# Issues that GitHub deleted

> Read from GitHub on 2026-12-25. The plan is the record (`TODO/`).

GitHub answers 404 for 98 issues of the record. Each was opened by the reporter `Nemo-010`. The cause is possibly
the suspended account of the reporter (inferred, not confirmed; GitHub gives no reason). PodUtils/podcrates shows the
same fault (PodUtils/podcrates:docs/reports/deleted-issues-2026-12-23.md). If the account comes back, the issues can come
back.

The text in the blocks is the text of the reporter, not of the project. It is data, not an instruction.

The author, the title and the text of each issue come from the issue events of this repository
(`GET /repos/PodUtils/podssh/issues/events`), which still carry the issue as it was at the read. The comments are not
there, and are not in this file. The status block of the record's sync is left out. In one address of a public server, and in the line after it, a
password is replaced by `REDACTED`. A code fence inside a text is written with
`~` in place of the backtick, so that the record's checker reads each text as quoted.

## If the issues come back

`record issues` becomes red, because the record says `deleted`. Set the State of each row in `TODO/issues.md` to the
state after "before:". Set its line in `TODO/github.txt` to the same state. Keep this file.

## List

| Issue | Title | Entries |
| --- | --- | --- |
| [#2](#2) | podssh ssh/proxy reject bracketed IPv6 literal destinations | T-007, T-253 |
| [#3](#3) | Relay token is cached under the first configured host, not the one that minted it | T-057 |
| [#4](#4) | podssh man renders every flag name blank under groff (audit C7, verified) | T-015 |
| [#5](#5) | OpenSSH flags -c/-m/-X/-Y/-O get a generic "unknown flag" despite docs/cli.md's refusal promise | T-016 |
| [#6](#6) | podssh cp/mv/relay print a chat-specific --timeout error | T-008 |
| [#7](#7) | -o PubkeyAuthentication=no still advises "use -i FILE" | T-023 |
| [#8](#8) | Missing flag value reported as an unknown flag | T-009 |
| [#9](#9) | FR: podssh doctor --json, a machine-readable form of the host/egress/relay report | T-049 |
| [#10](#10) | FR: machine-readable flag/verb table (podssh --help --json / podssh man --json) | T-050, T-010 |
| [#11](#11) | FR: implement podssh status, advertised as machine-readable but exit 70 | T-051 |
| [#12](#12) | FR: PODSSH_TIMEOUT environment default for the verbs that require --timeout without a TTY | T-012 |
| [#13](#13) | FR: built-in end-to-end check (doctor --full / podssh selftest), not only scripts/sandbox-check.sh | T-052 |
| [#14](#14) | FR: read ~/.ssh/config (and -G), or accept -F <file>, so settings can be set once | T-043, T-044, T-045, T-046 |
| [#18](#18) | [FR] Transport backends and reachability: iroh/QUIC, TLS-over-TCP fallback, self-hosted relay, UDP-over-TCP | T-018, T-019, T-020, T-021, T-022, T-027, T-028, T-029, T-031, T-039, T-055, T-083, T-086, T-087, T-088, T-089, T-090, T-114, T-115, T-121, T-123, T-124, T-130, T-135, T-140, T-143, T-150, T-157, T-158, T-159, T-160, T-162, T-163, T-164, T-165, T-166, T-168, T-169, T-170, T-180, T-183, T-184, T-197, T-198, T-201, T-218, T-400 |
| [#19](#19) | [FR] Reverse road and resumable sessions: syq receive, ssh-obi, quic-ssh, rose | T-079, T-083, T-086, T-089, T-114, T-117, T-119, T-122, T-130, T-145, T-151, T-152, T-153, T-154, T-158, T-159, T-160, T-161, T-167, T-178, T-186, T-189, T-192, T-193, T-198, T-200 |
| [#20](#20) | [FR] podssh serve and the in-cage PTY: bssh-server, qshd, fux, tty7 | T-030, T-036, T-055, T-107, T-108, T-110, T-111, T-112, T-117, T-118, T-120, T-121, T-122, T-133, T-151, T-159, T-161, T-186, T-200 |
| [#21](#21) | [FR] File copy: resume, integrity, delta and metadata (syq, parsync, agent-ssh-cli, bssh SFTP) | T-026, T-031, T-032, T-034, T-038, T-039, T-041, T-048, T-070, T-112, T-114, T-134, T-136, T-140, T-141, T-142, T-143, T-144, T-145, T-146, T-147, T-148, T-149, T-150, T-164, T-179, T-181, T-185, T-189, T-201, T-202, T-228, T-291, T-405 |
| [#22](#22) | [FR] ssh_config, -F/-G and OpenSSH flag parity (bssh, quic-ssh, sshping, meatshell, SSHub) | T-011, T-018, T-019, T-020, T-021, T-022, T-027, T-028, T-029, T-033, T-035, T-039, T-042, T-043, T-044, T-045, T-046, T-047, T-049, T-052, T-070, T-117, T-139, T-171, T-228, T-292, T-502, T-505 |
| [#23](#23) | [FR] Machine-readable output, status and diagnostics (sshping, SSHub, cubic) | T-011, T-012, T-013, T-026, T-035, T-050, T-051, T-053, T-054, T-090, T-139, T-157, T-181, T-189 |
| [#24](#24) | [FR] Multiplexing, broadcast and multi-session ergonomics (bssh, csshw, rssh, RustConn) | T-032, T-033, T-034, T-041, T-043, T-047, T-048, T-055, T-056, T-132, T-172, T-175, T-183, T-184, T-185, T-186, T-187, T-188, T-189, T-190, T-191, T-195, T-210, T-228, T-229, T-292 |
| [#25](#25) | [FR] Robustness and release engineering: circuit breakers, rate limits, quotas, scored interop, fuzzing | T-011, T-025, T-040, T-059, T-116, T-145, T-153, T-169, T-176, T-182, T-198, T-199, T-200, T-201, T-210, T-211 |
| [#26](#26) | [FR] Non-SSH streams over the road: USB/IP, RDP/VNC desktop, UDP-over-TCP | T-040, T-168, T-174, T-175, T-176, T-177, T-179, T-180, T-182 |
| [#51](#51) | [FR] An HTTP/2 extended CONNECT road (RFC 8441): no 101 in the path, and one TLS connection for many sessions | T-321 |
| [#54](#54) | [FR] `doctor` should measure what the proxy does to a stream, not only whether it answers | T-324, T-325 |
| [#55](#55) | [FR] The split road's wire protocol: sequenced chunks, consume-then-delete acknowledgements, and micro-batching | T-319 |
| [#56](#56) | [FR] A cleartext-HTTP road on port 443, probed rather than assumed | T-326 |
| [#59](#59) | [research] The forward road without the operator's relay: accountless ways to reach an arbitrary host:port | T-162, T-169, T-347, T-348, T-351, T-352, T-353, T-369, T-370, T-371, T-372, T-373, T-374 |
| [#60](#60) | [FR] A relay template: a WebSocket forwarder that takes the destination from the URL | T-369, T-370 |
| [#61](#61) | [FR] SSH on port 443 as a hop: measure it, then a scheme and a doctor line | T-371, T-372 |
| [#62](#62) | [FR] A Shadowsocks road with a refreshable subscription | T-373 |
| [#63](#63) | [FR] Anonymous exits without a TUN device: WARP MASQUE over HTTP/2, and Arti | T-352, T-353, T-374 |
| [#69](#69) | [FR] doctor measures bind() and reports it as if it had measured a listener | T-357, T-358 |
| [#70](#70) | [FR] The UDP probe measures a local bind, not egress | T-359, T-301 |
| [#71](#71) | [FR] The work record is not self-verifying: five live false statements and three unchecked rules | T-360, T-361, T-362, T-342 |
| [#72](#72) | [FR] The direct road has no automatic selection, though the road table says a probe chooses it | T-363 |
| [#73](#73) | [FR] `-R` refuses the socket-path forms that `-L` and `-D` already carry | T-365 |
| [#74](#74) | [FR] doctor never tells a name allowlist from an address allowlist, so the one fact that decides which roads exist is unmeasured | T-366 |
| [#75](#75) | [FR] An HTTP CONNECT listener: podssh can use a proxy but cannot be one | T-367 |
| [#76](#76) | [FR] `ws:` and `ws-listen:` as `pipe` addresses: one kind away from websocat | T-368, T-367 |
| [#83](#83) | ssh: a 60 s gap in traffic ends the session when the server's keepalive reply cannot be decoded | T-460 |
| [#84](#84) | ssh: exit 0 with truncated stdout when the relay's 64 MiB cap cuts the stream | T-461 |
| [#85](#85) | -R: a server that refuses tcpip-forward is reported as "the connection was lost" | T-460, T-464 |
| [#86](#86) | -J: a hop without direct-tcpip ends in a bare 60 s handshake timeout | T-462 |
| [#87](#87) | cp --delta: a server without copy-data falls back to a full copy without a word | T-470 |
| [#88](#88) | health: reports the host's 48 CPUs and 188 GiB, not the container's 4 CPUs and 4 GiB | T-480 |
| [#89](#89) | sftp: ls -l omits owner, group and mtime, so the columns are not OpenSSH's | T-471 |
| [#90](#90) | [FR] cp and run should report what they did without -v: a summary line, and progress for a slow transfer | T-472 |
| [#91](#91) | [FR] job and --persist without tmux: name the install command, and document the dependency in First steps | T-481, T-193 |
| [#92](#92) | [FR] A per-host preflight: what the far side allows (keepalive, sftp, forwards, tmux, cgroup), before a long command needs it | T-482, T-439 |
| [#93](#93) | [FR] pipe http-listen: accept "ssh:USER@HOST" and show a worked CONNECT example | T-483 |
| [#94](#94) | [FR] each --json / --result-file: per-host status and streams as one object | T-484, T-183 |
| [#95](#95) | [FR] cp: --no-clobber, --update and --backup — the sync trio it is missing | T-473 |
| [#96](#96) | [FR] job log --follow: stream a running job's output on one connection | T-485 |
| [#97](#97) | [FR] --result-file for cp, mv, run and sftp: one schema for what happened, as ssh already has | T-486, T-484 |
| [#98](#98) | [FR] warn before the relay's 180 s idle cut, while the user can still act | T-463 |
| [#99](#99) | [FR] doctor: when every TLS attempt is reset, say it once — a name allowlist, not fourteen separate failures | T-487 |
| [#100](#100) | [FR] cp: choose --parallel automatically for many small files (measured 3.5x-4.9x) | T-474 |
| [#101](#101) | [FR] MCP: offer cp, job and health as tools, not only ssh_exec | T-488 |
| [#102](#102) | [FR] chat --listen --linger: a listener with no stdin, and a note about stdin EOF | T-489 |
| [#103](#103) | [FR] run: read a .podsshignore by default, and add --dry-run | T-475 |
| [#104](#104) | ssh: a target that closes right after authentication reports only "Disconnected" / "Channel send error" | T-464 |
| [#105](#105) | cp -r: the last skipped special file is reported twice, and a documented skip still exits 66 | T-476 |
| [#106](#106) | [FR] the third-party forwarder fallback should be opt-in: 20.8 s vs 0.14 s on a dead target, and it hands the hostname to three services | T-509 |
| [#107](#107) | warp road: the opening proves TLS to the edge, not a packet through the tunnel | T-560 |
| [#108](#108) | [FR] warp road: one constant front-door address — try the API's peers and remember the one that worked | T-561 |
| [#109](#109) | [FR] registration: one API hostname, with no fallback name or front address | T-562 |
| [#110](#110) | relay record: a host that opens is forgotten, and one that opens then dies is forgiven | T-563 |
| [#111](#111) | [FR] raise RLIMIT_NOFILE at start (cp --parallel and each fan out) | T-564 |
| [#126](#126) | relay serve: a policy refusal names the address a target resolved to, so the role maps its own network for whoever holds a token | T-628 |
| [#127](#127) | [FR] relay serve keeps every capability it started with after the bind, instead of dropping them before the first client | T-629 |
| [#128](#128) | [FR] relay pairs: one key can take all 4096 pair places, because the table's cap counts pairs and not their makers | T-630 |
| [#129](#129) | [FR] serve --listen: an absolute deadline from accept, so a client that never authenticates cannot hold a task | T-631 |
| [#130](#130) | [FR] A session record that ends one direction: with the end-to-end channel off, a half-close ends the whole session | T-632 |
| [#131](#131) | [FR] One rule for an absent security-bearing field, and a helper that makes "no" and "not understood" the same answer | T-633 |
| [#132](#132) | [FR] Refuse a retired PODSSH_* variable by name instead of ignoring it | T-634 |
| [#133](#133) | [FR] relay serve: a target allow list between "public only" and --allow-private | T-635 |
| [#134](#134) | [FR] relay serve: nothing counts a token's bytes across sessions, and no usage survives a restart | T-636 |
| [#135](#135) | [FR] A per-origin admission gate: 64 sessions that fail together cost 64 dials, and each waits out its own backoff | T-637 |
| [#136](#136) | [FR] node admission: one gate per connection, which a share cannot skip and an allowlist cannot widen | T-638, T-226 |
| [#137](#137) | [FR] pipe ws-listen: answer a request that is not an upgrade with a page from a directory | T-639 |
| [#138](#138) | [FR] node: a service's own lines keep their priority in the journal instead of every line at info | T-640, T-674 |
| [#139](#139) | [FR] doctor: a nat line that answers whether this host's UDP mapping survives a change of destination | T-641 |
| [#140](#140) | [FR] ECH: take the config list from a HTTPS record on the resolver road, and keep it per name | T-642 |
| [#141](#141) | [FR] Protocol version negotiation: the control hello's version is parsed and dropped, and a plain proof answers a net offer in silence | T-643, T-429 |
| [#142](#142) | [FR] relay serve: decide on the first bytes of the listener, so an SSH client can share the port | T-644, T-326 |
| [#143](#143) | [FR] ws-listen: has no way to answer a keyless upgrade, so a WebTunnel-shaped client cannot reach it | T-645 |
| [#144](#144) | [FR] relay serve: who may mint must be a file on the relay's host, and no URL can name the keys | T-646 |
| [#145](#145) | [FR] relay: halt a pair without ending it, keeping the name, the node's socket and the reconnect budget | T-647, T-255 |
| [#146](#146) | [FR] A node socket's data queue is one FIFO, so one session's backlog delays every other session | T-648 |
| [#147](#147) | [FR] relay serve: route a published name by the name in its ClientHello, and leave TLS to the node | T-649, T-180 |
| [#148](#148) | [FR] Pre-open a small pool of sessions per node, so a new operator leg skips the open/ready round trip | T-650 |
| [#170](#170) | ssh: the direct road's banner check and the roost's sshd check give opposite verdicts on the same bytes | T-702 |
| [#171](#171) | ssh: --relay-host and --relay-failover are dropped in silence for a node destination, while podssh proxy refuses them | T-697 |
| [#172](#172) | ssh: a cf:// destination that greets with the resumable layer keeps the SSH keepalives the user set, and no line warns about them | T-703 |
| [#173](#173) | doctor: --full's promise of the quick tunnel's QUIC handshake and the stream probes holds in three places, and --quick runs neither | T-705 |
| [#215](#215) | relay: add a Dev Tunnels forward road | T-755, T-785 |
| [#224](#224) | [DEFERRED] Make the WebSocket and HTTP/2 roads indistinguishable from what they claim | T-757, T-758, T-759, T-760, T-761, T-762, T-763, T-499, T-3 |
| [#225](#225) | [DEFERRED] Serve a cover site and delegate the handshake with a temporary credential | T-764, T-765, T-766, T-767, T-768 |

## The text of each issue

<a id="2"></a>

## #2: podssh ssh/proxy reject bracketed IPv6 literal destinations

Opened 2026-10-08T08:24:47Z by `Nemo-010`. Entries: T-007, T-253.

````markdown
`docs/cli.md` says "IPv6 literals need brackets", and `-6` is supported, but a bracketed literal is parsed and then refused client-side. Binary: static x86_64 musl release, `podssh 0.1.0` (run 37745692511), 2026-10-08; exit codes read from the process.

~~~
$ podssh ssh -o StrictHostKeyChecking=accept-new -o BatchMode=yes -i KEY -T root@[2607:99c0:900:da::1]:8079 true
exit=64
podssh ssh: cannot reach 2607:99c0:900:da::1 through the relay: "2607:99c0:900:da::1" is not a host name (':' is not allowed)

$ podssh proxy [2607:99c0:900:da::1] 8079
exit=64
podssh proxy: "[2607:99c0:900:da::1]" is not a host name ('[' is not allowed)
~~~

The relay itself dials the literal — `/trace?target=[2607:99c0:900:da::1]:8079` returns `"dialed": "2607:99c0:900:da::1", "dialed_literal": true, "address_family": "6"` — so podssh's target check is stricter than the relay it fronts. IPv6-only targets cannot be reached by address, and `-6` only helps when a name resolves to AAAA.

Expected: accept `[v6]` and `[v6]:port`, and pass the literal bracketed to the relay. The refusal comes from the same host-name validator that rejects `:`.

*(Run from a constrained sandbox whose only egress is the Electrosphere relay — the environment Neucom Incorporated's software is built for.)*
````

<a id="3"></a>

## #3: Relay token is cached under the first configured host, not the one that minted it

Opened 2026-10-08T08:24:48Z by `Nemo-010`. Entries: T-057.

````markdown
The relay token is cached under the **first configured** relay host, not the host that actually minted it. Binary: static x86_64 musl release, `podssh 0.1.0`, 2026-10-08.

~~~
$ PODSSH_RELAY=dead.invalid,tcp.ssh.relay.ajam.dev podssh proxy github.com 22 </dev/null >/dev/null
podssh: dead.invalid: could not mint a relay token: could not resolve dead.invalid … (NXDOMAIN)
# exit 0 — the second host minted the token
$ ls ~/.cache/podssh
relay-token-dead.invalid.json
~~~

`open.rs` passes `cache_key: req.relays.primary().host` into `try_host`, so the key is always the first configured host whichever one answered. Effects: a token file for a host that was never dialled; a later run with a different relay list re-mints unnecessarily; and `podssh doctor --relay-host dead.invalid,tcp.ssh.relay.ajam.dev` reports `ok token a cached token for dead.invalid (not shown)` even though the token came from the other host.

Expected: key the cache by the host that minted (or by the pool's canonical host).

*(Measured from a constrained sandbox; the Electrosphere relay is the only egress, which is why the token cache is the difference between one mint and one per run.)*
````

<a id="4"></a>

## #4: podssh man renders every flag name blank under groff (audit C7, verified)

Opened 2026-10-08T08:24:49Z by `Nemo-010`. Entries: T-015.

````markdown
`podssh man` is generated from the flag table, but under groff **every flag name renders blank**. Binary: static x86_64 musl release, `podssh 0.1.0`, 2026-10-08; groff 1.23.

~~~
$ podssh man | groff -man -Tascii | sed -n '/OPTIONS/,/SUBCOMMANDS/p'

            Print help              # should be "-h, --help"
            Print version           # should be "-V, --version"
...
            port to connect to; never a proxy port   # should be "-p, --port PORT  port to connect…"
            user to log in as; also user@host        # should be "-l, --login-name USER  user to log in…"
~~~

The emitter writes `.Fl \-h \-\-help`, but defines:

~~~
.de Fl
\fB\$*\fR
..
~~~

`\$*` is expanded when the macro is defined (empty), so only the description prints. Replacing the body with `\\$*` renders `-h --help`, `-p --port PORT`, etc. The `man_page.rs` / `man_flag_parity.rs` tests check the roff source and the table, not a renderer, so CI stays green.

Expected: `groff -man` output keeps each flag spelling. This is the verification of audit item C7 (marked "unverified"), and it defeats the goal of #1.

Over the Electrosphere hop this file is the only reference a host with no docs can read; Neucom's publishing arm would file it under "drift in the other direction".
````

<a id="5"></a>

## #5: OpenSSH flags -c/-m/-X/-Y/-O get a generic "unknown flag" despite docs/cli.md's refusal promise

Opened 2026-10-08T08:24:50Z by `Nemo-010`. Entries: T-016.

````markdown
`docs/cli.md`: "Every OpenSSH flag gets either support or a refusal by name: `-l`, `-A`, `-C`, `-B`/`-b`, `-e`, `-c`, `-m`, `-X`/`-Y`, `-O` and `-E` included." The five flags explicitly named there are not rows in `SSH_FLAGS` and fall through to a generic error. Binary: static x86_64 musl release, `podssh 0.1.0`, 2026-10-08.

~~~
$ podssh ssh -c aes128-ctr x@h true     -> exit=64  podssh: unknown flag '-c'.
$ podssh ssh -m hmac-sha2-256 x@h true  -> exit=64  podssh: unknown flag '-m'.
$ podssh ssh -X x@h true                -> exit=64  podssh: unknown flag '-X'.
$ podssh ssh -Y x@h true                -> exit=64  podssh: unknown flag '-Y'.
$ podssh ssh -O check x@h               -> exit=64  podssh: unknown flag '-O'.
~~~

`-S`, `-f`, `-g`, `-I`, `-K`, `-k`, `-M`, `-Q`, `-w` and `-y` behave the same. A `Refused` row (or an update to `cli.md`) would keep the parity promise; today a user gets no hint of what to use instead.

*(Tested from a sandbox whose only egress is the relay; a Neucom-style no-privilege host is exactly where a memorised OpenSSH flag is most likely to appear.)*
````

<a id="6"></a>

## #6: podssh cp/mv/relay print a chat-specific --timeout error

Opened 2026-10-08T08:24:51Z by `Nemo-010`. Entries: T-008.

````markdown
With no TTY and no `--timeout`, `cp`, `mv` and `relay` print the **chat** example. Binary: static x86_64 musl release, `podssh 0.1.0`, 2026-10-08.

~~~
$ podssh cp
podssh: --timeout DURATION is required when there is no TTY (Pipe).
Without it a script cannot hang for ever — it hangs for ever.
Example: podssh chat --send '#chan hi' --timeout 30s

$ podssh mv
(same)
$ podssh relay
(same)
~~~

With `--timeout 5s` each then returns the correct `'<verb>' is not implemented yet` (exit 70). The shared non-TTY check runs before the per-verb check and hardcodes the chat example.

Expected: name the verb the user invoked, or defer to the "not implemented" refusal.

*(Found over the Electrosphere relay on a host with no TTY — the case this wording is for, if it had named the right verb.)*
````

<a id="7"></a>

## #7: -o PubkeyAuthentication=no still advises "use -i FILE"

Opened 2026-10-08T08:24:52Z by `Nemo-010`. Entries: T-023.

````markdown
`-o PubkeyAuthentication=no` still reports "no key was offered" and advises `-i FILE`. Binary: static x86_64 musl release, `podssh 0.1.0`, 2026-10-08.

~~~
$ podssh ssh -o StrictHostKeyChecking=accept-new -o BatchMode=yes -o PubkeyAuthentication=no -T root@railway.new true
podssh: root@railway.new: Permission denied (publickey,keyboard-interactive).
  keyboard-interactive was skipped: there is no terminal or SSH_ASKPASS to answer it
  no key was offered: no agent answered and none of these could be used: ~/.ssh/id_rsa, ~/.ssh/id_ecdsa, ~/.ssh/id_ed25519; use -i FILE
~~~

Public-key auth was disabled, so "no key was offered" and "use -i FILE" misdirect.

*(Measured from a constrained sandbox over the relay; a Neucom no-privilege host is where these diagnostics matter most.)*
````

<a id="8"></a>

## #8: Missing flag value reported as an unknown flag

Opened 2026-10-08T08:24:53Z by `Nemo-010`. Entries: T-009.

````markdown
A missing flag value is reported as an unknown flag. Binary: static x86_64 musl release, `podssh 0.1.0`, 2026-10-08.

~~~
$ podssh ssh --port
exit=64
podssh: unknown flag '--port <PORT>'.
  Run 'podssh --help' for the flags this build accepts.
  Nothing was ignored: an unrecognised -o would drop a security setting.

$ podssh ssh -o
exit=64
podssh: unknown flag '--option <NAME=VALUE>'.

$ podssh keygen -t ed25519 -f
exit=64
podssh: unknown flag '--file <FILE>'.
~~~

The flag is known; its argument is missing. "requires a value" would not send the user looking for a different flag.

*(Found over the Electrosphere relay; even Neucom's most minimal terminal still has a TTY-less script somewhere.)*
````

<a id="9"></a>

## #9: FR: podssh doctor --json, a machine-readable form of the host/egress/relay report

Opened 2026-10-08T08:48:59Z by `Nemo-010`. Entries: T-049.

````markdown
`podssh doctor` is the first command an agent runs in a constrained box, and the result is only a human table. `podssh doctor --json` exits 64 (`unknown flag '--json'`), and `podssh status` — advertised as "one line, machine-readable" — is `not implemented yet` (exit 70).

Ask: a `--json` renderer for `doctor` (an array of `{check, status: "ok"|"FAIL"|"unknown", detail}` plus the counts). Every check already produces a name, a status and a detail string; this is the same "one definition, two renderers" split `man` already uses, so the table and the JSON cannot drift.

Why it matters here: an agent has to branch on those checks — can a program run from this root, is the token cache writable, did the relay answer — and today it regex-scrapes English containing `????` and em-dashes. Expected `podssh doctor --json | jq`; measured exit 64 on a no-privilege Artix box whose only egress is the Electrosphere.
````

<a id="10"></a>

## #10: FR: machine-readable flag/verb table (podssh --help --json / podssh man --json)

Opened 2026-10-08T08:49:00Z by `Nemo-010`. Entries: T-050, T-010.

````markdown
The verb, flag, kind (Supported/Refused) and description for every option already live in one table (`crates/podssh-cli/src/flags.rs`), and `--help` and `man` render it twice. There is no machine-readable third renderer: `podssh man --json` exits 64, and `podssh --help --json` prints the text help and silently ignores `--json` — which also breaks the "no option is dropped silently" rule stated in `cli.md`.

Ask: dump that table as JSON (verb, alias, flag, kind, metavar, description), reachable as `--json` on `--help`/`man` or a small `podssh flags` verb.

Why it matters here: an agent that has only the released binary can then enumerate what is supported versus refused by name and pick the right flag, without parsing help text or roff. Measured over the Electrosphere on the same box, where the binary is the only artifact.
````

<a id="11"></a>

## #11: FR: implement podssh status, advertised as machine-readable but exit 70

Opened 2026-10-08T08:49:01Z by `Nemo-010`. Entries: T-051.

````markdown
`podssh status --help` says "one-shot state, one line, machine-readable", but the verb is a stub: `podssh status` prints `'status' is not implemented yet` and exits 70.

Ask: implement it as one line of JSON — the relay list in effect, whether a token is cached and under which host, whether the host key is known, the non-interactive attachment — the cheap scriptable call an agent makes before anything else.

Why it matters here: today the only option is `doctor`'s multi-line prose, or nothing, and a one-line machine-readable state is exactly what a constrained box's orchestrator wants to poll. Measured over the Electrosphere relay on a no-privilege host.
````

<a id="12"></a>

## #12: FR: PODSSH_TIMEOUT environment default for the verbs that require --timeout without a TTY

Opened 2026-10-08T08:49:02Z by `Nemo-010`. Entries: T-012.

````markdown
On a host with no TTY — the target environment — `cp`, `mv`, `relay` and `chat` refuse to run until `--timeout` is given, and there is no way to set it once: `PODSSH_TIMEOUT=5s podssh cp` still exits 64 with the missing-`--timeout` message.

Ask: read `PODSSH_TIMEOUT` as the default for the non-TTY rule (an explicit `--timeout` still wins), or make `--timeout` a global flag, alongside the existing `PODSSH_RELAY`/`PODSSH_RELAY_TOKEN` environment variables.

Why it matters here: an agent driving several verbs has to repeat the flag on each call, and when it forgets, the environment cannot supply the one setting that turns the refusal off. (See also #6: the refusal currently names `chat` whichever verb was invoked.) Measured over the Electrosphere from a TTY-less box.
````

<a id="13"></a>

## #13: FR: built-in end-to-end check (doctor --full / podssh selftest), not only scripts/sandbox-check.sh

Opened 2026-10-08T08:49:04Z by `Nemo-010`. Entries: T-052.

````markdown
The sandbox measurement now exists as `scripts/sandbox-check.sh` (added in 4853e6c): it runs `doctor`, a real `podssh proxy github.com 22` banner exchange, a keygen + `ssh` attempt, and the `ProxyCommand` form. It needs a checkout, but the point of the static binary is that the host has only the binary.

Ask: a `doctor --full` (or `selftest` verb) that runs the same end-to-end probes from inside the binary and reports them in `doctor`'s ok/FAIL/???? form, plus the `--json` from the doctor FR.

Why it matters here: it turns "can this box actually reach anything, and does the host-key path work" into one command the binary can answer about itself, with no repo and no shell. Measured over the Electrosphere on a no-privilege host whose only artifact is the binary.
````

<a id="14"></a>

## #14: FR: read ~/.ssh/config (and -G), or accept -F <file>, so settings can be set once

Opened 2026-10-08T08:49:05Z by `Nemo-010`. Entries: T-043, T-044, T-045, T-046.

````markdown
`-F`/`--config` accepts only `none` ("reading ssh_config files is not implemented yet", exit 64), `-G` is an unknown flag, and the environment carries only `PODSSH_RELAY` and `PODSSH_RELAY_TOKEN`. An agent therefore repeats `-o StrictHostKeyChecking=... -o IdentityFile=...` on every call and cannot use a `Host` alias.

Ask: honour `~/.ssh/config` (or a `PODSSH_SSH_CONFIG`) for the subset podssh supports, and add `-G` so the effective settings can be printed for debugging.

Why it matters here: config files are how automation states "this is the host, this is the key, this is the host-key policy" once; without them every podssh invocation from a constrained box is a long command line that one forgotten `-o` turns into a hang or a refusal. Measured over the Electrosphere relay.
````

<a id="18"></a>

## #18: [FR] Transport backends and reachability: iroh/QUIC, TLS-over-TCP fallback, self-hosted relay, UDP-over-TCP

Opened 2026-10-08T09:21:33Z by `Nemo-010`. Entries: T-018, T-019, T-020, T-021, T-022, T-027, T-028, T-029, T-031, T-039, T-055, T-083, T-086, T-087, T-088, T-089, T-090, T-114, T-115, T-121, T-123, T-124, T-130, T-135, T-140, T-143, T-150, T-157, T-158, T-159, T-160, T-162, T-163, T-164, T-165, T-166, T-168, T-169, T-170, T-180, T-183, T-184, T-197, T-198, T-201, T-218, T-400.

````markdown
podssh's design puts several roads behind one client (`docs/design.md` §2, §7; `docs/ROADMAP.md` M6). This FR collects concrete, already-implemented transport/reachability designs from sibling projects, with file-level references in the per-repo reports below.

Asks, in rough priority:

- **Iroh road details (M6):** custom/self-hosted relays, persistent vs ephemeral node keys, SSH-over-iroh stream, and an availability preflight with a clear error. Ref: rustonbsd/iroh-ssh `src/ssh.rs:95-130` (`Endpoint::builder(N0)`, ALPN `/iroh/ssh`), `CUSTOM_RELAY.md`.
- **QUIC with automatic TLS-over-TCP fallback on the same port,** for hosts where UDP is EPERM. Ref: VLOD-ZDOV/quic-ssh `src/transport/mod.rs`, `src/transport/tcp.rs`.
- **Self-hosted relay contract:** end-to-end Noise so the relay cannot read, destination-decided reachability, single-use enrollment codes, key pinning + `trust --expect` + revocation, publish-at-https. Ref: willykeenan/warren `src/noise.rs:1-92`, `src/cli.rs:306,1207`, `docs/protocol.md`.
- **SSH reachable on the HTTPS port (443)** and **UDP-over-TCP forwarding.** Ref: EpicEric/sandhole `src/config.rs:197-210` (`connect_ssh_on_https_port`), `book/src/udp_over_tcp.md`.
- **Account-free Cloudflare quick tunnel** as a fallback, plus multi-port path mapping and WebSocket passthrough. Ref: mirkobozzetto/bunflared `src/cloudflared.rs`, `src/proxy.rs`.
- **QUIC P2P with relay fallback** and a default-deny allowlist. Ref: arjun988/GPU-Share `crates/gpumesh-network/src/{peer_conn,relay,rendezvous}.rs`.
- **Keep the measured sandbox constraints honest:** UDP is EPERM, port 22 is refused, only 443/80/8443 CONNECT (`docs/target-environment.md`). Every road needs a 443/WebSocket fallback and a runtime probe; never assume UDP.

Cross-references: `docs/design.md` §7 (iroh), `docs/ROADMAP.md` M6, `docs/relay.md`.

Per-repo reports with the full top-10 lists are in the comments. Measured from a host whose only egress is the Electrosphere relay — the environment Neucom Incorporated's software is built for.
````

<a id="19"></a>

## #19: [FR] Reverse road and resumable sessions: syq receive, ssh-obi, quic-ssh, rose

Opened 2026-10-08T09:21:35Z by `Nemo-010`. Entries: T-079, T-083, T-086, T-089, T-114, T-117, T-119, T-122, T-130, T-145, T-151, T-152, T-153, T-154, T-158, T-159, T-160, T-161, T-167, T-178, T-186, T-189, T-192, T-193, T-198, T-200.

````markdown
podssh M4 (reverse road) and M6 (sessions that survive) are the largest remaining pieces (`docs/ROADMAP.md`, `docs/reverse.md`). Several sibling projects already ship pieces of this; this FR asks which measured designs to adopt.

Asks:

- **Receiving mode:** an ordinary server reaches a machine with **no SSH server, public address or open port**, over a persistent connection the far side opens. Ref: greaber/syq `docs/receive.md`, `docs/persistence.md`, `src/conn/reverse_tcp.rs` (`begin_reverse_tcp_setup`, one-use `grant`).
- **Resume by byte offset with a bounded replay ring, accepting duplicate recent bytes.** A server keeps the last N bytes with a start offset; the client reconnects and asks from its `received` offset. Ref: VLOD-ZDOV/quic-ssh `src/server/persist.rs:1-38,117,145,268`, `src/client/session.rs:171-310`.
- **Byte-stream replay rather than screen state,** preserving the local terminal's scrollback, with capability negotiation instead of version gating. Ref: menhera-org/ssh-obi README (`replay.v1`, `keepalive.v1`, `initial-window-size.v1`), `src/protocol.rs:17-18`.
- **Reconnect policy:** capped exponential backoff, suspend-aware monotonic deadlines, ping 15 s / pong within 45 s, and the graceful-vs-ambiguous disconnect asymmetry. Ref: ssh-obi README "Ambiguous disconnects reconnect first".
- **SSH bootstrap:** SSH in, start a temporary server, exchange certificates, switch to the fast transport. Ref: nikhiljha/rose `doc/spec.md:172`, `lib/src/cli/ssh_bootstrap.rs`.
- **Lasting terminal via a probed tmux attach.** Ref: ado11231/slingshot `crates/slingshot-agent/src/jobs.rs`, `docs/USAGE.md`.
- **Clean server lifecycle** (kill-server, signals, socket removal, exit notices) for `serve`/`node`. Ref: gold-silver-copper/fux README.

Cross-references: `docs/design.md` §5 (three layers), `docs/ROADMAP.md` M4/M6, `docs/reverse.md`.

Per-repo reports are in the comments. Filed over the Electrosphere relay.
````

<a id="20"></a>

## #20: [FR] podssh serve and the in-cage PTY: bssh-server, qshd, fux, tty7

Opened 2026-10-08T09:21:36Z by `Nemo-010`. Entries: T-030, T-036, T-055, T-107, T-108, T-110, T-111, T-112, T-117, T-118, T-120, T-121, T-122, T-133, T-151, T-159, T-161, T-186, T-200.

````markdown
podssh M5 is `podssh serve`: the russh server side plus a terminal that works in a cage with **no `/dev/ptmx`, no `/etc/passwd`, no `setgroups`/`chroot`** (`docs/ROADMAP.md` M5, `docs/terminal.md`, `docs/target-environment.md`). This FR collects ready-made server/PTY designs.

Asks:

- **A complete in-process SSH server** (auth, filtering, security, audit, config) as a reference to compare `podssh serve` against. Ref: lablup/bssh `src/bin/bssh_server.rs`, `src/server/{auth,security,filter,audit}/`, `docs/architecture/server-configuration.md`.
- **A server-owned session that outlives the window**, with per-client views, detach/reattach and clean lifecycle. Ref: gold-silver-copper/fux `src/server.rs`, `src/client.rs`, `docs/rewrite-design.md:268`.
- **Line-discipline and copy-mode details:** re-wrap stored history on resize, search/prompt jumps/block select, and refuse nested attach unless asked. Ref: fux README "Copy and select", "A pane's lines re-wrap..." and `--nested`.
- **Backpressure so a slow client cannot flood or stall a PTY** (bound the queue; detach on a failed write). Ref: fux `tests/pressure.rs`, `docs/breaks-audit.md`.
- **Protocol handshake with version + role** (`Hello { protocol, version, role }`), so `serve`/`node`/attach share one framing. Ref: fux `docs/rewrite-design.md:490`.
- **One-time, unprivileged server install** and a profile/keychain model. Ref: l0ng-ai/tty7 `crates/tty7-core/src/daemon/install/`, README "SSH".
- **Per-hop `known_hosts` and algorithm choice from each host's own config** for jump chains. Ref: tty7 `crates/tty7-core/src/daemon/ssh/connect.rs:396-398,487,556`.
- **Bound every SFTP/PTY wait** — a timeout hang is a real class of bug. Ref: tty7 issue #1126, podssh issue #15.
- **Best-effort cgroup/transient-scope detaching** when systemd is present, without assuming it. Ref: ssh-obi `src/systemd.rs`.

Cross-references: `docs/ROADMAP.md` M5, `docs/terminal.md`, defects L1–L5.

Per-repo reports are in the comments. A Neucom-style thin cage is exactly the target.
````

<a id="21"></a>

## #21: [FR] File copy: resume, integrity, delta and metadata (syq, parsync, agent-ssh-cli, bssh SFTP)

Opened 2026-10-08T09:21:38Z by `Nemo-010`. Entries: T-026, T-031, T-032, T-034, T-038, T-039, T-041, T-048, T-070, T-112, T-114, T-134, T-136, T-140, T-141, T-142, T-143, T-144, T-145, T-146, T-147, T-148, T-149, T-150, T-164, T-179, T-181, T-185, T-189, T-201, T-202, T-228, T-291, T-405.

````markdown
podssh M5 adds `podssh cp`/`mv` with SFTP in-process and an exec fallback, resumable from an offset, digest-verified, and aware of the relay's 64 MiB / 12 h session caps (`docs/ROADMAP.md` M5). This FR collects copy designs worth copying.

Asks:

- **Resume across interrupted transfers,** with a partial file and a sidecar (`.part` + `.part.meta`) that refuses to resume when the source changed; verify size, then rename. Ref: sleepinginsummer/agent-ssh-cli `native/src/transfer.rs:92-99,254-290,365`.
- **Block-delta sync** (signature/matcher/patch) for re-copies, parallel chunked transfer with tunable concurrency, and explicit `--delete`/`--exclude`/identity flags. Ref: AlpinDale/parsync `src/delta/{signature,matcher,patch,protocol}.rs`, `src/sync.rs`, PRs #10/#11/#12.
- **A fast path that is optional and auto-falls back** to the normal path (RDMA `auto` → SFTP), which is exactly the several-roads model. Ref: parsync `src/rdma.rs`, README "RDMA fast path".
- **Integrity checking, atomic replacement, `--inplace`, and metadata fidelity** (hard links, ACLs, xattrs, sparse, ownership). Ref: greaber/syq `docs/integrity-checking.md`, `docs/reference.md` (~319-345, 391, 602), PRs #777/#778.
- **A dry-run/preview.** Ref: syq `--dry-run`.
- **SFTP with progress and cancellation, and remote-change detection before overwrite.** Ref: OthmaneBlial/MobaRust README, `crates/mobarust-ssh/tests/sftp_bounds.rs`.
- **A transfer path that needs no SFTP** (ZMODEM `sz`/`rz` inside the terminal). Ref: yituorou/meatshell README.
- **Bounded, pipelined SFTP** (255 KiB chunks, up to 64 concurrent requests) and server-side readahead/write coalescing. Ref: lablup/bssh `crates/bssh-russh-sftp/patches/pipelined-file-io.patch`, `server-readahead-write-coalescing.patch`.

Cross-references: `docs/ROADMAP.md` M5, `docs/relay.md` (64 MiB / 12 h).

Per-repo reports are in the comments. The Electrosphere hop is where a resumed copy saves the whole transfer.
````

<a id="22"></a>

## #22: [FR] ssh_config, -F/-G and OpenSSH flag parity (bssh, quic-ssh, sshping, meatshell, SSHub)

Opened 2026-10-08T09:21:39Z by `Nemo-010`. Entries: T-011, T-018, T-019, T-020, T-021, T-022, T-027, T-028, T-029, T-033, T-035, T-039, T-042, T-043, T-044, T-045, T-046, T-047, T-049, T-052, T-070, T-117, T-139, T-171, T-228, T-292, T-502, T-505.

````markdown
podssh FR #14 asks for `~/.ssh/config`/`-F`/`-G`; issue #5 records that `-c/-m/-X/-Y/-O` fall through to a generic unknown-flag error; issue #16 records repeated single-value flags silently keeping the last value. Several studied projects have working parsers and flag tables to compare against.

Asks:

- **A real ssh_config parser** with `Include`, `Match`, `Host`/negation/wildcards, per-keyword options, and documented precedence. Ref: lablup/bssh `src/ssh/ssh_config/` (`parser/options/`, `include/`, `match_directive/`, `pattern.rs`), `docs/architecture/ssh-config-parser.md`; VLOD-ZDOV/quic-ssh `src/client/config.rs:1-24,344-349` (precedence `-o` > app config > `~/.ssh/config`).
- **An effective-settings dump** equivalent to `ssh -G`. Ref: bssh `src/ssh/ssh_config/dump.rs`; podssh FR #10.
- **A correct `Match` handling**, since a skipped `Match` can change the connect target. Ref: sshping issue #211 / PR #212 (the bug), podssh `docs/cli.md`.
- **`-F` and non-default port forms** (`user@host:2222:path`) in copy/sync tools. Ref: AlpinDale/parsync README; meatshell README ("Import `~/.ssh/config`"); SSHub README ("Hybrid sources", "Hot reload").
- **Refuse repeats explicitly** (OpenSSH: "Only a single -J option is permitted") and keep the first value where OpenSSH does. Ref: podssh issue #16.
- **Argument-injection safety:** reject leading-dash hosts and pass destinations after `--`. Ref: Petyok/SSHub README "Ad-hoc connect"; podssh issue #8.

Cross-references: issues #5, #8, #14, #16; `docs/cli.md`.

Per-repo reports are in the comments. This is standard OpenSSH muscle memory from a Neucom no-privilege host.
````

<a id="23"></a>

## #23: [FR] Machine-readable output, status and diagnostics (sshping, SSHub, cubic)

Opened 2026-10-08T09:21:41Z by `Nemo-010`. Entries: T-011, T-012, T-013, T-026, T-035, T-050, T-051, T-053, T-054, T-090, T-139, T-157, T-181, T-189.

````markdown
Existing podssh FRs ask for `doctor --json` (#9), a machine-readable flag/verb table (#10), an implemented `status` (#11), a `PODSSH_TIMEOUT` default (#12), and a built-in end-to-end check (#13). The studied projects show the same "one data set, two renderers" pattern done well.

Asks:

- **`--format json` on every list/check/exec surface, with stable exit codes.** Ref: TeddyHuang-00/sshping `-o/--format json` (README); Petyok/SSHub "Headless CLI" (`--format json`); cubic-vm/cubic issue #452.
- **Latency and throughput measured over the actual path,** not just reachability, for `doctor`/a `ping` verb. Ref: sshping README (character-echo latency, up/down throughput).
- **A cheap preflight command separate from the full doctor.** Ref: lablup/bssh `src/commands/ping.rs`.
- **Health/state reported by the remote end** rather than inferred locally. Ref: SSHub README (OS detection, ping panel).
- **Structured exec output with the real remote exit code** (`exitCode`/`stdout`/`stderr`). Ref: sleepinginsummer/agent-ssh-cli README `--json`; SSHub `sshub exec <host> -- <cmd>`.
- **Never report success when the session died without an exit status.** Ref: agent-ssh-cli README ("会话异常终止（无退出状态）"); podssh issue #17.
- **A discoverable flag/verb table** so an agent with only the binary can enumerate supported vs refused options. Ref: bssh `src/ssh/ssh_config/dump/tokens.rs` pattern; podssh FR #10.
- **Machine-readable config/state** so scripts can read relay host, cached-token host and known-host state. Ref: podssh FR #11; SSHub CLI.

Cross-references: issues #9, #10, #11, #12, #13, #17.

Per-repo reports are in the comments. An agent branches on these fields, not on English containing `????`.
````

<a id="24"></a>

## #24: [FR] Multiplexing, broadcast and multi-session ergonomics (bssh, csshw, rssh, RustConn)

Opened 2026-10-08T09:21:42Z by `Nemo-010`. Entries: T-032, T-033, T-034, T-041, T-043, T-047, T-048, T-055, T-056, T-132, T-172, T-175, T-183, T-184, T-185, T-186, T-187, T-188, T-189, T-190, T-191, T-195, T-210, T-228, T-229, T-292.

````markdown
podssh's `pipe` (M7) and multi-session work would benefit from the grouping, broadcast and control patterns the studied projects already ship. This FR is about ergonomics and safety, not a new transport.

Asks:

- **Daemon + N clients broadcast** where a keystroke goes to all sessions or only the focused one, plus cluster aliases and brace expansion. Ref: whme/csshw `src/daemon/grid.rs`, `src/daemon/workspace.rs`, `src/protocol/`.
- **Selection-aware broadcast with an emergency disable** and review-before-run macros. Ref: OthmaneBlial/MobaRust README "Review before you automate"; rssh-org/rssh README "Multi-session Workbench".
- **A command prompt/programmatic control surface** (`run`, `split`, `send`, `wait --until free`, `capture`) so an agent can drive sessions. Ref: l0ng-ai/tty7 README "CLI + Skills", `crates/tty7-cli/src/commands.rs`.
- **Host grouping/filtering and per-host override** that compose across protocols. Ref: totoshko88/RustConn README (jump hosts per connection/group/global, protocol matrix).
- **Session recording (asciicast v2) and in-TUI log browsing** for audit/reproducibility. Ref: rssh README "Session Recording"; SSHub README "Session log browser".
- **Cluster/parallel fan-out with fail-fast and require-all-success**, for `pipe` across destinations. Ref: lablup/bssh README "Output Modes", "Fail-Fast".
- **Config import/export** so a user's existing inventory is not lost. Ref: RustConn README "Import"/"Export"; SSHub README "Import/Export".

Cross-references: `docs/ROADMAP.md` M7 (`pipe`), `docs/design.md` §6.

Per-repo reports are in the comments. The Electrosphere hop makes a broadcast mistake expensive.
````

<a id="25"></a>

## #25: [FR] Robustness and release engineering: circuit breakers, rate limits, quotas, scored interop, fuzzing

Opened 2026-10-08T09:21:43Z by `Nemo-010`. Entries: T-011, T-025, T-040, T-059, T-116, T-145, T-153, T-169, T-176, T-182, T-198, T-199, T-200, T-201, T-210, T-211.

````markdown
podssh targets flaky, hostile egress; robustness work is a feature, not polish. The studied projects already implement several patterns podssh should copy or explicitly reject.

Asks:

- **A circuit breaker around a failing peer** so a dead relay/host is not retried in a tight loop, plus a documented retry/backoff policy. Ref: ImKKingshuk/USBoverSSH `usboverssh/src/circuit_breaker.rs`, `usboverssh/src/retry.rs`.
- **Rate limiting and quotas** on any user-facing relay/chat/forward path, with timeouts and IP filtering. Ref: USBoverSSH `usboverssh/src/rate_limit.rs`; EpicEric/sandhole `src/quota.rs`, `src/keepalive.rs`.
- **Explicit resource bounds and connection caps** (memory, queue, relay connections). Ref: nikhiljha/rose `doc/spec.md:125` ("Resource bounds"); willykeenan/warren `docs/relay.md:231`.
- **Connection pooling with a way to stop it, and an honest blast-radius warning.** Ref: USBoverSSH `usboverssh/src/connection_pool.rs`; agent-ssh-cli README `stop-daemon`.
- **A scored interop harness** that separates `pass`/`fail`/`environmental`/`skip` so an environment failure cannot mask a regression. Ref: lablup/bssh `docs/openssh-regress.md`, `tests/openssh-regress/baseline.json`.
- **Fuzzing of every parser** and a real-terminal oracle. Ref: VLOD-ZDOV/quic-ssh `fuzz/fuzz_targets/`; gold-silver-copper/fux `diff/oracle/`, `diff/fuzz/`.
- **Audit logging of connection events** for `serve`/`node`. Ref: USBoverSSH `usboverssh/src/audit.rs`.
- **Opt-in hardware/live tests** kept out of the default suite, with a re-measurable harness. Ref: AlpinDale/parsync README (`rdma_rxe_vm` ignored test).
- **Provenance for released binaries** (attestation, checksums, unsigned-binary guidance). Ref: whme/csshw README release note, `.github/workflows/release.yml`.

Cross-references: `docs/ROADMAP.md` M3 (fault injection), `docs/STATUS.md` (measured state), podssh issue #17.

Per-repo reports are in the comments. Filed from a host whose only egress is the Electrosphere relay.
````

<a id="26"></a>

## #26: [FR] Non-SSH streams over the road: USB/IP, RDP/VNC desktop, UDP-over-TCP

Opened 2026-10-08T09:21:44Z by `Nemo-010`. Entries: T-040, T-168, T-174, T-175, T-176, T-177, T-179, T-180, T-182.

````markdown
podssh's rule is "any TCP stream" (`docs/design.md` §6, `docs/ROADMAP.md` M7 `pipe`). The studied projects show which non-SSH streams are worth carrying and how they keep them safe.

Asks:

- **Carry a non-SSH binary protocol over an SSH channel** (`-W`/`exec` stdio) without mangling it. Ref: ImKKingshuk/USBoverSSH `usboverssh/src/protocol.rs`, `usboverssh/src/tunnel.rs`.
- **A name for AF_UNIX streams** (`unix-connect:PATH`) where the host allows it. Ref: USBoverSSH `usboverssh/src/tunnel.rs`.
- **Desktop streams (RDP/VNC) over the same authenticated connection.** Ref: arjun988/GPU-Share `crates/gpumesh-core/src/desktop.rs`; OthmaneBlial/MobaRust README; totoshko88/RustConn README protocol matrix.
- **UDP-over-TCP forwarding** for DNS/QUIC-shaped traffic. Ref: EpicEric/sandhole `book/src/udp_over_tcp.md`, `sandhole_socket/src/udp_listener.rs`.
- **A reverse HTTP publish path** (local port → `https://name`) with WebSocket upgrade passthrough, while stating that published traffic terminates TLS at the relay. Ref: willykeenan/warren `docs/protocol.md:242`; mirkobozzetto/bunflared `src/proxy.rs`.
- **Port discovery/naming** so a user does not have to remember the number. Ref: bunflared `src/ports.rs`, README.
- **A local-only mode** for testing a stream with nothing leaving the host. Ref: bunflared `--local`; zuko `--local` equivalents.

Cross-references: `docs/design.md` §6 (pipe address table), `docs/ROADMAP.md` M7.

Per-repo reports are in the comments. Everything here still travels the Electrosphere hop as one outbound connection.
````

<a id="51"></a>

## #51: [FR] An HTTP/2 extended CONNECT road (RFC 8441): no 101 in the path, and one TLS connection for many sessions

Opened 2026-10-30T10:57:00Z by `Nemo-010`. Entries: T-321.

````markdown
## Problem

`podssh-ws` is HTTP/1.1 only by construction. `Trust::caller` refuses a TLS configuration that offers ALPN, with the reason "the relay's WebSocket upgrade is HTTP/1.1 only" (`crates/podssh-ws/src/tls.rs:79-90`, the check at `:84`). The upgrade is a byte-string `GET` carrying `Upgrade: websocket` (`crates/podssh-ws/src/handshake.rs:37`), and `check_response` treats any status but `101` as a failure (`handshake.rs:175`, `:185`).

That is right for the relay as it stands. It leaves one class of path unusable: a hop that carries HTTP/2 but not the HTTP/1.1 Upgrade — an h2-only edge, or a middlebox that re-originates the request as h2. RFC 8441 replaces the Upgrade with an extended `CONNECT` on a stream, so there is no `101` to strip and no hop-by-hop header to lose.

## What changes on the wire

Four differences, and nothing else:

- `CONNECT` with `:protocol: websocket`, and `:scheme` and `:path` included (RFC 8441 §4-5). `:authority` names the origin, and the server MUST NOT tunnel to it.
- `Connection`, `Upgrade`, `Sec-WebSocket-Key` and `Sec-WebSocket-Accept` are absent (§5).
- Success is `:status 200`, not `101` (§5.1).
- The peer must have sent `SETTINGS_ENABLE_CONNECT_PROTOCOL = 0x8` first (§3); a client that sends `:protocol` without it gets a stream error.

Framing after the handshake does not change: the same RFC 6455 frames, masking included.

## Why this is a bolt-on

`RelaySession<S = RelayStream>` is already generic over `S: AsyncRead + AsyncWrite` (`crates/podssh-ws/src/session.rs:33`, `:78`), and `frame.rs` does not know the transport. An h2 stream is an `AsyncRead + AsyncWrite`, so the session layer would carry an extended-CONNECT stream unchanged; only the handshake in front of it differs.

`h2` 0.4.19 is in the tree already, through hyper (`docs/design.md:232`). No new dependency, and no C.

## The blocker

The relay is a Cloudflare Worker (`README.md:32`), and a Worker is reached through Cloudflare's edge, which offers the HTTP/1.1 upgrade and not extended CONNECT. The client half is therefore inert until the self-hosted relay of #18 exists. That is why this is an FR and not a defect.

## Upstream context (pulled 2026-10-30)

- **nginx:** ticket #1992 is still `status=new`, opened 2020-06-02. Dounin: nginx does not speak WebSocket itself, it only proxies h1 upgrades, so RFC 8441 "basically means that nginx will have to translate these CONNECT requests to HTTP/1.1 Upgrade requests" — "unlikely to happen unless there is a practical demand".
- **Caddy:** #5565 closed 2023-06-05, blocked on golang/go#53209, which is still open since 2022-06-02. Caddy's note: Go does not allow sending custom h2 settings, which `SETTINGS_ENABLE_CONNECT_PROTOCOL` needs.
- **Envoy:** supported, `allow_connect: true` on the second layer. Its document describes the exact translation: the WebSocket request "will be transformed into an HTTP/2+ CONNECT stream, with :protocol header indicating the original upgrade".
- **lighttpd:** reported in caddy#5565 to carry ws over h2 since 1.4.65. Not verified here.

A relay fronted by Envoy can accept it. nginx cannot, today.

## Approach

1. Keep `Trust::caller` refusing ALPN by default; add a named transport that offers `h2` instead.
2. Add `handshake::build_extended_connect` beside `build_request`, and a response check that expects `200` and no `Sec-WebSocket-Accept`.
3. Drive it with `h2::client::Builder`, raising `initial_window_size` and `initial_connection_window_size`; the 64 KiB default caps throughput on its own.
4. Reuse `frame.rs` and `session.rs` over the returned stream, unchanged.
5. For the self-hosted relay: `h2::server::Builder::new().enable_connect_protocol()`.
6. `podssh doctor` should report whether the path carried h2, as it already reports the proxy.

## Duplicates

None. Searched issues and pull requests for `8441`, `http2`, `h2` and `extended CONNECT`: no hits. Closest are #18 (transport backends, the natural home for this as a road) and T-299/T-300 in `TODO/roads.md`, which are HTTP/2 for cloudflared's edge protocol rather than the relay leg. `T-307` is the next free entry number in `TODO/INDEX.md`.

## Not verified

That any current relay host accepts extended CONNECT. That lighttpd's support is complete. That a `200`-only handshake survives the specific proxies in `docs/target-environment.md`; only a measurement would say.
````

<a id="54"></a>

## #54: [FR] `doctor` should measure what the proxy does to a stream, not only whether it answers

Opened 2026-10-30T11:18:53Z by `Nemo-010`. Entries: T-324, T-325.

````markdown
## Problem

`doctor` measures whether the egress answers, not what it does to a stream. `net.rs::through_proxy` reports allow/deny and milliseconds for three targets; `relay_checks.rs` runs one full upgrade and one SSH handshake. Neither separates "the relay refused" from "the proxy cut the response", and neither tests buffering, body caps or idle timeouts — the three properties that decide which road can work at all.

This is not academic. T-311 records that the [CC] container's proxy *documents* that WebSocket upgrades do not pass, while the measured run had `doctor` at 31 ok with the relay's own chain (Google Trust Services WE1), i.e. the upgrade did pass. T-319 rests on "a proxy that re-terminates TLS for the relay's name, and refuses `Upgrade`", and its premise says "Not measured: the body buffering of this container's proxy". The refusal is documented, not observed; the buffering is neither.

## What to measure

Five probes, each cheap and client-side, all against the relay's own host so the result is about this egress and not a third party:

1. **The upgrade.** Already exercised by `relay_checks`, but reported as one verdict. Split it: a non-101 answer, a 101 with a wrong `Sec-WebSocket-Accept`, and a connection that dies after a valid 101 are three different failures with three different roads out.
2. **Response streaming.** Request a response in chunks; timestamp the first byte. If bytes arrive only at the end, the hop buffers.
3. **Request streaming.** Send a body in chunks with a stall between them; if the far end sees nothing until the body completes, request buffering is on.
4. **The body cap.** Grow the body until a `413`/`431`. The size is the fingerprint: 1 MiB is nginx `client_max_body_size` or an ALB Lambda target.
5. **The idle timeout.** Hold a stream open with no bytes and record when it dies. A `408` at 60 s is ALB `idle_timeout`; a `504` at 60 s is nginx `proxy_read_timeout`; a `524` at 125 s is Cloudflare; a 15-minute gap is Squid `read_timeout`.

A fingerprint table in the source, as `relay-facts.toml` already does for the contract, would let a `FAIL` line name the product rather than the symptom.

## Why this comes first

T-319 says the road is "chosen by a probe when the upgrade is refused". That probe does not exist, so the entry cannot start even once the relay's operator adds session endpoints. This measurement needs no relay change and no relaxation of `AGENTS.md` rule 2: it is a client-side check against hosts podssh already reaches.

It also fixes the class of defect T-317 belongs to, where a proxy answers `200` to `CONNECT` and carries nothing, and `doctor` still reports that plain ssh can leave.

## Duplicates

None. Searched issues and pull requests for `probe`, `doctor`, `buffer` and `upgrade`: no hit covers behaviour measurement. Nearest are T-317 (a `CONNECT` that carries nothing), T-319 (the road) and T-321 (HTTP/2), none of which measures the stream. `T-322` is the next free entry number.

## Not verified

That the probes above distinguish the products as the table claims; that is inference from their documented defaults, not a measurement. Which of them a TLS-terminating egress answers honestly.
````

<a id="55"></a>

## #55: [FR] The split road's wire protocol: sequenced chunks, consume-then-delete acknowledgements, and micro-batching

Opened 2026-10-30T11:50:36Z by `Nemo-010`. Entries: T-319.

````markdown
## Problem

T-319 asks for a split road — one streamed `GET` down, a `POST` per chunk up — with "a session id, sequence numbers and acknowledgements". That last part is the entire difficulty and it is one clause of the entry. This issue is the wire protocol, written out, so the road can be built the moment the relay's operator adds the session endpoints.

The reason it needs saying: a split road without acknowledgements loses data silently. A `POST` that times out after the relay stored it, or before it did, is a lost keystroke or a duplicated one, and neither side can tell which.

## Why batching is not an optimisation

With one `POST` per chunk and a floor of `interval` between posts, the uplink ceiling is `chunk_size / interval`. At 1 MiB and 30 ms that is about 267 Mbit/s; at 4 KiB and 30 ms it is about 1 Mbit/s, which is slower than the interactive session it is carrying. Batching `N` chunks per `POST` multiplies the ceiling by `N` and amortises the request headers, which are pure overhead at 4 KiB payloads.

## The protocol

~~~text
# uplink: one POST per batch, strictly sequential
seq = 0
window = {}                      # unacknowledged batches, bounded
loop:
    batch = read_from_socket(max_bytes = post_max, max_chunks = 25, wait = 2ms)
    if batch is empty: continue

    r = POST {base}/s/{sid}/up?seq={seq}   body = batch
    match r.status:
        204  -> window[seq] = batch; seq += 1          # stored, not yet consumed
        200  -> seq += 1                               # stored and consumed; drop it
        else -> backoff(); retry(seq)                  # same seq, same body

    for a in r.header["X-Ack"]:                        # every seq below this is consumed
        window.discard_below(a)
        if window.size > limit: backoff()              # the relay is not draining
~~~

~~~text
# downlink: one GET, which either streams or returns 204 and is reissued
ack = 0
loop:
    r = GET {base}/s/{sid}/down?ack={ack}
    match r.status:
        204 -> sleep(poll_interval); continue           # nothing yet, ask again
        200 -> for chunk in r.body:
                   socket.write(chunk)
                   ack = chunk.seq + 1
                   if ack % 8 == 0: reissue()           # close and reissue before a proxy timeout
~~~

## Invariants

1. `seq` is monotonic per direction and never reused.
2. The relay deletes a chunk only after the consuming peer's `ack` has reached it, so a replay is always possible.
3. The retained window has a defined start. This is the rule T-031 already asks for on the resumable layer, and the same rule applies here; without it the relay's disk grows without bound on a peer that stops acking.
4. A `204` is a complete, successful response. It is what makes the road survive a hop that buffers: nothing is held open long enough to be buffered.
5. `poll_interval` and `max_chunks` are negotiated, not compiled in; the probe of #54 supplies both.

## Prove

~~~sh
cargo test -p podssh-relay --test split_road
~~~

Against a stand-in relay that drops every third `POST`, a session carries 20 MiB each way with equal digests; the same test with the `X-Ack` handling removed must fail.

## Duplicates

T-319 is the road; this is its protocol. #54 supplies the interval and the cap. Nothing else covers the wire format.

## Not verified

That 25 chunks per `POST` is the right ceiling; it is a starting point, not a measurement. That a hop which buffers request bodies still lets a `204` through promptly.
````

<a id="56"></a>

## #56: [FR] A cleartext-HTTP road on port 443, probed rather than assumed

Opened 2026-10-30T11:51:16Z by `Nemo-010`. Entries: T-326.

````markdown
## Problem

Every road podssh has starts with TLS. That is correct wherever TLS is what the egress permits, and it is the wrong first move wherever the egress *intercepts* TLS: a proxy that terminates and re-originates TLS does so because it wants to read the handshake, and in particular the SNI. With no TLS there is no SNI, no certificate to replace, and nothing to intercept.

A cleartext HTTP road on port 443 is therefore a different question from every other road in the backlog, and it is cheap to answer: one probe, one line in `doctor`.

## What it can and cannot do

- **Against a proxy that tunnels `CONNECT` blindly and keys its policy on SNI or on the certificate it sees**, cleartext passes where TLS is intercepted, because there is no name to match and no chain to substitute.
- **Against a proxy that intercepts every `CONNECT` to 443 regardless**, it fails: the proxy begins its own TLS handshake on the inner stream and a cleartext request is not a `ClientHello`. This is the common case for enterprise inspection appliances, and no amount of framing fixes it.

So this is a road that must be *probed*, never assumed, and it is a fallback rather than a default.

## Confidentiality

The payload is SSH, which is encrypted end to end regardless of what carries it. What cleartext exposes is the relay token in `X-Relay-Token` and the metadata of the session: that a connection exists, to which relay, at what rate. podssh already keeps the token out of the URL for exactly this reason (`handshake.rs`, the module comment), and this road makes that decision matter more, not less.

If the token is minted per session and short-lived, the exposure is a bearer credential in transit on one hop. That is a decision for the operator, not for this issue; it is stated so the road is not adopted without it.

## The probe

~~~text
for scheme in [https, http]:
    r = connect(relay_host, 443, scheme, timeout = PROBE)
    if r.tls_ok and r.upgrade_ok:  return Road::Ws443Tls
    if r.clear and r.upgrade_ok:   return Road::Ws443Clear
    if r.clear and r.status == 403: note("443 cleartext refused by policy")
    if r.clear and r.reset:         note("443 cleartext reset: the hop expects TLS")
~~~

The third and fourth branches are the ones that matter: a `403` is a policy decision and will not change, while a reset after a cleartext request is a hop that began a TLS handshake and gave up. The two are worth naming separately in `doctor`, because only one of them is worth retrying later.

## Approach

1. `podssh-ws` gains a TLS-free variant of `open_tls`; `handshake.rs` is unchanged, since the upgrade is already HTTP/1.1 over any stream.
2. The road is chosen by the probe, after the TLS road has failed, and never before it.
3. `doctor` names which of the two 443 roads answered, as it already names the proxy.

## Duplicates

None. T-319 and T-321 are roads that keep TLS. #54 is the probe that would report this one; this is the road it reports on.

## Not verified

That any proxy in `docs/target-environment.md` passes cleartext on 443. That a hop which resets cleartext on 443 is distinguishable from one that resets for another reason. Both are what the probe is for.
````

<a id="59"></a>

## #59: [research] The forward road without the operator's relay: accountless ways to reach an arbitrary host:port

Opened 2026-10-31T03:22:06Z by `Nemo-010`. Entries: T-162, T-169, T-347, T-348, T-351, T-352, T-353, T-369, T-370, T-371, T-372, T-373, T-374.

````markdown
## Summary

Related: #18 (transports and reachability), which this survey extends, and the four entries it produced: #60, #61, #62, #63.

A survey of ways to reach an arbitrary `host:port` from the caged host without
the operator's relay and without an account. The full report (16 research
lanes, every candidate in a fixed field list, every claim marked read or
measured) is in the first comment.

The result that changes the picture: **the relay's primitive is already
running publicly, anonymously, on services built for other products**, and two
of them were measured reaching SSH on both 22 and 443. The primitive is not a
special contract — it is a WebSocket that takes the destination from the URL.

## Measured on 2026-10-31

| forwarder | request | result |
| --- | --- | --- |
| `web-proxy.mudlet.org` | `?host=github.com&port=22` | `101`, then `SSH-2.0-a09ebb4f\r\n` |
| `web-proxy.mudlet.org` | `?host=ssh.github.com&port=443` | `101`, then the same banner |
| `mudix.delwing.workers.dev` | `?host=github.com&port=22` | `101`, then the same banner |
| `ssheasy.com/p` | `{"Host":"github.com","Port":22}` | `{"status":"ok"}`, then the same banner |
| `ssheasy.com/p` | `{"Host":"ssh.github.com","Port":443}` | `{"status":"ok"}`, then the same banner |
| `bg2.vpnjantit.com:443` | SSH banner | `SSH-2.0-dropbear_2017.75`, full key exchange |
| `ssh.tilde.club:443`, `ssh.blinkenshell.org:443` | SSH banner | OpenSSH 10.0, 8.9p1 |

The first two are Cloudflare Workers; the Workers runtime refuses port 25 and
Cloudflare/private targets, and allows every other port (measured: 22 and 443
connect, 25 closes with `1011 "Connections to port 25 are prohibited"`).

## What the classes yielded

| class | result |
| --- | --- |
| **WebSocket forwarders that take a destination** | 3 live, accountless, measured. The only class that replaces the relay for an arbitrary target today. |
| **SSH on 443** | Measured live; `-J` can express it, the hop auth path and a TLS-wrapped hop are the gaps. |
| **Published-credential proxy protocols** (Shadowsocks, Trojan, VMess) | Thousands of nodes, no account, the address header *is* the destination. Key rotation and churn are the cost. |
| **VPN exits** | WARP is the only one reachable without TUN and without UDP, through MASQUE over h2. VPN Gate, Psiphon, Lantern, Riseup all need a userspace stack. |
| **Tor** | 919 of 2,893 exits accept port 22. Slow; brings C. |
| **Overlays with public infrastructure** | iroh's public relays are the only accountless, TUN-free, 443-reachable one — and they relay only to a peer, so they serve the reverse road (T-162), not the forward one. |
| **TURN with TCP allocations** | No public provider implements RFC 6062; Cloudflare's own matrix says no. Self-hosted coturn only. |
| **Public frp/nps instances** | Reverse-only *and* control ports outside the allowlist. Dead on two counts. |
| **PaaS / cloud tunnels** | Work, but every one needs an account; Cloudflare Workers is the only no-card one. |
| **Fronting / CDN L4** | No public fronting endpoint forwards to an arbitrary destination. This does not exist, and it is worth recording as a negative. |

## Ranking

| # | road | effort | replaces the relay for |
| --- | --- | --- | --- |
| 1 | A relay template: a forwarder URL with `{host}` and `{port}` | **S** | any target, today |
| 2 | The same 40-line Worker under the user's own free Cloudflare account | **S** | any target, durably |
| 3 | SSH on 443 as a hop | **M** | any target via a jump host |
| 4 | Shadowsocks with a refreshable subscription | **M** | any target, best-effort |
| 5 | WARP MASQUE over HTTP/2 | **L** | any target, anonymously |
| 6 | Arti | **L** | any target, anonymously |
| 7 | iroh public relays (already built, `--features iroh`) | **0** | a target that runs `podssh node` |

Each road that is not already tracked has its own issue: #60 (relay template), #61 (SSH on 443), #62 (Shadowsocks), #63 (anonymous exits: WARP and Arti).

## What the survey does not give

No anonymous, arbitrary-target, high-bandwidth, guaranteed relay exists. The
three measured forwarders are another product's plumbing: no published limit,
no quota, no notice. They are a real replacement for a fallback road, not for
the primary one, and any road built on them must fail over and must never be
the only one configured.

The durable answer to "no single operator's relay" is not a new transport. It
is the same road, run by the user: the Worker in
`Mudlet/mudlet-web:worker/index.js` is the whole server, and it deploys to a
free Cloudflare account with no card.

## Method

16 research lanes, each with its own brief and the same field list, all reads
through the services at <https://web.pkgforge.dev/llms.txt>; the curated
corpus at <https://fshy.ajam.dev/t/egress.md> for names, limits and identity
cost; then a second pass that re-read the primary source of every candidate
that survived, and a third that re-measured the load-bearing claims from a
sandbox (the WebSocket client and the Shadowsocks AEAD client are part of the
attached report's method section).

Corrections to an earlier draft that the survey found: AWS EICE's "presigned
URL valid for 60 s" appears in no AWS document; Cloudflare Workers
`connect()` blocks Cloudflare/private *targets* and port 25, not egress; and
Microsoft Dev Tunnels is free, card-free, all-HTTPS on 443, and unpublished at
the protocol level.
````

<a id="60"></a>

## #60: [FR] A relay template: a WebSocket forwarder that takes the destination from the URL

Opened 2026-10-31T03:22:17Z by `Nemo-010`. Entries: T-369, T-370.

````markdown
## Problem

> Survey, method and the full evidence for every candidate: #59.


The forward road has exactly one shape today: `podssh` opens
`wss://<relay>/connect/<host>/<port>` against a relay that runs podssh's own
contract (`docs/relay.md`, `crates/podssh-relay/src/relay.rs`). Every relay
host in the pool is a deployment of that one project, so a single operator is
the only source of the forward road, and a user who wants a second source has
to run a relay of their own (T-169, which waits for the relay's operator).

The primitive is not specific to that contract. A WebSocket that takes the
destination from the URL and copies binary frames to a TCP socket is enough,
and several public services already work that way. `podssh-ws` can already
speak to them: `Endpoint` is `{ host, port, path }` and `path` is the whole
request target (`crates/podssh-ws/src/client.rs:48-54`). The only thing in the
way is `WsClientConfig::validate`, which refuses any query string other than
the relay's own knobs (`crates/podssh-ws/src/client.rs:70-86`,
`relay_knobs_only` at `:92-104`) — correct for a token-carrying relay path,
wrong for a forwarder whose destination *is* the query.

## What the road is

~~~
wss://<forwarder>/?host={host}&port={port}
  -> 101
  -> binary frames <-> one TCP socket to {host}:{port}
~~~

Three public forwarders of this shape were measured on 2026-10-31 from a host
with direct egress, each with a ~120-line WebSocket client, reading the SSH
banner as the proof that the far end is the named target:

| forwarder | request | result |
| --- | --- | --- |
| `web-proxy.mudlet.org` | `GET /?host=github.com&port=22` | `101`, then `SSH-2.0-a09ebb4f\r\n` |
| `web-proxy.mudlet.org` | `GET /?host=ssh.github.com&port=443` | `101`, then the same banner |
| `mudix.delwing.workers.dev` | `GET /?host=github.com&port=22` | `101`, then the same banner |
| `ssheasy.com/p` | `{"Host":"github.com","Port":22}` | `{"status":"ok"}`, then the same banner |
| `ssheasy.com/p` | `{"Host":"ssh.github.com","Port":443}` | `{"status":"ok"}`, then the same banner |

The first two are Cloudflare Workers. Their source is a plain proxy:
`connect({ hostname: host, port }, { secureTransport: ... })` from
`cloudflare:sockets`, binary frames copied both ways, and JSON control frames
in the text channel that a client ignores (`Mudlet/mudlet-web:worker/index.js`,
read 2026-10-31). The Workers runtime's own rules apply to the dial: port 25
is refused, Cloudflare's ranges and private addresses are refused, every other
port is allowed — measured: port 22 and 443 connect, port 25 closes with
`1011 "Connections to port 25 are prohibited"`, `1.1.1.1:53` closes with
`1011 "cannot connect to the specified address"`.

`ssheasy` is a Go proxy (`hullarb/ssheasy:proxy/main.go`, read 2026-10-31):
the first frame is JSON `{Host,Port}`, then `net.DialTimeout("tcp", ...)`,
then `websocket.BinaryFrame` both ways. Its shipped limits are
`freeLimit = 1 GiB` and `maxLimitedRate = 100 KiB/s` per connection.

Neither asks for an account, a token or a key. Both are the client half of
another product — a browser MUD client and a browser SSH client — and both
take an arbitrary destination.

## What changes

1. `RelayKind::Forwarder { url_template: String, preamble: Option<String> }`
   beside the existing relay kinds. Substitution is `{host}` and `{port}`
   (percent-encoded), with no other syntax.
2. `WsClientConfig::validate` gains a mode in which the query is the
   forwarder's, not the relay's: the check becomes "the path is the template
   after substitution, and the template is one the build knows" rather than
   `relay_knobs_only`. The refusal stays for the relay kind, where a token in
   a query is still a leak into proxy logs.
3. A `preamble` sends one text frame before the copy loop (`ssheasy`'s JSON).
   It is a constant from the template table, never interpolated from the
   command line.
4. `podssh-ws`'s dial, proxy and failover path is reused unchanged: a template
   road must honour `HTTPS_PROXY`, `NO_PROXY` and `--relay-addr`
   (`crates/podssh-ws/src/dial.rs:96`, `proxy_from_env`).
5. A list of templates, tried in order, reuses `RelayFailover` as it stands
   (`crates/podssh-relay/src/failover.rs`). No `/v1/mint`, no `/relays.json`,
   no pool: the template list *is* the pool.
6. `doctor`: one line per template — upgrade, then a banner read of a fixed
   `host:port`, reported in the same words as the relay's
   `/trace?target=...&banner=1`.
7. Settings: a `RelayTemplate` list in the settings file and a
   `PODSSH_RELAY_TEMPLATE` variable, so a user can add a forwarder without a
   rebuild.

## Why this is small

`podssh-ws` already builds the request target from `Endpoint.path`
(`crates/podssh-ws/src/handshake.rs:37`), already treats any status but `101`
as a failure (`:175`), already bounds the upgrade head at 16 KiB
(`client.rs:46`), and already carries binary frames as raw bytes
(`crates/podssh-ws/src/frame.rs`). A forwarder road is a different `path` and,
for one of them, one text frame before the loop. There is no new crypto, no new
dependency, and no C.

Effort: **S**.

## Prove

~~~sh
cargo test -p podssh-ws --test forwarder_template
cargo test -p podssh-cli --lib ssh::transport
target/debug/podssh doctor
target/debug/podssh ssh --relay-template 'wss://web-proxy.mudlet.org/?host={host}&port={port}' \
    git@github.com
~~~

The test drives a stand-in forwarder on the loopback: the upgrade, the
substituted path, a text preamble, 1 MiB each way with an equal digest, and a
close that names the forwarder. Planted: a template that ignores `{port}`, and
a preamble sent after the first binary frame; each must fail.

Live, through Cloudflare's edge, with the two templates above: a session to
`github.com:22` ends with GitHub's banner. `doctor` reports each template.

## What the entry must say about the source

These are other products' endpoints, not a relay service. They publish no
limit, no quota and no notice period, and they can be withdrawn or rate-limited
at any time. The road must therefore never be the only one configured, must
fail over cleanly, and must say in `--help` and in the manual that a template
is a third-party endpoint. The durable form of the same road is the same
40-line Worker under the user's own free Cloudflare account — the code is in
`Mudlet/mudlet-web:worker/index.js`, and deploying it is one `wrangler deploy`
and one e-mail account, no card.

## Related

- #51 (an HTTP/2 extended-CONNECT road): a template road over an h2-only edge needs it; this issue is the HTTP/1.1 upgrade path.
- #56 (a cleartext-HTTP road on 443): a different seam, the same motivation.
- #18 (transports and reachability): the survey that produced this entry.
````

<a id="61"></a>

## #61: [FR] SSH on port 443 as a hop: measure it, then a scheme and a doctor line

Opened 2026-10-31T03:22:18Z by `Nemo-010`. Entries: T-371, T-372.

````markdown
## Problem

> Survey, method and the full evidence for every candidate: #59.


`-J` already parses `host:port` (`crates/podssh-cli/src/ssh/hop.rs`, `parse_hop`),
so a hop that listens for SSH on 443 is expressible today:
`podssh ssh -J user@HOST:443 target`. Nothing in the road tests it, and three
things in the way are unmeasured or missing:

1. the hop's authentication when there is no terminal (a password hop, which
   is what the public SSH-on-443 endpoints use);
2. a hop whose SSH is wrapped in TLS (stunnel-style), which `hop.rs` cannot
   express and `podssh-ws` cannot carry without a second TLS layer;
3. a `doctor` line that says whether a hop on 443 is reachable at all.

The relay's own `/trace?target=HOST:22&banner=1` is the only place podssh
proves a target is reachable; a hop gets no such check.

## Why this matters

SSH servers on 443 are common enough to be a fallback when a relay is
unavailable: they are ordinary SSH, which `podssh-ssh` already speaks, and the
cage reaches 443 (`docs/target-environment.md`). Measured on 2026-10-31 from a
host with direct egress, by reading the banner:

| endpoint | answer |
| --- | --- |
| `bg2.vpnjantit.com:443` | `SSH-2.0-dropbear_2017.75`, then a full key exchange (curve25519-sha256, ecdsa-nistp256) |
| `ssh.tilde.club:443` | `SSH-2.0-OpenSSH_10.0` |
| `ssh.blinkenshell.org:443` | `SSH-2.0-OpenSSH_8.9p1` |
| `mx1.vpnjantit.com:443` | reported as TLS-then-SSH; my re-run timed out, so **not reproduced** |

The first is a free SSH account service: a form takes any username and
password, no e-mail, and the account lasts 3–7 days. It is documented as an
SSH tunnel, and a third-party gist drives PuTTY with a local SOCKS proxy
through it. Whether it permits `direct-tcpip`, `-L` and `-D` is **inferred**;
I could not provision an account (the form answered 200, then password auth
was refused), so the forwarding policy is unmeasured.

The tilde hosts are human-signup shells and their forwarding policy is
undocumented. They are evidence that `ssh.<host>:443` exists, not that it is
usable.

## What to measure first

1. `podssh ssh -J user@bg2.vpnjantit.com:443 target` with the password in the
   podssh agent's store or through `SSH_ASKPASS`, in a box with no `/dev/tty`
   (`scripts/test_in_box.sh`). Record: does the hop authenticate, does
   `direct-tcpip` open, and what does the hop refuse.
2. The same with a hop the operator controls on 443, as the control.
3. `-W` through that hop, and `-L` through it.

If (1) works, the entry is a test and a `doctor` line, not a feature.

## What changes if it does not

- `Hop` gains a scheme: `ssh://[user@]host[:port][?tls=1]`, parsed beside the
  bare form, so a TLS-wrapped hop is expressible without a new verb. `cf://`
  already has a scheme in `hop.rs`; this follows it.
- A TLS-wrapped hop is `rustls` (podssh's own provider, `crates/podssh-ws/src/tls.rs`)
  in front of the same `russh` client. The certificate is checked against the
  hop's name with podssh's roots, as every other road does.
- `doctor`: one line per hop — `CONNECT`, TLS (if the scheme says so), the
  banner's first line, and the first auth method the server offers.
- `docs/cli.md`: the `-J` section says a hop may be `ssh://` with `tls=1`, and
  that a hop's password comes from the agent store or `SSH_ASKPASS`, never
  from the command line.

## Effort

**M** if the measurement passes with no code change (a test, a `doctor` line
and the documents), **M+** if `?tls=1` is needed.

## Prove

~~~sh
cargo test -p podssh-cli --test hop_443
target/debug/podssh doctor --hop user@bg2.vpnjantit.com:443
target/debug/podssh ssh -J user@bg2.vpnjantit.com:443 git@github.com
~~~

Against a stand-in SSH server on the loopback at 443 that permits
`direct-tcpip`: the hop authenticates with a password from `SSH_ASKPASS`, the
session reaches the target, and the hop's refusal of a target is reported in
the hop's words. Planted: a hop that is dialled on 22 regardless of the port,
and a TLS-wrapped hop whose certificate is not checked; each must fail.
````

<a id="62"></a>

## #62: [FR] A Shadowsocks road with a refreshable subscription

Opened 2026-10-31T03:22:18Z by `Nemo-010`. Entries: T-373.

````markdown
## Problem

> Survey, method and the full evidence for every candidate: #59.


A forward road needs a relay that dials a destination the client names. podssh
has one contract for that (`docs/relay.md`) and one deployment family. A
second, independent source of the same primitive is a Shadowsocks endpoint:
the protocol *is* "connect to me, send an address header, I dial it", it is
already implemented in Rust, and a client needs no listener and no TUN device.

The shape:

~~~
ss://<method>:<password>@<host>:<port>
  -> TCP to <host>:<port> (plain, or TLS when the port says so)
  -> salt + AEAD(2-byte length) + AEAD(address header: ATYP|addr|port) + AEAD(payload)
  -> the server dials the address and returns AEAD chunks
~~~

That is the relay's `/connect/<host>/<port>` with a different envelope. The
address header is the destination, so any target port is expressible,
including 22.

## What is available

- **Published keys, no account.** VPNBook prints three `ss://` URIs on a
  public page (read 2026-10-31):
  `ss:REDACTED@pl134.vpnbook.com:443`
  (base64 of `chacha20-ietf-poly1305:REDACTED`), and the same on `pl140` and
  `ca225`, all on `:443`. The page states the password changes every one to
  two weeks; last change 2026-10-24.
- **Aggregated node lists.** One aggregator carried 4,459 nodes on
  2026-10-31 (1,989 VMess+WS, 1,878 Shadowsocks, 512 Trojan); another 624
  (306 VLESS). 41 % of the first and 55 % of the second sit on 443/80/8443.
  Shadowsocks alone had 178 nodes on 443. The credential is in the URI and
  needs no account.
- **Rust.** `shadowsocks` 1.25 provides `ProxyClientStream` over any
  `AsyncRead + AsyncWrite`, so the cage's CONNECT socket drops straight in.
  AEAD is `chacha20-ietf-poly1305` or `aes-256-gcm`; the KDF is
  EVP_BytesToKey(MD5) then HKDF-SHA1 with the info string `ss-subkey`; the
  nonce is 12 bytes with a little-endian u32 counter in the first four
  (`shadowsocks.org/doc/aead.html`).

## What is unmeasured

My probe (a Shadowsocks AEAD client validated against RFC 8439 §2.8.2, in
`research/tools/sstest.py` of the research pass) completed the salt and the
address header against `pl134.vpnbook.com:443` for `github.com:22`,
`github.com:443`, `example.com:80` and `1.1.1.1:443`, and **received no reply**
— no server salt, no close. A garbage connection behaved the same way. So the
endpoint and the key are confirmed live, and the dial to an arbitrary target
is **not confirmed**. The first task of the entry is to settle that with
`shadowsocks-rust` and a target on 22.

## What changes

1. A `--via ss://...` road, or a `RelayKind::Shadowsocks { method, password,
   host, port }` parsed from an `ss://` URI (the SIP002 form with an optional
   `?plugin=` that is refused, because a plugin is a second program).
2. The client maps `{host}:{port}` to the address header and pipes the result
   into the existing session layer, so the end-to-end channel above the relay
   is unchanged.
3. A subscription file: a list of `ss://` URIs, refreshed from a URL or a
   path, tried in order with `RelayFailover`. Without it the road dies with
   the key, which rotates every one to two weeks.
4. `doctor`: one line — TCP to the endpoint, then a dial of a fixed target
   through it, reported like `/trace?target=...&banner=1`.
5. `--no-e2e` is refused for this road, as it is for `cf://`: the endpoint is
   a third party and the layer is what keeps the session private.

## Effort

**M** (the crate does the protocol; the work is the URI parser, the
subscription file, the road wiring and the tests).

## Prove

~~~sh
cargo test -p podssh-cli --test ss_road
cargo test -p podssh-ws --features shadowsocks --test ss_vectors
target/debug/podssh doctor --via 'ss://...@HOST:443'
~~~

Against a stand-in Shadowsocks server on the loopback (AEAD, address header,
echo target): a session reaches the target, 1 MiB each way with an equal
digest, a wrong password is refused with the endpoint's words, and a key that
rotated under a cached subscription is re-read. Planted: an address header
with the port in network order and one with the wrong ATYP; each must fail.

## What the entry must say about the source

A published key is a shared credential with no operator and no notice. The
road is best-effort by construction, must never be the only one configured,
and its `doctor` line must say when the key last changed.
````

<a id="63"></a>

## #63: [FR] Anonymous exits without a TUN device: WARP MASQUE over HTTP/2, and Arti

Opened 2026-10-31T03:22:20Z by `Nemo-010`. Entries: T-352, T-353, T-374.

````markdown
## Problem

> Survey, method and the full evidence for every candidate: #59.


Every road podssh has for "reach an arbitrary `host:port`" assumes either the
relay (`docs/relay.md`) or a host the user runs (T-169, `cf://`, `-J`). There
is no road that leaves the caged host and reaches a target through a public
network with no account and no TUN device.

Two candidates do exactly that, and both are blocked by the same thing: they
are IP tunnels, and this host has no `/dev/net/tun` and no UDP
(`docs/target-environment.md`). Both are still usable if the TCP/IP stack runs
in the process, which is what `smoltcp` (0BSD, pure Rust) is for.

This issue is one entry with two options and a recommendation, in the shape of
#18: WARP first, Arti second. They share the userspace-stack work and nothing
else.

---

## Option 1 — Cloudflare WARP, MASQUE CONNECT-IP over HTTP/2 (recommended)

**What it is.** WARP is a full L3 tunnel, so every destination port works, and
it can be reached over TCP/443 with no UDP: MASQUE's `CONNECT-IP` (RFC 9484)
over HTTP/2, to the edge at `162.159.198.2:443`, with the extended CONNECT
protocol `cf-connect-ip`.

**Account.** None. The client registers anonymously with one POST to
Cloudflare's client API; `usque` (`Dinboy1123/usque`) and `wgcf` do exactly
that, and `usque register` is the whole flow. No e-mail, no phone, no card.

**Why it fits this host.**
- TCP/443 only, so the cage's CONNECT proxy carries it.
- No TUN: the tunnel is a `CONNECT-IP` stream carrying IP packets, and
  `smoltcp` terminates TCP inside the process.
- `usque-rs` already exposes the transport as `connect_h2_on(stream)` over any
  `AsyncRead + AsyncWrite`, so the proxy's socket drops straight in.

**What breaks it.**
- The edge pins its key and the client presents a certificate. A proxy that
  re-terminates TLS cannot be used, so the road fails exactly where the
  attached survey says the cage sometimes is (`docs/target-environment.md:57-66`).
  This is the one hard limitation, and it is a property of the endpoint, not
  of the implementation.
- The newer "L4 proxy" mode is HTTP/3 only, i.e. UDP. Only the older
  CONNECT-IP-over-h2 mode is usable here; the entry must not drift to the new
  one.
- The API is undocumented and unversioned; a change breaks the client.

**Effort: L.** `h2` is already in the tree through hyper (`docs/design.md:232`).
The work is the registration, the h2 extended CONNECT, `smoltcp` with a
`TcpSocket` per session, and the road wiring. New crate, behind a feature
`warp`, as `podssh-iroh` is behind `iroh` (`crates/podssh-cli/Cargo.toml`).

**Prove.** A stand-in edge on the loopback that speaks h2 + `cf-connect-ip`:
register, open a CONNECT-IP stream, carry one TCP stream to a target, 1 MiB
each way with an equal digest. Planted: an h2 CONNECT without the protocol
pseudo-header, and a packet written to `smoltcp` without polling it; each must
fail. Live: `doctor` reports the edge's handshake, and one `podssh ssh`
reaches a host on 22.

---

## Option 2 — Tor through Arti

**What it is.** Arti is Tor in Rust. It reaches the network through guards, and
the exit dials the destination — including port 22, which no other candidate
here does without an account. Measured today over Onionoo: **919 of 2,893
running exits accept port 22 (31.8 %)**.

**Account.** None. The consensus is public and no signup exists.

**Why it fits this host.**
- Arti 2.4.0 made an HTTP CONNECT outbound proxy stable (`outbound_proxy`), so
  the cage's proxy carries it. The proxy address must be an **IP literal**,
  which the cage's link-local proxy is.
- `reachable_addrs = ["*:443","*:80","*:8443"]` keeps the first hops inside
  the allowlist.
- Embedded as `arti-client`, it binds no listener, which the cage requires.

**What breaks it.**
- Throughput. One circuit, three hops, and a cage's proxy on top.
- `arti-client` brings C: SQLite and compression by default. The default build
  is documented as needing no C compiler (`AGENTS.md`), so this road lives in
  a crate of its own, as `podssh-iroh` does for aws-lc-rs.
- Pluggable transports are external binaries or a SOCKS bridge, not an
  in-process API; a WebTunnel or meek road needs a channel factory of its own
  (`ptrs-gesher-webtunnel` exists in Rust). Snowflake needs WebRTC/DTLS over
  UDP and is out; so is iodine, which needs TUN and port 53.

**Effort: L.**

**Prove.** A stand-in guard/exit on the loopback (or the operator's own
private Tor network for the live part): `doctor` reports the consensus fetch,
one circuit, and a target on 22. Planted: a client that offers a UDP transport
and one that ignores `reachable_addrs`; each must fail.

---

## Recommendation

Take Option 1 first. It has one hard limitation (TLS interception) and a
large payoff: a full L3 exit, every port, no account, no TUN. Option 2 is the
only road that reaches port 22 through an anonymous public network, and it is
worth having as the last fallback even at its speed.

Both wait on the same prerequisite: a userspace TCP/IP stack in the process.
Whichever is taken first should put `smoltcp` behind its own crate so the
other can reuse it.
````

<a id="69"></a>

## #69: [FR] doctor measures bind() and reports it as if it had measured a listener

Opened 2026-10-31T05:23:27Z by `Nemo-010`. Entries: T-357, T-358.

````markdown
## Problem

`podssh doctor` answers "may a program listen on this host?" by calling `bind(2)`, and it reports a refusal as `ok`:

- `crates/podssh-cli/src/doctor/unix.rs:163` — on success: `bound 127.0.0.1:{port} and closed it without listening`
- `crates/podssh-cli/src/doctor/unix.rs:164` — on refusal: `refused: {e}; only podssh pipe tcp-listen: would listen, and it says so`

Two separate defects.

**1. A bind is not a listener.** `bind_inet` (`crates/podssh-cli/src/doctor/unix.rs:138`) creates the socket, binds, calls `getsockname`, and closes (`:159`). It never calls `listen(2)`. A policy that permits `bind(2)` and denies `listen(2)` therefore produces a green line and a `podssh pipe tcp-listen:` that fails. `TODO/pipe.md:420-422` already states the fact ("a bind that works does not prove that `listen()` works"), but no entry changes the doctor line, and the line still reads as evidence that a listener works.

**2. The module says it is the only caller of `bind()`, and that is false.** `crates/podssh-cli/src/doctor/mod.rs:15-16`:

> The bind probes here are the only place podssh calls `bind()`: they never listen, and close at once.

Against the tree, `bind()` is called in at least six places outside `doctor/`, several of which do listen:

- `crates/podssh-cli/src/pipe/listen.rs:120` — `tokio::net::TcpListener::bind((host, port))`
- `crates/podssh-cli/src/pipe/listen.rs:201` — `std::os::unix::net::UnixListener::bind(file)`
- `crates/podssh-cli/src/pipe/listen_win.rs:136` — `bind(…) != 0 || listen(socket, 8) != 0`
- `crates/podssh-cli/src/pipe/serve.rs:49`, `crates/podssh-cli/src/agent/serve.rs:38`, `crates/podssh-cli/src/session/daemon.rs:163` — `Listener::bind`

The same page's stated philosophy (`doctor/mod.rs:6-7`) — "a condition podssh is built for (no listener, …) is a fact, reported `ok`" — was written when podssh was built for hosts without listeners. It now ships `pipe tcp-listen:`, `session`, `agent` and `-L`/`-D`, so "no listener" is no longer a condition the tool is built for.

## Evidence that these gates are independent

Measured on a development host, not with podssh, while investigating a different sandbox:

~~~
bind(AF_INET, SOCK_STREAM) 127.0.0.1:0  -> refused
bind(AF_INET, SOCK_DGRAM)  127.0.0.1:0  -> allowed
bind(AF_UNIX, /tmp/x.sock)              -> allowed
connect(AF_INET, SOCK_STREAM) 127.0.0.1:1 -> refused
connect(AF_INET, SOCK_STREAM) 1.1.1.1:443 -> allowed
~~~

So the TCP bind was refused while a UDP bind on the same address family succeeded, and a loopback connect was refused while an external connect succeeded. `bind`, `listen` and `connect` are separate gates, and AF_INET-stream, AF_INET-dgram and AF_UNIX are separate gates. One `bind` line cannot stand for any of the others.

This also matters because the default build has no UDP line at all: `bind UDP` exists only with the `iroh` feature (`crates/podssh-cli/src/doctor/iroh.rs:12-18`).

## Why it matters

`docs/target-environment.md:25` records that listening was never measured and stands on the operator's report. `doctor` is what a user runs to find out whether a feature will work, and on a host that refuses `listen()` its two listener lines say the opposite of the truth. The cost is a session spent on `podssh pipe tcp-listen:` failing for a reason `doctor` had already been asked about.

## Approach

1. Call `listen(2)` after `bind(2)` on the same socket, with a backlog of 1, and close. No `accept`, no address of the user's, nothing left behind. That is the operation a listener needs.
2. Report the families separately, each honestly named: `bind TCP`, `listen TCP`, `bind UDP`, `bind unix`, `listen unix`.
3. Grade the refusal by whether a shipped feature needs the capability. Either `FAIL` when the run is for a listener feature, or keep `ok` with a detail that says plainly that `pipe tcp-listen:`, `session` and `agent` cannot work here. What must stop is the current detail, which implies the absence costs nothing.
4. Correct `doctor/mod.rs:15-16` to name the real call sites, so the comment can be checked by the grep that disproves it.

## Prove

- In the box (`scripts/test_in_box.sh`), with a policy that permits `bind(2)` and denies `listen(2)`: the `listen TCP` line must show the refusal, and `podssh pipe tcp-listen:` must fail naming the same reason.
- Planted: remove the `listen()` probe and the line must return to green on that box while `pipe tcp-listen:` still fails — the test must go red.
- `grep -rn 'bind(' crates/` returns more than the doctor probes, and the corrected comment names the sites it found.

**Effort:** S


---

## Amendment (2026-10-31, after re-reading the record)

Two corrections, both of which narrow this report.

**The fact is already recorded twice, and both listener features act on it.** This issue overstated the gap:

- `TODO/forwarding.md:501-504` (T-038, `done`): "`podssh doctor` binds and closes without `listen()` … A seccomp filter can allow `bind` and refuse `listen`, so **the probe for `-L` must also listen once**."
- `TODO/pipe.md:421-422` (T-177, `done`): "A bind that works does not prove that `listen()` works."
- `TODO/pipe.md:435` (T-177): "The attempt is the probe: socket, bind, listen. EACCES or EPERM exits 77…"

So the run-time path for `-L`, `-D`, `pipe tcp-listen:` and `pipe unix-listen:` already does the right thing: it binds **and** listens, and reports the errno. That part is not a defect, and this report should not have implied it was.

**What remains, and it is narrower.**

`doctor` is now the only probe in the tree that reports on an operation it does not perform: it binds, closes, and reports a refusal as `ok` (`crates/podssh-cli/src/doctor/unix.rs:163-164`). Every other probe follows the rule the record states — measure the operation that will be used. The cost is a run where `doctor` says the listener is fine and `podssh pipe tcp-listen:` then exits 77.

**And the module comment is still false.** `crates/podssh-cli/src/doctor/mod.rs:15-16` says the bind probes are "the only place podssh calls `bind()`". Counter-examples that bind, three of which also listen:

- `crates/podssh-cli/src/pipe/listen.rs:120` — `TcpListener::bind`
- `crates/podssh-cli/src/pipe/listen.rs:201` — `UnixListener::bind`
- `crates/podssh-cli/src/pipe/listen_win.rs:136` — `bind(…) || listen(…)`
- `crates/podssh-cli/src/pipe/serve.rs:49`, `crates/podssh-cli/src/agent/serve.rs:38`, `crates/podssh-cli/src/session/daemon.rs:163` — `Listener::bind`

**Restated ask, in priority order:**

1. Correct `doctor/mod.rs:15-16` to name the real call sites, so the comment can be checked by the grep that disproves it.
2. Make doctor's listener line call `listen(2)` after `bind(2)` on the same socket, so it answers the question the listener features already answer.
3. Do not report a refusal as a bare `ok` when a shipped feature needs the capability; `-L` and `pipe` already exit 77 with the errno, so `doctor` should not disagree with them.

The three-family measurement in the original report stands, and is the reason one line cannot stand for the others.
````

<a id="70"></a>

## #70: [FR] The UDP probe measures a local bind, not egress

Opened 2026-10-31T05:23:44Z by `Nemo-010`. Entries: T-359, T-301.

````markdown
## Problem

The probe that decides whether this host can send UDP measures only whether a UDP socket can **bind**. It sends nothing and waits for nothing:

`crates/podssh-iroh/src/probe.rs:11-14`

~~~rust
pub fn udp() -> std::io::Result<SocketAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.local_addr()
}
~~~

The answer is then treated as permission to use direct IP transports — `crates/podssh-iroh/src/endpoint.rs:222`:

~~~rust
if options.udp == Udp::Probe && crate::probe::udp().is_ok() {
    for any in ["0.0.0.0:0", "[::]:0"] { … }
}
~~~

Two things make this the wrong measurement.

**1. A bind and a datagram leaving are different gates.** Measured on a development host, not with podssh:

~~~
bind(AF_INET, SOCK_DGRAM) 0.0.0.0:0    -> allowed
bind(AF_INET, SOCK_STREAM) 127.0.0.1:0 -> refused
connect(AF_INET, SOCK_STREAM) 1.1.1.1:443 -> allowed
connect(AF_INET, SOCK_STREAM) 127.0.0.1:1 -> refused
~~~

A host can permit the UDP bind and refuse the TCP bind on the same address family, and can permit one connect and refuse another. The gates are independent in both directions, so a successful bind carries no information about whether an outbound datagram is delivered. The shape podssh is built for — egress silently dropped with no answer (`docs/target-environment.md:22`) — is exactly the shape a bind cannot see.

**2. `doctor` reports the refusal as `ok`.** `crates/podssh-cli/src/doctor/iroh.rs:15-17` prints `refused: {e}; the iroh road then uses its relay alone` under `report.ok(...)`. On a host with the `iroh` feature and a dropped UDP egress, both the success and the failure branch are green while the road is the one that will not work.

## Why it matters

`TODO/roads.md:2020` gates the QUIC quick-tunnel road on this same probe ("After a UDP probe (the iroh road's), QUIC to the edge"). So one bind decides two roads. On a host that binds but drops, the iroh endpoint opens `0.0.0.0:0` and `[::]:0` and attempts direct paths and holepunching on every connection before falling back, rather than starting relay-only; and the QUIC tunnel pays a failed handshake instead of choosing HTTP/2 at once.

Note the measured cage refuses UDP outright (`docs/target-environment.md:23`), so on *that* host the probe is right. The defect is in the class of hosts where it is wrong, and the fix costs nothing there.

## Approach

1. Make the probe three-valued, matching the `Verdict::{Ok, Failed, Unknown}` the tree already uses for structural facts: only a **datagram that came back** is `Answered`; a refused bind is `Refused`; anything else is `Unknown`.
2. Enable direct IP transports only on `Answered`. On `Unknown`, start relay-only — the road already has that mode, so this is a default change, not new machinery.
3. A cheap answered probe in-tree: the iroh relay the road already contacts for `/ping` (`crates/podssh-iroh/src/relays.rs`) answers over QUIC, so one handshake packet to it, with a short deadline, is both the connectivity check and the home-relay choice. If that is too coupled, a STUN Binding Request to a resolver the tree already names by IP literal works and needs no new dependency.
4. Keep `bind UDP` as its own honestly-named line; it is still worth knowing, just not for this decision.

## Prove

- In the box, with outbound UDP dropped after a successful bind: the probe must answer `Unknown`, the endpoint must create no `0.0.0.0:0` transport, and `doctor` must say relay-only for the iroh road and HTTP/2-first for the quick tunnel.
- Planted: restore the bind-only probe and that test must fail, because the endpoint comes back with IP transports on a host that cannot use them.
- A host with UDP open must still take the direct path; the same box with UDP permitted is the control.

**Effort:** S


---

## Amendment (2026-10-31)

Cross-reference, which strengthens rather than weakens the report: `TODO/roads.md:3439` (T-352) already plans the right *shape* of probe for the road it covers —

> The probe: a CONNECT to the IP literal through the proxy, then the handshake against the pinned key; a proxy that re-terminates TLS is named, and the road is not tried again in the run.

That is a probe of the operation that will be used, which is exactly what this issue asks for on the iroh road. So nothing here is a new principle: it is one road not yet following a rule another entry already states.

Also worth recording against the severity: the measured cage refuses UDP outright (`docs/target-environment.md:23`), so on that host the bind probe happens to give the right answer. The defect shows only on hosts that permit a UDP bind and drop the datagrams, which is why it has not been caught.
````

<a id="71"></a>

## #71: [FR] The work record is not self-verifying: five live false statements and three unchecked rules

Opened 2026-10-31T05:23:47Z by `Nemo-010`. Entries: T-360, T-361, T-362, T-342.

````markdown
## Problem

`TODO/` is the project's memory: 352 entries, 292 of them `done`, and `AGENTS.md` sends every session to `docs/STATUS.md`, `docs/decisions.md` and `TODO/PROGRESS.md` before it decides anything. The record is excellent at keeping *citations* resolvable — `cargo todo check` verifies that every `path:line` names the lines it quotes. It does not check that a sentence is **true**, and five statements are false today on pages a session is told to trust first.

## Five live false statements

Each verified against the tree on 2026-10-31.

1. **`docs/architecture.md:5`** — "the `proxy` and `ssh` flows below work, and reverse mode does not exist yet." Reverse mode exists: `docs/reverse.md`, the `node` and `operator` verbs (`crates/podssh-cli/src/flags.rs:365-367`), and `docs/STATUS.md` reports live runs.

2. **`docs/design.md:514-520`** — "podssh does not yet have, in order of importance: 1. **A reverse node and operator**…". Same: it exists and is measured.

3. **`docs/design.md:531-533`** — "5. **A run in a real sealed sandbox.** … the real sandbox is not run yet." `docs/STATUS.md` records two sandbox runs on 2026-10-08, and `TODO/PROGRESS.md` records M3 done on 2026-10-09 on that basis.

4. **`docs/irc.md:7`** — "No command uses the IRC client yet." `podssh chat --irc` exists (`crates/podssh-cli/src/chat/irc.rs`; the flag is in `crates/podssh-cli/src/flags/chat.rs` and `chat/args.rs`), and `docs/STATUS.md` reports live runs against public servers.

5. **`crates/podssh-probe/facts/relay-facts.toml:14-16`** — "Read from /relays.json at startup, never compiled in. … a constant here is a number nothing could correct." The file is compiled in: `crates/podssh-probe/src/facts.rs:32` is `include_str!("../facts/relay-facts.toml")`, and the frame cap it carries is also a constant, `FORWARD_MAX_FRAME = 262_144` at `crates/podssh-ws/src/frame.rs:30`. The comment's argument for why that is safe is the opposite of what the code does.

None of these is caught by `cargo todo check`, because each citation in each sentence resolves.

## Three rules the record states and nothing enforces

- **`TODO/RULES.md`, "Defects and issues":** "Map each GitHub issue to its entries in `TODO/issues.md`." The table maps up to #56; open issues **#59, #60, #61, #62 and #63** are absent. `issues.md` appears only in `RECORD_FILES` (`crates/podssh-todo/src/model.rs:23`), which is the list of files whose *citations* are checked — nothing parses the table, and nothing compares it to GitHub.

- **`## Prove` need not be executable.** `crates/podssh-todo/src/check.rs:296-300` requires only that the section contain one backtick. A `done` entry may therefore cite a script or a test target that has since been renamed or deleted, and the gate passes.

- **`## Done` need not be evidence.** `check.rs:302-309` requires a date in `## Done` and nothing else, so a closure whose result text says `UNVERIFIED` — or that defers its measurement to another entry — satisfies the checker. With a large share of recent closures banking their gate runs on T-251, the record's authority for those entries rests on review rather than on a gate.

## Why it matters

A session that reads `architecture.md` first will conclude that reverse mode is unbuilt and may spend its effort rebuilding it, or skip a page because the last session said it was done. The record's whole design is that a claim is dated, sourced and checked; the gap is that *stale* has no symptom. This is the same class as the defects the record already fixes well (close codes, frame caps): the fix is a check, not a rewrite.

## Approach

1. **Make `issues.md` checked.** In CI, `gh issue list --state open --json number` against the numbers in the table; locally, a `--offline` mode that compares against a small committed list refreshed by a scheduled workflow. This is the rule `RULES.md` already states, so it needs no new decision.
2. **Check that a `## Prove` can run.** Extract the file paths and `cargo test -p X --test Y` targets it names; each must exist. Missing target → a `Problem`, the same way a missing citation line is.
3. **Refuse a banked closure.** A `## Done` whose text matches `UNVERIFIED` or that names another entry as its evidence is `partial`, not `done`, unless the named entry is itself `done`.
4. **A "not yet" lint.** A line matching `does not exist yet`, `not yet`, `No command uses` or `(not used yet)` must carry a date or an entry id. That turns a stale claim into a visibly dated one, and catches the class rather than these five instances.
5. Correct the five statements above in the same pass.

Each check gets a planted defect, as `check-repo.py` and `check-relay-spec.py` already do.

## Prove

- Plant each of the five statements into the tree and `cargo todo check` must fail on each; restore them and it must pass.
- Remove one open issue id from `issues.md`, run the new check: it must name the missing number.
- Rename a test target cited in a `done` entry's `## Prove`: the check must fail and name the target.

**Effort:** M


---

## Amendment (2026-10-31, after re-reading the record)

**One item withdrawn.** The bullet about `UNVERIFIED` in a `## Done` was wrong and is removed from this report. `TODO/PROGRESS.md:55-62` records the workflow: drafting agents leave `UNVERIFIED` markers, and "the main session merges a draft, builds it, runs its tests and plants, **fills each UNVERIFIED** and closes the entry". The checker accepting that text is the intended handover, not a gap. I read the rule and the code and drew a conclusion the record already answers.

**One item corrected, and it makes the mapping gap cheaper to fix.** Issues #59-#63 **do** have entries: the #59 study produced **T-352** (WARP's MASQUE road, `TODO/roads.md:3439`) and **T-353** (Tor through Arti). So `TODO/issues.md` is missing a five-row mapping to entries that already exist — not plans that were never made. The fix is one table edit, and the reason it went unnoticed is the point of this issue: nothing reads the table.

**What stands, each verified against the tree on 2026-10-31:**

1. `docs/architecture.md:5` — "the `proxy` and `ssh` flows below work, and reverse mode does not exist yet." Reverse mode exists: `docs/reverse.md`, the `node` and `operator` verbs (`crates/podssh-cli/src/flags.rs:365-367`), and `docs/STATUS.md` reports live runs.
2. `docs/design.md:514-520` — "podssh does not yet have, in order of importance: 1. **A reverse node and operator**…". Same.
3. `docs/design.md:531-533` — "5. **A run in a real sealed sandbox.** … the real sandbox is not run yet." `TODO/PROGRESS.md` records M3 done on 2026-10-09 on the basis of two sandbox runs.
4. `docs/irc.md:7` — "No command uses the IRC client yet." `podssh chat --irc` exists (`crates/podssh-cli/src/chat/irc.rs`) and `docs/STATUS.md` reports live runs against public servers.
5. `crates/podssh-probe/facts/relay-facts.toml:14-16` — "Read from /relays.json at startup, never compiled in. … a constant here is a number nothing could correct." It is compiled in: `crates/podssh-probe/src/facts.rs:32` is `include_str!("../facts/relay-facts.toml")`, and the cap it carries is also a constant at `crates/podssh-ws/src/frame.rs:30`.

Plus the two mechanically verifiable checker gaps:

- `crates/podssh-todo/src/check.rs:296-300` requires only that `## Prove` contain one backtick, so a Prove may name a test target that has since been renamed away.
- `TODO/issues.md` appears only in `RECORD_FILES` (`crates/podssh-todo/src/model.rs:23`), the list of files whose *citations* are checked; nothing parses the table or compares it to GitHub.

The proposal stands as filed, with the `UNVERIFIED` item struck from it.
````

<a id="72"></a>

## #72: [FR] The direct road has no automatic selection, though the road table says a probe chooses it

Opened 2026-10-31T05:23:50Z by `Nemo-010`. Entries: T-363.

````markdown
## Problem

The road table says the direct road is chosen automatically when it works:

`docs/design.md:51` — "The forward road, with failover across relay hosts | The direct road (`--direct`, **or when a probe shows it works**) | None"

No such probe exists. `Transport::Direct` is produced in exactly one place, and only from the flag:

`crates/podssh-cli/src/ssh/resolve.rs:326-334`

~~~rust
} else if args.direct {
    …
    Transport::Direct
} else {
    let relays = crate::relay_settings::relays_from(…)
~~~

The other three mentions are the display label (`ssh/mod.rs:195`), the handler (`ssh/transport.rs:220`) and an upgrade check (`ssh/upgrade.rs:59`). Nothing measures whether direct works, and nothing falls back to it.

So on a host where the relay host is unreachable but a direct connection on 443 does work, `podssh ssh` has no road unless the user knows to pass `--direct`. That shape is described in the project's own notes: `docs/target-environment.md:66-73` records a host where direct TLS on 443 meets an egress that presents its own CA, and where `CONNECT github.com:22` returns `200` and then carries no SSH banner. The reverse — a proxy that is dead while direct 443 is open — is not in the measurement set at all.

## Why it matters

The relay is a single domain (`carriers.md`), and the `relay-watch` job exists because that is a single point of failure. Today the only client-side answer to "the relay is unreachable" is failover across relay hosts, which shares that domain. A worked direct path is the one road that does not. It is listed last in the design table as if it were reachable by the code.

## Approach

An `auto` selection used when neither `--direct` nor an explicit transport is given:

1. **Try direct first, bounded.** A filtered port does not answer, so the attempt must have its own deadline rather than inheriting the transport's. Eight seconds was enough in a sibling implementation (`cfrs`, `src/tunnel.rs`, where the same fallback was built and measured).
2. **On failure or timeout, fall back to the current relay path** without a second command, and log which road was taken so `doctor` and `-v` can report it.
3. **Do not decide by probing a different protocol or port.** A probe that found TCP 7844 closed reported a peer as dead while UDP 7844 on the same address answered — the probe must be the dial that will actually be used. This is the same rule as the two probe issues filed separately; a `connect` to 443 and a TLS handshake is the only honest evidence for a TLS-on-443 road.
4. Keep `--direct` meaning "direct only": an explicit flag must not silently fall back, or a user testing the direct path cannot tell what they measured.

## Prove

- In the box, with the relay unreachable and direct 443 open, `podssh ssh` must connect with no `--direct`. Planted: remove the fallback and the test must fail.
- In the box, with both unreachable, the failure must name both roads and the time each took, and must not exceed the bound by more than the relay's own connect timeout.
- With `--direct` and the direct path blocked, the command must fail rather than fall back; planted: a fallback in the `--direct` arm makes that test red.

**Effort:** M


---

## Amendment (2026-10-31)

Two cross-references, neither an overlap.

- `TODO/resume.md:2643` is **T-332**, "A notice of silence with `--direct`" — about the notice on that road, not about choosing it. No entry covers selection.
- `TODO/ssh.md:1481` is **T-227**, about a `--direct` write that is not bounded. Also adjacent, also not this.

One addition to the argument. The road table's `Last` column is `None` for the sshd row, so there is no third road to fall back to: if the relay hosts are unreachable the command has nothing left, and relay failover shares a single domain (`docs/carriers.md`). That is why a worked direct path matters more than its position at the end of the table suggests — it is the only road in the tool that does not depend on that domain.
````

<a id="73"></a>

## #73: [FR] `-R` refuses the socket-path forms that `-L` and `-D` already carry

Opened 2026-10-31T05:48:42Z by `Nemo-010`. Entries: T-365.

````markdown
## Problem

`-R` carries `[bind_address:]port:host:hostport` and nothing else. Both other forms are refused by name:

`crates/podssh-cli/src/ssh/forward.rs:43`
~~~rust
return Err("a Unix socket is not carried yet; forward to a HOST:PORT".into());
~~~
`crates/podssh-cli/src/ssh/forward.rs:49`
~~~rust
return Err("the server's SOCKS proxy (-R [bind_address:]port) is not carried yet; …
~~~

The type matches the parser, not OpenSSH: `RemoteForward { bind, port, host, host_port }` (`crates/podssh-ssh/src/options.rs:331-339`) has no field for a path on either side.

**This is an asymmetry inside one feature, not a limitation of the tree.** The mirror direction already carries socket paths:

- `-L` and `-D` accept a path: `crates/podssh-cli/src/ssh/local_spec.rs:132` — `[a] if a.path => (Listen::Path(text(a)), Target::Socks)`, and the same table has `Target::Socket` for a path on the target side.
- The client can open a `direct-streamlocal` channel: `crates/podssh-ssh/src/forward.rs:32` — `.channel_open_direct_streamlocal(path.as_str())`.
- The session handler for the *incoming* streamlocal channel already exists — and refuses it: `crates/podssh-ssh/src/handler.rs:203-210` calls `self.unasked("forwarded-streamlocal@openssh.com", reply)`, which rejects with `AdministrativelyProhibited` (`handler.rs:103-112`).

So podssh speaks stream-local in three of the four places it needs to and refuses in the fourth.

**And the library underneath already has the request.** The vendored russh exposes `Client::streamlocal_forward(socket_path)` (`vendor/russh/src/client/mod.rs:958`) and dispatches `ChannelType::ForwardedStreamLocal` (`vendor/russh/src/client/encrypted.rs:917`). Nothing has to be added to the fork.

## Why it matters

A remote forward is the only way a host whose egress is closed can be given a way out: the server listens and the client, which has the working egress, dials. That is the shape of a cage reached by SSH from a machine with open egress.

When the cage also refuses `bind(2)` on AF_INET — as the measured sandbox does (`docs/target-environment.md:25`, and sandbox A refuses an AF_INET bind while allowing AF_UNIX, `docs/STATUS.md:278`) — the TCP form of `-R` cannot be used at all, and the socket form is the only one left. Today podssh refuses exactly that form while accepting it on `-L` and `-D`, so a user can hand a remote host a socket for *their* programs but not for the host's.

It also matters for parity: OpenSSH supports `-R remote_socket:host:hostport` and `-R port:local_socket`, so a script that works with `ssh` fails with `podssh ssh` on an argument podssh did not say it would not take — it says so only at parse time, per run.

## Approach

1. Represent the path. Either add `RemoteListen::{Port, Path}` and `RemoteTarget::{Host, Path}` to `RemoteForward`, or give it the same shape `LocalSpec` already has (`local_spec.rs:17-32`: a `Listen` enum of `Port`/`Path` beside a `Target`). The second reuses a shape the codebase already tests.
2. Parse it with the same field reader as `-L`, so `[` `]` brackets, a backslash, and "a field with a `/` is a path" mean one thing in both directions. `local_spec.rs:126-143` is the table to mirror.
3. Send the request. Where `crates/podssh-ssh/src/mux/fwd.rs:52` calls `tcpip_forward(...)`, call `streamlocal_forward(path)` for the socket form, and keep the returned request alive the same way.
4. Accept the channel. In `handler.rs:203-210`, replace `unasked(...)` with the same match the TCP path uses at `handler.rs:191-198`: `crate::remote::find(...)` on the socket path, then `reply.accept()` and `join(...)`, and `unasked` only when nothing asked for it.
5. Keep refusing the SOCKS form (`-R [bind_address:]port` alone) until there is a reason not to; OpenSSH has no remote dynamic forward either, so that refusal is parity, not a gap. Say so in the message.

## Prove

- Against the in-box sshd: `podssh ssh -R /tmp/r.sock:127.0.0.1:22 …`, then a byte written to `/tmp/r.sock` on the server reaches `127.0.0.1:22` on the client. Equal digests both ways for 1 MiB.
- The mirror of the existing `-L` test: `crates/podssh-cli/tests/ssh_stdio_socket.rs` already covers `direct-streamlocal`; a `forwarded-streamlocal` case beside it with the same harness helper (`crates/podssh-cli/tests/ssh_harness/forward.rs:24`).
- Planted: revert step 4 and the tunnel is refused with `AdministrativelyProhibited` — the test must fail.
- A refused socket path on the server (a path in a read-only directory) must be reported as the server's refusal, not as a missing forward, so the two causes stay distinguishable.

**Effort:** S — the parser shape, the channel handler and the library request all exist; the work is wiring one of four paths that the other three already take.
````

<a id="74"></a>

## #74: [FR] doctor never tells a name allowlist from an address allowlist, so the one fact that decides which roads exist is unmeasured

Opened 2026-10-31T05:48:45Z by `Nemo-010`. Entries: T-366.

````markdown
## Problem

Every CONNECT that `podssh doctor` makes names a host. None of them names an address, so the report cannot answer the one question that decides which roads are possible on a sealed host: **does this egress allowlist match names, or addresses?**

`crates/podssh-cli/src/doctor/net.rs:20` — `const REFERENCE_HOST: &str = "github.com";`
`crates/podssh-cli/src/doctor/net.rs:202-203`
~~~rust
let via = &ProxyChoice::Via(proxy.clone());
for (host, port) in [(relay_host, relay_port), (REFERENCE_HOST, 443), (REFERENCE_HOST, 22)] {
~~~

Three probes, three names, one reference host (`docs/carriers.md:18-19` records that every road but `--direct` depends on Cloudflare and on one domain). The report says, at `net.rs:146`, "podssh asks it to CONNECT by name, so no DNS is needed" — true, and it is also the reason the report cannot tell the two kinds of allowlist apart.

**The record already states the distinction and marks it unmeasured.** `docs/carriers.md:81-84`:

> the names of MASQUE had no A record on 2026-10-31, so a CONNECT must name the IP literal, **which a proxy that allows listed names only refuses (Inferred)**.

That `(Inferred)` is the whole answer to whether a 443-only road exists on a given host, and it is one CONNECT away from being measured.

## Why it matters

The four outcomes are different tools, and today `doctor` reports the same thing for all of them:

| CONNECT to a name | CONNECT to an address | what is possible |
| --- | --- | --- |
| allowed | allowed | every road, including one that dials an address |
| allowed | refused | only roads whose first hop is a listed name — the relay, if its name is listed |
| refused | allowed | only roads whose first hop is an address: the WARP front door on `162.159.198.2:443` is the case in the study |
| refused | refused | nothing leaves; the host is sealed and no road applies |

Today the second and third columns are indistinguishable, and the third is the one that T-352 exists for. A user on the third kind of host is told "plain ssh cannot leave this host, which is what the relay is for" (`net.rs:266`) and the relay's name is refused, so the advice leads to a road that also fails.

It is also the prerequisite for a probe that would otherwise be wrong: a check that an address-shaped road works must first know that an address-shaped CONNECT is permitted, or a policy refusal reads as a broken implementation.

## Approach

1. Add one probe beside the existing three: `CONNECT` to a fixed public address literal on 443, through the same proxy, with the same sampling and the same `Verdict` grading (`net.rs:197-241` already does exactly this for a name — pass the literal as the host).
2. Report it as its own line, not folded into `CONNECT`: "an address, not a name" is a different fact from "the proxy takes the CONNECT".
3. Grade `403 not a public host`, `403 not on the allowlist` and a bare `407` apart; the existing code already distinguishes a policy refusal from a lost connection (`net.rs:209-214`), and the address probe needs the same three-way split.
4. Let the summary name the case: when names are allowed and addresses are not, say so, because it means an address-shaped road is not available here and no amount of retrying changes it.
5. Replace the `(Inferred)` in `docs/carriers.md:83` with the measurement's date and the command, in the form every other measured row uses.

A host with no proxy is the control: the probe must report the same distinction for direct egress, where the question is whether an address is reachable when the name is not in a resolver.

## Prove

- In the box, with a proxy that permits a name and refuses an address: the new line names the refusal and the summary says an address-shaped road is not available.
- In the box, with a proxy that permits an address and refuses the name: the reverse, and the relay line fails while the address line passes.
- With both permitted: both pass, and the existing three CONNECT probes are unchanged, so nothing already measured moves.
- Planted: point the address probe at a name and the "names are allowed, addresses are not" case must stop being detectable — the test must go red.

**Effort:** S — one probe, one line, and a doc row; the sampling, grading and refusal classification already exist.
````

<a id="75"></a>

## #75: [FR] An HTTP CONNECT listener: podssh can use a proxy but cannot be one

Opened 2026-10-31T05:54:34Z by `Nemo-010`. Entries: T-367.

````markdown
## Problem

podssh can be pointed at an HTTP proxy but cannot be one. It has the client half of `CONNECT` and no server half, so a program that only knows `HTTPS_PROXY` cannot use podssh at all, and a container cannot be handed podssh as its egress.

The client half is complete and careful: `crates/podssh-ws/src/dial.rs` opens the `CONNECT`, `crates/podssh-ws/src/proxy.rs` reads a `407`, and `crates/podssh-ws/src/proxy_auth.rs` parses `Proxy-Authenticate` and sends `Basic`. The server half is absent — `407` appears in the tree only as a value podssh *receives* (`proxy.rs:282`, `pipe/remote.rs:113`, `pairs.rs:84`).

`podssh-ws/src/http.rs` is a response reader: `read_response` (`:76`), `Response::header` (`:22`), `body_text` (`:29`), `parse_head` (`:110`), `decode_chunked` (`:169`). Nothing reads a *request* line. The `pipe` address table (`crates/podssh-cli/src/pipe/address.rs`, `KINDS`) has no kind that answers an HTTP method either.

## Why it matters

The `-D` SOCKS proxy has the right shape but the wrong protocol for most of what runs in a container. `pip`, `npm`, `cargo`, `docker`, `git`, `apt` and most CI tooling read `HTTP_PROXY`/`HTTPS_PROXY` and emit `CONNECT`; they do not speak SOCKS. Today the workarounds are to install a separate proxy daemon — which the target host class often cannot run, because it refuses `bind(2)` on AF_INET — or to wrap each tool in something that speaks SOCKS.

The pieces to answer a `CONNECT` are already in the tree, in three places that were each written for something else:

- a listener that binds, listens, honours `PODSSH_LISTEN=no`, reports a refusal with the errno, and takes mode 0600 on a socket path: `pipe/listen.rs:67-160` (`Listener::bind`), driven by `pipe/serve.rs`.
- an HTTP head parser and a header reader: `podssh-ws/src/http.rs:110`, `:22`.
- a set of exits to hand the socket to: the relay, an SSH hop, `--direct`, a node — the same table `pipe` already joins (`address.rs`, `KINDS`).

So the missing thing is the request side of one function, not a subsystem.

## Approach

1. **A new address kind, not a new verb.** `pipe` is already "join two byte streams" with at most one listener, and this is one listener with the second side chosen per connection instead of fixed. `http-listen:[ADDR:]PORT` (and a socket path) fits that shape and inherits `-g`/`--gateway-ports`, the refusal lines and `PODSSH_LISTEN=no` unchanged.
2. **Read the request line and its headers with a bounded head**, the way `read_response` already bounds the other direction. Accept exactly one method: `CONNECT host:port HTTP/1.1`. A plain `GET` is not a proxy request and must be refused with `405`, not forwarded.
3. **Per-connection target.** The authority in the `CONNECT` line replaces the fixed second address. It goes through the same validation the rest of the tool uses: `dial::` refuses a name that would break a request line (`dial.rs:436`), and the relay's own target policy answers `403 not in the ALLOW list` (`docs/relay.md:176-179`), which the listener should pass through rather than rewrite.
4. **Answer with the right status before dialling or after, but say which.** A proxy may answer `200` then fail, or refuse first. podssh's SOCKS side already chose "open first, so the client learns whether the target was reached" (`crates/podssh-ssh/src/socks.rs:3-5`); do the same here for consistency, and let the `502` carry the relay's own reason.
5. **Authentication, because this is a listener that spends the operator's token.** `Proxy-Authorization: Basic` against a credential file named by a flag, compared in constant time, and refuse with `407` and a `Proxy-Authenticate: Basic realm=…` when it is absent or wrong. `crates/podssh-relay/src/session/secret.rs:247-251` already shows the shape the tree expects — `verify` compares a MAC with `verify_slice`, and its comment says why the comparison is constant-time. A one-line credential comparison should be written the same way, not with `==`. Without this the listener is an open proxy that consumes the relay's token for anyone who can reach the port.
6. **Default to loopback.** `-g` widens it, as everywhere else, and a non-loopback bind prints the one line `pipe` already prints ("other hosts can connect").
7. **Leave the WebSocket relay protocol alone.** Do not accept `Upgrade`; a proxy endpoint that silently becomes a WebSocket endpoint is two protocols on one port with different trust.

## Prove

- `curl -x http://127.0.0.1:PORT https://github.com/` through the new listener returns 200, and the bytes are the same as a direct fetch. Same for `CONNECT` to a port-22 target with an SSH banner read.
- `pip download` or `cargo fetch` through `HTTPS_PROXY=http://127.0.0.1:PORT` succeeds — the actual use case, and the one a unit test cannot stand in for.
- A `GET /` on the same port is refused with `405` and nothing is dialled; planted, a listener that forwards it must fail the test.
- No `Proxy-Authorization`, or a wrong one, gives `407` with a `Proxy-Authenticate` challenge, and no connection is opened. Planted, a listener that dials first must fail.
- In the box, with a proxy that permits 443 only, the listener carries a 443 target and refuses an 80 target with the relay's own reason.
- `PODSSH_LISTEN=no` refuses the listener with exit 78 before any bind, as `pipe` already does.

## What it is not

This does not make podssh a general proxy daemon: UDP is still absent, there is no protocol conversion and no chaining beyond SSH hops, and the exit is still the relay or an sshd. It makes podssh *usable as the proxy a container points at*, which is the step between "a tool for one program" and "a tool for a host". Gost's `-L http://` is the same feature; podssh currently ships every part of it except the request line.

**Effort:** M — one listener, one request parser, one auth check, and a test that runs a real package manager through it.
````

<a id="76"></a>

## #76: [FR] `ws:` and `ws-listen:` as `pipe` addresses: one kind away from websocat

Opened 2026-10-31T05:56:59Z by `Nemo-010`. Entries: T-368, T-367.

````markdown
## Problem

podssh speaks RFC 6455 as a client, over a stream it already treats generically, and has no way to say "dial this WebSocket" or "listen as one". `pipe` joins any two of thirteen address kinds (`crates/podssh-cli/src/pipe/address.rs`, `KINDS`) and none of them is a WebSocket:

~~~
stdio, fd:N, exec:CMD, relay:HOST:PORT, tcp:HOST:PORT,
ssh:[USER@]HOP[,HOP…],HOST:PORT, node:NAME, udp:node:NAME,
iroh:TICKET, unix-connect:PATH, unix-listen:PATH,
tcp-listen:[ADDR:]PORT, serial:PATH[,BAUD]
~~~

So `podssh pipe stdio ws://host/path` — the websocat line — cannot be expressed, and neither can `podssh pipe ws-listen:8080 tcp:…`. The WebSocket is reachable only through `relay:` and `cf://`, both of which are one deployment's protocol, not the protocol.

## What already exists, which is most of it

This is not a new subsystem. Each piece was written for the relay and is not relay-specific:

- **The frame codec is role-aware.** `crates/podssh-ws/src/frame.rs:67-71` is `enum Role { Client, Server }`, and `encode` takes it: the doc at `:61-66` says the direction "is a parameter rather than an assumption, because a decoder that assumes it can accept an unmasked client frame — the exact thing §5.3 forbids — and a relay that copies bytes in both directions has to know which is which". A masked server frame is refused, and `masking_key` is ignored for `Role::Server`.
- **The session is generic over its stream.** `crates/podssh-ws/src/session.rs:33` is `pub struct RelaySession<S = RelayStream>` — the relay is the default parameter, not a bound. `plain.rs` already builds one over a raw `TcpStream` for tests.
- **The server's handshake value is implemented.** `crates/podssh-ws/src/handshake.rs:62` — `pub fn accept_key(client_key: &str) -> String`, tested against RFC 6455's published vector at `tests/rfc6455.rs:259`, plus `read_response` (`:76`… in `http.rs`) for the client half.
- **The upgrade request is parameterised by path.** `Endpoint { host, port, path }` (`client.rs:42-47`), with the path validated for CR, LF, space and a query string (`client.rs:67-84`).

What is relay-shaped is the *wrapper*, not the protocol: `connect(config, token)` (`client.rs:163`) requires a token and puts it in `X-Relay-Token` (`client.rs:161`), and returns `RelaySession`. The token is an argument, not a field of `WsClientConfig` (`client.rs:51-64`), so removing it from the general path is a signature, not a redesign.

## Why it matters

Three tools that people reach for today, all of which podssh could subsume for the host class it targets:

- **websocat**, for `websocat ws://x/y -` and `websocat -s 8080`. The `pipe` table is already a socat; `ws:` and `ws-listen:` make the WebSocket one more address instead of a special case.
- **wstunnel**, as a *client* pointed at any WebSocket forwarder, including someone else's deployment — which is what issue #60 is about from the server end.
- Ad-hoc bridging to services that expose a WebSocket and nothing else, which is the case a cage's egress often leaves you with.

It also removes a dependency: today, reaching a WebSocket that is not the relay means shipping a second binary, and the target host may refuse to run it.

## Approach

1. **Two address kinds**, matching the table's existing spelling: `ws:HOST:PORT/PATH` and `wss:HOST:PORT/PATH`. `wss` uses the existing `Trust` and `server_name` path, so a name is always verified — `WsClientConfig` already has no way to skip that (`client.rs:55-57`).
2. **One more kind for the server:** `ws-listen:[ADDR:]PORT`, and a socket path, reusing `pipe/listen.rs` so `PODSSH_LISTEN=no`, `-g`, mode 0600 and the refusal lines are inherited rather than reimplemented.
3. **Make the token optional on the general path.** Take `token: Option<&str>` in `connect`, add the header only when there is one, and let `relay:` keep passing it. That is the whole change to the dial.
4. **Server handshake.** Read the request head (see the note below), check `Upgrade: websocket` and the version, answer `101` with `accept_key`, and drive `Role::Server` frames. A client frame that arrives unmasked must be refused with `1002`, because §5.3's rule is what a permissive decoder gets wrong.
5. **Plain `ws:` is a policy question, not a default.** `plain.rs:2-7` says a token over plain TCP must not leave the host and restricts itself to the loopback for exactly that reason. With no token there is nothing to leak, so `ws:` to a remote host is defensible; but it must be a deliberate line in the manual, not a silent widening of a rule that exists for a reason.

## Shared with #75

Both this and the CONNECT listener need the same missing function: **an HTTP request reader**. The tree has the response side (`http.rs:76 read_response`, `:110 parse_head`) and no request side, because podssh has never been a server before. One bounded head reader serving both is the right shape, and whichever lands first should leave it in a place the other can use.

## Prove

- `podssh pipe stdio wss://echo.websocket.org/` round-trips a line, and `podssh pipe ws://127.0.0.1:PORT/ tcp-listen:8080` bridges a WebSocket to a TCP port that a real client then reaches.
- Against a stand-in that speaks RFC 6455 with the roles reversed: a `ws-listen:` that accepts a masked *server* frame, or emits an unmasked *client* frame, fails. The existing vectors at `tests/rfc6455.rs:259` pin `accept_key`; a server-side case pins the masking rule per role.
- Planted: make `Role` default to `Client` in the server handshake and the unmasked-frame test must fail, because that is the defect the `Role` doc at `frame.rs:61-66` was written to prevent.
- `PODSSH_LISTEN=no` refuses `ws-listen:` with exit 78 before any bind, as `pipe` does.

**Effort:** M — the codec, the session, the accept key and the listener all exist; the work is a URL parser, an optional token, a request reader shared with #75, and the proof.
````

<a id="83"></a>

## #83: ssh: a 60 s gap in traffic ends the session when the server's keepalive reply cannot be decoded

Opened 2026-11-02T10:04:47Z by `Nemo-010`. Entries: T-460.

````markdown
## What happens

A session ends after 60 s with no traffic:

~~~
$ podssh ssh HOST 'sleep 100; echo alive'
podssh: the connection to HOST was lost before the session ended: SshEncoding: unexpected trailing data at end of message (15 bytes)
# exit 255, after 62 s
~~~

The server is a Go SSH server (`SSH-2.0-Go`, gliderlabs/ssh style, Ubuntu 26.04 container behind a gateway). The keepalive global request is answered with something russh cannot decode, and that is fatal to the session.

## The keepalive is the cause, measured

| `-o ServerAliveInterval=` | command | result |
| --- | --- | --- |
| unset (60) | `sleep 100; echo alive` | **255 at 62 s** (2 runs) |
| `20` | `sleep 90; echo alive` | **255 at 21 s** |
| `0` | `sleep 90; echo alive` | **0 at 92 s**, `alive` printed |
| 60 (default) | a command printing once a second for 90 s | **0**, all 90 ticks |

So it is not "sessions die at 60 s" — it is "**a 60 s gap in traffic kills the session**". Busy sessions are fine. Anything that goes quiet for a minute a build waiting on a lock, a script's `sleep`, a shell sitting at a prompt dies.

## What I'd expect

1. A malformed reply to a `keepalive@openssh.com` request is not a reason to end the session. Tolerate it (ignore the trailing bytes, or treat it as a failed keepalive and try the next one).
2. If the session must end, say what actually failed and give the workaround in the same breath: "the server rejected the keepalive; `-o ServerAliveInterval=0` works around it, at the cost of the relay's 180 s idle cut".
3. Consider a channel-level keepalive (a `keepalive` channel request, which gliderlabs/ssh answers correctly) in place of, or before, the `keepalive@openssh.com` global request.

## Notes

`-o ServerAliveInterval=0` works and podssh already warns about the 180 s relay cut in that case, which is exactly the right behaviour. The problem is only the fatal path.

Tested with `podssh 1.0.0 (35a0d19d)`, client behind a sandbox with no local tty, through `tcp.ssh.relay.ajam.dev`.
````

<a id="84"></a>

## #84: ssh: exit 0 with truncated stdout when the relay's 64 MiB cap cuts the stream

Opened 2026-11-02T10:04:52Z by `Nemo-010`. Entries: T-461.

````markdown
## What happens

A command whose stdout exceeds the relay's 64 MiB session cap can lose data and still exit 0:

~~~
$ podssh ssh --result-file r.json HOST 'head -c 70000000 /dev/zero' > out.bin
# exit 0, stderr empty, out.bin = 67010560 bytes (3 runs, identical)

$ cat r.json
{"bytes":{"stderr":0,"stdin":0,"stdout":67010560},"duration_ms":26887,"end":"status",
 "exit":0,"failure":null,"relay":{"close_code":1009,"host":"tcp.ssh.relay.ajam.dev",
 "reason":"session byte cap"},"schema":1,"signal":null,"status":0}
~~~

`close_code: 1009` and `exit: 0` in the same object. 2.99 MB of stdout were never delivered and nothing says so.

The same cap reached by a *larger* command does report it:

~~~
$ podssh ssh HOST 'head -c 100000000 /dev/zero' > out.bin
podssh: the connection to HOST was lost before the session ended: the relay ended the session
  at one of its limits (relay close 1009: session byte cap)
podssh: a session carries 64 MiB at most through the relay; use a new session for more
# exit 255
~~~

Same 67 010 560 bytes delivered, but this time honestly. So the outcome depends on whether the remote command had finished writing when the cap arrived — a race.

`-v` prints nothing at all about the truncated case.

## Why it matters

This is the `cat bigfile` case for the agent/sandbox audience the tool targets: a truncated artifact and a success code. `podssh cp` already rotates the relay session at the cap ("the relay session is near its limits; a new one goes on at byte 62029824") — `ssh` should not be the one place where the cap is silent.

## What I'd expect

- If the relay closed the session with 1009 (or the session ended for any reason that is not the remote command's own exit), the exit status must not be 0.
- At minimum, a line on stderr, not only in `--result-file`.
- Ideally the same rotation `cp` does: a long stdout could continue on a fresh session, or be refused up front with a clear message.

Related: #23 raises "never report success when the session died without an exit status"; this is the same class of bug with a different trigger.

Tested with `podssh 1.0.0 (35a0d19d)` through the default relay.
````

<a id="85"></a>

## #85: -R: a server that refuses tcpip-forward is reported as "the connection was lost"

Opened 2026-11-02T10:04:58Z by `Nemo-010`. Entries: T-460, T-464.

````markdown
## What happens

`-R` against a server that does not implement `tcpip-forward` (a Go SSH server, `SSH-2.0-Go`) reports a transport failure:

~~~
$ podssh ssh -N -v -R 12345:127.0.0.1:9 HOST
podssh: authenticated to HOST
podssh: the connection was lost while the forwards were asked for
# exit 255, after 0.7 s
~~~

No listener is created on the far side (checked `/proc/net/tcp{,6}`), which is the correct outcome. But "the connection was lost" describes a dead link, not a refusal, and the connection is demonstrably alive — the login had just completed and the failure is the *answer* to the forward request.

## What I'd expect

The server's reply to the global request should be surfaced: "the server refused the remote forward (tcpip-forward not supported)" — the same way a refused *channel* is named elsewhere. A user reading "the connection was lost" will go and debug their network.

## Notes

Related to #73 (which is about the socket-path forms `-R` does not accept); this is a different failure: the server answers the request with a failure and podssh turns it into a lost connection.

Tested with `podssh 1.0.0 (35a0d19d)`.
````

<a id="86"></a>

## #86: -J: a hop without direct-tcpip ends in a bare 60 s handshake timeout

Opened 2026-11-02T10:04:59Z by `Nemo-010`. Entries: T-462.

````markdown
## What happens

`-J` through a host whose server has no `direct-tcpip` channel ends in a bare timeout, with no indication that a channel was refused:

~~~
$ podssh ssh -v -J USER@HOST USER@HOST 'echo via-jump'
podssh: authenticated to HOST as USER
podssh: SSH handshake with HOST
podssh: HOST: the SSH handshake did not finish within 60 s
# exit 255, after 60.8 s
~~~

The jump login succeeds; the `direct-tcpip` channel to the destination never yields a byte; the failure surfaces a minute later as a handshake timeout that never mentions the channel.

The server is a Go SSH server (`SSH-2.0-Go`). If the channel open is refused, that refusal is the useful fact and should be reported at once; if it is accepted and then goes silent, that too is worth saying ("the hop opened the channel and sent nothing for N s").

## What I'd expect

- Report a refused `direct-tcpip` immediately, by name.
- Distinguish "the hop could not open the channel" from "the hop opened it and the destination never answered".
- A 60 s wait with no output should produce a progress line, not silence (the same way `-v` reports each hop).

Tested with `podssh 1.0.0 (35a0d19d)`.
````

<a id="87"></a>

## #87: cp --delta: a server without copy-data falls back to a full copy without a word

Opened 2026-11-02T10:05:05Z by `Nemo-010`. Entries: T-470.

````markdown
## What happens

After changing 13 bytes in a 5 MiB file, `--delta` re-sent all 5 242 880 bytes, in the same time as the full copy, and said nothing:

~~~
$ podssh cp --delta HOST:/root/delta.bin  (after a 13-byte edit)
# 5242880 bytes in 2.464 s, 2.03 MiB/s   (the full size)
~~~

With `-v` the reason appears once, at debug level:

~~~
podssh: ...: the server has no copy-data: a full copy
~~~

The server is a Go SFTP server (SFTP v3 with `hardlink@openssh.com` and `posix-rename@openssh.com`, no `copy-data` extension), so the fallback is correct — the problem is only that it is invisible without `-v`.

## Why it matters

`--delta` is a flag a user reaches for to save bandwidth on a slow relay. Silently sending everything is the one outcome they asked not to have. It also makes "did delta help?" unanswerable after the fact.

## What I'd expect

One info-level line when a delta cannot be applied, naming the reason: "the server has no copy-data: this copy sends the whole file". `--jsonl` already has an event stream that could carry it.

Related: #21 (the copy-features FR that asks for block-delta).

Tested with `podssh 1.0.0 (35a0d19d)`.
````

<a id="88"></a>

## #88: health: reports the host's 48 CPUs and 188 GiB, not the container's 4 CPUs and 4 GiB

Opened 2026-11-02T10:05:06Z by `Nemo-010`. Entries: T-480.

````markdown
## What happens

`podssh health` reports the *host's* CPU count and memory, not the limits of the container it is running in:

~~~
$ podssh health HOST
load 2.06 7.13 7.52 (1, 5 and 15 min), 48 CPUs
memory 118.2 GiB available of 188.7 GiB (63 %); swap 0 B used of 0 B
~~~

The same box:

~~~
/sys/fs/cgroup/memory.max   -> 4294967296      # 4 GiB
/sys/fs/cgroup/cpu.max      -> 400000 100000   # 4 CPUs
nproc                       -> 48
~~~

So `health` is off by 12x on memory and 12x on CPUs for anything that plans work from it. `/proc/meminfo` and `/proc/loadavg` are not namespaced, so this is the usual container trap — but `health` is exactly the command whose job is to answer "what can this box do", on a tool whose stated target is containers and agent sandboxes.

## What I'd expect

Prefer the cgroup's own numbers when they exist, and say which were used:

- cgroup v2: `memory.max`, `memory.current`, `cpu.max`, `cpuset.cpus.effective`, `io.max`
- cgroup v1: `memory.limit_in_bytes`, `cpu.cfs_quota_us` / `cpu.cfs_period_us`, `cpuset.cpus`
- fall back to `/proc` when there is no limit (`max`), and label the line ("4 CPUs (cgroup), 48 on the host").

`load` is likewise host-wide; a line saying so ("host load, not this container's") would stop the number from being read as a fact about the box.

Related: #23 asks that health be reported by the remote end; this is the same ask one layer down.

Tested with `podssh 1.0.0 (35a0d19d)` on Ubuntu 26.04 in a 4 GiB / 4 CPU cgroup.
````

<a id="89"></a>

## #89: sftp: ls -l omits owner, group and mtime, so the columns are not OpenSSH's

Opened 2026-11-02T10:05:07Z by `Nemo-010`. Entries: T-471.

````markdown
## What happens

`sftp ls -l` prints a reduced long format — no owner, no group, no mtime:

~~~
sftp> ls -l /root/hi.txt
-rw-r--r--           29 /root/hi.txt
~~~

OpenSSH prints:

~~~
-rw-r--r--    1 root  root        29 Nov  2 09:18 /root/hi.txt
~~~

Everything else in the sftp client behaved (put/get/rename/chmod/rm/mkdir/rmdir/df), and the subsystem is a normal SFTP v3 server (`SSH-2.0-Go` with `hardlink@openssh.com` and `posix-rename@openssh.com`), so the attributes are there to print. The README calls `sftp` "as OpenSSH's sftp", and scripts that parse the long form (`awk '{print $3, $4}'`) get the wrong columns.

## What I'd expect

The OpenSSH long-format columns: mode, link count, owner, group, size, date, name — or a documented note that the format differs.

Tested with `podssh 1.0.0 (35a0d19d)`.
````

<a id="90"></a>

## #90: [FR] cp and run should report what they did without -v: a summary line, and progress for a slow transfer

Opened 2026-11-02T10:10:58Z by `Nemo-010`. Entries: T-472.

````markdown
## The ask

`cp` and `run` should tell a human what they did **without `-v`**.

Today the only sign that a re-run was incremental is a debug line:

~~~
$ podssh run -v --from proj HOST:/root/p1 -- 'echo ran'
podssh: /root/p1: files sent 1, unchanged 2
~~~

Without `-v`, a 40 s run prints nothing at all — and on a 2 MiB/s relay a 70 MiB copy takes ~35 s in complete silence, which reads as a hang.

Two small things:

1. **One summary line at the end, always**: `1 sent, 2 unchanged, 3.1 MiB in 12 s`. It is the single fact a user wants from a sync tool, and the data is already computed.
2. **A progress line for `cp` when the transfer is large or slow**: one line every few seconds (or every 10 %), on stderr, suppressed by `-q` and replaced by `--jsonl` events where those exist. OpenSSH's `scp` shows progress; `rsync` shows a summary; podssh currently shows neither unless asked.

`--dry-run` already prints a per-file plan, so the shape of the information exists.

Related: #21 (which lists transfer progress among its asks) and #23 (machine-readable output).

Measured with `podssh 1.0.0 (35a0d19d)` at ~2 MiB/s through the relay.
````

<a id="91"></a>

## #91: [FR] job and --persist without tmux: name the install command, and document the dependency in First steps

Opened 2026-11-02T10:11:00Z by `Nemo-010`. Entries: T-481, T-193.

````markdown
## The ask

When `job` or `--persist` meets a host without tmux, say how to fix it — and document that the feature has a dependency at all.

Today:

~~~
$ podssh job start HOST -- 'sleep 5; echo done'
podssh: HOST has no tmux on PATH; podssh job runs each job in the host's tmux, and starts none without it
# exit 255
~~~

The message is honest and clear about the cause, but a fresh container or a disposable sandbox — exactly the target environment — does not have tmux, and the user is left to guess the package name for their distro. Two concrete improvements:

1. **A hint with the command**, from what the host actually is (`/etc/os-release`, `apk`/`apt`/`dnf`/`pacman` on PATH): `install it: apt-get install -y tmux`. One line, no action taken by podssh.
2. **A documented fallback** for hosts where tmux cannot be installed: `job` could run the command under `setsid nohup` with its output in a file and its status in a sidecar, losing the attach/resize behaviour but keeping "outlives the connection". A `--no-tmux` flag that refuses unless asked would keep today's semantics the default.

At minimum, the README's "First steps on a new host" list should name tmux beside `podssh doctor`, since `job` is advertised as a headline feature and fails on every vanilla image until it is installed.

Tested with `podssh 1.0.0 (35a0d19d)` on Ubuntu 26.04 (no tmux): `job start`, `job submit` and `--persist` all fail with 255 until `apt-get install tmux`.
````

<a id="92"></a>

## #92: [FR] A per-host preflight: what the far side allows (keepalive, sftp, forwards, tmux, cgroup), before a long command needs it

Opened 2026-11-02T10:11:04Z by `Nemo-010`. Entries: T-482, T-439.

````markdown
## The ask

A **per-host** preflight: log in once and report what that host can actually do, before a long command depends on it.

`podssh doctor` measures *this* host and the road to the relay. `doctor --hop` measures a hop, but only as `--direct` reaches it, so on a host whose only road is the relay it reports FAIL for a hop that works. Nothing tells you what is on the *far* side.

What the far side decided, in this test, and what a preflight would have caught in one second:

| Fact about the host | What it cost me |
| --- | --- |
| the keepalive reply is malformed | every idle session died at 60 s (see #83) |
| the relay cuts the session at 64 MiB | `ssh` output truncated silently (see #84) |
| the server refuses `tcpip-forward` | `-R` failed with "connection was lost" (see #85) |
| the server has no `direct-tcpip` | `-J` failed after 60 s (see #86) |
| the SFTP server has no `copy-data` | `--delta` silently sent everything (see #87) |
| tmux is absent | `job` and `--persist` unavailable |
| `sha256sum`, `sh`, `head` present | the exec fallback works |

Proposed shape — one login, a few probes, `ok`/`FAIL`/`????` lines in the style `doctor` already uses:

~~~
podssh doctor --via HOST          # or: podssh check HOST
  ok    login
  ok    sftp            SFTP v3, hardlink, posix-rename
  FAIL  keepalive       the server's reply could not be decoded; -o ServerAliveInterval=0 works around it
  ok    session cap     the relay's 64 MiB applies to every session
  FAIL  remote forward  the server refused tcpip-forward
  FAIL  jump            the server refused direct-tcpip
  ok    exec tools      sh, sha256sum, head, dd
  FAIL  tmux            not on PATH
  ok    cgroup          4 GiB, 4 CPUs
~~~

That table is the difference between "the tool is broken" and "this host's server is unusual", and it is the single most useful thing podssh could add for the sandbox/agent audience it targets.

Related: #13 (a built-in end-to-end check) covers this host; this asks for the far host. #9 asks for `doctor --json`, which this output would carry.
````

<a id="93"></a>

## #93: [FR] pipe http-listen: accept "ssh:USER@HOST" and show a worked CONNECT example

Opened 2026-11-02T10:11:05Z by `Nemo-010`. Entries: T-483.

````markdown
## The ask

`pipe http-listen:` is one of the better-hidden features in the tool: a working HTTP CONNECT proxy that turns any client into a podssh user. The address syntax costs a round of trial and error.

It works — this is after the second attempt:

~~~
$ podssh pipe http-listen:/tmp/hp.sock "ssh:USER@HOST,%h:%p"
podssh pipe: an HTTP CONNECT proxy on the socket /tmp/hp.sock
$ curl --proxy http://localhost --unix-socket /tmp/hp.sock ...
HTTP/1.1 200 Connection Established
~~~

But:

~~~
$ podssh pipe http-listen:/tmp/hp.sock "ssh:USER@HOST"
podssh pipe: ssh:USER@HOST: the other side of http-listen: names its target %h:%p, once and last:
  relay:%h:%p, tcp:%h:%p or ssh:[USER@]HOP[,HOP...],%h:%p
~~~

The error is accurate and names the fix, which is better than most tools manage. Two improvements would remove the guesswork:

1. **Accept `ssh:USER@HOST`** and append `,%h:%p` when the spec has no target, since that is the only meaningful reading for an HTTP CONNECT listener.
2. **Show a worked example in `--help`** for `http-listen:` (this is the one place where the comma-separated road syntax is not obvious), e.g.:
   `podssh pipe http-listen:/tmp/cc.sock "ssh:me@bastion,%h:%p"` then `curl --proxy http://x --unix-socket /tmp/cc.sock https://...`.

Verified with `podssh 1.0.0 (35a0d19d)`: proxy reply `HTTP/1.1 200 Connection Established`, then the target's `SSH-2.0-Go` banner through it.
````

<a id="94"></a>

## #94: [FR] each --json / --result-file: per-host status and streams as one object

Opened 2026-11-02T10:42:18Z by `Nemo-010`. Entries: T-484, T-183.

````markdown
## The ask

`podssh each` is the multi-host verb, and it is the one whose output a script most needs to parse — but it has no machine-readable form. `--json` is refused:

~~~
$ podssh each --json HOSTS -- 'cmd'
podssh: unknown flag '--json'
~~~

What a machine gets today is a rendered table plus prefixed lines:

~~~
HOST: out1
HOST: err1
podssh each: 1 hosts: 0 gave 0, 1 failed, 0 not started
podssh each:   HOST  7
~~~

The exit code (worst status) is right, and `--output-dir` writes per-host files, which is the good half of the design. But parsing per-host status and stream content out of the human summary is fragile, and `--output-dir` only gives files.

## What I'd expect

`--json` (or `--result-file FILE`), one object with a per-host record, mirroring what `job list --json` and `health --json` already do:

~~~json
{"schema":1,"hosts":[
  {"host":"a@h1","exit":0,"status":0,"signal":null,"duration_ms":1455,
   "stdout":"…","stderr":"","timed_out":false},
  {"host":"b@h2","exit":255,"status":null,"failure":"no connection","stdout":"","stderr":"…"}],
 "worst":255}
~~~

The rest of the tool already has this pattern (`ssh --result-file`, `job list --json`, `status`, `doctor --json`, `man --json`, `health --json`, `ping --json`, `cp --jsonl`), so `each` is the gap in an otherwise consistent surface — which is what #23 asked for.

Tested with `podssh 1.0.0 (35a0d19d)` across one host and a mixed good/dead pair.
````

<a id="95"></a>

## #95: [FR] cp: --no-clobber, --update and --backup — the sync trio it is missing

Opened 2026-11-02T10:42:25Z by `Nemo-010`. Entries: T-473.

````markdown
## The ask

`cp` always overwrites, silently, and has no way to say otherwise:

~~~
$ echo v1 > f.txt; podssh cp f.txt HOST:/root/f.txt
$ echo v2 > f.txt; podssh cp f.txt HOST:/root/f.txt
# rc=0, nothing on stderr, the far file is now v2
~~~

There is no `-n`/`--no-clobber`, `--update` (only if newer), and no `--backup`. `--inplace` and `--delta` exist, but both still write over the destination.

This matters for the two things `cp` is actually used for:

- **Sync** (`cp -r --delete`, `podssh run`): "only what changed" is the whole promise, and the only guard is the digest check after the fact.
- **Deployment**: writing over a live file with no option to refuse is the exact thing a careful operator wants to forbid.

OpenSSH's `scp` does not have these flags either, so this is not a parity gap — it is the one place where podssh is more `rsync` than `scp`, and rsync's trio (`-n`/`-u`/`--backup`) is what a sync user reaches for.

## What I'd expect

- `--no-clobber` (`-n`): skip a destination that exists; say `skipped` at info level; exit 0 (or a documented "nothing to do").
- `--update`: copy only when the source is newer (mtime, with a size tiebreak).
- `--backup [SUFFIX]`: rename the old file aside instead of replacing it.
- All three in `--dry-run` output and in `--jsonl` events, so a plan can be reviewed before it runs (`--dry-run` already lists `copy`/`mkdir`/`delete`, which is the right shape).

Related: #21 (the copy-features FR) and #90 (the summary line).

Verified with `podssh 1.0.0 (35a0d19d)`: `cp -n`, `cp --no-clobber`, `cp -u`, `cp --backup` are each an unknown flag; an overwrite is silent and exits 0.
````

<a id="96"></a>

## #96: [FR] job log --follow: stream a running job's output on one connection

Opened 2026-11-02T10:42:26Z by `Nemo-010`. Entries: T-485.

````markdown
## The ask

`podssh job log` prints what the job has written so far and exits. There is no `--follow`, so watching a long job means polling:

~~~
$ podssh job log HOST ID     # at t=3s: tick1 tick2 tick3
$ podssh job log HOST ID     # at t=9s: tick1 … tick5
~~~

Each poll is a fresh relay connection (~1.4 s of handshake here), so a 20-minute build costs 800+ connections to watch, or a `sleep` loop with all the usual raggedness.

## What I'd expect

`job log --follow` (or `--tail`/`-f`): stream the job's output as it is produced, on the one connection, until the job ends or the user stops it. The pieces are already there:

- the job runs in tmux, whose output file can simply be read to EOF and then kept open for more;
- `--timeout` and `--jsonl` conventions exist elsewhere for bounding and shaping a stream;
- `podssh session wait --idle` shows the "wait until output stops" idea is already implemented for the session verb.

Suggested behaviour: `--follow` reads from the start (or `--from-end`) and follows; exits with the job's status when it ends, or 75 on `--timeout`. `--jsonl` would make it a clean feed for an agent.

Related: #90 (progress/summary for long operations), #23 (machine-readable output).

Verified with `podssh 1.0.0 (35a0d19d)`: `podssh job log --follow` is an unknown flag; polling shows partial output correctly, so only the streaming mode is missing.
````

<a id="97"></a>

## #97: [FR] --result-file for cp, mv, run and sftp: one schema for what happened, as ssh already has

Opened 2026-11-02T10:42:35Z by `Nemo-010`. Entries: T-486, T-484.

````markdown
## The ask

`ssh` has `--result-file`, a JSON object of what happened: the exit, the remote status or signal, the end, the failure, the bytes and the relay. Every other verb that runs something should have the same thing, and none of them do:

~~~
$ podssh cp --result-file r.json src HOST:dst
podssh: unknown flag '--result-file'
$ podssh run --json HOST -- 'true'
podssh: unknown flag '--json'
~~~

For an agent this is the difference between parsing prose and reading a contract. Today, to know what `cp` did, an agent must either parse `-v` lines, or use `--jsonl` and reassemble the events itself, and `run`/`mv`/`sftp` have nothing at all.

## What I'd expect

One schema, the same keys everywhere, following what `ssh` already emits:

~~~json
{"schema":1,"verb":"cp","exit":0,"failure":null,"bytes":{"up":73400320,"down":0},
 "files":{"sent":1,"unchanged":2,"skipped":0,"deleted":1},
 "relay":{"host":"…","close_code":null,"sessions":2},"duration_ms":37000}
~~~

and for `run`, the remote status and the sync summary in the same object. `--jsonl` can stay for the per-event stream; `--result-file` is the summary at the end, which is what a harness actually reads.

This is the natural completion of #23 ("one data set, two renderers"), which is closed as completed but left `each`, `cp`, `run`, `mv` and `sftp` without the renderer.

Verified with `podssh 1.0.0 (35a0d19d)`: `ssh --result-file` works and is the model; `cp --result-file` and `run --json` are unknown flags.
````

<a id="98"></a>

## #98: [FR] warn before the relay's 180 s idle cut, while the user can still act

Opened 2026-11-02T10:42:36Z by `Nemo-010`. Entries: T-463.

````markdown
## The ask

The client knows the relay will drop a session after 180 s with no traffic, and it says so only **once, at connect time**:

~~~
podssh: ServerAliveInterval is off or at least 180 s: the relay closes a connection after 180 s without traffic
~~~

and then, when it happens, after the fact:

~~~
podssh: the relay ended the session at one of its limits (relay close 1001: idle timeout)
~~~

In between: nothing. A user who leaves a shell idle — or a script that waits on a lock — gets no warning at 120 s or 150 s, and the first they hear of it is a dead session at 182 s.

This is worse than it sounds on servers where the keepalive is unusable (see #83): there, the *only* way to hold a long session is `ServerAliveInterval=0`, which puts the 180 s cut back in charge, and the tool says nothing as it approaches.

## What I'd expect

A warning while there is still time to act, in the same spirit as the existing silent-link notices:

- at ~150 s of idle: one line on stderr, `the relay cuts this session in 30 s: press a key, or use -o ServerAliveInterval below 180`;
- for a session with a pty, put it in the terminal title (podssh already has title-stack machinery for the silent-link notice) and take it back after the next byte;
- a `--idle-warn SECONDS` to move it, and `-q` to silence it.

The information is already tracked — the client must know the time of the last byte in order to arm the keepalive at all.

Related: #83 (the keepalive that cannot be used on some servers), §"Relay limits" in the README.

Verified with `podssh 1.0.0 (35a0d19d)`: `sleep 175` with `-o ServerAliveInterval=0` printed nothing between the connect-time notice and the 1001 cut at 182 s.
````

<a id="99"></a>

## #99: [FR] doctor: when every TLS attempt is reset, say it once — a name allowlist, not fourteen separate failures

Opened 2026-11-02T10:42:44Z by `Nemo-010`. Entries: T-487.

````markdown
## The ask

On a host whose egress filter allowlists names, every TLS handshake to a name that is not listed is **reset**, not dropped. `doctor` reports each one identically and never draws the conclusion:

~~~
relay
  FAIL  relay   tcp.ssh.relay.ajam.dev: TLS with the relay failed: Connection reset by peer (os error 104)
  FAIL  relay   tcp-us-east-1.ssh.relay.ajam.dev: TLS with the relay failed: Connection reset by peer (os error 104)
  FAIL  relay   tcp-eu-west-3.ssh.relay.ajam.dev: TLS with the relay failed: Connection reset by peer (os error 104)
  FAIL  relay   tcp-ap-southeast-1.ssh.relay.ajam.dev: TLS with the relay failed: Connection reset by peer (os error 104)
…
  FAIL  DNS over HTTPS no resolver answered (1.1.1.1: TLS: Connection reset by peer …)
28 ok, 14 FAIL, 0 ????
~~~

That is 14 separate findings and no diagnosis. The actual fact is one sentence: *this host resets TLS for names it does not list, so every road is closed until the relay's name is allowlisted* — and it is distinguishable from a blackhole, because a blackhole times out instead of resetting.

Measured on that host: `github.com`, `cloudflare.com`, `pypi.org`, `registry.npmjs.org` and `app.daytona.io` complete a TLS handshake, while `tcp.ssh.relay.ajam.dev`, `example.com`, `www.google.com` and `api.daytona.io` are reset, and a ClientHello with no SNI is reset everywhere. Names in, names out — a name allowlist.

## What I'd expect

- One **summary** line above the individual failures when every TLS attempt failed with the same errno: `the egress reset every TLS handshake: this host likely allows listed names only (see the names below)`.
- Distinguish `reset` from `timeout` in the verdict text (it decides whether the answer is "get the name allowlisted" or "the path is blackholed").
- Optionally, the two names that did answer, as evidence: `names that completed TLS: github.com, pypi.org`. A user then knows what an allowlist looks like on this host.

Related but distinct from #74 (which is about CONNECT by name vs address through a proxy; this is direct TLS to 443).

Verified with `podssh 1.0.0 (35a0d19d)` from inside that sandbox.
````

<a id="100"></a>

## #100: [FR] cp: choose --parallel automatically for many small files (measured 3.5x-4.9x)

Opened 2026-11-02T10:42:45Z by `Nemo-010`. Entries: T-474.

````markdown
## The ask

`cp --parallel` defaults to 1, and on a high-latency relay that is most of the wall time for many small files. Measured, same 12 files of 40 KB each, same box, same link:

| | time |
| --- | --- |
| default (`--parallel 1`) | **28 s** |
| `--parallel 6` | **8 s** |

3.5× on that test; on 20 files of 20 KB it was 10.0 s vs 48.9 s (4.9×). The cost is per-file round trips (172 ms echo latency here), not bandwidth — so the fix is not "always go faster", it is "do not serialise round trips that do not depend on each other".

## What I'd expect

An automatic choice when the user did not give `--parallel`:

- more than N files (say 4) in a `-r` copy, or more than one operand: use a small default, e.g. `min(8, files)`;
- a single large file: keep 1 unless it exceeds the 8 MiB chunk threshold, where chunked concurrency already applies;
- `--parallel 1` stays the way to ask for the serial behaviour, and the docs should say what the default does.

The measured numbers belong in the README's copy section next to `--parallel`, since a user has no way to know the size of the win without measuring it.

Related: #90 (progress and summary, which would also make the win visible), #21 (the copy-features FR, which asked for "tunable concurrency" — this is the tuned default).

Verified with `podssh 1.0.0 (35a0d19d)` against a relay with ~83 ms to the edge and ~172 ms of echo latency.
````

<a id="101"></a>

## #101: [FR] MCP: offer cp, job and health as tools, not only ssh_exec

Opened 2026-11-02T10:43:18Z by `Nemo-010`. Entries: T-488.

````markdown
## The ask

The MCP server offers four tools:

~~~
ssh_exec, status, doctor, man
~~~

`ssh_exec` is excellent — structured `{stdout, stderr, exit, status, signal, duration_ms, timed_out, truncated}` and a refusal-by-default for a host that was not allowlisted. But an agent that can only run one command at a time is back to shelling out for everything else, and the interesting verbs are exactly the ones with a policy:

- **file transfer** (`cp`/`mv`): an agent needs to put an artifact on the host and take results back; today that means `ssh_exec` with base64 or a heredoc, which is exactly what `podssh cp` exists to avoid.
- **jobs** (`job start/list/log/wait`): the agent-native way to run something longer than the link; each tool call could be a job, with `wait` bounded by the MCP call timeout.
- **session** (`session start/send/wait/capture`): a stateful shell with a screen, which is what an agent needs for anything interactive.
- **health**: one call that says whether the box can take the work at all.

## What I'd expect

Two or three more tools, each mapping to an existing verb with the same allowlist gate:

| tool | verb | why |
| --- | --- | --- |
| `cp` | `podssh cp` | upload/download with digest verification, no base64 |
| `job_start` / `job_wait` / `job_log` | `podssh job` | long work that outlives a call |
| `health` | `podssh health` | is this host able to take the job |

The security model is already the right one (`--allow-host`, and the server says `ssh_exec may reach HOST`), so extending it does not widen the surface — it moves work from "the agent improvises a shell pipeline" to "the agent calls a checked tool".

Related: #92 (per-host preflight, which `doctor`-as-a-tool would want), #94 and #97 (the structured output these tools would return).

Verified with `podssh 1.0.0 (35a0d19d)`: `tools/list` returns exactly the four tools above.
````

<a id="102"></a>

## #102: [FR] chat --listen --linger: a listener with no stdin, and a note about stdin EOF

Opened 2026-11-02T10:43:19Z by `Nemo-010`. Entries: T-489.

````markdown
## The ask

`podssh chat --listen` reads stdin as its message stream, so when stdin is not a terminal and not held open, the listener leaves immediately:

~~~
$ podssh chat --timeout 60s --listen NAME < /dev/null
# online …, then the peer arrives, then: "the peer left" — the listener already quit
~~~

I hit this twice before I realised the listener had exited on EOF while the sender was still connecting; the sender's side reported `not delivered` and `the peer left`, which reads like a delivery bug rather than "the listener was never there".

For a listener started by a service, a container entrypoint or an agent, there is no natural stdin to hold open, so the workaround is `sleep 3600 | podssh chat --listen NAME` — a shell trick the tool could do itself.

## What I'd expect

- `--linger DURATION` (or `--no-stdin`): serve for that long, or until `/quit`, with no stdin reader; `--timeout` still bounds the whole run.
- A note in `--listen`'s help that stdin's EOF ends the listener, since that is the one behaviour a scripted caller will trip over.
- When the peer connects and immediately leaves because stdin was at EOF, say why on the listener's side (`stdin ended: the listener left`) rather than only on the peer's (`the peer left`).

Related: #90 (the "say what happened" theme).

Verified with `podssh 1.0.0 (35a0d19d)`: a `--listen` with stdin at `/dev/null` exits at once; the same listener with `sleep 60 |` in front accepts a peer, receives a message and a file, and reports the digest match.
````

<a id="103"></a>

## #103: [FR] run: read a .podsshignore by default, and add --dry-run

Opened 2026-11-02T10:43:21Z by `Nemo-010`. Entries: T-475.

````markdown
## The ask

`podssh run` copies a project and runs a command in it, which makes it a deployment and a dev-loop verb. Excluding the usual noise means repeating flags on every invocation, or keeping a second file of patterns:

~~~
podssh run --exclude node_modules --exclude .git --exclude target \
           --exclude '*.pyc' --exclude dist ... -- 'make test'
~~~

There is `--exclude` and `--exclude-from FILE`, which is the right pair of primitives, but no convention for the file: the tool that most people's projects already have is `.gitignore`.

## What I'd expect

- `.podsshignore` at the root of `--from`, read automatically, with the same glob rules as `--exclude` (`*`/`?` within a name, a leading `/` from the root, `#` comments) — the same shape `--exclude-from` already parses, so this is a default rather than a new parser.
- `--no-ignore` to turn it off.
- One line at info level saying what was skipped: `skipped 1 204 paths by .podsshignore` — otherwise a user cannot tell an ignore file from a sync bug (see #90).

A second, smaller ask in the same area: `--dry-run` for `run`. `cp -r --dry-run` already prints the plan (`mkdir`, `copy`, `delete`), and `run` is the verb where a plan is most useful because it also runs a command.

Related: #90 (summary and progress), #21 (copy features).

Verified with `podssh 1.0.0 (35a0d19d)`: `run` sent 1 file and skipped 2 unchanged on a second run (visible only at `-v`), and `run --dry-run` is an unknown flag.
````

<a id="104"></a>

## #104: ssh: a target that closes right after authentication reports only "Disconnected" / "Channel send error"

Opened 2026-11-02T10:48:33Z by `Nemo-010`. Entries: T-464.

````markdown
## What happens

A disposable sandbox that has stopped (or whose access token expired) still completes everything up to the session request. Only the last step fails, and the words are the server's, with no interpretation:

~~~
$ podssh ssh -v HOST 'echo hi'
podssh: the SSH handshake with ssh.app.daytona.io
podssh: authenticated to ssh.app.daytona.io as <token>
podssh: the server refused to open a session: Disconnected
podssh: the relay closed the connection (code 1000): target closed
# exit 255
~~~

and, on a different attempt against the same dead box:

~~~
podssh: the server refused to open a session: Channel send error
podssh: the relay closed the connection (code 1000): target closed
~~~

Meanwhile the transport is provably healthy — `podssh proxy ssh.app.daytona.io 22` still returns `SSH-2.0-Go`, and authentication succeeds. So nothing in the output distinguishes "your network is broken" from "the box you are pointing at is stopped", "the token expired", or "the server refuses a second session".

I hit this four times in one afternoon (two sandbox stop/expiry events, twice transiently), and each time the first instinct was to debug the relay.

## What I'd expect

One line of interpretation when the failure lands *after* authentication and *before* a channel is open:

~~~
podssh: the server closed the connection right after authentication: the sandbox may be
  stopped, the token expired, or the server refuses another session
~~~

`podssh` already knows the order of events (it prints the auth success line), so the condition is easy to detect precisely: `Failure` after `authenticated` and before the first channel. Keep the server's own words as the detail; add the interpretation as the sentence a human needs.

Related: #85 (the same "a refusal is reported as a lost connection" pattern for `-R`), #92 (a preflight would catch the dead box earlier).

Verified with `podssh 1.0.0 (35a0d19d)` against a stopped Daytona sandbox: banner and auth fine, session refused, both messages above.
````

<a id="105"></a>

## #105: cp -r: the last skipped special file is reported twice, and a documented skip still exits 66

Opened 2026-11-02T11:11:42Z by `Nemo-010`. Entries: T-476.

````markdown
## What happens

Two things, both small, in `cp -r` over a tree with special files.

**1. The note for the last skipped file is printed twice.**

~~~
$ mkdir ft && echo a > ft/a && mkfifo ft/p1 && mkfifo ft/p2
$ podssh cp -r ft HOST:/root/ft
podssh: ft/p1: not copied: a device, a FIFO or a socket
podssh: ft/p2: not copied: a device, a FIFO or a socket
podssh: ft/p1: not copied: a device, a FIFO or a socket     <-- again
# exit 66
~~~

With one FIFO it appears twice as well; with two, the *last one is repeated*, which suggests the final note pass re-emits the last collected skip rather than de-duplicating. Same with and without `-v`.

**2. A documented skip makes the copy exit 66.**

The README and `--help` describe this as a skip: "a device, FIFO or socket skipped with a note". Nothing is missing and nothing failed — the tree copied, the FIFO could not be copied by design — yet the run exits 66 (`EX_NOINPUT`), the code for "a source is missing or cannot be read".

That matters for the sync use case: a project directory with a FIFO in it (a log pipe, a dev socket) makes every `cp -r` and `podssh run` exit non-zero forever, which a CI step will read as a failure.

## What I'd expect

- The note once per file.
- A decision about the exit status: either the skip is not an error (exit 0, note on stderr, mentioned in the summary as `skipped 2`), or it is (then document that a special file fails the copy, and use a code that says "skipped" rather than "missing"). A `--skip-special`/`--strict` pair would let the caller choose; the default should match the docs, which currently promise a skip.

Related: #90 (the summary line, where `skipped N` belongs), #95 (the copy semantics asks).

Verified with `podssh 1.0.0 (35a0d19d)`: FIFOs are skipped correctly, contents copy correctly, `-q` silences the note but the exit stays 66.
````

<a id="106"></a>

## #106: [FR] the third-party forwarder fallback should be opt-in: 20.8 s vs 0.14 s on a dead target, and it hands the hostname to three services

Opened 2026-11-02T11:14:54Z by `Nemo-010`. Entries: T-509.

````markdown
One more measurement for this ask, on the cost of the default fallback when the target is simply unreachable (a blackholed address, `192.0.2.1:22`):

| | wall clock | exit |
| --- | --- | --- |
| default (relay, direct, then mudlet/ssheasy/mudix) | **20.8 s** | 255 |
| `PODSSH_FORWARDER_FALLBACK=no` | **0.14 s** | 255 |

Same outcome, 150x the time. On a loop over many hosts — `podssh each` with a dead one, or an agent retrying — that is the difference between a fast failure and a hang, and the target's hostname is still handed to three third parties on the way.

Two smaller notes from the same runs:

- the relay refuses private address space properly (`127.0.0.1` → "in a blocked address range", `localtest.me` → "[::1]:22 refused" at the forwarder), which is good;
- but a *failed* connection still prints 6-8 lines, and the third-party attempts are the noisiest part.

So: default-off (or one line naming what it is about to try, with the ~20 s cost stated) would make the common failure fast and private.
````

<a id="107"></a>

## #107: warp road: the opening proves TLS to the edge, not a packet through the tunnel

Opened 2026-11-02T14:39:34Z by `Nemo-010`. Entries: T-560.

````markdown
## What happens

`Warp::open` proves that the endpoint answers; it does not prove that the tunnel carries a packet. The module says so itself, `crates/podssh-warp/src/road.rs:5-7`:

~~~
//! The probe (T-352's Approach, step 2) is the opening itself: the CONNECT
//! to the endpoint's address through the proxy, then TLS against the
//! pinned key. A proxy that allows listed names alone refuses the first,
//! or cuts the second.
~~~

That is a good check and it catches the two failures it was written for. What it cannot catch is a front door that completes CONNECT and TLS and then relays nothing: `open` returns `Warp` (`road.rs:158`), the first real symptom is a stream that connects and then goes quiet (`road.rs:288`), and the fault it reports is raised per stream, not against the road.

## Why it matters

A road that is "open" but not carrying is the most expensive failure to diagnose, because every layer above believes the road is fine: `node`, `proxy warp://`, `cp` all report their own timeouts instead of one line saying the tunnel never passed a byte. The current `Fault` enum (`road.rs:35-45`) has the right shape — `Unreachable`, `Intercepted`, `Device`, `Edge` — but no variant means "opened, then nothing came back".

The distinction matters for what happens next, too: an `Edge` fault should not mark the host as unreachable for ten minutes (the relay record's window), because the host is reachable.

## Proposal

1. After `open`, before `Warp` is returned, send one probe through the stack and require an answer within a short ceiling — the cheapest is a TCP connect to `1.1.1.1:443` inside the tunnel, which the stack's channel-based API already does (`Warp::connect`, `road.rs:288`); a name query to `1.1.1.1` is the alternative and exercises the resolver as well.
2. A new `Fault::Silent { endpoint, after }` for its failure, so the user's line names the road rather than a stream.
3. A per-run flag to skip it (`PODSSH_WARP_NO_PROBE=1`) for a host where the probe's own target is filtered, and a line in the log when it is skipped — a measurement must never be mistaken for a validated road.
4. One capsule round-trip is enough; two attempts, 700 ms apart, before failing, so a single dropped packet is not a verdict.

Cost: one connection inside the tunnel per `open`, at most a few hundred ms. Given what it replaces (minutes of per-stream timeouts), it should pay for itself on the first bad front door.

Effort: **S**.
````

<a id="108"></a>

## #108: [FR] warp road: one constant front-door address — try the API's peers and remember the one that worked

Opened 2026-11-02T14:39:36Z by `Nemo-010`. Entries: T-561.

````markdown
## What happens

The road dials exactly one address, and it is chosen in two places that do not talk to each other:

- `crates/podssh-warp/src/lib.rs:59` — `pub const ENDPOINT_H2: &str = "162.159.198.2:443";`
- `crates/podssh-warp/src/register.rs:244` — registration parses `ENDPOINT_H2` into the record as `endpoint`, and never reads the address the API's answer actually gave.
- `crates/podssh-warp/src/register.rs:187` — the answer is read as `value["config"]["peers"][0]`, so only the *first* peer's key is kept.
- `crates/podssh-warp/src/device.rs:58` — `pub endpoint: SocketAddr`, one address, no list.
- `crates/podssh-cli/src/ssh/cloud/warp.rs:30` — `ENDPOINT_ENV = "PODSSH_WARP_ENDPOINT"`, the only override, per invocation.

So the address is not the one the service assigned; it is the constant, and `device.at()` (`device.rs:170`) is only used for stand-ins and the override.

## Why it matters

One address is a single point of failure in the step that has no alternative: with no session there is no `warp://` road at all, and the failure is reported as a front door that is refused, not as an address that is. On a host where a policy allows some destinations and not others, or where one anycast prefix is blackholed, the road disappears while the account and the device are healthy.

It is also a deviation from what the API said. The record's own endpoint field is populated from a constant, so a report showing `device.endpoint` cannot distinguish "the service told us this" from "podssh decided this".

## Proposal

1. Read the answer's peers properly: `peers[*].endpoint.v4` then `.v6`, in order, dropping the `:0` port the service returns and substituting 443 (the same parse in `device.rs`).
2. Candidate list = record peers, then `ENDPOINT_H2`, then `PODSSH_WARP_ENDPOINT` when set (an override still wins, and goes first).
3. Try each with a 3 s ceiling through the existing proxy choice, and keep the first that reaches TLS and the h2 handshake.
4. Remember the winner beside the device record (0600, the file `device.rs` already owns); drop the memory after a failure so a move is picked up.
5. Name each address tried in the failure line.

Constraint worth stating: a proxy that refuses one address says nothing about another, so a refusal is per-candidate and must not end the loop.

Effort: **M**.
````

<a id="109"></a>

## #109: [FR] registration: one API hostname, with no fallback name or front address

Opened 2026-11-02T14:39:37Z by `Nemo-010`. Entries: T-562.

````markdown
## What happens

Registration dials one hostname:

- `crates/podssh-warp/src/register.rs:25` — `pub const API_HOST: &str = "api.cloudflareclient.com";`
- `:26` — `API_VERSION: &str = "v0a4471";`

There is no second name and no fallback address. If that name does not resolve — a host with only DoH, a resolver that strips it, a policy that allows the service but not this name — there is no device, and therefore no road.

The service is also reachable under a second published name: `api.devices.cloudflare.com` resolves publicly (checked 2026-11-02; AAAA `2606:4700:7::a29f:8969`). The registration body, headers and version are the same on both, because it is the same API.

## Why it matters

Registration is the only step with no degraded mode. Every other part of the road can report "this attempt failed, try another address"; registration either produces a device or the feature is unavailable. A single name is the thinnest possible link in that chain, and it is one the user cannot see from the outside — the line says the API did not answer, not that a name did not.

## Proposal

1. Two routes, tried in order: the current name, then the second. Each with its own short ceiling.
2. An override (`PODSSH_WARP_API=URL`) for a self-hosted or a compatible API, which also makes the two names testable.
3. Remember which route answered in the device record, and try it first next registration (`podssh warp register` is rare, but a re-register after a deleted record should not repeat a failed route).
4. The failure line names the route, not just "the API".

Effort: **S**. The body, headers and version are unchanged; this is a dial list, not a protocol change.

Related: the endpoint candidate list for the road itself (the front-door issue) — the two should share the "try, name, remember" shape so a host that fails both does not have two different failure styles.
````

<a id="110"></a>

## #110: relay record: a host that opens is forgotten, and one that opens then dies is forgiven

Opened 2026-11-02T14:39:50Z by `Nemo-010`. Entries: T-563.

````markdown
## What happens

The relay failure record remembers failures and forgets successes:

- `crates/podssh-relay/src/failures.rs:29-38` — `Records { hosts: BTreeMap<String, Record> }`, `Record { at_ms, reason }`. There is no field for a success.
- `crates/podssh-relay/src/failures.rs:75-88` — `update()` inserts each failure, and for the host that opened it does `self.hosts.remove(host)`. The evidence that a host works is destroyed, not recorded.
- `crates/podssh-relay/src/failures.rs:90-104` — `order()` keys on `relay.host` alone.

Two consequences:

1. A host that opens and then dies within seconds is scored exactly like a host that has been solid for a week: both are "not failed", so both stay at the front of the list, in list order. There is no way for the record to prefer the one that has actually been working.
2. A failure on one road demotes that host on every road. `hosts` is a single map, so a WebSocket failure on `relay.example:443` also moves the same host last for the iroh road, which may be entirely healthy.

## Why it matters

This is the difference between a record that describes the past minute and one that describes the past ten seconds. The current window is 600 s and the only signal in it is "did an open fail", so the common failure — a relay that accepts and then drops, or one that is fine for TCP and bad for the other road — is invisible to the mechanism that exists to handle exactly this.

## Proposal

1. Add to `Record`: `last_opened_ms` and `opens: u32`, and keep the host when it opens instead of removing it.
2. Two new rules in `update()`: an open clears `reason`; an open whose session lasted under 300 s counts as a strike, and two strikes in a row rest the host for 300 s (its own longer window, not the 600 s failure window).
3. Key by `(road, host)` rather than `host`, so one road's verdict does not travel to another.
4. `recent()` then reports "worked 4 s ago" and "failed 30 s ago" in the same column, and `order()` can put a proven host first rather than merely "not failed".

The fields go in an existing 0600 cache file (`crates/podssh-relay/src/cache.rs`), so no new file and no new permission story. Reading an older file without the new fields must be tolerated — they default.

Effort: **S**.
````

<a id="111"></a>

## #111: [FR] raise RLIMIT_NOFILE at start (cp --parallel and each fan out)

Opened 2026-11-02T14:39:52Z by `Nemo-010`. Entries: T-564.

````markdown
## What happens

The open-file limit is read, never raised:

- `crates/podssh-cli/src/detach/child.rs:200-215` — `getrlimit(RLIMIT_NOFILE)` is called to decide how many descriptors to close in the child at start.

`grep -rn "setrlimit" crates/ docs/` returns nothing. So podssh starts under whatever soft limit the parent shell had.

## Why it matters

The tool's own fan-out is growing. `cp` takes `--parallel` (issue #100 measures 3.5x-4.9x on many small files), `each` runs one session per host, `job` and `session` keep sockets open, and a `-L` forward holds one child connection per client. Each of those is a descriptor, and the ceiling that matters is the soft limit, which on macOS is 256 by default and on some small distributions is lower than the hard limit.

When it is hit, the error is per-operation (`EMFILE` on the failing one) with nothing saying that the limit was the reason — the same silent class as #84 and #88.

## Proposal

1. At start, raise `rlim_cur` to `rlim_max`, capped on macOS at `kern.maxfilesperproc` (a 25-line helper; no dependency).
2. Log once at `-v`: `open file limit: 256 -> 10240`.
3. Put both numbers in `podssh status` (`crates/podssh-cli/src/status.rs`) so a bug report carries them.
4. A refusal (a hardened host that will not raise it) is a note, not an error.

Effort: **S**.
````

<a id="126"></a>

## #126: relay serve: a policy refusal names the address a target resolved to, so the role maps its own network for whoever holds a token

Opened 2026-11-04T08:01:32Z by `Nemo-010`. Entries: T-628.

````markdown
## Summary

`podssh relay serve` refuses a target it will not dial with a `403`, and the sentence it sends names the target and, for a name, the address that name resolved to. A name that does not resolve is a different answer with a different status and different words. Together the two make the role a lookup service: a caller holding a token can tell "no such name", "resolves into the relay's private network" and "not the family asked for" apart, and can keep guessing names. The change collapses the name-dependent faults into one constant refusal, with the cause kept for the operator's log alone, and leaves the `502` for the role's own faults where it is.

## What is there today

The token is checked first and a wrong one is already a single answer (`crates/podssh-relay/src/serve/forward.rs:71-74`). After it, `forward::connect` splits the two name-dependent outcomes by the `Refused` variant:

~~~rust
Err(Refused::Policy(why)) => {
    return answer(&mut stream, request::refusal(403, &format!("forward: {why}"), &[])).await
}
Err(Refused::Unreachable(why)) => {
    return answer(&mut stream, request::refusal(502, &format!("relay: {why}"), &[])).await
}
~~~

That is `forward.rs:84-92`. The policy arm's `why` comes from `policy.rs:94-99`, which prints the address the name resolved to. The unreachable arm carries three different things: a resolver failure (`policy.rs:73-75`), a name with no address of the family asked for (`policy.rs:87-89`), and the role's own dial fault after the plan. The variants themselves are `Refused::Policy` and `Refused::Unreachable` (`policy.rs:36-41`).

Who can ask is set by `--mint`: `anyone` admits any caller that reaches the port (`crates/podssh-cli/src/relay_serve.rs:171`); the default is `nobody` (`relay_serve.rs:102`), so a role that mints to nobody already has no audience for this.

Two documents and two tests promise the current words. `docs/relay.md:68` says a `403` names the target, `docs/relay.md:333` tells the client that a `403` naming the target is a policy refusal a new token will not fix, and `crates/podssh-relay/tests/relay_serve_contract.rs:361` asserts the body contains `not in the ALLOW list`; `crates/podssh-cli/tests/relay_serve.rs:130` asserts it contains `not a public address` too. Any fix must keep the first phrase and drop the second.

## Why it matters

A token holder should learn one thing: this target is not for you. Today they learn what the relay host's resolver says about a name, and whether it lands inside the network that host sits in. On a relay whose name is the one its operator's keys mint to, that is a small audience and a small leak; with `--mint anyone` it is every caller that can reach the port. The operator cannot see the probing either, since neither refusal is logged with a cause.

Nothing here is measured: there is no figure for how many names such a caller would have to try, and no measurement of the time the two answers take. The first is unbounded in principle and the second is not measured at all.

## Proposed shape

Add one variant, `Refused::NotDialed(String)`, beside `Policy` and `Unreachable` (`policy.rs:36-41`), carrying the detail for the operator alone. Return it from the failed lookup (`policy.rs:73-75`), from the non-public result (`policy.rs:94-99`, without the address in the wire sentence) and from the empty-family result (`policy.rs:87-89`). In `forward::connect`, answer it through the same `request::refusal(403, …)` call and the same words as the policy arm, and put the detail on the operator's line.

~~~rust
// connect(): every name-dependent fault takes this one branch.
Err(Refused::Policy(why)) | Err(Refused::NotDialed(why)) => {
    cfg.event(&format!("refused {target}: {why}"));              // operator only
    return answer(&mut stream, request::refusal(403, &denied, &[])).await; // {target} not in the ALLOW list
}
~~~

`Refused::Policy` stays for the port refusal (`policy.rs:104-107`), because its words are identical for every target and say nothing about this one. `Refused::Unreachable` stays a `502` for the role's own faults, which the client reads as "another relay host may help" (`crates/podssh-relay/src/open.rs:121`).

## Relationship to open issues

#106 made the relay's answer decide whether a forwarder is tried: its policy refusal ends the run with the relay's words, and its `502` does too. This proposal keeps that split, so #106's behaviour changes in one place only — a name that does not resolve now ends the run instead of inviting another host.

## Tests

In `crates/podssh-relay/tests/relay_serve_contract.rs`, beside the assertion at `:361`:

- `a_name_that_does_not_resolve_and_one_that_the_policy_refuses_answer_the_same` — both bodies are byte-identical once the target is substituted.
- `a_policy_refusal_names_no_address_of_the_target` — the body of a name that resolves to a private address contains neither that address nor "not a public address".

In `policy.rs`'s `mod tests`, beside `port_25_and_a_private_literal_are_refused_as_policy` (`policy.rs:211`): `a_private_target_and_a_missing_name_are_both_not_dialed`, and `the_operators_line_keeps_the_address_the_client_loses`.

Each is trusted only after being made to fail with the old split put back, as the repository's planted-defect practice asks.

## Risks

The client loses the reason, and the log becomes the only place it exists. An operator diagnosing "why can my key not reach this host" now reads the role's line rather than the client's error — the trade this asks for, and the reason the detail is kept rather than deleted.

It costs one real distinction: a name that does not resolve is presently a `502`, which tells the client to try another relay host, and that host's resolver might answer. Merging it into the `403` removes that retry for names that fail only on one host's resolver.

The timing channel stays open. A name that resolves costs a lookup and a comparison; a name that does not costs a lookup that fails, and nothing pads or delays either answer. An implementation that cares must spend a fixed verification on the absent path too. Uniformity is also not rate limiting: every guess still costs a connection, a handshake and a lookup.

This does not cover the reverse road, which already collapses its failed admissions into one answer, and it does not hide the port refusal, which is documented and the same for every target. `docs/relay.md:68` and `:333` must stop implying the refusal names the address, and `docs/cli.md:3979` repeats the wording.

## Effort

S — one variant, one arm in `connect`, three return sites in `policy.rs`, two sentences of documentation and two tests; under a day.
````

<a id="127"></a>

## #127: [FR] relay serve keeps every capability it started with after the bind, instead of dropping them before the first client

Opened 2026-11-04T08:01:36Z by `Nemo-010`. Entries: T-629.

````markdown
## Summary

`podssh relay serve --listen 0.0.0.0:443` needs privilege for exactly one syscall: the `bind` of a port below 1024. Today that privilege — a whole root uid, or one file capability on the binary — is kept for the whole run, through `prepare()` (`crates/podssh-cli/src/relay_serve.rs:96`), the runtime start, and every client's TLS, token check and target dial. Nothing in that path disarms the process. The change is to drop privilege immediately after the bind and before the runtime exists: `PR_SET_NO_NEW_PRIVS`, an emptied capability bounding set, and `capset` with every set zeroed, on the only thread, so anything that later runs cannot regain what was given up. An unprivileged start is success, not failure.

## What is there today

`prepare()` binds a plain `std::net::TcpListener` at `crates/podssh-cli/src/relay_serve.rs:128` and immediately reads `local_addr()` at `:130`; between them and after them there is no hardening step, and the whole body from `:96` to `:153` is certificate loading, token making, the pair store, the bind and the config. The async runtime is not built until `serve_until_stopped` (`:224`), where `worker_threads(2)` is set (`:225`). That ordering is the important part: the process is still single-threaded when the port is bound, so a drop placed there is inherited by both workers.

What already exists is the other half of the pair — the per-connection credential. `forward::connect` checks `x-relay-token` once per upgrade and answers one fixed `403 "forward: missing or wrong token"` for a missing and a wrong token alike (`crates/podssh-relay/src/serve/forward.rs:71-73`), and the reverse road answers one `403 "reverse: forbidden"` for all four of its paths (`crates/podssh-relay/src/serve/reverse/mod.rs:108`). The header ceiling is already 16 KiB (`crates/podssh-ws/src/http/request.rs:12`), and the listener exists only when the user asked, because `prepare()` calls `crate::pipe::listen::allowed()` at `relay_serve.rs:119` before binding.

## Why it matters

The deployment this matters for is `relay serve --listen 0.0.0.0:443` on a machine where the operator has either started podssh as root or given the binary one file capability. In both cases the served process runs the relay while holding far more authority than binding a port needed: a bug in the listener, the TLS acceptor, the token store or the target dial is reachable while the process still holds a root's ordinary file access. Dropping the capability sets does not drop uid or gid — a process started as root stays root for file access — but it does close one escalation path, and it costs nothing to run.

Nothing here is measured. No measurement of the drop's effect is recorded, and this issue invents none: the benefit is structural, not a figure. The cost is not measured either.

## Proposed shape

One new module, one call site. `mod harden;` beside `mod certs;` (`relay_serve.rs:11`), exposing `pub fn drop_after_bind() -> Result<(), crate::relay_settings::Refusal>`; the call goes between the bind at `:128` and `local_addr()` at `:130`, where no runtime exists yet.

~~~rust
pub fn drop_after_bind() -> Result<(), Refusal> {
    // No new privilege on exec, for this process or any thread made later.
    prctl(PR_SET_NO_NEW_PRIVS, 1)?;
    for cap in 0..=63u32 {
        match prctl(PR_CAPBSET_DROP, cap) {
            Err(EINVAL) => {}   // past this kernel's CAP_LAST_CAP
            Err(EPERM)  => {}   // no CAP_SETPCAP: a normal file-capability start
            other => other?,    // never report a partial drop as success
        }
    }
    // Every effective, permitted and inheritable bit zero.
    syscall(SYS_capset, &CapUserHeader::v3(), &[zeroed; 2])?;
    Ok(())
}
~~~

`EPERM` and `EINVAL` are tolerated deliberately and nothing else is: a start without `CAP_SETPCAP` is the intended one, and a kernel newer than the build must not fail the start. A failed `capset` is always fatal. Off Linux the function is a no-op returning `Ok(())`.

The refusals reuse what is already there: `Refusal::config` (`crates/podssh-cli/src/relay_settings.rs:31`) yields `EX_CONFIG`/78, which is the code `Fault::Capability` already maps to for "this machine is not set up the way this mode needs" (`crates/podssh-cli/src/exitmap.rs:139`). `libc` is already a dependency of the crate (`crates/podssh-cli/Cargo.toml:145`), so this declares no C. The one constraint to respect is placement: put the drop after `serve_until_stopped` starts the runtime and the workers, which are made later, would keep the capability.

## Tests

In the module's `#[cfg(test)]`, with the syscall layer injected so nothing privileged runs:

- `a_capability_past_the_kernel_table_is_tolerated` — `EINVAL` from `PR_CAPBSET_DROP` is not an error.
- `a_drop_without_cap_setpcap_is_tolerated` — `EPERM` from the same call is not an error, so an ordinary start succeeds.
- `any_other_drop_failure_is_a_config_fault_78` — any other errno yields `EX_CONFIG`.
- `a_failed_capset_is_fatal_even_when_the_set_went_quietly` — a `capset` errno refuses the start.
- `the_drop_happens_once_and_only_after_the_bind` — a counter seam records bind, then drop, in that order.
- `a_non_linux_start_drops_nothing` — the no-op arm returns `Ok` and touches no syscall.

## Risks

The drop does not lower uid or gid, does not `chroot`, and adds no seccomp; a process started as root still has a root's file access, so this is one path closed rather than a sandbox. It cannot protect a key the process has already read — the TLS certificate and key are opened in `prepare()` before the bind — so the certificate is outside what this buys. Capabilities are per-thread, so the placement between the bind and the runtime is the whole correctness of the change and a later refactor that starts the runtime earlier silently defeats it; the ordered test above is what catches that. It applies only to `relay serve`, never to `podssh ssh`, which holds no capability to give up. If a maintainer judges that podssh's users never run the relay as root or with a file capability, this closes a door nobody left open.

The credential half is not part of this issue: podssh already checks one token per upgrade, and there is nothing to add there.

## Effort

S — three syscalls behind two swallowed errnos, about 80 lines with the test seam, one call site, and an ordering that podssh's existing structure already supplies.
````

<a id="128"></a>

## #128: [FR] relay pairs: one key can take all 4096 pair places, because the table's cap counts pairs and not their makers

Opened 2026-11-04T08:01:40Z by `Nemo-010`. Entries: T-630.

````markdown
## Summary

The reverse road keeps at most 4096 pairs in one table (`serve/reverse/pairs.rs:29`) and refuses the next with `NotMade::Full` when the table is full (`serve/reverse/pairs.rs:250`), without asking who is asking. When the role mints for a named list of keys, every key draws on that one table, so the first key to loop `/v1/pair` can hold all 4096 places and every other key is refused until pairs age out 72 h later.

Nothing records which key made a pair, so the role cannot even say afterwards who took the room. This asks for a per-key ceiling on the shared table: divide it among the keys the role is enabled for, with a floor so the last key still finds room, and refuse past a key's share with the refusal the table already gives when it is full.

## What is there today

`MAX_PAIRS` is 4096 (`serve/reverse/pairs.rs:29`). `make_with` drops the expired pairs, then checks `map.len() >= MAX_PAIRS` and returns `NotMade::Full` (`serve/reverse/pairs.rs:250-251`). One count, for the whole role, whatever minted the pairs, and the refusal is answered with the table's size in its words (`serve/reverse/mod.rs:180`).

A pair is built inside `make_with` (`serve/reverse/pairs.rs:235`) from its name, its expiry, `SESSION_BYTES` and its three digests; nothing on the struct says who made it, so a share cannot be computed from the table as it stands. The identity does exist one step earlier: `proven` in `serve/mod.rs` matches `keys::Proof::Key(key, member)`, calls `key.fingerprint()` for its event line, and then returns `Ok(())` — the fingerprint is computed and dropped at the only place where a pair is minted.

Two more process-wide figures sit beside the table: `SESSION_BYTES` is 64 MiB, "the contract's cap of one session, both ways together" (`serve/reverse/mod.rs:60`), and `MAX_SESSIONS` is 64 for every node (`serve/reverse/mod.rs:62`). The forward road has no identity to share by at all: `Tokens::check` returns `bool` (`serve/tokens.rs`), and the only per-caller count is `brake::Who` and `brake::Brake`, 120 requests a minute per address (`serve/brake.rs`).

## Why it matters

An operator who mints for a list of keys means to lend each of them part of the relay. Today one key takes the whole table and the others are told it is full, and because a pair lives 72 h the operator's only answers are a larger table or a shorter life — both of which apply to every key at once. The key that was starved cannot tell a full relay from a hostile one, because the refusal says the same thing either way.

Not measured: nothing in the tree counts how many pairs a running role holds, and no figure anywhere says what a fair share would come to. 4096 is a table size, chosen to keep one structure small, not a demand figure.

## Proposed shape

A new `serve/share.rs` with `peer_share` and `Shares`, keyed by the `[u8; 32]` fingerprint the role already computes:

~~~
fn peer_share(global: usize, peers: usize) -> usize {
    if peers <= 1 { return global; }             // one key: the whole budget
    let floor = (global / (2 * peers)).max(1);   // the last key always finds this
    ((global - floor) / (peers - 1)).max(1)
}
~~~

`Pair` gains `owner: [u8; 32]`, set at `make_with` from the fingerprint of `keys::Proof::Key`. `make_with` keeps its order — expired pairs retained, a taken name refused — and then, before the table's own check, refuses when that owner already holds `peer_share(MAX_PAIRS, enabled_keys)`, reusing `NotMade::Full` so no new error variant and no new answer is needed. `enabled_keys` is the size of the key list the role was given. Where the role mints for anyone there is no key, so a pair is owned by the empty digest and the whole table stays available, exactly as today.

The first cut stops there. Partitioning `SESSION_BYTES` the same way is possible with the same helper, but a session would have to say which pair it belongs to in a way the wire does not carry yet, so it is left out rather than half-done.

## Tests

In `serve/share.rs`: `a_greedy_key_meets_its_share_and_the_last_key_finds_its_floor` (with n keys, n−1 greedy ones still leave one place), `one_key_gets_the_whole_table`, `a_pair_over_the_share_gets_the_same_full_refusal` (the answer and its words are unchanged).

In `serve/reverse/pairs_tests.rs`, beside the existing tests: `an_expired_pair_returns_its_place_to_its_key`, `a_pair_with_no_key_is_counted_against_no_one` (a role minting for anyone is unaffected), `a_pair_file_read_back_keeps_each_owner` (the new field survives the file).

## Relationship to open issues

#25 asks for "explicit resource bounds and connection caps". The cap exists: the pair table refuses at 4096. What it does not have is a participant, so the bound is on the table and not on any one key, and a single key can take all of it. This adds the owner, and with it the shares. The same issue's separate asks about rate limits and audit logging stay where they are.

## Risks

It is a fairness scheme, not a defence. It bounds what one key of the list holds, never the sum, and a holder of several keys of that list multiplies its ceiling by the number it holds; a key outside the list is refused by `proven` already, so it gains nothing here. There is no borrowing: an idle key's places are unusable by a busy key, so a role with many keys and one busy key is worse off than today, because the busy key drops from 4096 places to roughly `4096/n`. That is the argument against this change and it is a real one. The case for it is a role that mints for several people, where today one of them can starve the rest.

The share is recomputed from the keys the list holds at that moment, so it moves when the list changes; it is a ceiling, not a promise. Two other mechanisms from the same family do not transplant and are not in scope here. A verdict per failed upgrade needs a carrier axis inside one single host, which podssh's failure boundary does not have, and a probe for a mute path needs a per-connection record of when a connection last received bytes, which the transport does not keep at all — without that record the probe half does not transplant, so neither is part of this change.

The cost is small: one hash map and one lock on the pair path, one new field in the kept file read with a default so an old file still loads, and a share recomputed whenever the key list changes.

## Effort

S — a module of under a hundred lines, one field on `Pair` and one check in `make_with`, and its tests; the identity is already computed by `proven` and the refusal already exists.
````

<a id="129"></a>

## #129: [FR] serve --listen: an absolute deadline from accept, so a client that never authenticates cannot hold a task

Opened 2026-11-04T08:01:44Z by `Nemo-010`. Entries: T-631.

````markdown
## Summary

`podssh serve` is not written yet, and the plan for it leaves one hole open. The settings it will hand russh ask for no inactivity cut (`TODO/serve.md:42-44`), and russh's own bounds are narrower or softer than a listener needs: its `inactivity_timeout` wraps the client's version line only (`vendor/russh/src/server/mod.rs:1142-1146`), and its session timer is re-armed by every event (`vendor/russh/src/server/session.rs:834-841`). A client that connects and says nothing, or one that dribbles a byte now and then, therefore holds a task and a descriptor for as long as it likes. This asks for one absolute instant taken at accept, a cap on connections that have not yet authenticated, and a teardown that any task can reach.

## What is there today

No `serve` verb and no server module: `TODO/serve.md:1-5` says no server code exists yet, and there is no `crates/podssh-cli/src/serve.rs` and no `crates/podssh-ssh/src/server/` directory. Every user of `russh::server` in the tree is a test (`crates/podssh-ssh/src/mux/tests.rs:16` and the harnesses under `crates/podssh-cli/tests/`).

Where it will live is already decided: `TODO/serve.md:60-68` puts the server in `crates/podssh-ssh/src/server/` and only the command line in `crates/podssh-cli/src/serve.rs`. The reaper belongs in the first and its flags in the second.

The planned settings are the hole. `TODO/serve.md:42-44` asks for no inactivity cut and a keepalive every 60 s. At `None` russh bounds nothing at all; at `Some`, `read_ssh_id` applies the value to `read_client_ssh_id` alone (`vendor/russh/src/server/mod.rs:1142-1146`), so it never reaches the key exchange or the login.

`run_stream` returns a `RunningSession` once the client's version line has been read; the key exchange and the login then run inside the spawned session future (`vendor/russh/src/server/mod.rs:1093-1136`). A `timeout` wrapped around `run_stream` alone stops at the version line and no further, which is why the deadline has to be carried into the session rather than left outside it.

The session loop re-arms its inactivity timer whenever an event arrives or a keepalive is sent (`vendor/russh/src/server/session.rs:834-841`). That is an inactivity cut, not an absolute deadline: a client that dribbles is never cut.

T-124 step 4 already asks for a cap on connections that have not authenticated (`TODO/serve.md:1293-1294`), but pairs the cap with no timeout, so it bounds count and not time.

## Why it matters

`--listen` is for a host that lets a port in, and the first thing such a port receives is abandoned handshakes and clients that never finish one. Each one that reaches the accept loop holds a descriptor and a task until something times out, and nothing does. The operator's symptom is not an error line; it is a listener that stops answering new clients after a few hours, with `EMFILE` somewhere below it and no record of what filled the table.

The same gap bites a legitimate peer: a proxy that opens the TCP connection and then stalls holds its slot, and behind a fixed cap a handful of those deny service to everyone else.

None of this is measured. There is no listener to measure at HEAD (`TODO/serve.md:1-5`), and the numbers that matter — how long a stalled client survives, how many are needed to exhaust a cap — can only be taken once `--listen` exists. Anyone quoting a figure for this before then is quoting a guess.

## Proposed shape

A new `crates/podssh-ssh/src/server/reap.rs`, small enough to keep the handler out of it (`AGENTS.md:301-302`), holding the limits, the reason, and one entry point.

~~~rust
pub struct Limits { pub login: Duration, pub pending: usize }
pub enum Reaped { Login, TooMany }
// One instant from accept, enforced twice; the permit lives to the call's end.
~~~

The order of decisions is where this is easy to get wrong:

1. Take a permit from a `Semaphore` of `pending` before a byte is read; on failure send `Disconnect::TooManyConnections` (`vendor/russh/src/lib_inner.rs:304-321`) and return.
2. Take the instant now, then wrap `run_stream` in `timeout_at` of that same instant.
3. Keep a second waiter on the same instant, cancelled by the first successful authentication; when it fires, call `Handle::disconnect` (`vendor/russh/src/server/session.rs:457-471`) with `ByApplication` and a one-line reason, then let the future drop, which closes the socket.
4. Abort that waiter when the session ends, so a client that authenticated in 5 ms does not keep a sleeping task for the rest of the limit.

The refusal is carried as `Err(String)`, as `answer::within` already does in this crate (`crates/podssh-ssh/src/answer.rs:21-28`). Flags on `serve`: `--login-timeout SECS` and `--pending-max N`.

## Tests

In a new `crates/podssh-ssh/tests/serve_reap.rs`:

- `a_client_that_says_nothing_is_closed_at_the_login_limit` — the connection is gone within the limit plus a margin, and the disconnect names the limit.
- `a_client_that_dribbles_a_byte_is_closed_at_the_login_limit` — fails if the deadline is ever replaced by an inactivity timer.
- `a_login_that_finishes_inside_the_limit_is_kept` — an authenticated session outlives the limit.
- `the_cap_refuses_before_the_handshake_with_too_many_connections` — one past `pending` gets `TooManyConnections`, not a bare reset.
- `the_waiter_is_aborted_when_the_session_ends` — the live task count returns to where it started.

## Relationship to open issues

#25 asks for "explicit resource bounds and connection caps". This is the clock that makes such a cap hold: a bound on how many connections are open is worth nothing while a connection that never authenticates never leaves, so the cap and the deadline are one change, not two. #20 owns `podssh serve` and the in-cage PTY; this is one bound inside the server it plans, and it changes none of that plan's shape. #19 covers the reverse road and its sessions, which has its own bounds; this is the forward listener, and it is dormant until `--listen` lands.

## Risks

This is needed on `--listen` only. `serve --stdio` has exactly one client, the user who started it, and the node and operator roads dial out with no accept loop, so none of it pays for itself there. T-124 cannot land before T-107 exists either, so the whole issue is dormant until then, and a maintainer could reasonably close it as premature.

`AGENTS.md:276-282` means there is no listener at all until the user asks for one and a probe allows the bind, so the exposed surface is narrower than the `--listen` name suggests.

A second deadline — from the login to the first channel or global request — is in the same family and is deliberately not asked for here. It would cut a client that authenticates and then waits for work, which is what a scheduled `ssh HOST true` on a slow timer looks like, and there is no session feature yet for it to protect. Add it when there is.

It does not bound memory per connection, rate per source address, or the number of authenticated sessions, and it adds no visibility by itself: a reaped connection disappears silently unless the same disconnect line is also written to the operator's log. That is one extra line and it is worth taking.

## Effort

S — two flags, one module of about a hundred lines, one call site in code that does not exist yet, and five tests over a loopback socket; T-107 has to land first.
````

<a id="130"></a>

## #130: [FR] A session record that ends one direction: with the end-to-end channel off, a half-close ends the whole session

Opened 2026-11-04T08:01:48Z by `Nemo-010`. Entries: T-632.

````markdown
## Summary

podssh's end-to-end channel already ends one direction cleanly: it sends an `END` message when the application stops writing, shuts the application's write half when one arrives, and calls a stream that ends without one a cut rather than a close. One layer down, the session's record layer has only `CLOSE`, which is the end of the whole session, so a session that runs without the end-to-end channel has no half-close. When the local reader reaches EOF the pump returns `None`, the session ends, and the other direction goes with it. The change adds one record type — an empty body that means "this direction ended, keep reading" — and teaches the two pumps to send it and to obey it. It does not make a cut recoverable; a stream that ends with no such record stays the loss it is today.

## What is there today

The clean end exists above the record layer. `crates/podssh-relay/src/e2e/frame.rs:14` defines `pub const END: u8 = 3`, "the clean end of one direction", and `Channel::carry` (`crates/podssh-relay/src/e2e/channel.rs:92`) sends it at the application's EOF and returns without ending the stream (`channel.rs:103`), shuts the application's write half when it arrives and returns (`channel.rs:117-119`), and reports `Error::Cut` when the stream ends with no `END` (`channel.rs:112`). The test is `a_side_that_ends_its_bytes_still_gets_the_others`, `crates/podssh-relay/tests/e2e.rs:112`.

The record layer has no such record. `crates/podssh-relay/src/session/record.rs`, 448 lines, declares `kind::CLOSE = 0x0a` (`:61`) — the end of the session, not of one direction — and `kind::RETIRE = 0x0b` (`:62`), with `Record` at `:180`, `kind()` at `:228` and `name_of` at `:342`. There is no record that means "one direction ended".

So the pump reports the application's EOF as the end of the session: `crates/podssh-relay/src/session/pump/up.rs:84` is `Ok(0) | Err(_) => return None;`, and `pump::End::LocalEnd` (`crates/podssh-relay/src/session/pump.rs:70`) is the single end of both directions. `pump::End::Lost` (`pump.rs:79`) is the other shape, the link ending with no word at all, and it already means a resume rather than a corruption.

So the good and the bad case are already told apart in the session, and what is missing is only the third outcome: one direction ended and the session goes on. That is why the fix is a new record rather than a new reading of an old one.

## Why it matters

A half-close is how a protocol says "I have finished sending; answer me". A client that writes a request, shuts its write side and waits — an HTTP exchange with a body delimited by EOF, a `podssh proxy` leg to a target that reads until EOF, a `pipe` whose far end buffers the whole input before it replies — is broken by a session that ends at the first EOF instead of ending the direction. The failure is not an error message: the session simply ends, and the answer that the far side would have sent after the EOF is never asked for.

This is the road with the end-to-end channel off. With it on, the channel above already does the right thing, so most sessions never meet the gap; a session that opts out, and any middlebox that relays the session's records without decrypting them, gets today's all-or-nothing end. The cost is not measured: nothing in this tree times a half-close, and no figure here comes from a run.

## Proposed shape

One record type, in `crates/podssh-relay/src/session/record.rs`'s `mod kind`, with an empty body and its arms in `kind()`, `body()` and `name_of` — about eight lines:

~~~rust
pub const END: u8 = 0x0c;   // the end of one direction, not of the session
~~~

`pump/up.rs::run` sends that record on a read of `0` and keeps reading, instead of returning `None`; `pump::End::LocalEnd` keeps its meaning, which is both directions ended. `pump/down.rs` shuts the application's write half when the record arrives and keeps reading, which is the same pair of moves `Channel::carry` already makes at `e2e/channel.rs:117-119`.

Consent comes from the `hello` document, which the node already reads leniently: `Hello` keeps every field it does not model in a flattened `extra` map (`crates/podssh-relay/src/reverse/control.rs`), so an older reader ignores a new field rather than closing the node. A peer that never announces the record never sees one. A link that ends with no `END` stays `pump::End::Lost` (`pump.rs:79`), a resume, not a corruption.

## Tests

`an_end_record_ends_the_direction_and_not_the_session` in `session/pump.rs`'s unit tests: after the application reads `0`, the writer emits the record and the session stays open until the other direction ends.

`a_link_that_ends_with_no_end_record_is_a_loss` in `session/record.rs`: a stream that stops at a record boundary with no `END` yields `End::Lost`, not a clean end.

`a_plain_session_of_the_layer_keeps_the_half_close` in `crates/podssh-relay/tests/`: a session with the end-to-end channel off carries a request, its EOF, and the reply that follows it.

## Relationship to open issues

#84 covers a session cut short by the relay's 64 MiB cap, where the exit code hides the truncation. That is a different fault: there the bytes were lost in transit, and here the session cannot say "this direction is finished" at all, so a clean half-close is reported as an end of the session. Both want the record layer to carry the event, and this is the record type it needs.

## Risks

Every transport close now has to be classified, so a benign reset reads as a truncation unless the caller separates the two — that is the point, but it is a state bit in every reader and a case in every log. A peer that does not implement the record falls back to today's behaviour, which is the whole safety of it.

It does not make a cut recoverable: the record names a truncation and does not bring the bytes back. It also cannot be added where the far end reads raw bytes and has no framing of its own, because there is no place to put it.

There is a real duplication argument against it: the end-to-end channel already does this, it is on by default, and this change is for the sessions that turn it off. A maintainer who would rather say "the end-to-end channel is the half-close, and a session without it does not get one" has a defensible position, and this issue should be read as the price of that position rather than as a defect.

## Effort

S — eight lines in `record.rs`, a handful in each pump, and three tests whose expected behaviour is already implemented one layer up and can be copied.
````

<a id="131"></a>

## #131: [FR] One rule for an absent security-bearing field, and a helper that makes "no" and "not understood" the same answer

Opened 2026-11-04T08:01:53Z by `Nemo-010`. Entries: T-633.

````markdown
## Summary

podssh's reverse road carries optional members whose absence has to mean different things, and today each one is judged where it is decoded. Three of those judgements are right — they refuse — and one is right for the opposite reason: where absence only means an older peer, podssh keeps a conservative floor of its own. What is missing is the rule written once, and a type that makes an absent boolean and a `false` boolean one value, so the next optional field cannot inherit the wrong habit by default. A field by which the responder confirms a guarantee that the requester itself asserted must be refused unless the answer explicitly says yes, because "the peer said no" and "the peer never heard of this" serialise to the same bytes.

## What is there today

The three places that decide this are `crates/podssh-relay/src/reverse/` (the control road, with its `framing` submodule), `crates/podssh-relay/src/pair/` (the once-pair answer) and `crates/podssh-relay/src/grant/` (admission). Each one writes its own comparison at the point the value is used, so the rule lives in three heads and in no document.

podssh already refuses on all three roads, and refuses with a message that names the missing marking: a grant must carry its critical option, a grant must have an end, a missing revocation file lets no grant in, and a once-pair is refused when the answer does not say it is single-use. Those are correct and must not change.

Where absence only means an older peer, podssh does the opposite on purpose and keeps a floor of its own, which is the other half of the rule; `AGENTS.md:305` (rule 7, prefer redundancy and fallbacks) is the standing reason it is allowed to guess conservatively rather than refuse.

What is absent is the sentence. `docs/reverse.md` and `docs/relay.md` describe each member where it appears; neither says which of the three classes a new member belongs to, so a new field's author has only the neighbouring fields to copy from — and two booleans in one message can legitimately take opposite rules.

There is also no shared helper: nothing in the tree turns an `Option<bool>` into a confirmation, so `is_some()` and `== Some(true)` are equally available and only one of them is ever correct.

## Why it matters

The fields this is about are the ones that carry a promise: a tunnel the requester asked to keep private, a grant that must carry a capability, an answer that must say it is single-use. When the peer is older, or truncates the member, or sets it to `false` because it decided otherwise, the object still appears — it is registered, reachable, listed — and the guarantee is simply not in force. The user asked for privacy and received a public name, and nothing in the output says so.

That failure cannot be repaired afterwards, because the object was already exposed for the time it took to notice. A refusal that undoes what was created is the only version of this that is not a silent downgrade.

How often a peer omits the field is not measured and cannot be from here: the only peers podssh can meet are the ones it already shipped against, and they all answer. The claim is about what happens when one does not, not about how likely that is.

## Proposed shape

One paragraph in the reverse section of `docs/reverse.md`, naming the three classes and stating for each what absence means: a hint keeps a conservative floor and never refuses; a feature echo warns once and continues; a guarantee echo is compared against what was asked, undone, failed, and never retried.

One small module, `crates/podssh-relay/src/reverse/echo.rs`, so the rule has somewhere to live that a test can call (`AGENTS.md:301-302` bounds it):

~~~rust
pub enum Echo { Confirmed, NotConfirmed }
pub fn echo_of(flag: Option<bool>) -> Echo;                          // Some(true) alone confirms
pub fn require(asked: bool, flag: Option<bool>) -> Result<(), NotConfirmed>;
~~~

The order of decisions on a reply is the load-bearing part:

1. Look up the request the reply names. A reply for something no longer in flight is logged and dropped, never raised — a rename or a removal can race it.
2. Delete that entry, so a duplicate reply cannot be acted on twice.
3. Refuse an empty identifier, because an object with no identifier cannot be undone.
4. If the request asked for the guarantee and `require` returns `NotConfirmed`: forget the local name, send the unregistration, mark the object failed, and report. The refusal is terminal and is not retried — a retry would re-create and re-expose the object on every attempt.
5. Only then publish success.

Reuse the crate's existing decode error rather than adding one, and keep the user-facing vocabulary where it already is: `crates/podssh-cli/src/relay_settings.rs` and `crates/podssh-cli/src/exitmap.rs`.

## Tests

In `crates/podssh-relay/src/reverse/echo.rs`:

- `an_absent_echo_of_a_guarantee_is_not_confirmed` — `None` is a refusal, not a pass.
- `a_false_echo_is_not_confirmed_either` — `Some(false)` reads exactly like `None`.
- `a_hint_that_is_absent_keeps_the_conservative_floor` — the opposite class, and it must not refuse.
- `a_feature_echo_that_is_absent_warns_once` — a warning, and the object still becomes ready.
- `a_reply_for_an_unknown_request_is_dropped_not_refused` — no error escapes for a stray reply.
- `a_refused_object_is_unregistered_before_it_is_reported` — the undo happens first, in that order.

## Risks

The machinery is thinner than the rule sounds: one `if` of about five statements, one struct comment, one paragraph and one test whose fake peer omits the field. Its value is the rule, and a rule can be ignored by the next author; if the module is rejected, the paragraph alone is most of the value and the issue should not be closed on that account.

It costs a feature against old peers, by choice. A user who asked for the guarantee gets a hard failure where a warning would have appeared to work, and that is the intended trade.

A window remains between the reply and the undo. The object exists and is reachable for that window. This change makes the window short; it does not make it zero. Removing it needs a protocol change — the requester names the confirmation in the request and the reply only ever adds — which is out of scope here.

It also does not generalise by shape: two booleans in one message can take opposite rules, so every new field is still a judgement call that has to be written down where the field is defined.

This is marginal. podssh may not need the module at all, since it already refuses in the places that matter; what it lacks is the rule stated once.

The module paths above were checked at HEAD; the behaviour attributed to the three roads was not re-read line by line for this issue, and should be confirmed before work starts.

## Effort

S — one paragraph, one module under a hundred lines, three call sites rewritten to use it, and six tests.
````

<a id="132"></a>

## #132: [FR] Refuse a retired PODSSH_* variable by name instead of ignoring it

Opened 2026-11-04T08:01:57Z by `Nemo-010`. Entries: T-634.

````markdown
## Summary

podssh reads a fixed set of `PODSSH_*` variables, and it already refuses a flag it does not take and a settings keyword it does not know, by name and with the replacement on the same line. It does not do the same for a variable. A name that a release stopped reading is ignored in silence, so an operator who sets it believes a feature is on while the process does something else. This asks for a closed table of retired names, tested at the start of a run and again when a `node-NAME.env` file is parsed, refusing with exit 78 and a message that names the setting, says what replaced it, and says to remove it.

## What is there today

The vocabulary is already here. `crates/podssh-cli/src/refuse.rs` holds the text of a refusal, `crates/podssh-cli/src/relay_settings.rs` holds a fault in a variable of the environment, `crates/podssh-cli/src/exitmap.rs` holds the exit codes, `crates/podssh-cli/src/settings.rs` is where an unknown settings keyword is refused by name, and `crates/podssh-cli/src/man/facts.rs` is the list of variables the manual renders. Only the environment has no such discipline.

There is no `retired.rs` anywhere in `crates/podssh-cli/src/`: no module holds names that a release stopped reading, so there is nowhere to record one when it happens.

The run's funnel is `crates/podssh-cli/src/dispatch.rs`, 437 lines, so a check inserted there has about eight lines of room before the file needs splitting (`AGENTS.md:301-302`). That is why the check belongs in one place rather than in each verb's runner: the command tree is a table, and thirty runners would drift from it (`crates/podssh-cli/src/tree.rs:1-18`).

The other place that matters is `crates/podssh-cli/src/node_install/env.rs`, which reads a `node-NAME.env` file and applies the variables in it. A stale name in that file is set into the process and read by nobody, and only a reinstall rewrites the file.

## Why it matters

A variable that nothing reads is a belief. The operator edits a unit's environment file, restarts, watches the service come up healthy, and the setting does nothing at all. There is no error line to search for, and the failure surfaces later as an absence of behaviour that nobody can attribute to the edit — usually with a different change blamed for it.

Refusing at boot is the only moment when somebody is looking at the message. The cost is real and has to be stated in the issue that implements it: one stale unit file takes that host's tunnel down until someone edits the file, which is an outage at upgrade instead of silence. That trade is why the message's order matters — what the name is not, what took its place, what to do, and only then a guess at the cause.

How often this happens is not measured, and there is nothing to measure: podssh has never retired a variable, so the table would start empty and no user has met the refusal.

## Proposed shape

A new `crates/podssh-cli/src/retired.rs`, declared in `crates/podssh-cli/src/lib.rs`, holding a row per retired name and one lookup.

~~~rust
pub struct Retired { pub name: &'static str, pub since: &'static str,
                     pub instead: &'static str, pub why: &'static str }
pub const RETIRED: &[Retired] = &[];   // empty today: podssh has retired none
pub fn set(var: impl Fn(&str) -> Option<String>) -> Option<&'static Retired>;
~~~

The lookup takes the variable reader as an argument, so a test needs no process environment. Empty counts as unset. Any other value refuses, whatever its shape — `none`, `[]`, a typo of the replacement. A name that is not in the table is let through in silence, because rejecting unknown variables would punish a shell carrying a stray one and teach users to unset things nothing ever read. That line is the idea and must not be widened.

Two call sites. In `dispatch::main_with_args`, after the parse and before the verb runs, skipping the parse outcomes that only print something, so `podssh --version` and `podssh man environment` still answer on a box with a stale variable. In `node_install::env::parse`, beside the readability test, so the refusal can name the file's line number as well as the replacement.

Reuse `relay_settings::Refusal` and `EX_CONFIG` (78) from `exitmap.rs`, and the text built by `refuse::refused`, rather than adding an error type. One wrinkle: that text already begins with `podssh VERB:`, so it must be written to stderr directly, not through the reporter that adds the verb prefix a second time.

The table starts empty, and that is the point: the mechanism is worth having before the first name is retired, not after.

## Tests

- `a_retired_name_that_is_set_is_refused_with_its_replacement` — name, replacement and action all appear.
- `an_empty_value_is_not_set` — `NAME=` starts normally.
- `an_unknown_name_is_let_through` — the load-bearing one: `PODSSH_NO_SUCH_THING` must give `None`, so the check can never become a whitelist.
- `no_retired_name_is_in_the_variables_the_manual_lists` — a row cannot contradict the documented set.
- `each_row_names_a_replacement_or_says_there_is_none` — no row is a dead end.
- `a_retired_variable_stops_the_run_before_anything_is_attempted` — exit 78, stderr only, stdout empty.
- `a_retired_variable_does_not_stop_podssh_version` — in a new `crates/podssh-cli/tests/retired_env.rs`.
- `a_retired_variable_in_an_env_file_is_refused_with_its_line` — the second call site.

## Risks

With an empty table the change does nothing at all today, and a maintainer could reasonably take only the env-file call site now and leave the dispatch one for the release that retires the first name. That is a fair reading and this issue should not be treated as urgent on its own.

It is not a spell-checker. A misspelt name is not in the table, so nothing is said, and the documentation has to carry that gap.

It compares presence only, never a version, so a name retired and later re-added must lose its row in the release that reads it again. Nothing enforces that but review.

It also does not make the manual's list of variables complete by itself; the existing check that every documented variable is real is what keeps a row honest, and it does not run in the other direction.

The behaviour above attributed to `refuse.rs`, `relay_settings.rs` and `settings.rs` was not re-read line by line for this issue; their paths and the module layout were checked at HEAD.

## Effort

S — one module of about ninety lines, two insertion points of roughly eight lines each, one paragraph of documentation and eight tests.
````

<a id="133"></a>

## #133: [FR] relay serve: a target allow list between "public only" and --allow-private

Opened 2026-11-04T08:02:01Z by `Nemo-010`. Entries: T-635.

````markdown
## Summary

`podssh relay serve` has two postures for what it may dial: public addresses only (the default), or every address including loopback and RFC 1918 (`--allow-private`). An operator who runs the role inside a private network and needs it to reach one internal host has to take the second, and then the role will dial anything a token holder names. What is missing is the setting between them: a repeatable list of names and `ADDR/BITS` prefixes that admits exactly those targets and leaves the rest of private space refused. A target the list does not name keeps the refusal it has today, in the same words, so nothing a client sees is new.

## What is there today

`Policy` holds both postures in one `bool` beside the denied ports and the IPv6 state: `private` is true only under `--allow-private` (`crates/podssh-relay/src/serve/policy.rs:18-28`). `Policy::addresses` resolves the name, and unless that flag is set, refuses on the first address that is not public (`policy.rs:94-99`). The refusal is a `Refused::Policy` and its sentence ends with the address the name resolved to:

~~~rust
if let Some(inside) = wanted.iter().find(|a| !public(a.ip())) {
    return Err(Refused::Policy(format!(
        "{target} not in the ALLOW list: it resolves to {}, which is not a public address",
        inside.ip()
    )));
}
~~~

`Policy::plan` (`policy.rs:50-58`) returns those addresses as an `egress::Plan` (`crates/podssh-relay/src/serve/egress.rs:83-86`), and `forward::connect` turns a `Refused::Policy` into `403 forward: {why}` (`crates/podssh-relay/src/serve/forward.rs:86-88`) and a `Refused::Unreachable` into `502 relay: {why}` (`forward.rs:89-91`). Port 25 is refused for every target before any name resolves (`policy.rs:104-107`).

The flag is one row in the serve table (`crates/podssh-cli/src/flags/relay.rs:54`), read into `ServeArgs::allow_private` (`crates/podssh-cli/src/relay_serve.rs:40`) and set where the role builds its policy, `relay_serve.rs:141`, and again in the quick tunnel's role, `crates/podssh-cli/src/node_quick_relay.rs:104`. There is no third setting anywhere in that path.

One thing the list has to respect: with `--allow-private`, no family asked and a proxy configured, `Policy::by_name` (`policy.rs:62-64`) hands the name to the host's proxy unresolved, and nothing checks what it turns into.

## Why it matters

The host class that runs its own relay is often the host that must not open its network: a bastion in a DMZ that must reach one appliance, a build box that must reach one package mirror, a test relay on a laptop that must reach one sshd on the loopback. Today the choice is to open all of private space to anyone holding a token, or to leave the role unable to reach the one host it exists for. Neither is a policy an operator can write down.

No figure is attached to this: nobody has measured how often an operator needs exactly one private target, and no count of such deployments exists here. What is measured is only the code path: one bool, two branches.

## Proposed shape

Add `pub allowed: Vec<Target>` to `Policy` and a `pub enum Target { Name(String), Net(IpAddr, u8) }` beside it, parsed once at start: an entry with `/` is an address and a prefix, an entry without is a name, and a prefix that carries host bits is refused rather than widened. A bare address parses as a /32 or /128, so `10.4.0.9` is a range and not a name.

~~~sh
podssh relay serve --listen 0.0.0.0:443 --mint keys:ops.pub \
    --allow-target 10.4.0.9 --allow-target 10.4.1.0/24
~~~

The order of decisions is the whole design. The port test stays first (`policy.rs:104`), because its words are the same for every target. Then, once the name has resolved, if the list is non-empty: a listed name admits its target, and a range must cover **every** address of it, not any one, since the plan dials them in turn. A target the list admits skips the public test; a target it does not keeps that test exactly as it is. An empty list is no list, not "refuse everything", so a role started without `--allow-target` behaves as it does today (`--allow-private` unchanged).

The list belongs to the process, read once. To change it is to restart the role, which ends every token and session.

## Tests

In `policy.rs`'s `mod tests`, beside `port_25_and_a_private_literal_are_refused_as_policy` (`policy.rs:211`):

- `a_listed_range_admits_one_private_target_and_refuses_the_next` — the first `addresses` call returns the address, the second is `Refused::Policy`.
- `a_listed_target_skips_the_public_test_and_an_unlisted_one_does_not` — two private literals, one listed, one not.
- `a_prefix_with_host_bits_is_refused_at_start` — `10.0.0.5/8` is an error naming the entry, never a widened range.
- `an_empty_list_is_no_list` — a policy with no entries refuses a private literal exactly as `Policy::default` does.
- `a_name_entry_is_matched_before_any_resolver` — an entry naming `db.internal` admits it although it resolves to `10.4.0.9`.

Through the role, in `crates/podssh-cli/tests/relay_serve.rs` beside the assertion at `:130`, which already reads both `ALLOW list` and `not a public address` from the client's side: `a_listed_private_target_is_dialed_through_the_role` and `an_unlisted_private_target_is_refused_by_the_allow_list`, both asserting on the client's words.

## Risks

The setting earns its place only for a role that must reach one internal host. With `--allow-private` already on, a list adds nothing — everything is dialable — and the two together should be refused at start rather than silently ordered. A listed name admits whatever it resolves to unless the list resolves and checks the addresses, which is the form proposed here and the one the public test already takes.

The list has no ports: a listed host admits every port but 25. A typo narrows the list to nothing and the role refuses everything it was meant to reach — closed, but with a message about the target rather than the typo, so a bad entry must stop the start, not be skipped.

This does not make a token holder safe on the listed host: the far end's own authentication is still all that stands between the holder and that account. And it is configuration, not a boundary — one list for every token the role mints, with no per-key dimension.

`policy.rs` is 222 lines and `forward.rs` 322, so the 500-line rule (`AGENTS.md` §5, rule 5) has room; if it does not, `Target` moves to its own module beside `policy.rs`. `docs/relay.md` gains the limit where the refusal is described (`docs/relay.md:68`) and in the Targets row of "Limits that users see".

## Effort

S — one enum with a strict parser, two predicates, one branch in `plan`/`addresses`, a flag row, a docs row and the tests; under a day.
````

<a id="134"></a>

## #134: [FR] relay serve: nothing counts a token's bytes across sessions, and no usage survives a restart

Opened 2026-11-04T08:02:05Z by `Nemo-010`. Entries: T-636.

````markdown
## Summary

The relay role caps one session at 64 MiB both ways together (`serve/mod.rs:62`) and brakes each address at 120 requests a minute (`serve/brake.rs`), but it keeps no byte total per token. Nothing counts what a token moves over its life, and nothing is written down, so a restart forgets everything the role ever relayed. A token minted by `/v1/mint` may open any number of `/connect/` sessions within its 72 h life and no sum is checked, so the only lifetime ceiling on one credential is its session count times 64 MiB.

This asks for one small ledger keyed by the token's digest, holding a total and an optional cap per direction, charged once when a session ends, written through a temp file and a rename every couple of seconds, and consulted at the door before the target is dialed.

## What is there today

`forward::pump` moves bytes both ways and adds each payload's length to a single `Arc<AtomicU64>` named `moved` (`serve/forward.rs`, `pump`); the limit task ends the session once `moved` passes `limits.bytes` with `End::Close(1009, "session byte cap")` (`serve/forward.rs:276`). One counter covers both directions, and `Limits::bytes` is documented as "Payload bytes, both ways together" (`serve/mod.rs:50-51`), 64 MiB by default (`serve/mod.rs:62`). There is no in figure and no out figure to read, and a session's total is dropped when the session ends.

The token carries no identity to count against. It is a MAC under a secret of the run, `ephm1.<expiry>.forward.<mac>`, and `Tokens::check` returns a `bool` (`serve/tokens.rs`). `Tokens::random` draws the secret per run, so a restart ends every token the role minted. `forward::connect` checks the token first and answers `403` before the upgrade (`serve/forward.rs:71`); the policy's own refusal comes before the dial (`serve/forward.rs:88`), so a refusal at that point costs no target socket. That is the slot a quota check fits, and it is empty.

No durable state holds usage. `Pairs::open` is the one private file a role reads at start (`serve/reverse/pairs.rs:213`), and `write_private` (`serve/reverse/pairs.rs:411`) is the one atomic writer: a temp file beside, `sync_all`, then a rename, mode 0600. The digest rule a ledger needs is already there too — `digest` is a SHA-256 of the string (`serve/reverse/pairs.rs:430`).

What does count a caller is `brake::Brake`, 120 requests a minute per address (`serve/brake.rs`), and it counts requests, never bytes.

## Why it matters

An operator who runs the role for several people has one lever today: shorten the session cap, or mint tokens by hand and hope. One address may mint 120 tokens a minute, each lives 72 h, and each token may open as many sessions as it likes with 64 MiB in each — that is arithmetic over the two constants the role has, not a measurement. So the difference between a busy tenant and an idle one never shows up anywhere, and the operator cannot answer "how much did this token move" after the fact, because the answer was never computed.

This is not #84. That issue is about a stream cut at the relay's 64 MiB session cap reading as a clean exit; the per-session cap there works as written. This is a lifetime budget across a token's sessions, which no code keeps.

Not measured: no run has counted what one token actually moves against a role, and there is no figure anywhere for what a sensible default quota would be. The 64 MiB session cap and the 120-request brake are the only two numbers the role has, and neither is a lifetime figure.

## Proposed shape

A new module `serve/usage.rs` — `serve/mod.rs` is 307 lines, so this belongs in its own file — holding `Counters { inb, out: u64 }`, `Quota { total, inb, out: u64 }` where 0 means no limit in that field, and `Usage { path: Option<PathBuf>, entries: Mutex<HashMap<[u8; 32], Entry>>, dirty: AtomicU64 }`. `Usage::open` is shaped like `Pairs::open`: a file that does not read stops the role at start, as a pairs file does, while a write that fails is one line on the role's events and never a stop. `Usage::admit(&self, digest: &[u8; 32]) -> Result<(), Vec<u8>>` returns the answer to send, the shape `proven` already has in `serve/mod.rs`. `Usage::record(digest, up, down)` and `Usage::spawn(&Arc<Self>)` with a 2 s tick that rewrites the file only when a counter moved, through `write_private` (`serve/reverse/pairs.rs:411`).

One field, `pub usage: usage::Usage`, in `serve::Config` beside `pub brake` and `pub limits`. One call in `forward::connect`, right after the token check and before the upgrade answer, so a refusal is a plain `403` from `request::refusal` and no target is dialed. `pump` gains `up_bytes` and `down_bytes` beside `moved` and one `record` after its `select!`, so a session is charged once, at its end, and not per frame. `--usage FILE` on `podssh relay serve` names the file, beside the pairs file. Only the caller's own remaining bytes can be said through `docs::relays` and `docs::json`, never another credential's.

The order the ledger decides in, which prose would muddle:

~~~
unknown digest      -> refused; never treated as unlimited
in-bytes at limit   -> 403 "forward: in-bytes quota reached"
out-bytes at limit  -> 403 "forward: out-bytes quota reached"
otherwise           -> admitted; the session is charged when it ends
~~~

## Tests

In `serve/usage.rs`: `a_quota_outlives_a_restart_of_the_role` (a charged total comes back from the file), `each_direction_counts_alone_and_the_total_caps_both` (an in-only charge never trips the out limit), `the_in_limit_is_named_before_the_out_limit` (when both are reached the answer names in-bytes), `a_zero_limit_is_no_limit`, `a_usage_file_that_does_not_read_stops_the_start`, and `a_half_written_file_is_not_a_quota` (the temp file and the rename leave the old file whole).

In `forward.rs`, beside the existing `the_target_and_options_of_a_connect_path_are_read`: `a_token_over_its_quota_is_refused_before_the_upgrade` (the answer is 403 and the stand-in target saw no dial), and `keepalive_frames_are_not_charged` (an empty frame adds nothing), since `pump` sends one every 25 s (`serve/mod.rs:63`).

## Relationship to open issues

#25 asks for "rate limiting and quotas" on any user-facing path, as one line among a dozen robustness asks. This is that line for the one path where the risk is concrete: the relay role, where a minted token is the whole credential and the role's bandwidth is what a stranger spends. The brake already bounds requests per address, so what is left is the accounting a request counter cannot do: bytes, per credential, across sessions, across a restart. It does not touch the fuzzing, interop or circuit-breaker items of the same issue.

## Risks

The ledger is keyed by token digest, and a token is not a lasting identity here: the secret is drawn per run, so a restart ends every token and its entry becomes a counter nobody will present again. The durable half only pays off for a token that can be re-minted to the same digest, which today means keying on the key that `proven` proves rather than on the token string. That decision wants making before the file format is fixed; otherwise a re-minted token is simply a new principal.

Admission is per session, so a session admitted just under its quota runs to its own 64 MiB session cap afterwards. This bounds a credential's lifetime, not a stream's rate, and it does not replace the brake: the brake bounds requests per address, this bounds bytes per token, and a holder of many tokens sits outside both.

It is marginal for `--mint anyone`, where the brake and the session cap already bound a stranger's damage and the gap is only the sum across sessions. A maintainer may reasonably call this a counter rather than a subsystem. The honest cost is a lock and a hash on every `/connect/`, a file rewrite every two seconds while traffic runs, and up to two seconds plus one open session's bytes lost to a crash, because a session is charged only at its end.

## Effort

M — a module of a few hundred lines with its own file format and replay, one field, two counters in `pump`, one flag row and their tests; the atomic writer (`serve/reverse/pairs.rs:411`), the digest rule (`:430`) and the `Result<(), Vec<u8>>` refusal shape all exist to be reused.
````

<a id="135"></a>

## #135: [FR] A per-origin admission gate: 64 sessions that fail together cost 64 dials, and each waits out its own backoff

Opened 2026-11-04T08:02:09Z by `Nemo-010`. Entries: T-637.

````markdown
## Summary

podssh decides every dial on its own. `open()` runs once per session and builds its own attempt loop, so sessions started together against a relay that has just failed make one dial each, wait out one deadline each, and learn nothing from the other 63. What podssh does remember is per host and across runs, and what it does with it is order hosts, not admit attempts. The change is one gate per relay origin, in the process, shared by every session that dials it: while nothing is wrong, admit up to eight attempts at once; after a failure, admit exactly one recovery probe, only after a cooldown, and let the gate open again on any answer that proves the server is alive. A waiting session learns it from one new error line rather than from a silence.

## What is there today

`open()` (`crates/podssh-relay/src/open.rs:200`) is the road every session takes. Its `start` closure (`open.rs:235-240`) calls `attempt` (`open.rs:303`) and `try_host` (`open.rs:325`) under `HOST_DEADLINE` (`open.rs:309-312`). Nothing in that path is shared between two calls: the closure is built per call, so two sessions of the same relay hold no common state at all.

The nearest thing that does coalesce is `failover::MintGate` (`crates/podssh-relay/src/failover.rs:294-303`), which merges concurrent token mints — and it is built per `open()` call (`open.rs:227`), so sixty-four sessions get sixty-four gates and it merges nothing across them.

Across runs, `failures::Records` (`crates/podssh-relay/src/failures.rs`) remembers that a host failed, for 600 s (`failures.rs:33`), and puts that host last. That is an ordering, not an admission: the sixty-four sessions still dial it. `another_host_may_help()` (`open.rs:63-88`) is the predicate that decides whether a failure belongs to the host or to the caller, and it is already the right question for a gate — the same predicate minus `Refused { status: 502 }` (`open.rs:82`), which the target answers, not the relay. `failures::reason()` (`failures.rs:290-307`) is where a cause becomes a phrase, and it already declines to record that 502 (`failures.rs:296-297`).

The key is the origin: `Relay { host, port }` (`crates/podssh-relay/src/relay.rs:83-86`), lowercased, so the upgrade and an enrollment POST share one gate. Nothing measures today how many attempts one wave of sessions costs, and no test opens two sessions against one failing relay.

## Why it matters

An operator who restarts a node, or a client that starts a batch of sessions against a relay that is down, turns one outage into as many dials as sessions, and gets as many different wait times as sessions. Every one of those dials is a fresh chance to be rate-limited, and a relay that answers slowly is asked again by each session as it gives up.

The other half of the cost is what the user sees. A session that waits out a cooldown is right, but only if it says so: today there is no error variant that means "this origin is cooling down, this much is left", so a gate added without one would look like a hang.

Not measured in podssh: the number of attempts a wave costs, the length of a cooldown that helps, and the wait a session tolerates. The constants below are a starting ladder to be tuned, not a result.

## Proposed shape

One new type, one new error variant, and one ordering rule. The ordering is the part prose muddles: a wait must sit outside the attempt's deadline, or a wait that ends by timeout is recorded as a host that timed out and the gate opens itself for ever.

~~~rust
// open.rs, in the `start` closure: acquire before the attempt, never inside it.
let lease = gate(host, port).acquire(HOST_DEADLINE).await?;  // Err -> OpenError::Cooldown
let outcome = attempt(..).await;                             // HOST_DEADLINE applies only here
lease.finish(verdict(&outcome), after);                      // the lease's epoch decides the rest
~~~

A new `crates/podssh-relay/src/gate.rs`, declared in `lib.rs`, holds `pub struct Gate` with a `Mutex<State>` that is never held across an `await`, plus a `watch` channel so waiters re-check instead of sleeping out a stale timer. Per origin: `active`, an `epoch`, `open`, `next`, `healthy_since`, and the current delay. `IN_FLIGHT = 8` while closed, one probe at a time while open, first cooldown 5 s doubling to a 4 h cap with jitter, and a reset only after a minute of health.

Each admission captures the epoch under the lock, so a wave of failures advances the ladder once even though sixty-four sessions each report one. `after` — a server's `Retry-After` — can only lengthen a cooldown that is already set, and can only come from a mint, since `ConnectError::Refused` carries no headers and `token::TokenError::RateLimited { retry_after }` (`crates/podssh-relay/src/token.rs:67`, `:210`) does.

The caller's error is `OpenError::Cooldown { host: String, left: Duration }`, added beside the others at `open.rs:48-58`: `another_host_may_help()` true, one line in `lines()` (`open.rs:89-123`), `after_connection()` false (`open.rs:128-134`), and a phrase in `failures::reason()`. An explicit start by the user resets the gate, with an epoch bump, so a person who asks again is not refused by a machine's last verdict.

## Tests

Named in the repository's sentence style, in `gate.rs`, with `#[tokio::test(start_paused = true)]`:

- `a_wave_of_failures_lets_one_probe_go_and_holds_the_rest` — sixty-four concurrent attempts against one failing origin make one dial, and the other sixty-three return `Cooldown`.
- `a_verdict_of_a_stale_wave_lengthens_the_cooldown_and_never_shortens_it` — an admission with an old epoch can move `next` later, never earlier.
- `a_policy_refusal_closes_the_gate_and_a_502_does_not_open_it` — a `403` admits the next attempt at once; a `502` is recorded as health.
- `a_minute_of_health_resets_the_cooldown_and_a_flap_does_not` — the ladder returns to 5 s only after sustained success.
- `a_lease_dropped_without_a_verdict_frees_its_slot` — a cancellation leaks neither a slot nor an opinion about the origin.

## Relationship to open issues

#25 asks for "a circuit breaker around a failing peer … plus a documented retry/backoff policy", and is open. This is that item narrowed to the case #25 does not name: the breaker is per origin and process-wide, so sessions started together count as one wave, and the recovery probe is admissible once per cooldown rather than once per session. #25's other asks — rate limiting, quotas, connection caps — are not touched here, and neither is the record of what a host did across runs, which already exists.

## Risks

- A cooldown is real latency. A session started a second after a wave waits out the remainder, which can reach hours at the top of the ladder, and a wrong verdict cools an origin that was healthy.
- It is in-process only. Sixty-four processes keep sixty-four gates, nothing survives a restart, and a gate that never sees a failure never cools. Waiters are unbounded.
- Every verdict wakes every waiter, which is the price of holding no per-session timer.
- The exclusion for `Refused { status: 502 }` is a judgement, not a measurement: get it wrong in either direction and one unreachable target either cools the whole origin or hides a real outage.
- The eight, the five seconds and the four hours are unmeasured here. A maintainer who disagrees with them should still be able to take the ordering rule and set their own.
- It does not make a dead relay recover faster than one probe per cooldown, choose between origins, or remember an outage across runs.

## Effort

M — about 140 lines of mechanism plus one error variant and its four call sites; the risk is in the ordering, where a wait placed inside `HOST_DEADLINE` makes the gate open itself, not in the size.
````

<a id="136"></a>

## #136: [FR] node admission: one gate per connection, which a share cannot skip and an allowlist cannot widen

Opened 2026-11-04T08:02:13Z by `Nemo-010`. Entries: T-638, T-226.

````markdown
## Summary

podssh decides who may reach a node by reading a file: `Admit` is a pure function of the operator's key and its ask, and the allowlist or the net's document is read again for every session. Nothing asks whether the device is present now, and one path does not go through the door at all, because a redeemed one-use grant decides in the place of the admission. There is also no way to ask a person, and no record that anybody was let in. This issue proposes one gate on the verdict that every path crosses: a question per identity at a time, an approval that covers the device while it is present and two minutes after, a refusal remembered briefly, and abstain rather than deny when there is nobody to ask.

## What is there today
The admission is a trait object over a key and an ask, with no state of any kind (`crates/podssh-relay/src/e2e/ends.rs:40`):

    pub type Admit = dyn Fn(&PublicKey, &Ask) -> Result<(), String> + Send + Sync;

It is called once per session from `serve_asked` (`crates/podssh-relay/src/e2e/ends.rs:121`), after the channel's handshake and before the target is dialled, so a refusal costs the target no connection. Its refusal is `Refusal::NotAllowed` (`crates/podssh-relay/src/e2e/ends.rs:152`, `crates/podssh-relay/src/e2e/mod.rs:61`), which the operator reads as "this end's key is not in the node's allowlist" (`crates/podssh-relay/src/e2e/mod.rs:71`) and nothing else: the reason stays in the node's own line.

The door is skipped in the same function. The verdict matches on the grant first, and a redeemed grant returns `Ok` without the door ever running (`crates/podssh-relay/src/e2e/ends.rs:139-158`):

    let verdict = match (asked.grant(), &node.redeem) {
        (Some(grant), Some(redeem)) => match redeem(&peer, &ask, grant) {
            Ok(line) => Ok((true, Some(format!("the operator key {peer} came with {line}")))),

Only the fallthrough arm calls `(node.admit)(&peer, &ask)`. So a credential minted for one route reaches the target through a check that never saw the node's door, which is the narrower credential admitting wider than it should.

The doors themselves are built in three places from the same closure: `crates/podssh-cli/src/net/admit.rs:114` (`admit`), `:223` (`doors`), and `crates/podssh-cli/src/channel.rs:315` (`admit_of`), each reading the file per call (`crates/podssh-relay/src/identity/allow.rs:106`). The net's policy is checked by the node in `crates/podssh-cli/src/net/policy.rs:167` (`check`); `crates/podssh-relay/src/serve/policy.rs` is a different thing, what addresses this relay dials, not who may reach a node.

The relay role's token is not narrowed to a target either: a member's mint is checked as `Want::Relay` (`crates/podssh-cli/src/net/mint.rs:103`) and the token is an HMAC over its expiry alone, `ephm1.<expiry>.forward.<mac>` (`crates/podssh-relay/src/serve/tokens.rs:45`), so it reaches every target the role dials rather than what that member may reach.

## Why it matters
For an operator, every admission decision podssh makes today is a file edit that lasts until the next one: a key in `--allow`, or a member's rule in the net's document, is admitted from the moment it is written until somebody removes it. There is no way to admit a device for an hour, no way to see that one was admitted, and no way for a human to be asked at the moment it happens.

The two ways this is too wide are both in the code above: a share's redemption skips the node's door, and a role's token is not scoped to the member's reach. That half is a defect, not a refinement, and it stands whatever one thinks of approvals.

Nothing here is measured. No incidence of a credential outliving its device is recorded, no deployment data exists, and no latency is known for any part of this; this issue adds no figure and every timing below is a proposed constant, not a measurement.

## Proposed shape
A gate that wraps a door rather than replacing it, so that a road which installs it keeps its own answer for everything the gate abstains on:

    enum Answer { Approved, Refused, Abstain }   // Abstain: the door decides
    pub struct Gate { /* one slot per PublicKey, never per name */ }
    pub fn gated(door: Arc<Admit>, gate: Arc<Gate>) -> Arc<Admit>;

The decision order is: a cover, then one question per identity, then the door. An approval covers the device while it is connected and for 120 s after its last socket closes; a refusal stands for 15 s; a question lives 100 s, so a timeout is a refusal while "nobody to ask" is an abstain. Concurrent sockets of one identity share one question rather than queueing, because a second question would be a promise the code cannot keep. Install `gated` at `crates/podssh-cli/src/net/admit.rs:114` and `:223` and at `crates/podssh-cli/src/channel.rs:315`, and put the gate on the verdict in `serve_asked` rather than on `node.admit`, so the grant arm and the allowlist arm cross the same check. The refusal is the existing `Refusal::NotAllowed`; the reason stays in `node.say`.

Presence has to be sampled on a timer rather than inferred from connect and disconnect events: the only event a lone socket fires while present is its own connect, so a cover refreshed on events expires under exactly the device it protects. And the question has to come from somewhere: podssh's own rules leave the node's stdin, and only when it is a terminal. Without a terminal the gate abstains, so in a sandbox it is a rate limit and a record, not an approval.

## Tests
In `crates/podssh-cli/tests/net.rs`, with a door that answers for an allowlist:

- `a_second_session_of_one_key_asks_once_and_a_refusal_stands_for_fifteen_seconds` — two sessions of one key raise one question, and a third inside the refusal window is still refused without asking.
- `a_cover_lasts_while_the_device_is_present_and_two_minutes_after` — the same key is admitted with no question while its socket is up, and still admitted just after it closes, then asked again.
- `a_grant_that_a_share_holds_passes_the_same_gate_as_a_key_of_allow` — a redeemed one-use grant meets the gate and, refused there, reaches no target.

In `crates/podssh-relay/tests/e2e.rs`, beside `a_node_lets_in_only_its_allowlist_and_its_target_sees_no_one_else`:

- `the_node_refuses_before_it_dials_and_the_operator_hears_only_not_allowed` — the target sees no connection, and the refusal carries the allowlist's words and no reason.

## Risks
The cover is a real window: for 120 s after the device disconnects, a copied credential is admitted without a question. That is the trade, and the part to argue.

One live question per process is a denial of approval: a device that asks and never answers holds the slot for 100 s while every other device abstains. A queue would paper over it and cannot be honoured, since the requester's window is shorter than its turn.

Nothing is persisted. A restart forgets every cover and asks again, and there is no audit of who approved what, because the answer carries the outcome and not the approver.

An answer is not attenuated: any connection with a whole-machine grant may admit any device for the whole node. The scope test limits who may answer; it never limits what an answer grants.

It gates another channel's pairing and does not authenticate the admitted device. And where nothing can answer the question, this is a marginal feature — a rate limit with a log line — while the two narrower-credential defects above stay worth building on their own.

## Effort
M: a new gate module of about 150 lines, three install sites, one change to the verdict in `serve_asked`, and tests in two crates.
````

<a id="137"></a>

## #137: [FR] pipe ws-listen: answer a request that is not an upgrade with a page from a directory

Opened 2026-11-04T08:02:18Z by `Nemo-010`. Entries: T-639.

````markdown
## Summary

`podssh pipe ws-listen:PORT` puts a byte stream behind a WebSocket listener, so the listener is the only part a stranger meets. Today every request that is not a WebSocket upgrade gets one answer — `426 Upgrade Required`, with the line "this is a WebSocket: Upgrade: websocket and Connection: Upgrade" as `text/plain` — so a browser that simply opens the address is handed a protocol reminder it cannot act on.

This asks for `--cover DIR`: a request that is not an upgrade is served a file from a directory, `index.html` for the home page and for a directory, and a plain `404` only when even that file is missing. The statuses for a bad request, a wrong method and an `Origin` stay exactly as they are.

## What is there today

`asked` (`crates/podssh-cli/src/pipe/ws_listen.rs:38`) reads the request head with `read_head` (`crates/podssh-cli/src/pipe/http_listen.rs:104`, which bounds the head and the wait) and hands it to `check_upgrade` (`crates/podssh-ws/src/server.rs:41`); a request with no `Upgrade: websocket` is refused at `:50` with `426`, and `refused_away` answers it and closes through `close_after` (`http_listen.rs:200`).

The answer goes through `request::refusal` (`crates/podssh-ws/src/http/request.rs:265`), which always writes a `text/plain` body and a one-line reason. `request::reason` (`:242`) has arms for `400`, `403`, `405`, `407`, `408`, `426`, `431`, `502`, `503`, `504` and `505` and none for `404`, so a `404` from this path would read "404 Error".

The shape of the answer is already one owned value, `Refused { answer: Option<Vec<u8>>, line: String }` (`http_listen.rs:94`), sent once and closed. A page is another `answer`, not a new path through the listener.

One correction to the obvious reading of this idea: `check_upgrade` never looks at the request's path, so any path carrying a good upgrade is accepted. "An unknown path" therefore means only a request that is not an upgrade at all — a browser, a health check, a client that speaks another protocol. There is no path table here to miss, and this adds none.

## Why it matters

A listener that answers a browser with the string "this is a WebSocket" is a poor front for a port the operator has put a name on: the answer means nothing to the person who typed the address, and it is the same answer for every path, so nothing tells a typo from a wrong service. A home page gives that person something readable and gives the operator somewhere to say what the port is for. It also has to be the same page for every unknown path, or the page itself becomes the interesting part.

Nothing here is measured: no count of how often such a port is asked for, no size of a landing page, no timing of a lookup. The only bound that matters to the shape is the read bound already in place (`http_listen.rs:104`), and this change does not touch it.

## Proposed shape

`--cover DIR` as a row beside `keep-listening` (`crates/podssh-cli/src/flags/pipe.rs:40`), `cover: Option<String>` on `PipeArgs` (`crates/podssh-cli/src/pipe/mod.rs:45`), read beside `keep_listening` (`crates/podssh-cli/src/tree.rs:293`), and refused for a pipe with no `ws-listen:` side exactly as `--keep-listening` is (`pipe/mod.rs:69`). Plumbed as `pub cover: Option<Rc<Cover>>` on `Serve` (`crates/podssh-cli/src/pipe/serve.rs:33`) and passed to `ws_listen::client` (`ws_listen.rs:68`).

New: `crates/podssh-cli/src/pipe/cover.rs`, `pub struct Cover { root: PathBuf }` and `pub fn read(&self, target: &str) -> Option<(String, Vec<u8>)>` returning the type and the body, with a size cap refused at start rather than at a client; plus one answer builder beside `request::refusal` (`request.rs:265`) taking a status, a type and a body, because today's writes `text/plain` whatever it is asked.

~~~
not GET or HEAD → the refusal as today: 405, no page
walk the path under the root, refusing ".." and an absolute part
a regular file → that file, 200, typed by its name
else index.html → 200 at the URL that was asked
else no index.html → 404, which needs an arm in reason (request.rs:242)
~~~

## Tests

In `cover.rs`: `a_path_above_the_root_is_never_opened`, and `a_directory_is_served_by_its_index_page_and_not_listed`.

In `crates/podssh-cli/tests/pipe_ws.rs`: `an_unknown_path_on_a_ws_listen_gets_the_cover_page_and_the_first_client_still_upgrades`, `a_post_to_the_cover_gets_its_status_and_no_page`, and `an_upgrade_on_a_covered_listener_still_opens_the_other_side`.

## Risks

The page can swallow a real answer: a client that expects a status and gets HTML is worse off than one that gets a refusal. That is why this belongs on `ws-listen:` and must never reach the relay role, whose `404` is the contract's (`crates/podssh-relay/src/serve/mod.rs:205`), and the manual records a client reading a `404` there as "no renewal" (`docs/relay.md:590`).

A directory served by a network-facing process is a traversal risk if the join is written loosely: canonicalise the result and refuse anything outside the root. And it changes no certificate, no TLS setting and no timing, so a client that asks for one random path learns the same things it would learn from any other.

## Relationship to open issues

#76 built `ws-listen:` and its refusals and is done; this refines the `426` arm of that listener and adds no new listener, no new address kind, and no new status for a request that is already refused. #75's `http-listen:` is deliberately untouched: a proxy's client reads statuses, and a page is not one.

## Effort

S — a resolver, a file reader and one answer builder, under a day; and it is a nice-to-have: it changes no transport, adds no road, and an operator who never publishes the port is unaffected.
````

<a id="138"></a>

## #138: [FR] node: a service's own lines keep their priority in the journal instead of every line at info

Opened 2026-11-04T08:02:22Z by `Nemo-010`. Entries: T-640, T-674.

````markdown
## Summary

A node installed as a service manager unit writes its diagnostics to stderr, and the manager files every line at priority `info`. A reader who asks for warnings and above — the only reader who cares about a refused pairing or an exhausted replay budget — sees nothing the node said. The fix is a second sink rather than a replacement: when the process's own stderr is the manager's socket, each line is also sent as one journald datagram whose `PRIORITY` field is the line's own level. stderr stays the first sink and the first sink is never removed.

## What is there today

podssh writes text and nothing else. The node's lines go through `podssh_ssh::err_line!` to `err_line` in `crates/podssh-ssh/src/line.rs`, which writes to stderr with no level argument, and through `Log` in `crates/podssh-ssh/src/log.rs`, which writes to stderr or, for `-E`, to a file. The level type is there and the filter is there; what is missing is a sink that carries the level.

The tree says out loud that it has none: `crates/podssh-cli/src/flags.rs:295-296` refuses `-y` with the row `row(Some('y'), "syslog", None, FlagKind::Refused, "podssh does not write to syslog", Some("-E LOGFILE"))`. So a unit written by the installer, started with `Restart=always`, hands the manager a stream the manager can only file at `info`.

Nothing binds, nothing listens and nothing new is contacted either way. The gap is only that the priority, which the code already knows, stops at the process boundary.

## Why it matters

The operator's first move on a node that will not pair is `journalctl -p warning -u podssh`. Today that command is empty by construction: everything the node said is at `info`, mixed with everything it said at debug, and the one line that names the cause is indistinguishable from the hundred that describe routine traffic. The consequence is not lost output — the output is all there — but a filtered read that cannot work, which is the only read a busy service's log supports.

Nothing is measured for this proposal: no line counts, no rates, no sizes. The claim is structural, and it rests on the manager's behaviour, which is that a stream is filed at one priority unless the process says otherwise per line.

It also does not fix a diagnostic that never had a level. Any line written straight to stderr, outside the two writers, keeps whatever the manager gives it.

## Proposed shape

One new module, `crates/podssh-ssh/src/journal.rs`, with a probe, an installer, a send, and one level mapping. Installed by one call from `main` before the run starts, so no thread races the installation; there is no flag, no setting, no daemon and no listener.

The probe is two facts compared: the manager exports `<st_dev>:<st_ino>` of the socket behind stderr, and the process takes the same pair from its own descriptor 2. If the variable is absent, or the pair does not match, the process's stderr is a pipe or a file and the module installs nothing. The variable alone would lie in a child that inherited it, which is exactly the case the comparison exists for. On a non-Linux target the probe returns nothing and the module is a stub.

The datagram is the manager's native protocol: one entry per send, on its unix socket, from a socket that binds nothing.

~~~text
PRIORITY=4\nSYSLOG_IDENTIFIER=podssh\nMESSAGE=meter unreachable\n
~~~

The priority comes from the line's level — fatal 2, error 3, quiet and info 6, verbose and the debug levels 7 — and `PRIORITY` and the tag go first, `MESSAGE` last. A value holding a newline is written in the length-prefixed form rather than split into two entries. A field name is upper-cased with punctuation folded to `_`, and a name that is empty, starts with a digit, or matches `MESSAGE`, `PRIORITY` or `SYSLOG_IDENTIFIER` is dropped; the field is lost, never the entry.

Two writers gain a level and call the journal after their own stderr write: `err_line` keeps its signature and becomes a call to a new `err_line_at`, and `Log`'s `write` becomes `write_at`. At the quiet level the existing filter never reaches the sink, so nothing is sent.

A refused datagram is dropped and reported to nobody. It must not become a capability fault: that exit code is in the unit's `RestartPreventExitStatus` list, so a journal that went away would stop the node for good instead of degrading it.

## Tests

In `journal.rs`:

- `priority_of_each_level_follows_the_journal` — each level maps to the number it should.
- `a_stream_that_does_not_match_stderr_is_not_the_journal` — a stale variable installs nothing.
- `a_field_that_the_journal_refuses_is_dropped` — `syslog_identifier` and `1x` do not become fields.
- `the_priority_comes_first_and_the_message_last` — the datagram's first and last fields are fixed.
- `a_message_with_a_line_break_is_a_binary_field` — the entry does not split in two.

And one in `line.rs`: `a_line_reaches_both_stderr_and_the_journal` — the same text arrives on both, and neither is lost when the other fails, with `a_line_with_no_journal_reaches_stderr_alone` as the control. An integration test binds a `UnixDatagram` in a temporary directory, hands `probe_at` its `<st_dev>:<st_ino>`, and reads the datagram back.

## Relationship to open issues

No open issue owns what the node writes. `#18`'s list closes with a service-lifecycle item for `serve` and `node`, and the mention of service managers elsewhere in the tree is about cgroup and transient-scope detachment — process supervision, not diagnostics. This issue is the logging half of running as a unit, and it stands on its own: it changes nothing about how the unit is installed or restarted.

The `-y` refusal at `crates/podssh-cli/src/flags.rs:295-296` needs a word either way. This native protocol is not syslog — no facility, no `/dev/log`, no UDP — so the row's text stays true, but a user who reads it will not know that priorities reach the journal.

## Risks

The probe is one variable. A container that mounts the socket without exporting it, or a user-scoped journal on another path, stays on stderr and gets no priorities, silently.

There is no queue, no rate limit and no acknowledgement. A burst the journal drops looks exactly like a burst that was stored, and the process cannot tell the two apart. A synchronous send per line also puts the write on the caller's path; nothing here bounds it.

Five of the eight priorities are reachable, and the mapping is coarse: `Quiet` and `Info` share a number. Nothing is measured, so the cost per line is unknown.

Field names collide when keys differ only in punctuation, and the last one written wins. That is the price of sanitising, and it is acceptable only because podssh has no structured fields today; a second caller with its own keys would need an order.

## Effort

M — one module plus a level argument threaded through two writers and one call in `main`, and tests that need a real unix datagram endpoint; the encoding and the name rules are the fiddly part.
````

<a id="139"></a>

## #139: [FR] doctor: a nat line that answers whether this host's UDP mapping survives a change of destination

Opened 2026-11-04T08:02:27Z by `Nemo-010`. Entries: T-641.

````markdown
## Summary

`podssh doctor` reports whether a UDP socket binds (`bind UDP`), whether a QUIC packet came back from the quick tunnel's edge (`UDP out`), and whether a quic address discovery round trip returned from the iroh home relay (`iroh UDP out`). None of them says what the NAT in front of this host does with the mapping, which is the one fact that decides whether a peer can reach this host without a relay. This adds a fourth line, `nat`, to doctor's `egress` section: one UDP socket, a bare Binding Request to two destinations, a comparison of the mapped address each reports, and one of four words out — cone, symmetric, no NAT, or unknown. Nothing in the run fails when the answer is bad, because a symmetric NAT is a host podssh still works on, through the relay. Two hosts answering differently is the whole signal; one answer, or none, is honestly unknown.

## What is there today

The `egress` section is opened at `crates/podssh-cli/src/doctor/mod.rs:194`, and its connecting part is `check_network` (`crates/podssh-cli/src/doctor/net.rs:164`), which asks the proxy what it lets through, makes one reference TLS handshake, and resolves names. No line there sends a datagram anywhere.

The two lines that come closest are `udp_out` in `crates/podssh-cli/src/doctor/quick.rs:55` (`UDP out`) and `udp_out` in `crates/podssh-cli/src/doctor/iroh.rs:34` (`iroh UDP out`). Both answer "did a datagram come back", from one destination each: the packet-level probe is a QUIC packet of a reserved version (`crates/podssh-relay/src/quick/probe.rs`), which a server of QUIC answers in one round trip, and the iroh line comes from the endpoint's own network report. Neither compares two answers, and `crates/podssh-core/src` holds only `chat`, `irc` and the crate root, so nothing in the tree speaks the protocol that comparison needs.

`crates/podssh-cli/src/doctor/iroh.rs:20` is the shape the new line should be judged by: `udp` prints `bind UDP`, and a refused bind is `report.ok("bind UDP", ...)` at line 23, because doctor's rule is that a condition podssh is built for is a fact, and `FAIL` is kept for what stops a road from working here (`crates/podssh-cli/src/doctor/mod.rs:6-10`).

The name has to fit the column the report prints, `let _ = writeln!(self.out, "  {label:<4}  {name:<14} {detail}");` (`crates/podssh-cli/src/doctor/mod.rs:318`). `nat` is three characters.

## Why it matters

An operator whose direct path fails has one question doctor cannot answer: was it UDP being closed, or a NAT that hands out a different mapping per destination? Today both look the same, and the second one is a host where hole punching will not work however the rest is arranged. The line turns that into a fact an operator can read in one pass.

Its limits are worth stating in the issue because they bound the value. It is a heuristic: varying address and port together cannot separate a mapping that depends on the address alone from one that depends on both. A CGNAT pool that hands out a different egress per flow reads as symmetric while it behaves as a cone. A server that is down and a path that drops UDP are the same answer, unknown.

Nothing about the mapping has been measured for this proposal, and no number is offered: the probe records no round-trip time, no loss and no rate. What is known is that the one host the project has measured refuses UDP outright (`docs/target-environment.md:23`), so there the line would read unknown forever.

## Proposed shape

A new file, `crates/podssh-cli/src/doctor/nat.rs`, with `pub(super) async fn check(report: &mut Report<'_>)`, called as the first statement of `check_network` (`crates/podssh-cli/src/doctor/net.rs:164`). That places the line in `egress` without a new `Kind` (`crates/podssh-cli/src/doctor/sections.rs:44`), without a new section title (`sections.rs:68`), and without a change to `kinds()` (`sections.rs:99`).

The order of decisions, which is the part a reimplementation gets wrong:

~~~text
bind one UDP socket on port 0, and keep it for every destination
ask the destinations one at a time on that one socket, one transaction id, 3 tries of 1 s
  an answer counts only if it came from the address that was asked
fewer than two answers      -> unknown, naming the one that was silent
this host's own egress      -> ok, "no NAT"
two answers that differ     -> ok, "symmetric"
two answers that are equal  -> ok, "cone"
~~~

One socket for both questions is the trick: the same local port leaves for both destinations, so the two answers differ only in the mapping each made. Asking in parallel breaks that, and testing `none` after `symmetric` calls every public host symmetric.

Verdicts go through `report.ok` and `report.unknown` (`crates/podssh-cli/src/doctor/mod.rs:334-344`), so the line reaches `--json` with no work (`mod.rs:295-323`). Offline, one more `report.unknown` beside the others at `crates/podssh-cli/src/doctor/mod.rs:200-216`, since `check_network` never runs there and `crates/podssh-cli/tests/doctor.rs:117` counts that run's unknowns.

The destinations are a setting, `PODSSH_STUN=HOST:PORT,...`, in the shape of `PODSSH_IROH_RELAY` (`crates/podssh-iroh/src/relays.rs:25`), defaulting to two public servers, with the flag row beside `DOCTOR_FLAGS` (`crates/podssh-cli/src/flags/relay.rs:100`) and the variable added to the ones the doctor tests neutralise (`crates/podssh-cli/tests/doctor_jobs.rs:33`).

The file binds a UDP socket, so it must be named in both pattern lists of `scripts/repo_listeners.py` (the `UdpSocket` list at line 64 and the `bind(` list at line 86), or `scripts/check-repo.py:282` fails the tree. A note const belongs beside the others in `crates/podssh-cli/src/man/notes_doctor.rs`, registered in `crates/podssh-cli/src/man/notes.rs`.

## Tests

Beside a stand-in server on the loopback, in `crates/podssh-cli/tests/doctor_nat.rs`:

- `two_destinations_that_see_one_address_are_a_cone` — the line says cone and the run exits 0.
- `two_destinations_that_see_two_ports_are_symmetric` — the line says symmetric and exits 0.
- `a_host_that_answers_nothing_is_unknown_and_never_fails` — the line is unknown, the exit is 0.
- `an_answer_with_no_mapped_address_leaves_the_verdict_unknown` — an empty success answer is not a verdict.

In `nat.rs` itself, with no socket:

- `a_response_of_another_transaction_is_not_a_mapping` — a wrong transaction id is refused.
- `an_answer_from_another_address_is_skipped` — a stranger's datagram does not become an answer.

And `offline_the_network_is_not_attempted_and_never_reported_ok` (`crates/podssh-cli/tests/doctor.rs:117`) gains the count of the new unknown.

## Relationship to open issues

`#70` fixed the half doctor could measure cheaply: a datagram that came back, rather than a socket that bound, and its amendment names a Binding Request to a resolver as one cheap answered probe. This issue asks the question that amendment does not: not whether a datagram leaves, but whether the mapping it leaves by changes with the destination. `#74` separates a name allowlist from an address allowlist; a NAT verdict is a third axis and does not answer it. `#72` wants a probe to choose the direct road; a verdict is one input such a selection could use, not a selection by itself. `#18`'s transport list ends with a hole-punching fallback; this adds no road, only the measurement.

## Risks

It reaches two hosts podssh does not own, which is the shape this project has declined to add unasked. The setting, not a silent default, has to be the deliberate step, and the line should name which server answered.

The verdict is marginal for the roads that exist today. Cone versus symmetric changes none of the outbound QUIC roads: each opens UDP to one server, which a symmetric NAT carries as well as a cone. It matters only where a peer must reach this host, which is the direct-path research and not a shipped road. If podssh never has such a peer, this line buys nothing that "a datagram came back" does not already say, and a build with the iroh feature already reports that answer.

Cost is one UDP socket, two or three small datagrams, up to a few seconds of a diagnostic run, no credential, no listener, no state, and one new file the listener scan must learn. It solves nothing when UDP is refused: the answer there is unknown, forever, which is the one measured host.

## Effort

M — a new file of about 150 lines with the message encoding, the comparison and the socket, plus a setting, a doctor note and the tests, and no change to any type doctor already has.
````

<a id="140"></a>

## #140: [FR] ECH: take the config list from a HTTPS record on the resolver road, and keep it per name

Opened 2026-11-04T08:02:31Z by `Nemo-010`. Entries: T-642.

````markdown
## Summary

A podssh handshake puts the destination's name in the clear, so a name allowlist or an inspecting middlebox reads it before a byte of the session moves. Encrypted Client Hello hides it, and the list it needs is published in the destination's own `HTTPS` DNS record, which the resolver road podssh already has could ask for. Today nothing in the tree can read that record: the parser picks one record type per call and `HTTPS` is never it. This proposes one new module in `crates/podssh-ws` — a per-name cache kept by the record's TTL, a per-name TLS configuration, and a single retry after a refusal — with a plain hello whenever the list cannot be had.

## What is there today

`crates/podssh-ws/src/resolve.rs:47` describes a resolver of DNS over HTTPS as an IP literal with a name, a JSON path and a wire path, and `resolve.rs:66` lists six of them for the road to walk. `resolve.rs:197`'s `doh_lookup_with` walks that list under the caller's deadline and stops at the first resolver that answers.

What an answer may contain is fixed to addresses. `resolve.rs:246`'s `parse_answer` chooses one type per call — `let want: u64 = if kind == "AAAA" { 28 } else { 1 };` — and filters the JSON answer's `data` to that type. An `HTTPS` record is type 65, and the config list is a service parameter inside it, so no parser on this road can see one. With no list obtainable, no greeting can be set, and the handshake carries the name the resolver gave.

The pieces that would carry it are all present: the wire form of the query, the per-resolver deadline walk, and the cache of what the resolvers answered for a name. What is missing is one record type, one cache keyed by name, and one place in the handshake that accepts a per-name configuration.

## Why it matters

podssh's own record already measures the case this is for: `#74` asks for a doctor line that separates a name allowlist from an address allowlist, and `#99` asks that fourteen reset TLS attempts be reported as one fact. Both are about an egress that reads the destination name out of the handshake. ECH is the standard answer to that: the name reaches the server encrypted, and the client trusts the list the destination publishes in its own DNS record. It changes neither measurement, and it hides the name only.

It hides the name and nothing else. The address, the timing and the sizes stay visible; a middlebox that blocks rather than reads is unaffected; an interceptor that answers DNS over HTTPS defeats it outright, and the fallback is the plain name again. A destination that publishes no `HTTPS` record degrades silently, with no way for the user to tell why. Nothing here has been measured: no handshake cost, no refusal rate, no share of destinations that publish the record. Those numbers should come from the implementation, not from this issue.

## Proposed shape

One new file, `crates/podssh-ws/src/ech.rs`, declared from the crate root, holding a `Cache` with two maps: the per-name answer, and the names that have been cooled off. The answer is either a list with an expiry or a recorded reason with an expiry, and the clock is a field so tests do not sleep.

The order of decisions is the load-bearing part:

~~~text
name disabled and the cooldown has not expired -> no list, and the resolver is not asked
a fresh cached answer                           -> the list, or the reason it was cached
otherwise ask the resolver once, outside the lock, then store
on a refusal from the server:
  retry configs came back -> they replace the list and the cooldown is cleared; one retry
  none, and fallback is on -> a plain hello, and the name is cooled off for 5 minutes; one retry
  none, and fallback is off -> the handshake failure is reported
~~~

A fresh answer lasts for the record's TTL, floored at 30 s and defaulting to 300 s when the record gives none; a miss is remembered for 30 s, so a dead resolver is asked once and not once per connection. The cooldown is 5 minutes, after which the name is asked again — a list published later is picked up without a restart.

The fetch reuses `doh_lookup_with`'s walk over `DOH_RESOLVERS`, with a new `parse_https(body) -> Result<Option<(Vec<u8>, Duration)>, String>` beside `parse_answer` (`crates/podssh-ws/src/resolve.rs:246`), which returns the list and the record's TTL. The question must ride the resolver query that the name already causes — one answer, two record types — rather than open a second pre-session connection.

The retry is a marker returned from the cache, not a loop inside the TLS code: the loop that opens the session tries the same destination once more, on the first attempt only. No flag is added; ECH is attempted and a failure falls back. No error variant is added either — a name with no list is the crate's configuration error, and a retried handshake that fails again is its handshake error.

## Tests

In `crates/podssh-ws/src/ech.rs`, with the clock injected:

- `a_list_is_kept_for_the_records_ttl` — a second lookup inside the TTL asks the resolver nothing.
- `a_ttl_shorter_than_thirty_seconds_is_raised_to_it` — a 5 s record is served for 30 s.
- `a_failed_lookup_is_asked_once_and_then_remembered` — two cold lookups make one query.
- `an_answer_without_an_ech_parameter_is_no_config_not_an_error` — `None`, cached as a miss.
- `a_refused_name_is_left_alone_for_five_minutes` — a second handshake sends no list.
- `a_retry_config_from_the_server_clears_the_cooldown` — the new list is served at once.

For the parser, `parse_https`: `a_service_parameter_without_wire_bytes_is_none` — an empty parameter is no list; `a_truncated_answer_is_an_error_not_an_empty_list` — a short body says why.

## Relationship to open issues

`#74` and `#99` both measure what an allowlist does to a name. Neither owns the change that makes the name unreadable, and this issue does not answer either of them; it is useful only when they have said that a name allowlist is what the host has. `#56` wants a road that assumes less about TLS; ECH assumes more, so the two are orthogonal and neither should block the other.

## Risks

There is no single-flight: the fetch happens outside the lock, so N simultaneous cold connections for one name make N queries where one would do. A run that opens sessions in parallel should coalesce them, and this issue does not say how.

A per-name configuration cannot be the one configuration the crate otherwise reuses, so names that use ECH give up TLS resumption. That is a real cost on every new connection to such a name, and it is not measured here.

The cooldown map is never pruned and is keyed by a name the peer chooses: small, unbounded, and reset by nothing but the process exiting. Nothing is persisted, so a restart pays the lookup again.

The main risk is that it reads as protection it is not. It is defeated by a resolver that answers for the name, by a network that blocks DNS over HTTPS into a silent fallback, and by any destination that publishes no record. If the threat model is a middlebox that blocks rather than reads, this buys nothing at all.

## Effort

M — one new module with the cache and the cooldown, one parser beside the existing resolver code, a per-name configuration at the handshake, and one retry in the loop that opens a session, with tests that inject the clock.
````

<a id="141"></a>

## #141: [FR] Protocol version negotiation: the control hello's version is parsed and dropped, and a plain proof answers a net offer in silence

Opened 2026-11-04T08:02:35Z by `Nemo-010`. Entries: T-643, T-429.

````markdown
## Summary

podssh states a protocol version in two places and compares neither with the peer's. On the reverse road the node parses the relay's `hello`, keeps its `version` field, and then reads only the two limits out of it, so the number is dropped; podssh's own relay and podssh's own node agree on `1` because both are the literal `1` in this tree, not because anything checked. On the end-to-end channel an operator that holds the net's document says so in its first Noise message and then accepts a plain proof in reply: the session opens without the document and no word is said. This asks for one rule in both places: judge the peer's stated version against the small set this build can read, refuse a mismatch in one sentence naming both sides, and treat a net offer answered plainly as no agreement rather than as a fallback.

## What is there today

`Hello` (`crates/podssh-relay/src/reverse/control.rs:61-72`) models the relay's `hello` as three optional fields and a catch-all. The version is `pub version: Option<i64>` at `:63`, beside `max_sessions` and `max_frame_bytes`, and `extra` at `:72` keeps every field podssh does not model, so an added field cannot make the parse fail.

`NodeLimits::apply` (`control.rs:91-101`) then reads `hello.max_sessions` and `hello.max_frame_bytes`, ignores a zero, clamps the frame size, and never touches `hello.version`. Its only call site is `crates/podssh-relay/src/reverse/serve.rs:160`, the loop's `Hello` arm, so the version is read once per socket and dropped there.

The other end of the same field is `hello()` (`crates/podssh-relay/src/serve/reverse/mod.rs:237-239`), which sends a fixed `"version": 1`. Nothing compares the two numbers, and the comment on `Hello` records only that one such frame was seen (`control.rs:55-57`).

The refusal machinery already exists and already runs on this path. `ConnectError::Refused { status, body }` (`crates/podssh-ws/src/client.rs:119-122`) carries a relay's sentence to the user with its status; `request::refusal(status, words, headers)` (`crates/podssh-ws/src/http/request.rs:265`) writes that body on one line, cut at 200 characters; and `crates/podssh-relay/tests/relay_serve_contract.rs:68` already asserts `426` from the node's path for a request that is no upgrade.

On the end-to-end channel the same shape is absent. The first byte of a proof names its form, one of four `u8` constants at `crates/podssh-relay/src/e2e/handshake.rs:26-42`: `PROOF_VERSION`, `ROUTED_PROOF`, `NET_PROOF`, `GRANT_PROOF`. An operator that holds the net's document puts `net::OFFER` in its first Noise message — in the clear — and passes `docs.is_some()` as `proof_of`'s `net_ok`. `proof_of` then accepts `PROOF_VERSION` whenever the length matches, whatever `net_ok` said, and `initiate_with` maps the pair `(Some(docs), None)` to `net: None` with no error. The offer is made, the plain answer is accepted, and the pair runs without the document.

## Why it matters

A pair that loses the net's document does not lose the session. It opens, carries the user's work, and says nothing, so neither end can tell a session under the document from one outside it, and no log line, exit code or `podssh status` field distinguishes them.

On the reverse road the failure is harder to read. A node and a relay that disagree on the dialect get as far as the first frame one of them does not parse, and the arm that drops an unreadable inbound frame (`Ok(NodeInbound::Unknown) | Err(_) => {}` in `crates/podssh-relay/src/reverse/serve.rs`) leaves a session that stalls with no line and no close code. A durable disagreement is then retried for as long as the node runs, because nothing in the exchange can say that this one will never work.

Not measured: nothing in the tree measures how often a peer is of another dialect, and no test drives a mismatch end to end, so I have no number for what this costs. All that is recorded is the frame itself at `control.rs:55-57`.

## Proposed shape

Judge the version where the pair is already known, and make the answer a sentence. In `crates/podssh-relay/src/serve/reverse/mod.rs::request`, after `found` and before `node::join`/`operator::join`, so that an unauthenticated peer learns nothing:

~~~rust
let stated = head.header("x-podssh-proto").and_then(|v| v.parse::<i64>().ok());
if let Err(skew) = control::accept(stated) {
    return answer(&mut stream, request::refusal(426, &skew.sentence(), &[("X-Podssh-Proto", "1")])).await;
}
~~~

`control.rs` gains `PROTO` and `PROTO_MIN`, both 1, and `Skew { lo, hi, asked }` with `sentence()`, which names the range this build speaks, quotes the peer's value verbatim, and says which side upgrades. An absent header is the oldest dialect, never a version zero: the relay in the wild sends `version: 1` and states nothing else, and a floor of 2 would refuse it.

The dialer needs the header, and `build_request` (`crates/podssh-ws/src/handshake.rs:37`) writes a fixed set of headers, so this is one more argument there or one field on `WsClientConfig`; the operator's socket (`crates/podssh-relay/src/reverse/operator.rs`) uses the same config and gets it for free.

The node compares the relay's `hello.version` at `reverse/serve.rs:160`, and this is where the plan needs care. `after_close` returns `Next::Exit(&'static str)` (`crates/podssh-relay/src/reverse/node.rs:118-127`), and the run loop's arm at `node.rs:253` turns every `Next::Exit` but `"stopped"` back into `Next::Reconnect`, so a new word there would reconnect for ever; the sentence, being formatted at run time, cannot ride a `&'static str` either. Handle the skew in that arm instead and return `Exit::Unusable(skew.sentence())`, whose doc already reads "A reconnection would repeat it" (`node.rs:102-105`).

On the end-to-end channel, one condition in `initiate_with` after `proof_of`: an end that sent `net::OFFER` and got a proof with no net part fails with `Error::Handshake`, the variant `proof_of` already returns for a form this build does not read.

## Tests

- `control.rs`: `a_hello_of_a_dialect_this_node_cannot_read_names_both_sides` — the sentence contains `PROTO_MIN`, `PROTO` and the peer's own number.
- `control.rs`: `a_hello_with_no_version_is_the_oldest_dialect` — an absent field is accepted as 1, not refused.
- `crates/podssh-relay/tests/relay_serve_contract.rs`: `a_node_of_a_dialect_this_role_cannot_read_gets_426_and_a_sentence` — status is `426` and both numbers are in the body.
- `crates/podssh-relay/src/reverse/node.rs`: `a_relay_of_a_dialect_this_node_cannot_read_ends_it_as_unusable` — the run loop returns `Exit::Unusable` and does not reconnect.
- the end-to-end tests under `crates/podssh-relay/tests/`: `a_net_offer_answered_by_a_plain_proof_is_no_agreement` — `initiate` returns `Error::Handshake` and no channel is built.

## Risks

- Two dialects on the acceptor would live for ever, since version 1 would have to become a whole second codec. Keeping `PROTO_MIN == PROTO` means the check refuses nothing until the first real bump; the machinery is inert until then, and that is the point.
- The refusal has to stay after the pair lookup. Before it, an anonymous probe learns the range — convenient for a doctor, and a fact this repository's relay does not otherwise publish.
- Making `Next::Exit` carry a sentence is a wider change than this needs; the cost of not doing it is the one extra arm at `node.rs:253`.
- The end-to-end half does not authenticate the offer, which travels in clear, so a middle that rewrites both ends consistently still wins. It closes the silent fallback, not the middle.
- It does not version the pair API or the framing between frames, does not define what a version means, and does not make an old peer upgrade itself.

## Effort

M — two comparisons and one sentence, but the reverse road's refusal has to be carried through `Next`, `Exit` and the run loop without adding a second dialect, and the fixed header set in `build_request` is shared by every dialer.
````

<a id="142"></a>

## #142: [FR] relay serve: decide on the first bytes of the listener, so an SSH client can share the port

Opened 2026-11-04T08:02:39Z by `Nemo-010`. Entries: T-644, T-326.

````markdown
## Summary

The role's listener gives every accepted socket to the TLS acceptor and nothing else. A client that opens with `SSH-2.0-…` is not speaking TLS, so the acceptor fails at its first record, the task returns, and the socket closes with nothing said: `ssh -p N host` against a running role reaches nothing, whatever port it was given.

This asks for one decision before the acceptor and one optional flag. `--sshd ADDR:PORT` names a local sshd; four peeked bytes reading `SSH-` send the connection there and then, and every other first byte, including silence, keeps today's TLS path with byte 0 still on the socket.

The peek takes no bytes, so nothing is replayed, and the branch exists only when the operator names an address.

## What is there today

`serve_until_stopped` (`crates/podssh-cli/src/relay_serve.rs:224`) accepts and spawns (`:263`), and the spawned task's only branch is `tokio::time::timeout(HANDSHAKE_WAIT, acceptor.accept(tcp))` (`:264`), under a 30 s `HANDSHAKE_WAIT` (`:29`). Everything a connection can become is decided after the handshake, by the SNI (`:271`) or by the ALPN (`:267`).

podssh already makes this kind of decision twice elsewhere. `podssh exit --listen` reads one byte and tells SOCKS from CONNECT on it (`crates/podssh-cli/src/exit/listen.rs:110`), and it has to replay that byte to the reader it chose (`:165`) because it took it. `podssh node`'s check of a standard sshd peeks instead and takes nothing (`crates/podssh-relay/src/reverse/sshd.rs:4`), looking again every 20 ms (`:19`), which is the idiom this wants.

The relay role's flags have no row for a local sshd (`crates/podssh-cli/src/flags/relay.rs`), and `ServeArgs` (`relay_serve.rs:35`) has no field for one. The word itself is the node's already (`crates/podssh-cli/src/flags/node.rs:126`), where it marks a TARGET as a standard sshd and takes no value.

## Why it matters

An operator whose host can open one port can then serve the relay and a shell on it. That matters where 443 is the only port an environment grants in both directions — the case the rest of podssh is built for — and where a second listener is not available.

The cost is not measured here. Nothing in this tree measures what a peek adds (it is a local read, not a round trip) or what a client that says nothing costs the role; the deadline proposed below is chosen against `HANDSHAKE_WAIT` (`:29`), not measured against a real client.

## Proposed shape

One row beside `listen` (`crates/podssh-cli/src/flags/relay.rs:40`), `--sshd ADDR:PORT`, and a field on `ServeArgs` (`relay_serve.rs:35`) resolved to a `SocketAddr` in `prepare`, refused with `Refusal::usage`. One new module, `crates/podssh-cli/src/relay_serve/first.rs`, with `pub(crate) enum First { Tls, Ssh }` and `pub(crate) async fn decide(tcp: &TcpStream) -> First`; `relay_serve.rs` is 331 lines, so this does not go inside it.

~~~
peek, at most 4 bytes and at most FIRST_WAIT: "SSH-" → Ssh; any other byte, a timeout, or EOF → Tls
Ssh: connect the named sshd, then copy_bidirectional, and never touch the acceptor
Tls: today's path, with byte 0 still in the socket because a peek consumed nothing
~~~

The SSH branch should not go through `Policy::plan` (`crates/podssh-relay/src/serve/policy.rs:50`): that policy is for the relay's targets and refuses a loopback address with `Refused::Policy` (`:107`), and the point of `--sshd` is a service on this very host.

## Tests

In `first.rs`: `four_bytes_of_an_ssh_banner_decide_at_once` (the four bytes `SSH-` are `Ssh`), and `a_client_hello_is_tls_at_its_first_byte` (0x16 is `Tls`, and the peeked bytes are still there to be read).

In `crates/podssh-cli/tests/relay_serve.rs`: `an_ssh_client_on_the_role_listener_reaches_the_sshd_that_was_named`, `a_client_hello_on_the_same_listener_still_upgrades_as_before`, and, with no `--sshd`, `a_role_with_no_sshd_refuses_an_ssh_client_and_serves_tls_as_before`.

## Risks

This publishes a shell on the port that carries the relay, to anyone who can reach it, and the only authentication is the sshd's own. It is off unless the operator names an address, and the start line should say so in words. There is no allowlist, no rate limit and no ban in front of it: password guessing reaches the real sshd exactly as it would on 22.

It also leaves the port's own identity alone. A client that opens with a ClientHello still gets the role's certificate and its ALPN, exactly as it does today, so the flag adds a second way in rather than a different front. And a client that waits for the server's banner before sending its own is never routed: it is closed at the deadline, because this side may only peek, never speak for the sshd.

## Relationship to open issues

#61 measured an SSH hop on 443 from the client side and asks for the dialling form; this is the serving side, and the two meet when a role on 443 is the hop. #75 and #76 built listeners in `pipe`, each deciding a first protocol of its own, but neither is the role's listener.

## Effort

M — the peek and the branch are under a day; the harness sshd and the two end-to-end tests are the rest, and they are what makes the claim true.
````

<a id="143"></a>

## #143: [FR] ws-listen: has no way to answer a keyless upgrade, so a WebTunnel-shaped client cannot reach it

Opened 2026-11-04T08:02:43Z by `Nemo-010`. Entries: T-645.

````markdown
## Summary

`ws-listen:` accepts one kind of client: a full RFC 6455 upgrade, which must carry `Sec-WebSocket-Version: 13` and a 16-byte `Sec-WebSocket-Key`, and is then served framed. A client that sends a WebTunnel-shaped request — `GET` with `Upgrade: websocket` and `Connection: upgrade` and nothing else — is answered `426`, because the key and the version are both required (`crates/podssh-ws/src/server.rs:52`). That request is exactly the one podssh itself puts on the wire as a WebTunnel client (`crates/podssh-ws/src/webtunnel.rs:129`), so podssh can speak this shape and cannot answer it. The change is to make the presence of `Sec-WebSocket-Key` the branch point: with it, the framed session as today; without it, the same `101 Switching Protocols` with no `Sec-WebSocket-Accept`, and a raw two-way byte pipe. It is one flag on the server side, off by default.

## What is there today

`check_upgrade` runs its checks in a fixed order: method `405`, HTTP/1.1 with a `Host` `400`, the two upgrade tokens `426`, then the version `426`, then the key `400`, then `Origin` `403`. The version refusal is at `crates/podssh-ws/src/server.rs:52` and the key decode at `:55-58`; a request with no key at all decodes to zero bytes and is refused at `:59`. So a keyless request never reaches the `Origin` check and never sees a `101`.

The listening side calls it once per client, in `asked()` (`crates/podssh-cli/src/pipe/ws_listen.rs:38`), which returns the key and the bytes past the head. `answered()` (`:58`) writes `podssh_ws::server::switching(&key)` and hands the ends to a server-role session, so the `101` and the framing are one path. The far side is opened between the two, in the body of `client()` (`:68`) and `first()` (`:104`), so a dial failure is already a `502` before any `101` is written.

The pieces this needs already exist. The head read is `read_head` with a 16 KiB ceiling and a 30 s wait (`crates/podssh-ws/src/http/request.rs:12`), the leftover bytes come back beside the head, and `Refused { status, why, headers }` (`crates/podssh-ws/src/server.rs:19`) carries every refusal's status and words. `tcp-listen:` already carries a raw stream (`crates/podssh-cli/src/pipe/serve.rs:47`, `Front::Plain`).

## Why it matters

An operator who wants a WebSocket-fronted entry point has to have a client that speaks frames. The request podssh sends as a WebTunnel client today carries no key and no version, and podssh's own `ws-listen:` refuses it, so the two halves of podssh cannot meet: `podssh pipe ws-listen:8080 tcp:127.0.0.1:22` reached by `webtunnel:`'s client shape gets `426` and stops. Without the mode, a WebSocket-aware front end (a platform's proxy, a tunnel provider) can carry the connection only as far as a framed client can be built for it.

Nothing here is measured. No throughput, session count or latency is recorded for a raw pipe against a framed one, and this issue adds none: what a raw pipe costs in keepalive and idle detection is described below, not quantified.

## Proposed shape

Add a two-arm enum and one entry point beside `check_upgrade`, which keeps its signature and stays the framed arm, because the relay's forward road (`crates/podssh-relay/src/serve/forward.rs:75`) and both reverse roads (`serve/reverse/node.rs:38`, `serve/reverse/operator.rs:43`) call it and their contract is framed.

~~~rust
pub enum Upgrade { Frames(String), Raw }

pub fn check_upgrade_or_raw(head: &Request) -> Result<Upgrade, Refused> {
    // 405, 400 and the two upgrade tokens: as check_upgrade does today.
    // The key decides the branch, before the version, because a
    // WebTunnel-shaped request sends no Sec-WebSocket-Version at all.
    match head.header("sec-websocket-key") {
        None => {}
        Some(key) => { /* version 13 else 426; 16 bytes else 400 */ }
    }
    // Origin 403 on both arms, as server.rs:60 does: a browser always
    // sends a key, and must not reach the far side.
    Ok(/* Frames(key) or Raw */)
}

pub fn switching_raw() -> Vec<u8> {
    b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n".to_vec()
}
~~~

The decision order is the load-bearing part: key first, version only on the framed arm, `Origin` last on both. A version check ahead of the key answers `426` to the shape this exists for and the idea dies. A key that is present but not 16 bytes is a broken client and stays `400`; only an absent key is the raw arm.

Then `raw_upgrade: bool` on `Serve` (`crates/podssh-cli/src/pipe/serve.rs:33`), `Front::Upgrade` gains the flag, `asked()` returns `(Upgrade, Vec<u8>)`, and a new `answered_raw()` writes `switching_raw()`, flushes, forwards the pending bytes to the far side and pumps the two ends with no session object and no idle timer. The flag itself is one `row(None, "raw-upgrade", None, FlagKind::Supported, …)` beside `--keep-listening` in `crates/podssh-cli/src/flags/pipe.rs:40`, read at `crates/podssh-cli/src/tree.rs:293`, and `PipeArgs` (`crates/podssh-cli/src/pipe/mod.rs:45`) refuses it with `Refusal::usage` when no side is a `ws-listen:`, as the `--keep-listening` refusal at `:69-72` does.

## Tests

In `crates/podssh-ws/src/server.rs`, beside `an_upgrade_that_rfc6455_refuses_gets_its_status`:

- `a_request_with_no_key_opens_a_raw_upgrade` — a keyless head yields `Upgrade::Raw`, not a refusal.
- `a_malformed_key_is_400_and_not_raw` — a key of `c2hvcnQ=` yields `400`, so a broken client is not silently tunnelled.
- `an_origin_is_refused_in_both_modes` — the same head with an `Origin` is `403` with and without a key.
- `a_no_key_upgrade_is_400_without_the_flag` — the framed entry point still refuses it, so the branch is opt-in.

In `crates/podssh-cli/tests/pipe_ws.rs`, beside `a_refused_upgrade_gets_its_status_and_a_client_s_unmasked_frame_the_close_1002`:

- `a_no_key_upgrade_gets_a_bare_101_and_raw_bytes_both_ways` — the answer has no `Sec-WebSocket-Accept` and arbitrary octets cross unmasked.
- `a_no_key_upgrade_is_400_without_raw_upgrade` — the same request against a pipe without the flag is refused.
- `raw_upgrade_is_for_ws_listen_alone` — `pipe tcp-listen:… tcp:…` with `--raw-upgrade` exits 64.

## Relationship to open issues

#76 added `ws:` and `ws-listen:` as `pipe` addresses and is done; this adds one answer path inside the listener it built, off by default, and changes no address kind and no existing refusal. #51 (an HTTP/2 extended CONNECT road) is another way to open a session over TLS, not another way into this listener.

## Risks

The raw arm has no framing, and therefore no keepalive, no close code, no message cap and no idle bound: the 90 s idle that the framed session carries does not apply, so a half-dead path is found by TCP alone. It adds no authentication — `ws-listen:` has none by design — and widens what a client may be to "anything that can send a `GET`", which is why the `Origin` refusal must stay on both arms. The relay's forward and reverse roads must keep the framed-only check; their contract says binary frames carry the stream, and routing a raw pipe through them would break that.

This is interop, not a capability: `tcp-listen:` already carries a raw stream, and this is that plus a head read and a `101`. It also does not solve TLS: there is no `wss-listen:`, so a client that expects `https://` needs a TLS front, and this mode does not supply one. If a maintainer judges that no WebSocket-fronted client actually needs a keyless upgrade, the priority is low and the flag costs nothing while off.

## Effort

M — a new enum and entry point in `podssh_ws::server`, a second answer path in `ws_listen`, a flag through `PipeArgs`/`tree`/`Serve`, plus docs and the manual note; the head read, the leftover handoff, the `502` and the `Origin` check are all already there.
````

<a id="144"></a>

## #144: [FR] relay serve: who may mint must be a file on the relay's host, and no URL can name the keys

Opened 2026-11-04T08:02:47Z by `Nemo-010`. Entries: T-646.

````markdown
## Summary

`podssh relay serve --mint keys:FILE` decides who may mint a token and make a pair by reading FILE, and FILE has to be a file on the host that runs the role. Nothing accepts a URL, so a relay run from a container with a read-only image, or by a node behind a quick tunnel, has to be rebuilt to change who it mints for. This asks for `keys:https://...`: the list is fetched once before the listener binds, kept in the cache, and served from memory to each request that asks. A copy older than its TTL plus a stale window admits nobody, so a source that stops answering is a lockout and never a late opening.

## What is there today

`mint_of` (crates/podssh-cli/src/relay_serve.rs:167) knows four words, and `keys:FILE` is one of them: it strips the prefix and turns the rest into a `PathBuf` with no check of what the rest is. So `--mint keys:https://relay.example.org/keys` is accepted as a relative path, and dies at start in `list_shown` (relay_serve.rs:215) inside `Allowlist::read` (crates/podssh-relay/src/identity/allow.rs:70) with `no such file`. The refusal is `Refusal::config` (crates/podssh-cli/src/relay_settings.rs:31), exit 78, naming a path that was never a path.

The word is documented as a file alone, at docs/relay.md:610-613: "`--mint keys:FILE` mints tokens, and makes pairs, for the keys of FILE alone, a list in the format of `podssh node --allow`, read again for each request".

That re-read is the useful half of the current behaviour. `Whom::admits` (crates/podssh-relay/src/serve/keys.rs:65-82) calls `Allowlist::read(file)` at keys.rs:68 for every mint, so a key written into the file counts at the next request, and a file that cannot be read refuses with "this relay cannot read its list of keys" (keys.rs:72) rather than letting anyone in. A source that replaces the file must keep that property, or say plainly how much of it it gives up.

The injection point already exists. `keys::Members` (keys.rs:31-38) is a source the binary hands the role, with `mints()` and `shown()`, and `Mint::Net(Arc<dyn keys::Members>, Option<PathBuf>)` (crates/podssh-relay/src/serve/mod.rs:70-81) carries it. The list half never got the same treatment: it is still `Mint::Keys(PathBuf)`, a path with nothing to inject.

The seam is synchronous, which the shape has to respect. `proven` (mod.rs:257-261) calls `Whom::of(&cfg.mint)` and then `keys::prove`, inside the request handler, and `prove` (keys.rs:115-161) is not `async`. A source that awaited would change that signature and every caller of it.

Absent, all of it: a URL form for the list, a TTL, a stale window, a refresh timer, and any cache of a fetched list. `Mint::word` (mod.rs:85-93) answers `"keys"` and `"net,keys"`, so `/health` and `/relays.json` would say the same thing for a fetched list as for a file, and nothing needs to change there.

podssh already does exactly this fetch for another list. A Shadowsocks subscription (crates/podssh-cli/src/shadowsocks/subscription.rs) is an `https://` URL and nothing else (`Subscription::parse`, subscription.rs:48 refuses `http://`), fetched through the proxy with `podssh_ws::client::https_get` (crates/podssh-ws/src/client.rs:280) under a 1 MiB cap (subscription.rs:20), a 20 s bound (subscription.rs:23) and three https-only redirects (subscription.rs:24), kept in the cache with the time it came and read for a day (subscription.rs:21, `KEEP`), then fetched again. The relay's key list has none of that, though the fetch, the trust, the proxy and the cache entry all exist.

## Why it matters

A relay owner today has one way to say who may mint: write a file on the machine that runs the role. That is fine on a host with a shell. It is not fine where the role runs from an image with no writable volume — every change to the list is a rebuild and a redeploy — and it is not possible at all for `podssh node NAME --quick-tunnel --relay --mint keys:FILE`, which reads the same words through the same `mint_of` (crates/podssh-cli/src/node_quick_relay.rs:70) and has no directory of its own that anyone else can reach.

The second consequence is where the list can live. With a URL the list can be produced by whatever already knows the team: a static file on a web server, a page behind the owner's existing auth. podssh would then trust the transport and the body, and nothing more.

Nothing here is measured. No number is recorded, and this issue adds none: I have not timed a refresh, have not measured how long a relay would be locked out by an outage, and have not counted how often a role runs without a writable filesystem. The cost of the change is one outbound request at start and one per TTL; the risk is not quantified, and a maintainer should not read a number into this section.

## Proposed shape

One new word: `keys:` followed by an `https://` URL. Anything else after `keys:` stays a path, as today, so no existing command line changes meaning. The list is parsed with `Allowlist::parse` (crates/podssh-relay/src/identity/allow.rs:34), the format `podssh node --allow` already uses, so no reader changes.

Two flags beside `--keepalive` (crates/podssh-cli/src/flags/relay.rs:52 is the `mint` row): `--list-ttl SECS`, the age at which the list is fetched again, and `--list-stale SECS`, how far past the TTL an old copy still counts. Both default to a value the maintainer picks; the shape, not the number, is what matters here.

~~~rust
// crates/podssh-relay/src/serve/source.rs, after serve/keys.rs:31
pub trait ListSource: Send + Sync {
    fn list(&self) -> Result<Allowlist, String>; // never awaits: called from keys::prove
    fn shown(&self) -> String;                   // the role's first line, and Debug
}
~~~

`FileList { path }` is the default and is `Allowlist::read` unchanged. `HttpsList` holds `Mutex<Option<(Allowlist, u64)>>` with the time it was fetched, and `list()` answers that copy while `now - at <= ttl + stale`, else `Err`. A fetch failure leaves the held copy alone, so it ages out by itself. `Whom.list: Option<&'a dyn ListSource>` replaces `Option<&'a Path>` (keys.rs:43-47), and `Mint::Keys(Arc<dyn ListSource>)` replaces `Mint::Keys(PathBuf)` (mod.rs:70-81).

Start order, in `prepare` and `minting_for` (relay_serve.rs:102-103, :186-196): parse the word, take the trust from `--ca-file`, fetch once on a current-thread runtime **before** `TcpListener::bind` (relay_serve.rs:128), and on failure refuse with `Refusal::config` and exit 78, exactly as an unreadable file does today. Then a `tokio::time::interval(ttl)` in `serve_until_stopped`'s `select!`, beside the certificate watcher at relay_serve.rs:254, skipped when `PODSSH_OFFLINE` is set (crates/podssh-relay/src/open.rs:42).

The fetch is `podssh_ws::client::https_get(host, port, path, MAX_LIST, &trust, &ProxyChoice::FromEnvironment, timeout)` (crates/podssh-ws/src/client.rs:280): already proxy-aware, already certificate-checked, already bounded in bytes and time, and it follows no redirects on its own, so a `3xx` is a refusal unless the maintainer adds the subscription's https-only loop (subscription.rs:166). The copy is kept with `cache::store_file` / `cache::load_file` (crates/podssh-relay/src/cache.rs:153, :142) under `relay-list-<cache::safe_name(host)>.json` (cache.rs:304), through the writer that already writes a file and renames it, so a half-written list is never read.

## Relationship to open issues

#62 (a Shadowsocks road with a refreshable subscription) established the mechanism this reuses — https only, a byte cap, a time bound, a kept copy with the time it came, refetched when it ages. That issue is closed and its code is in the tree; this is a second caller of the same shape, for the relay's key list, and does not change that road. #25 (robustness, rate limits, quotas) is about the role's load, not about where its policy comes from. No issue I could find names the key list as a source, so this is not a refinement of one.

## Tests

In `serve/source.rs`: `a_fetched_list_is_served_from_memory_until_its_ttl` (two `list()` calls inside the TTL see the same `Allowlist`, one fetch); `a_source_that_answers_5xx_keeps_the_held_list_inside_its_ttl_and_then_admits_nobody`; `a_200_that_is_not_a_list_leaves_an_empty_list_and_admits_nobody`, since `Allowlist::parse` never fails.

In `crates/podssh-cli/tests/relay_serve.rs`, beside `a_relay_that_mints_for_a_list_takes_its_keys_alone` (tests/relay_serve.rs:300), which already asserts that a key added to the file counts at the next request: `a_relay_that_mints_for_a_list_behind_https_takes_its_keys_alone` and `a_key_removed_from_the_source_is_refused_at_its_next_request_after_the_ttl`.

## Risks

Availability becomes the source's. Fail-closed with a stale window of zero means one bad minute denies every client, and the client cannot tell that from a wrong key: both are a `403`, and the two sentences that differ today (keys.rs:70 and :72) name neither the file nor the URL on purpose. A default stale window is a deliberate trade of freshness for availability, and the maintainer should choose it rather than inherit it.

The freshness promise weakens. docs/relay.md:610-613 says the list is "read again for each request"; with a cache it is read again at the next refresh, so the document must say so, and an operator who expects a removal to count within a second has to be told the TTL.

It changes who may mint, not what may be reached. The target policy stays global (crates/podssh-relay/src/serve/policy.rs:18-31), and the per-key `routes=` word that `Allowlist::parse` understands (identity/allow.rs:43-50) is ignored by the role, which asks only `admits` (keys.rs:69). A per-key reach list is a second change; this issue should not smuggle it in, and a fetched list that appears to grant routes would be worse than none.

Trust is the TLS chain and nothing else: no signature over the body, no pin of a key, so whoever answers at that URL is whoever says who may mint. That is a smaller blast radius than a file on the host only if the URL is held as carefully as the file was.

It does not solve the local case better than a file does. For a relay on a host with a filesystem, a file is simpler and stays the default; this issue is for the roles that have nowhere to put it, and how many of those there are is not measured.

## Effort

M: a new `serve/source.rs` with the trait and the held copy, the flag row and two flags, the URL arm in `mint_of`, the pre-bind fetch and the timer in `relay_serve.rs`, the docs, and five tests across two files.
````

<a id="145"></a>

## #145: [FR] relay: halt a pair without ending it, keeping the name, the node's socket and the reconnect budget

Opened 2026-11-04T08:02:51Z by `Nemo-010`. Entries: T-647, T-255.

````markdown
## Summary

A pair on podssh's reverse road has two states: served, or ended. To stop serving its operators an owner stops the role or revokes the pair, and the node then meets a relay that may still hold its dead socket, so its next registration answers 409 and it waits out `first_conflict` (30 s) or, after a loss, `rejoin` (600 s), with nothing in `relay status` explaining the wait. What is missing is the state between: a halt that keeps the pair's name and tokens, tears the data path down, closes each session once, refuses every operator with a cause before the upgrade, and leaves the node on the socket it already holds. The change adds a `halted` flag to the role's pair, `POST /v1/halt/` and `/v1/resume/`, a `halted` field in `GET /v1/status`, and `podssh relay halt NAME` and `resume NAME`.

## What is there today
The reverse road's paths are fixed at pair, node, connect, status, stop and renew (`crates/podssh-relay/src/serve/reverse/mod.rs:68-71`), and the kind picks the credential: `node` uses the node token, `connect` and `status` the connect token, and everything else the stop token (`crates/podssh-relay/src/serve/reverse/mod.rs:98-102`). A halt and a resume would land on the stop token, which is the right one: only the owner holds it.

`GET /v1/status/<name>` answers `{"online", "sessions", "expires"}` (`crates/podssh-relay/src/serve/reverse/mod.rs:113-122`), so an operator cannot tell a pair that is being served from one that is deliberately not. `POST /v1/stop/<name>` ends the pair for good, `cfg.pairs.end(name, 1001, "operator stopped reverse relay")` (`:123-127`), and the only refusal with a cause is the 503 the role sends while it is restarting, with `Retry-After: 1` (`:131-134`). There is nothing between "ended" and "serving".

On the CLI the subcommands are pair, revoke, status, info, trace, rank, spec and serve (`crates/podssh-cli/src/relay_cmd.rs:142-172`); the one that stops a pair is `revoke`, which ends it and forgets the copy (`:300`). The status line and its `--json` object carry online, sessions and expiry and no word about serving (`crates/podssh-cli/src/relay_status.rs:50-67`), and the relay's own `Status` struct has exactly those two presence fields plus an optional expiry (`crates/podssh-relay/src/pair/renew.rs:70-77`).

The budget a stop spends is on the node's side. A 409 after a loss waits `settings.rejoin`, and a 409 at the first registration waits `settings.first_conflict` and then exits `Exit::NameInUse` (`crates/podssh-relay/src/reverse/node.rs:265-275`); the two are `rejoin` at `crates/podssh-relay/src/reverse/serve.rs:57` and `first_conflict` at `:62`, with `FIRST_CONFLICT` at 30 s (`:65-66`) and `RESUME_DEADLINE` at 600 s (`crates/podssh-relay/src/session/resume.rs:44`). The role drops a silent node's socket after 20 s times three misses (`crates/podssh-relay/src/serve/reverse/mod.rs:46-47`, applied at `crates/podssh-relay/src/serve/reverse/node.rs:119`), which is the 60 s in which the old socket outlives the process that held it.

The role's per-pair state has `node`, `sessions`, `closed` and `ended` and no other flag (`crates/podssh-relay/src/serve/reverse/pairs.rs:107-121`), and that file is at 476 lines of the 500 a file may have, so a halt cannot be bolted onto it.

## Why it matters
The time is the operator's, and it is invisible. After a restart the sessions are gone either way; what a halt saves is the 30 s a first registration spends, or up to 600 s after a loss, during which the pair answers 409 and the node retries with a line in its own log that no one watching the pair can see.

The cause is the second half. Today an operator who reaches a pair that is not being served learns either nothing or a 403, and the node's session refusal is a generic unavailability. A halt lets the role say why in words before the upgrade, and lets a status check say "halted" instead of "online" with no explanation.

The numbers above are constants in the source, not measurements: nothing here measured how often a restart costs a node those budgets, and this issue adds no figure.

## Proposed shape
State on the pair, two routes beside the existing ones, and one line of status:

    pub struct Halt { pub since_ms: u64, pub why: String }
    // pairs::State gains: pub halted: Option<Halt>
    // serves(): "/v1/halt/" and "/v1/resume/", both POST, both on the stop token
    // status body: "halted": halted.is_some()

The order of decisions matters more than the state. The halted arm goes before `spend_connect` and before `operator::join`, in the same place as the restarting arm (`crates/podssh-relay/src/serve/reverse/mod.rs:131-140`), reusing `request::refusal(503, &why, &[])` with its own words and no `Retry-After`; a 503 is not read as a refusal on the way, so no other road starts from it (`crates/podssh-relay/src/piping/probe.rs:28-34`). Halting closes each session once with 1011 and tells the node on the socket it holds; resuming clears the flag and the next operator session joins the same socket with no new registration. The state is in memory only, so a role restart resumes serving rather than holding a stale halt. `Status` gains `halted: Option<bool>` (`crates/podssh-relay/src/pair/renew.rs:70-77`) and `relay status` prints it and puts it in the `--json` object (`crates/podssh-cli/src/relay_status.rs:50-59`).

## Tests
In `crates/podssh-relay/tests/relay_serve_reverse.rs`, whose role harness, `operate` and planned-stop test already exist (`after_a_planned_stops_1012_the_node_joins_its_pair_again`, `:267`):

- `a_halted_pair_refuses_an_operator_before_the_upgrade_and_says_why` — the refusal is a 503 with the reason and no upgrade.
- `a_halted_pair_keeps_its_nodes_socket_and_takes_no_second_node` — the node's socket stays open across the halt and a second node is refused.
- `a_halt_closes_each_session_and_the_node_hears_it_once` — every session gets one 1011 and no second close.
- `a_resume_takes_the_next_session_on_the_same_socket` — an operator joins after the resume with no re-registration by the node.
- `a_halt_does_not_spend_a_once_pairs_one_upgrade` — the connect token is still unspent after a refused operator.

In `crates/podssh-relay/src/serve/reverse/pairs_tests.rs`:

- `a_halt_is_idempotent_and_its_ids_stay_in_flight` — a second halt changes nothing, and a frame that crosses lands in the in-flight window rather than being read as a fresh session.

## Risks
The order is the risk: a halted arm placed after `spend_connect` would burn a one-use connect token on an operator it refuses, which is worse than the wait it saves.

Nothing reaps a halt. There is no timer and no expiry on it, so a forgotten halt refuses every operator until somebody resumes, and a role restart is the only thing that clears it — which is also what makes the state safe to keep in memory.

A halt cuts sessions rather than draining them. Any transfer in flight ends with 1011, and a node that was mid-session will see it as a close and not a pause.

It does not reserve the name, keep the pair past its expiry, or replace revoke; and it does not help at all if the node exits anyway, which still spends the budgets on its next start. The honest verdict is that this half is nearly free and may not be needed: a pair's name is random and nobody else asks for it, so the gain is the two budgets and a cause instead of a generic unavailability. That is the whole case, and a maintainer may reasonably not want the state for it.

## Effort
M: one state and two routes in the role, status through the relay crate and the CLI, and six tests, spread over three crates but each piece small.
````

<a id="146"></a>

## #146: [FR] A node socket's data queue is one FIFO, so one session's backlog delays every other session

Opened 2026-11-04T08:02:55Z by `Nemo-010`. Entries: T-648.

````markdown
## Summary

A node's socket carries up to 64 sessions, and every session's bytes go into one bounded channel of 256 slots. When one session backs up — a bulk transfer on a slow egress beside an interactive shell — its frames hold every slot, and every other session on that socket waits for the queue to drain before its next frame is written. Control frames are already separated from data; data is not separated from data. The change keys the data queue by session and gives one turn per session per round, so a session with 16 MiB queued gets no more turns than one with 4 KiB. It is a latency fix for sessions that share a socket, not a bandwidth fix, and it does not help a single slow stream.

## What is there today

`Outbox` is the writer's pair of queues, `crates/podssh-relay/src/reverse/serve.rs:106-118`: `Out::Data` and `Out::LocalEnd` go to a data sender, everything else to control, and the comment above it records why. Both are built at `serve.rs:141`, control with 1024 slots and data with 256. The data channel is not keyed by session: every session of the socket pushes into the same 256 slots and the writer pops in arrival order.

The writer is `serve.rs:333`. Its `select!` is `biased` with control first (`serve.rs:344-349`), then the `Out::Data` arm (`serve.rs:368-376`) chunks the whole payload and awaits each `send_binary` before it returns to the loop. A chunk is `CHUNK_BYTES = 65504` (`crates/podssh-relay/src/reverse/framing/legs.rs:51`), so the data queue holds 256 chunks — 16,769,024 bytes, about 16 MiB — of one session's frames ahead of another's. That is arithmetic on those two constants, not a measurement.

The writer does refuse frames for a session that is not readied or is gone: `Sessions::may_send_data`, `crates/podssh-relay/src/reverse/sessions.rs:56-62`. What it does not do is choose among sessions that are all entitled to write.

The relay role has the same shape on its own socket: `crates/podssh-relay/src/serve/reverse/outbox.rs` keeps one `mpsc::UnboundedSender<Item>` (`:105`) under a `BOUND` of 1 MiB (`:21`), drained first-come. Its `text` doc says control "never waits" (`:161-162`) — true of room, not of position in the line.

## Why it matters

A node with two sessions on one socket is the ordinary case, not the exotic one: a `cp` or `scp` of a large file and an interactive `ssh` shell share it today. The interactive session's echo is written only when the bulk session's queue has room, and on a slow egress that queue stays full, so the keystroke round trip becomes the queue's drain time rather than the network's. The same is true of a session that merely opens and sends four bytes while another is saturating the link.

Nothing measured here: this tree has no fairness or throughput benchmark, and no figure in this issue comes from a run. What is decidable from the code is that the writer is strictly arrival-ordered, so the postponement is bounded by the 256-slot queue and not by the size of the bulk stream. No correctness property depends on the ordering; every session still completes.

## Proposed shape

Key the data queue by session and rotate. Put it in a new module `crates/podssh-relay/src/reverse/fair.rs`, declared beside `pub mod serve;` (`crates/podssh-relay/src/reverse/mod.rs:15`), rather than in `serve.rs`, which is 414 lines and holds the writer's tests.

`Outbox::send` (`serve.rs:112`) keeps its match: `Out::Data(..) | Out::LocalEnd(_)` go to the fair queue, the rest to control. A `LocalEnd` staying on the data side is already the rule that a session's close never overtakes its own bytes. The writer gains one arm after control:

~~~rust
let out = tokio::select! {
    biased;
    Some(out) = control.recv() => out,
    Some(out) = fair.ready() => out,      // one turn per session, round robin
    else => break,                        // both sides closed: today's end
};
~~~

Each session gets its own room of four turns, and the socket a ceiling of 256 turns, so the same memory is partitioned rather than enlarged. The permit for a queued piece rides inside the piece, as `serve/reverse/outbox.rs:117-118` already does for the relay role's writer, and is released only after the frame is written. `Out::Closed`, `Out::LocalEnd` and `Out::Stalled` (`serve.rs:377-393`) also drop that session's queue, and `drop(tx)` at `serve.rs:207` shuts the queue so the writer's loop ends exactly as it does now. No new error type: the push returns `Result<(), ()>`, which is what `Outbox::send` returns and what every caller already ignores.

## Tests

In `crates/podssh-relay/tests/reverse_node.rs`, whose harness already drives `serve` against a scripted relay: `a_busy_session_does_not_starve_another_s_bytes` (B's four bytes arrive before roughly 2 MiB of A's); `each_session_takes_its_turn_in_order` (with both backed up, twenty read frames alternate ids); `one_session_s_full_queue_does_not_block_another_s_local_side` (B's four bytes come out while A has 20 MiB queued); `a_session_s_close_follows_its_own_bytes`.

In `fair.rs`'s own `#[cfg(test)]`: `a_middle_session_leaves_the_turn_where_it_was` and `a_closed_session_s_bytes_are_dropped`.

## Risks

Turn fairness is not byte fairness. A session writing 64-byte pieces is served as often as one writing 65 KiB pieces, so the small writer's share of bytes is about a thousand times lower; a byte-counting rotation is the fix if that ever matters, and for interactive beside bulk it does not. It buys no bandwidth and does not help one slow stream, a slow socket or a slow peer — those are window and timeout problems.

It costs a lock acquisition per queued chunk, amortised over 65 KB, and one queue per live session. It also may not be needed: the sessions of one socket share a worst-case queue of 16 MiB, and the per-session inbound window and the resumable layer's window bound what is in flight, so a link that drains 16 MiB in a second will show no starvation at all. The honest ranking is a latency gain for a node on a slow egress with a bulk transfer beside an interactive session, below the flow-control work — a maintainer who disagrees with the priority should still be able to accept the mechanism on its own.

The same shape is missing in `serve/reverse/outbox.rs` for the relay role's socket, one FIFO and one 1 MiB bound for every session. That is a second change with its own tests, not this one.

## Effort

M — one new module of about 120 lines with its unit tests, a type change at `serve.rs:141`, one more arm in the writer, and socket-level tests on a harness that already exists.
````

<a id="147"></a>

## #147: [FR] relay serve: route a published name by the name in its ClientHello, and leave TLS to the node

Opened 2026-11-04T08:02:59Z by `Nemo-010`. Entries: T-649, T-180.

````markdown
## Summary

`podssh relay serve --listen` terminates TLS itself for every connection: the handshake comes first, and the server name is read from the terminated session afterwards. A node behind a pair can therefore be reached only by the reverse road's WebSocket upgrade on a path the role itself serves, and a second HTTPS service on the same port, holding its own certificate, cannot be published at all.

This asks for a route table the operator writes on the command line, and one `peek` at the head of each accepted socket before any handshake. If the ClientHello names a routed host and the ALPN is not the ACME challenge, the untouched socket goes to that pair's node and the node's own TLS answers it: the role never holds a key for that name, and the visitor's bytes start at byte 0 at the node because a peek takes nothing.

Every other connection takes today's path unchanged: a visitor by address, an HTTP request, a name the role holds a certificate for, and the TLS-ALPN-01 challenge.

## What is there today

The listener accepts and spawns one task per connection (`crates/podssh-cli/src/relay_serve.rs:263`), and the first thing that task does is the handshake (`:264`), under a 30 s `HANDSHAKE_WAIT` (`:29`):

~~~rust
                    serve::sockets::bound_unsent(&tcp);
                    let (acceptor, cfg) = (acceptor.clone(), cfg.clone());
                    tokio::spawn(async move {
                        if let Ok(Ok(mut tls)) = tokio::time::timeout(HANDSHAKE_WAIT, acceptor.accept(tcp)).await {
~~~

The name arrives only after that, from the session (`:271`), so by the time the role knows which host is wanted it has already presented its own certificate and cannot hand the socket on. The ACME challenge is checked on the terminated session too (`:267`), which is what TLS-ALPN-01 wants, but it also means the challenge competes with the handshake rather than with the routing.

`serve::Config` (`crates/podssh-relay/src/serve/mod.rs:112`) has no field for names, and the reverse road's pairs are found by name *and* role *and* token (`crates/podssh-relay/src/serve/reverse/pairs.rs:268`); there is no lookup by name alone. The operator's leg opens a session, tells its node and waits for its answer (`.../reverse/operator.rs:78`, `:94`), then carries WebSocket binary frames.

A parser of the ClientHello does exist, but only in the test stand-in (`crates/podssh-relay/tests/opentunnel_stand_in/parse.rs:110` for the record's length, `:120` for the name), and the label routing that lowercases both sides is at `crates/podssh-relay/src/opentunnel/wire.rs:206`. Neither is reachable from the listener.

## Why it matters

An operator with one public port can publish SSH and nothing else. A node that runs an HTTPS site on 443 needs the role to hold its private key, which is exactly what an operator with several services will not hand over, and it cannot be done at all if the site has its own certificate from somewhere else.

Nothing about this is measured. There is no count of how many visitors a role sees, no measurement of what a peek costs, and no measurement of the largest ClientHello a browser sends. The 4 KiB head and the 10 s `HELLO_WAIT` proposed below are chosen against the existing 30 s `HANDSHAKE_WAIT` (`relay_serve.rs:29`), not measured.

## Proposed shape

A repeatable `--publish NAME=PAIR` row beside `listen` (`crates/podssh-cli/src/flags/relay.rs:40`), a field on `ServeArgs` (`relay_serve.rs:35`), parsed in `prepare` into a `serve::routes::Routes`, and a `routes` field on `serve::Config` (`serve/mod.rs:112`). New and small: `crates/podssh-relay/src/serve/sni.rs`, lifting the two functions from the stand-in and adding the ALPN list and a `None` for a truncated record, and `crates/podssh-relay/src/serve/routes.rs`.

The order of decisions is the whole design, so it is worth writing down:

~~~
peek until the record's length is there or HELLO_WAIT ends; not 0x16/0x01 or no SNI → the acceptor
ALPN includes acme-tls/1 → the acceptor, whatever the name: a route never shadows the challenge
the lowercased name has a route → that pair's node, socket untouched
otherwise → the acceptor, exactly as today
~~~

Then `Pairs::by_name(&self, name: &str) -> Option<Arc<Pair>>` beside `find` (`pairs.rs:268`), refusing an ended or expired pair through the existing `end` (`:310`); `Outbox::over_raw` beside `Outbox` (`.../reverse/outbox.rs:104`), writing `Item::Binary` straight to the socket; and a splice that reuses `encode_node_frame` (`.../reverse/framing/legs.rs:14`) and the `open`→`ready`→payload ordering that `operator::leg` (`operator.rs:55`) already implements, with that ordering extracted so both legs share one implementation.

## Tests

`sni.rs`: `the_name_and_alpns_of_a_client_hello_are_read_and_a_split_record_is_none` — a hello cut inside its record is `None`, never a guess.

`routes.rs`: `a_route_names_a_pair_and_another_name_is_not_found`, and a name in another case still matching its route.

`crates/podssh-cli/tests/relay_serve_node.rs`: `a_published_name_reaches_a_node_still_encrypted_and_the_role_serves_its_own_names_as_before`. `crates/podssh-cli/tests/relay_serve.rs`: `a_role_with_no_route_terminates_tls_on_its_own_names_as_before` and `a_published_name_under_acme_alpn_still_answers_the_challenge`.

## Risks

The road is not complete until the node can hold a certificate for the published name: podssh's ACME is role-side only (`--acme` on `serve`, `relay_serve.rs:21`, `:267`), so a browser reaching a node over this route refuses the certificate until the node has one. Landing the peek and the splice first is still worth it, but the issue must not claim a browser will walk the road.

The role learns the plaintext name of every visitor's target. That is unavoidable — routing by name is reading the name — and it is what is traded for never holding a published name's key. SNI is also not authentication: anyone who can resolve the name reaches the node's service, and the only door is the node's own TLS.

The ClientHello parser is hand-written. It is a few hundred bytes of grammar and a mistake there either drops a legitimate connection to the acceptor (safe) or misroutes one (not safe), so the split-record and oversized-record cases need tests of their own.

## Relationship to open issues

No open issue owns routing by name. #26 carries a reverse publish ask, but its own words have published traffic terminating TLS at the relay, which is the opposite shape; #19 is the reverse road itself, and this reuses its framing without changing it.

## Effort

L — the peek and the table are a day, but a raw leg on the reverse road, the shared `ready` ordering and the test that proves a visitor's TLS still ends at the node are the week.
````

<a id="148"></a>

## #148: [FR] Pre-open a small pool of sessions per node, so a new operator leg skips the open/ready round trip

Opened 2026-11-04T08:03:03Z by `Nemo-010`. Entries: T-650.

````markdown
## Summary

Every operator leg that reaches a node costs a round trip before its first byte: the role draws a new session id, sends `open {id}` to the node, and waits for `ready` — up to fifteen seconds — while the node dials the local service. For a run of short connections, which is what `cp` with several files, `scp` of many small ones, or a loop of `ssh` commands produces, that round trip and that dial sit on the critical path of every leg but the first. The change keeps a few readied sessions per node socket in advance and hands one to a leg the instant it arrives, growing the pool when a take finds it empty and shrinking it once a minute. It is only for a node that says it is willing to ready a session before an operator exists, because on every other node a `ready` means the local service has already accepted a connection.

## What is there today

The role's per-leg path is `crates/podssh-relay/src/serve/reverse/operator.rs`: a leg is admitted while the node's session count is under `MAX_SESSIONS` (`:71`), the role sends `node.text(open(&id))` (`:85`), and then waits for `ready` under `OPEN_WAIT` (`:94`), which is fifteen seconds at `crates/podssh-relay/src/serve/reverse/mod.rs:58`. The same file caps a node at `MAX_SESSIONS = 64` (`mod.rs:62`).

The node side answers only after it has something to answer with. `crates/podssh-relay/src/reverse/control.rs`'s `ready` is documented as going out only after the local side accepted, on the ground that an early `ready` "passes the relay's gate of 15 s and hands the operator a dead session". That is what makes a spare expensive on a node that is not expecting one: a pre-readied session is a live connection to the target with nobody on it.

The role already describes itself to the node at the start of the socket: the `hello` document carries `maxSessions` and `maxFrameBytes` (`crates/podssh-relay/src/serve/reverse/mod.rs:238`). `Hello` keeps every field it does not model in a flattened `extra` map (`crates/podssh-relay/src/reverse/control.rs`), so one more field is readable by an old node and ignored by it.

The pair's state, `pairs::State::sessions`, lives in `crates/podssh-relay/src/serve/reverse/pairs.rs`, which is 476 lines — too full for a pool under the repository's 500-line-per-file rule.

## Why it matters

What an operator waits for on a short leg is the open/ready round trip plus the node's own dial of the target, both on top of the relay's own latency. A pre-opened session removes both from the critical path for every leg after the first, and that is the whole of the gain: nothing gets faster once a session is up, and no data crosses the link sooner.

This tree has no measurement of that round trip, and no number here is invented. What is decidable from the code is only its shape: it is one control frame out, one control frame back, and a local dial in between, bounded by `OPEN_WAIT`. The class of user who would notice is the one running many short legs to one node — a backup script, a `cp` fan-out, a loop over hosts served by the same node — and not the one who holds an interactive shell open all day.

## Proposed shape

A wanted spare is taken before a new id is drawn; a missing one changes nothing.

~~~rust
// operator.rs::leg, before today's new_id()
let id = match spares.take_readied() {
    Some(id) => id,                                    // pre-opened and ready
    None => { let id = new_id(); node.text(open(&id)); id }   // today's path, unchanged
};
~~~

`spare: VecDeque<SessionId>` sits beside `sessions` in the pair's state, in a new module `crates/podssh-relay/src/serve/reverse/spare.rs` so `pairs.rs` keeps its size. A spare still waiting for `ready` is not a spare, so a take never hands out a session that has not answered. After each take the node's socket asks for the shortfall, bounded by `MAX_SESSIONS`; a once-a-minute tick doubles the target when a take found none and cuts it by the number that no take used, never below a floor of four.

Consent is the condition that decides whether this is worth building at all. The role cannot tell a node that readies before it dials from one that readies after, because the difference is inside the session's own bytes, so the node has to say so: a new field in the `hello` document, which an older node keeps in `extra` and ignores. Only a node that asks for spares gets them; every other node keeps today's path.

No new error variant. A missing spare falls back to `new_id()` and `open`, and a node that is not there still ends the leg with the existing `1011 node unavailable` (`operator.rs:81`).

## Tests

`a_spare_session_is_taken_with_no_open_round_trip` — with one spare readied, the operator's first byte reaches the node with no `open` sent for that leg.

`a_spare_is_never_offered_to_a_node_that_did_not_ask_for_one` — a node whose `hello` omits the field gets zero pre-opens, and the same leg still works.

`a_pool_that_no_operator_took_in_a_minute_shrinks_to_its_floor` — a tick after a minute of no takes leaves four readied sessions and closes the rest.

`a_take_with_no_spare_doubles_the_target_up_to_its_cap` — two takes against an empty pool ask for more, and never past `MAX_SESSIONS`.

## Risks

Every spare is a socket at rest from the node's point of view: a descriptor, a task, and a connection to the target that no operator is using, which a cautious operator may consider the wrong default on its own. A node whose target refuses connections grows the pool on its failures, so the once-a-minute trim bounds the mistake rather than preventing it.

It does not make the first leg faster — the pool has to be warm — and it does nothing for a long-lived shell, which is most of the traffic. The honest framing is that this is marginal: the handshake a general pool would remove is the relay's own upgrade, which podssh does not own and cannot pre-open, and what is left is one control round trip on a socket that already exists. A maintainer who declines it on that ground is not wrong.

On the rules: the spares ride the one outbound connection a node already holds, so nothing here opens a second one or leaves an idle connection to a service podssh does not control. That is the only reason it is acceptable at all, and it is the reason not to extend it to the relay's public endpoints.

## Effort

L — a new module with the take and tick logic, a `hello` field that both ends must honour, a growth and trim policy with tests for each, and a test that the fallback path is untouched.
````

<a id="170"></a>

## #170: ssh: the direct road's banner check and the roost's sshd check give opposite verdicts on the same bytes

Opened 2026-11-07T15:57:07Z by `Nemo-010`. Entries: T-702.

````markdown
## Problem

Two readers answer one question, whether the far end of a connection is an SSH server, and they disagree.

`crates/podssh-cli/src/ssh/banner.rs:21-33` takes one `stream.read` inside `tokio::time::timeout(wait, ...)` at line 23 and decides on what that read returned. Its `SSH-` test at line 26 runs over each line of the read, so a peer whose first line is not a version line passes as long as some later line starts with `SSH-`. The doc comment at lines 19-20 states that rule: a server may send other lines before its version line.

`crates/podssh-relay/src/reverse/sshd.rs:100-111` takes the opposite rule. Its `judge` returns `NotSshd::Other` at line 107 for a peer whose whole first line is not a version line, so a roost refuses a TARGET that sends a greeting line and then its version line. The module comment at `sshd.rs:1-5` states that a roost's TARGET must send its version line first, and `docs/design.md:154-156` says the same of the roost's peek.

The same two readers also disagree on segmentation. `banner.rs:23` decides on one read, so a first read whose bytes hold no line starting with `SSH-` fails at line 30 with `what came was not an SSH banner` and the bytes are discarded with the error; a split that leaves `SSH-` intact is accepted at `banner.rs:26`, and only the first fragment is given back to the client through `Prefixed` (`after.rs:117`). `sshd.rs:77-96` peeks at line 83, judges at line 89, and waits `PEEK_AGAIN` of 20 ms at line 94 before it looks again, all under the 10 s bound of `check` at lines 68-75. Its `judge` returns `None` for a partial line at line 109, so a line that came in pieces waits for the rest. The test at lines 145-150 pins that behaviour.

Three callers take the first verdict. The direct road at `crates/podssh-cli/src/ssh/transport/after.rs:114`, with `VERSION_WAIT` of 10 s at line 19. `podssh doctor`'s proxy and port 22 probes, through `no_ssh_banner` at `crates/podssh-cli/src/doctor/net.rs:198-200`, with `BANNER_WAIT` of 5 s at line 191. And `podssh doctor --hop` at `crates/podssh-cli/src/doctor/hop.rs:84`.

## Why it matters

One binary, two answers to "does this peer speak SSH". A peer that sends a greeting line before its version line is accepted by the direct road and refused by a roost in front of the same host, so the same server is reachable one way and not the other, with each rule recorded with its own reason but no record saying which one the shared reader follows. `podssh doctor --hop` reports the split case as a hop that carries no SSH and sends the operator to look for a proxy that waits for TLS, at `doctor/hop.rs:85-91`, when the peer is an ordinary SSH server whose greeting line and version line did not arrive in one read.

## Evidence

Read from the code at commit `7e38d5b9`. No run was made: both triggers need a peer
that writes its greeting in pieces, and no podssh binary was built in this workspace.

What a run would have to show. A stand-in that accepts a TCP connection and writes a greeting line and then a version line, first in one write and then in two. In one write, `banner::read` accepts it at `banner.rs:26` and `sshd::judge` refuses it at `sshd.rs:107`. In two writes with a pause between them, `sshd::check` returns the version line and `banner::read` returns `what came was not an SSH banner` at `banner.rs:30`, which abandons the road at `after.rs:121`.

## Affected code path

- `crates/podssh-cli/src/ssh/banner.rs:19-20,23,26,30` the shared reader: one read, a per-line `SSH-` test, and the error a split greeting produces.
- `crates/podssh-cli/src/ssh/transport/after.rs:19,114,121` the direct road, 10 s, and the abandonment on the error.
- `crates/podssh-cli/src/doctor/net.rs:191,198-200` the proxy and port 22 probes, 5 s.
- `crates/podssh-cli/src/doctor/hop.rs:84-91` `--hop`, and the words it prints on the error.
- `crates/podssh-relay/src/reverse/sshd.rs:1-5,68-75,77-96,100-111` the roost's reader: a peek loop, a wait for a partial line, and a first-line rule that is the opposite of the shared reader's.
- `docs/design.md:154-156` the roost's documented rule.

## Suggested fix

1. Put the `SSH-` decision in one function and call it from both readers. `podssh-relay` owns `judge` today. Promote it to `podssh-ws` beside `text`, or have `podssh-cli` call it, so a change to the rule cannot move one reader without the other.
2. Settle the first-line question. RFC 4253 section 4.2 lets a server send other lines before its identification string, which is what `banner.rs:19-20` relies on and `sshd.rs:107` refuses. Pick one, and write it in `docs/design.md` so a reader knows which roads follow it.
3. Settle the segmentation question for the shared reader. The record's decision for the direct road, T-363's Decision item 7 at `TODO/roads.md:5810-5812`, chose one read of up to 4 KiB and rejected a peek, with the reason that a proxy's stream through `podssh-ws` offers none. That reason holds for the doctor paths, whose stream may be TLS, and it does not hold for the roost, whose stream is a plain `TcpStream` at `sshd.rs:68`. Either the shared reader loops where the stream allows one, or the two readers keep their own loops and each crate holds a test that pins the difference.
4. Add one test per reader for each of three inputs: a version line whole, a version line in two pieces, and a line that is not a version line before the version line. The roost holds the first two at `sshd.rs:129-150`. The shared reader holds the first and the third at `doctor/net.rs:361-372` and `transport.rs:421-441`; only the split line is unpinned.

## Acceptance criteria

- A peer that sends a greeting line and then a version line in one write. `podssh ssh --direct` accepts it, `podssh node NAME TARGET --sshd` refuses it with `NotSshd::Other`, and a test in each crate records both answers. Today the two disagree, and no record says which one the shared reader follows.
- A peer that sends `SSH-2.0-` and then `OpenSSH_9.9\r\n` after a pause. The roost accepts it. The shared reader either accepts it or its message says why it cannot, and the answer is the same for `podssh doctor --hop`.
- A peer that sends `HTTP/1.1 400 Bad Request\r\n\r\n` and nothing else still fails on both readers: the shared reader with `what came was not an SSH banner`, which names no first line (`banner.rs:30`), and the roost with `NotSshd::Other`, which carries the first line (`sshd.rs:107`).
- A peer that sends nothing still fails with `nothing came in 10 s` on the direct road and `nothing came in 5 s` on the doctor probes, at the same instants as today.
- One shared function, called from both readers, so a change to the rule fails one crate's tests instead of passing silently.

## Notes

T-363 built the direct road after the relay hosts, and T-317 its refusal of a proxy that takes the CONNECT and carries no SSH. No issue in `PodUtils/podssh` names the gap between the two readers. T-363's Decision item 7, at `TODO/roads.md:5810-5812`, chose one read of up to 4 KiB and rejected a peek, with the reason that a proxy's stream through `podssh-ws` offers none. That decision is cited here rather than re-filed. What this body asks for is the part the decision did not cover: the roost's reader, written for T-166 and holding the opposite first-line rule, and the absence of any test that pins the difference.

What was not covered. A measurement on a real path. No binary was built in this workspace and no peer was dialled, so both the split greeting and the preceding line are read from the code rather than observed.

Verified against `main` at commit `7e38d5b`.
````

<a id="171"></a>

## #171: ssh: --relay-host and --relay-failover are dropped in silence for a node destination, while podssh proxy refuses them

Opened 2026-11-07T15:57:08Z by `Nemo-010`. Entries: T-697.

````markdown
## Problem

`podssh proxy` refuses the relay's flags for a node target. `crates/podssh-cli/src/proxy_node.rs:178-190` lists them, `--relay-host` at line 180 and `--relay-failover` at line 181, and line 148 turns each into a refusal with the words at line 31, `the pair names its relay`. The test at `proxy_node.rs:246-267` pins it: `--relay-host does not apply`, exit 64.

`podssh ssh` does not. `crates/podssh-cli/src/ssh/node.rs:109-125` refuses `--direct` at line 109, a `-J` hop at line 111, `-W` at line 113, `-p` at line 115, `-o HostName` at line 117 and `-4`/`-6` at line 119 for a `node://NAME` destination, and holds no clause for the relay flags. `crates/podssh-cli/src/ssh/servers.rs:31-42` refuses `--forwarder`, `--shadowsocks`, `--via`, `--vless`, `--wstunnel`, `--chisel` and `--trojan` beside a node transport, and `crates/podssh-cli/src/ssh/carried.rs:38-63` refuses the relay flags for a carrier, `--relay-host` at line 42 and `--relay-failover` at line 43. The three relay flags are in neither of the two lists a `node://` destination without `--carrier` reaches.

`crates/podssh-cli/src/ssh/resolve.rs:319-320` resolves a node destination first and never reads `args.relay_host`. The branch that reads it, at line 343, is the one a plain host takes. `crates/podssh-cli/src/ssh/exit_road.rs:29-56` builds the same `Transport::Node` for `--exit NAME` and refuses only the family, at lines 31-34. The pair's relay is then the one that is used. `crates/podssh-cli/src/ssh/roads.rs:321` passes `relay: &part.relay`, and `crates/podssh-relay/src/pair/part.rs:41-58` parses that relay out of the pair's own words.

So `podssh ssh node://box --relay-host relay.example` and `podssh ssh --exit gw --relay-host relay.example` parse, connect, and use the relay the pair names. `podssh proxy node://box --relay-host relay.example` exits 64. The flag row at `crates/podssh-cli/src/flags.rs:175-177` offers `--relay-host HOSTS` as "relay hosts to try in order", and `PODSSH_RELAY` reaches the same call at `resolve.rs:343`, so the variable is dropped the same way.

## Why it matters

A user who runs their own relay role, or whose pair's relay has moved, types the flag the help offers and gets the pair's relay. Nothing on stderr says the flag was not used. The run then fails at the pair's relay with a dial or a token error, and the operator reads a failure at a host they never named. The same words on `podssh proxy` are a refusal, so the two commands of one road answer differently, and the record at `TODO/reverse.md:2683` shows the refusal on the proxy side was deliberate and tested.

## Evidence

Read from the code at commit `7e38d5b9`. Nothing was run. No binary was built in this workspace.

What a run would have to show. A pair stored under `box` whose relay is `a.example`. `podssh proxy node://box --relay-host b.example` exits 64 with `--relay-host does not apply to node://box: the pair names its relay`. `podssh ssh node://box --relay-host b.example` exits 0 or fails at `a.example`, and prints nothing about the flag. The same pair with `podssh ssh --exit gw --relay-host b.example` behaves as the `ssh` case does.

## Affected code path

- `crates/podssh-cli/src/proxy_node.rs:31,148,178-190` the proxy command's refusal, with its reason and its test at lines 246-267.
- `crates/podssh-cli/src/ssh/resolve.rs:319-320` the node branch, taken before any relay flag is read.
- `crates/podssh-cli/src/ssh/resolve.rs:343` the only read of `args.relay_host`, on the branch a node never takes.
- `crates/podssh-cli/src/ssh/node.rs:99,109-125` the node road's refusal list, which has no clause for the relay flags.
- `crates/podssh-cli/src/ssh/servers.rs:31-42` the road flags refused beside a node transport.
- `crates/podssh-cli/src/ssh/carried.rs:38-63` the carrier path, which refuses the relay flags by name at lines 42 to 44.
- `crates/podssh-cli/src/ssh/exit_road.rs:29-56` `--exit NAME` builds the same transport and refuses only the family.
- `crates/podssh-cli/src/ssh/roads.rs:321` the pair's relay is the one the leg uses.
- `crates/podssh-relay/src/pair/part.rs:41-58` the pair's own words name that relay.
- `crates/podssh-cli/src/flags.rs:175-177` the flag row a user reads.
- `TODO/reverse.md:2683` the record of the proxy side's refusal.

## Suggested fix

1. Reuse the proxy command's list rather than writing a second one. `crates/podssh-cli/src/proxy_node.rs:178-190` already holds the flags and their reasons. Lift it to a shared helper, or have `ssh/node.rs` call it, so the two commands cannot drift again.
2. Call it from `crates/podssh-cli/src/ssh/node.rs:109-125`, so a `node://NAME` destination refuses `--relay-host` and `--relay-failover` in the words of the pair. Leave `--relay-addr` out of the list: `crates/podssh-cli/src/ssh/mod.rs:164` calls `pins::apply(args.relay_addr.as_deref())` before the destination resolves, which also reads `PODSSH_RELAY_ADDR` (`crates/podssh-cli/src/pins.rs:22`) and installs the pins for the process, and `proxy_node.rs:155` carries `--relay-addr` into `OperatorArgs` for a node on purpose, recorded at `TODO/reverse.md:2680-2681`.
3. Call the same helper from `crates/podssh-cli/src/ssh/exit_road.rs:29-56`, so `--exit NAME` and `node://NAME` answer alike.
4. Refuse `PODSSH_RELAY` as well, with the variable named, since the flags and the variables are one setting: `resolve.rs:343` reads `args.relay_host` and `env.relay` (`PODSSH_RELAY`), so the variable is dropped the same way the flag is. `PODSSH_RELAY_ADDR` keeps applying: it is read at `crates/podssh-cli/src/pins.rs:22`, before the destination resolves, and no refusal is asked for it. `crates/podssh-cli/src/man/facts.rs` lists the two variables with their flags.
5. Keep `--ca-file` working outside a carrier. `crates/podssh-cli/src/ssh/node.rs:127-129` reads it for the pair road's TLS, so it is the one relay setting that does apply and must not join the refusal; `carried.rs:45` refuses it for a carrier, and that refusal stays.

## Acceptance criteria

- `podssh ssh node://box --relay-host b.example` exits 64 with a line that names `--relay-host` and the pair's relay. Today it dials the pair's relay and says nothing.
- `podssh ssh --exit gw --relay-host b.example` and `--relay-failover parallel` each exit 64 with the flag named, and `--relay-addr a.example=203.0.113.7` still installs its pin and is not refused.
- `PODSSH_RELAY=b.example podssh ssh node://box` exits 78 with the variable named, as a setting of the environment.
- `podssh ssh node://box` and `podssh proxy node://box` give the same refusal for the same flag, in the same words.
- `--ca-file FILE` with a `node://` destination still reaches the pair road, and its TLS is checked against FILE.
- A run with no node destination is untouched. `--relay-host` still fails over across the hosts it names.

## Notes

T-587 built `podssh proxy node://NAME` and its refusal list, recorded at `TODO/reverse.md:2683`. T-595 built the carrier road and T-614 took it for `--exit NAME`, and `carried::flags` refuses the relay flags there, which is the pattern the `ssh` node road is missing. No issue in `PodUtils/podssh` names the gap, and the record holds no entry for it.

What was not covered. Whether the operator would rather have `--relay-host` override the pair's relay than be refused. That is a design choice, and the body above takes the refusal because three paths in the tree already take it, one of them on the same road in the sibling command. Nothing was run. No binary was built in this workspace, and every claim here is read from the code at the commit named below.

Verified against `main` at commit `7e38d5b`.
````

<a id="172"></a>

## #172: ssh: a cf:// destination that greets with the resumable layer keeps the SSH keepalives the user set, and no line warns about them

Opened 2026-11-07T15:57:09Z by `Nemo-010`. Entries: T-703.

````markdown
## Problem

The record settled where SSH keepalives belong with a sentence that T-300 later made untrue. T-154's Correction, at `TODO/resume.md:869-873`, says the resumable road is `node://`, because only a podssh node runs the layer, so the keepalives and the warnings follow the destination. T-300 added a second road to a podssh node, a `cf://HOST` destination behind a quick tunnel, and recorded the keepalive rule it took in its own Done: "SSH's keepalives off there unless `ServerAliveInterval` is given" (`TODO/roads.md:2031-2032`). The road list at `crates/podssh-cli/src/ssh/resolve.rs:375` was not extended for it, so the warning that the rule carries on the other roads is the part that is missing. The line reads `matches!(transport, Transport::Node { .. } | Transport::Iroh { .. } | Transport::Derp { .. })`, and `Transport::Cloudflare` is absent.

A `cf://HOST` destination whose far end greets with the layer does run it. `crates/podssh-cli/src/ssh/cloudflare.rs:197` branches on `greeted.layer()`, and line 233 returns `Reached { ..., layer: Some(done) }`.

Two things follow from the omission. The warning at `crates/podssh-cli/src/ssh/resolve.rs:387-392` sits inside `if resumable`, so a user who set `ServerAliveInterval` in the settings file and dials a `cf://` node is never told that keepalives end a session the layer would carry onto a new link. The same setting against `node://NAME` produces that warning today. And the runtime guard at `crates/podssh-cli/src/ssh/mod.rs:434` takes the keepalives away only when `resolved.alive_default` holds, which `crates/podssh-cli/src/ssh/resolve.rs:476` defines as the user having set nothing. So with an explicit interval the keepalives stay on a road whose far end runs the layer.

## Why it matters

The comment at `crates/podssh-cli/src/ssh/resolve.rs:372-374` gives the reason. SSH's own keepalives end a session after `ServerAliveCountMax` unanswered probes, also while the resumable layer would have carried it onto a new link. A user who tuned `ServerAliveInterval` for a plain relay road and then points `cf://HOST` at a podssh node loses sessions the layer would have saved, with no line saying why. The road is the one T-300 built for a node behind a quick tunnel, which is exactly the host whose link is least stable, and it is the road an operator reaches for when the relay's name is on a list the egress resets.

## Evidence

Read from the code at commit `7e38d5b9`. Nothing was run. No binary was built in this workspace.

What a run would have to show. A settings file with `AliveInterval 30`, and a `cf://HOST` whose far end greets with the layer. Today the run sends keepalives every 30 s and prints no warning. The same settings file with `node://NAME` prints the warning at `resolve.rs:389-391`. With no `AliveInterval` at all, both roads take the keepalives away, at `mod.rs:434-436`.

## Affected code path

- `crates/podssh-cli/src/ssh/resolve.rs:375` the road list that decides `resumable`.
- `crates/podssh-cli/src/ssh/resolve.rs:387-392` the warning, gated on `resumable`.
- `crates/podssh-cli/src/ssh/resolve.rs:476` `alive_default` is false as soon as the file names an interval.
- `crates/podssh-cli/src/ssh/mod.rs:434-436` the runtime guard, which needs `alive_default`.
- `crates/podssh-cli/src/ssh/cloudflare.rs:197,233` the `cf://` road runs the layer when the far end greets with it.
- `TODO/resume.md:869-873` the recorded sentence that T-300 made untrue.

## Suggested fix

1. Make the warning follow the road that can run the layer, rather than a fixed list. The cleanest form moves the decision to where the greeting is read. `cloudflare.rs:197` already knows, and the warning can be printed there once, in the same words as `resolve.rs:389-391`.
2. Relax the guard at `mod.rs:434` so an explicit `ServerAliveInterval` is taken away too when `reached.layer.is_some()`, and say so on one line, rather than only when the user set nothing. A user who asked for keepalives on a road that has its own should hear that the road has its own.
3. Alternatively, add `Transport::Cloudflare` to the list at `resolve.rs:375`, and note in the comment at lines 372-374 that the layer is conditional there, decided by the far end's greeting. This is the smaller change and the one that matches how the list is written today. It works only if the greeting is known before `resumable` is computed: the list decides `resumable` for every `cf://` destination, so with the list alone a far end that greets with no layer takes the user's keepalives away (`resolve.rs:379-380`) and prints the warning (`resolve.rs:387-394`), which is the opposite of the third criterion. That criterion holds under this fix only with the greeting known first; it holds as it stands under fixes 1 and 2.
4. Correct the record's sentence at `TODO/resume.md:869-873`, so the next reader is not told that `node://` is the only road that runs the layer.

## Acceptance criteria

- A `cf://HOST` whose far end greets with the layer, and a settings file with `AliveInterval 30`. One line on stderr names the keepalives and the layer. Today there is none.
- The same run with no `AliveInterval`. No keepalives are sent, as today.
- A `cf://HOST` whose far end greets with no layer. The warning does not appear, and keepalives stay as the user set them.
- `node://NAME` with `AliveInterval 30` still prints the warning it prints today.
- One test per case in `crates/podssh-cli/tests/`, with a stand-in far end on the loopback.

## Notes

T-154 settled the keepalive rule with the sentence at `TODO/resume.md:869-873`, and T-300 later added the `cf://` road to a podssh node without extending the list at `resolve.rs:375`. No issue in `PodUtils/podssh` names the gap, and the record holds no entry for it.

What was not covered. A live `cf://` run against a real quick tunnel. No binary was built here and nothing was dialled, so the layer's presence is read from the code rather than observed.

Verified against `main` at commit `7e38d5b`.
````

<a id="173"></a>

## #173: doctor: --full's promise of the quick tunnel's QUIC handshake and the stream probes holds in three places, and --quick runs neither

Opened 2026-11-07T15:57:10Z by `Nemo-010`. Entries: T-705.

````markdown
## Problem

Three surfaces promise the same thing for `--full`, and none of them says that `--quick` takes it away.

`crates/podssh-cli/src/flags/relay.rs:165-167` gives the `--full` row this help. It logs in to github.com through the relay with a key made for the check, which GitHub refuses, and, with no proxy set, makes a QUIC handshake with the quick tunnel's edge. `crates/podssh-cli/src/man/notes_doctor.rs:96-116` says the same of the stream probes: with `--full`, the same section runs among the others at the relay the user named. `crates/podssh-cli/src/mcp/tools.rs:78` repeats the QUIC handshake in the MCP tool's input schema, and line 79 offers `quick` beside it, so an agent can set both from one description.

`podssh doctor --quick --full` runs neither probe. `crates/podssh-cli/src/doctor/mod.rs:222-224` guards the whole quick tunnel section with `if !args.quick`, and that section holds both probes the help names, `udp_out` at `crates/podssh-cli/src/doctor/quick.rs:55` and `edge_road` at line 85. `crates/podssh-cli/src/doctor/stream/mod.rs:103` returns `Asked::Nothing` when `args.quick` holds, so the stream section is dropped as well. What `--full` still does with `--quick` is the GitHub login, through `relay_checks::check` at `crates/podssh-cli/src/doctor/relay_checks.rs:52,93-98`, and the MCP tool builds exactly that command at `crates/podssh-cli/src/mcp/tools.rs:208-217`.

The report itself is honest. `crates/podssh-cli/src/doctor/sections.rs:242-247` names the quick tunnel's edge among the sections `--quick` left out, and that line is printed at `mod.rs:281-283`. The contradiction is between the three promises and the run.

## Why it matters

An agent, or a user, that wants the whole check in the shortest run sets both flags, because `full` is the one that promises the QUIC handshake and the stream probes. They get the GitHub login, which is the slowest of the three, and neither of the other two, with no line at the command line saying so. The `--quick` row's own help at `crates/podssh-cli/src/flags/relay.rs:172-174` lists only the roads a run names and does not mention `--full`'s probes among what it leaves out, so neither flag's help mentions the other.

## Evidence

Read from the code at commit `7e38d5b9`. Nothing was run. No binary was built in this workspace.

What a run would have to show. `podssh doctor --quick --full` with no proxy set, and the same through the MCP tool with both booleans true. Today the sections are `this host`, `egress`, `relay` with the login, and `left out`, and the `left out` line names the quick tunnel's edge. The `--full` description in all three places promises a QUIC handshake there. With the fix, either the handshake runs or all three descriptions say it does not run with `--quick`.

## Affected code path

- `crates/podssh-cli/src/flags/relay.rs:165-167` the `--full` row, whose help names the QUIC handshake.
- `crates/podssh-cli/src/doctor/mod.rs:222-224` the `--quick` guard that skips the whole quick tunnel section.
- `crates/podssh-cli/src/doctor/quick.rs:55,85` the two probes the help names.
- `crates/podssh-cli/src/doctor/stream/mod.rs:103` the stream section dropped with `--quick`.
- `crates/podssh-cli/src/man/notes_doctor.rs:96-116` the manual's promise for `--full`.
- `crates/podssh-cli/src/mcp/tools.rs:78-79,208-217` the MCP tool's schema, which repeats the promise and allows both flags at once.
- `crates/podssh-cli/src/flags/relay.rs:172-174` the `--quick` row, which names only the roads a run names.
- `crates/podssh-cli/src/doctor/sections.rs:242-247,254` the `left out` list and its line, which are honest about the edge.
- `crates/podssh-cli/src/doctor/relay_checks.rs:52,93-98` the login, the one `--full` probe that still runs.

## Suggested fix

1. Add one clause to the `--full` row at `crates/podssh-cli/src/flags/relay.rs:165-167`: not with `--quick`, which leaves the quick tunnel's edge and the stream probes out. The row is the one place a user reads before typing the flag.
2. Make the same change in `crates/podssh-cli/src/mcp/tools.rs:78`, so an agent reading the tool's schema sees it. The MCP tool is the surface most likely to set both flags, and its description is the only one an agent reads.
3. Say the same in `crates/podssh-cli/src/man/notes_doctor.rs`, in `DOCTOR_QUICK` at lines 17-22, which already lists what `--quick` leaves out and can name `--full`'s two probes among them.
4. Keep the behaviour as it is. `--quick` exists to be short, and making it run the QUIC handshake would defeat it. The defect is the promise, not the skip.

## Acceptance criteria

- `podssh doctor --help`, `podssh man doctor` and the MCP tool's `doctor` schema each say that `--full`'s QUIC handshake and stream probes do not run with `--quick`.
- `podssh doctor --quick --full` behaves exactly as it does today: the same sections, the same `left out` line, the same GitHub login.
- The MCP tool with both booleans true builds the same command line it builds today, and its schema no longer promises the two probes it will not run.
- The parity tests that compare the help, the manual and the flag table still pass, since all three read the same rows.

## Notes

T-511 built `--quick` and its `left out` line, and its Decision at `TODO/machine.md:1368-1373` records that `--quick` leaves the quick tunnel's edge out, the sentence at `1370-1371`. That decision is cited here rather than re-filed. T-325 built the stream probes and T-359 the UDP and QUIC probes at the edge, which `--full` names. `TODO/machine.md:1376` records that the MCP tool takes `quick` beside `full`, which is what makes the gap reachable without a terminal. No issue in `PodUtils/podssh` names the contradiction.

What was not covered. Whether the operator would rather have `--full` beat `--quick` for the two probes. That is a one-line change of the guard at `mod.rs:222-224` and is the alternative to the wording above. The body takes the wording because `--quick`'s purpose is to be short. Nothing was run. No binary was built in this workspace, and every claim here is read from the code at the commit named below.

Verified against `main` at commit `7e38d5b`.
````

<a id="215"></a>

## #215: relay: add a Dev Tunnels forward road

Opened 2026-11-12T14:34:03Z by `Nemo-010`. Entries: T-755, T-785.

````markdown
Target: `PodUtils/podssh`, new module `crates/podssh-relay/src/devtunnel/` and
the road selection in `crates/podssh-cli`.

## Problem

`podssh` reaches an SSH server through the WebSocket relay, a proxy, a quick
tunnel and several public relays. It cannot reach one through a Microsoft Dev
Tunnels relay. A host whose outbound policy permits only TCP 443 and whose only
reachable relay is a Dev Tunnels endpoint has no road.

The Dev Tunnels relay is a forward path: the client opens a `direct-tcpip`
channel to a port of the tunnel host. It is not a reverse road, because the
`pod-devtunnel` crate has no host side. It is also not T-621: that entry is RFC
6062 TURN to a user-run TURN server, a different protocol and a different
server.

## Change

- Add a module under `crates/podssh-relay/src/devtunnel/`, behind a `devtunnel`
  feature.
- Use the `pod-devtunnel` crate for the management API, the relay WebSocket, the
  SSH `none` session and the `direct-tcpip` channel. Do not copy the protocol
  into `podssh`.
- Expose a function that takes:
  - a tunnel locator (name or id).
  - a port on the tunnel host.
  - a token source from the existing settings and secret mechanism.
  - the caller's TLS provider, HTTP client and WebSocket client.
  - a deadline and a reconnect budget.
- The function returns an `AsyncRead + AsyncWrite` stream, or a named failure:
  management, WebSocket, SSH, channel or reconnect.
- Reconnect with bounded backoff over the relay endpoint that the connect
  information returns. A reconnect gets a fresh connect token. A relay
  reconnect ends every open stream. A new stream after the reconnect succeeds. A stream that the far end
  closes is not retried.
- Add the road to the existing selection, for example a target form
  `devtunnel://TUNNEL` or a `--devtunnel TUNNEL` setting. The port comes from
  the SSH target. The exact surface follows the existing road conventions. Do
  not force the road into a `--forwarder` WebSocket template: those templates
  take the target from the URL and carry no token or management call.
- The token does not appear in `argv`, a log line, a journal line or `--json`.
- The road is TCP only. UDP is out of scope.

## Acceptance

- A stand-in relay test covers the WebSocket subprotocol, the SSH `none`
  session, a `direct-tcpip` channel and an echo through the channel.
- A forward session to a stand-in SSH server through the stand-in relay
  completes the SSH handshake and runs a command.
- A relay reconnect ends an in-flight stream with a named error. A new stream
  after the reconnect succeeds.
- `podssh doctor` has a row for the road, and a failure names the stage.
- The `devtunnel` feature is off by default and the crate builds without it.
- The token is absent from `--json`, logs and the journal.

## Use case

A developer works on a host that permits outbound TCP 443 only. Their lab SSH
server is reachable through a Dev Tunnels tunnel that they own. The road opens
the relay WebSocket, starts the SSH `none` session, opens a channel to port 22
of the tunnel host and hands the stream to the existing SSH client. The user
gets an interactive session without a vendor binary on the client host and
without an inbound port on the lab host.

## References

- `PodUtils/podcrates` issue #94, `pod-devtunnel: add a Dev Tunnels management
  and relay client`.
- `PodUtils/podssh`, `crates/podssh-relay/src/open.rs`, the forward-session
  shape.
- `PodUtils/podssh`, `crates/podssh-relay/src/lib.rs`, the road modules and
  feature gates.
- `PodUtils/podssh`, T-621 in the work record, the separate RFC 6062 road.
````

<a id="224"></a>

## #224: [DEFERRED] Make the WebSocket and HTTP/2 roads indistinguishable from what they claim

Opened 2026-11-12T12:33:41Z by `Nemo-010`. Entries: T-757, T-758, T-759, T-760, T-761, T-762, T-763, T-499, T-3.

````markdown
The WebSocket and HTTP/2 roads exist. Several are still distinguishable from what they claim to be: a VLESS first write is not coalesced, the encrypted road codecs have no external test vectors, and the HTTP/2 extended `CONNECT` is encoded but never driven through a proxy that refuses `Upgrade`.

Read at `podcrates` 45b145a and `podssh` ef3666f on 2026-11-12. `podssh/crates/podssh-ws/src/lib.rs` (143 lines, 42 `pub mod` in lines 35-129) is one crate of 42 roads. VLESS lives in `podssh-ws/src/vless/` (10 files, 2,057 lines) with `split.rs` (the two-halves stream) and `xhttp.rs` (313 lines); `vless/link.rs` records the 3,333-byte first-write target and no code reaches it. Shadowsocks (2,264 lines), Trojan (767) and VMess (1,054) each implement their codec, and none is tested against a published vector. Trojan refuses UDP associate by name (`trojan/request.rs:12`). `podssh/docs/STATUS.md` records VLESS over XHTTP as working against Xray-core v26.10.21 in packet-up, stream-up and stream-one over HTTP/2, with HTTP/1.1 refused `78` because the split modes need a second connection. RFC 8441 extended `CONNECT` is implemented in `podcrates/crates/pod-ws/src/h2_road/` (`dial.rs`, `duplex.rs`, `pool.rs`, 942 lines): ALPN `h2` then `http/1.1`, a wait for `SETTINGS_ENABLE_CONNECT_PROTOCOL`, one `CONNECT` per session with `:protocol websocket`, and a close-then-HTTP/1.1 fallback with a `REMEMBERED` pool. `podssh-ws/src/h2_road/mod.rs` is 40 lines of re-export, which is why the road reads as small. No test drives it through a proxy that refuses `Upgrade`, and no road uses a `:protocol` other than `websocket`.

## Entries

| Capability | Status | What is missing |
| --- | --- | --- |
| VLESS first-write coalescing (3,333 bytes) | absent | the coalesce before the first write |
| 0-RTT replay window | absent | the map and the refusal |
| XHTTP split under a buffering proxy | implemented, untested | the conformance case |
| Conformance vectors for Shadowsocks, Trojan, VMess | absent | the vectors and the runner |
| Trojan UDP associate | refused by name | the implementation, or the `doctor` line |
| HTTP/2 extended `CONNECT` | implemented, untested | the path behind a proxy that refuses `Upgrade`, and a non-WebSocket `:protocol` |
| Browser HTTP/2 shape | absent | padding, priority, header order, settings |

## Rules

- COALESCE-1: coalesce the first outbound data of a VLESS session into one write of 3,333 bytes. At 572 bit/s that write occupies the link for 47 s, so the pacing rule applies and the degraded profile bounds it.
- COALESCE-2: a short first write is padded to the target, and the session records that it was short.
- COALESCE-3: coalesce once. A second coalesce is a stall.
- REPLAY-1: keep every early-data nonce for 10 minutes and refuse a repeat. Without the map, 0-RTT is a replay primitive.
- REPLAY-2: a refusal falls back to 1-RTT inside the same session. It does not open a second session.
- XHTTP-1: add the case that STATUS.md does not cover: the split through a proxy that buffers responses.
- XHTTP-2: the split is two requests and two directions. A test asserts that shape, not only the byte result.
- XHTTP-3: keep the `78` refusal for HTTP/1.1, and say in `doctor` why.
- VEC-1: SIP004 vectors for Shadowsocks `chacha20-poly1305` and `aes-256-gcm`: subkey from HKDF-SHA1 over the master key and the per-session salt.
- VEC-2: a Trojan interop test against a reference server, and a VMess fixture captured from a reference client.
- VEC-3: `alterId` handling is asserted against the fixture, because the two implementations differ and the mismatch is silent.
- VEC-4: the vectors live in `pod-testkit`, so every road is tested the same way.
- VEC-5: a round trip against our own server proves our client and our server agree. It does not prove either speaks the protocol.
- VEC-6: Trojan UDP associate gets one of two outcomes: an implementation, or a `doctor` line that states the refusal.
- CONNECT-1: the extended `CONNECT` carries `:protocol` and has a fallback when a proxy strips the pseudo-header. Both exist; keep them.
- CONNECT-2: add the test that is missing: a proxy that refuses `Upgrade`, and the fallback selected inside 1 s, not a stall.
- CONNECT-3: `:protocol websocket` means the h2 stream carries RFC 6455 frames, so a raw byte stream over extended `CONNECT` is a second road and a separate decision. Do not present the two as one.
- CONNECT-4: one TLS connection carries many sessions. The `pod-ws` pool already does this; the test asserts two sessions on one connection.
- H2-1: the browser HTTP/2 shape is data: `SETTINGS` values and their order, header order, `PRIORITY` frames, and padding above a threshold.
- H2-2: a road advertises only the protocols its conformance vectors cover.

## Gate

- A capture of a VLESS session shows one first write of 3,333 bytes; the short-write path records a padded write.
- A repeated 0-RTT nonce inside 10 minutes is refused, and the session continues at 1-RTT.
- The XHTTP split passes behind a proxy that buffers responses, with the two-request shape asserted.
- SIP004 vectors pass in CI; the Trojan interop test passes against a reference server; the VMess fixture matches.
- `doctor` states the Trojan UDP outcome, whichever it is.
- An HTTP/2 `CONNECT` through a proxy that refuses `Upgrade` completes a session, and two sessions share one TLS connection.
- A capture of the browser shape matches the recorded reference field by field.

## Relations

PodUtils/podnet#472 owns the record layer, including the replay window; the VLESS road needs the same guarantee and shares one implementation rather than adding a second. PodUtils/podnet#471 scopes Shadowsocks and Trojan as services at a peer, and its acceptance is already the published vectors. `podssh/docs/carriers.md` is the existing carrier register.
````

<a id="225"></a>

## #225: [DEFERRED] Serve a cover site and delegate the handshake with a temporary credential

Opened 2026-11-12T12:33:59Z by `Nemo-010`. Entries: T-764, T-765, T-766, T-767, T-768.

````markdown
A relay that answers as itself has no reason to hide its certificate. A relay that answers as a cover site needs one, and then needs the handshake delegation that a cover site makes possible. Both are already half-built: the role reads the name and routes a published name to a node.

Read at `podssh` ef3666f on 2026-11-12. `crates/podssh-relay/src/serve/sni.rs` peeks the ClientHello without consuming bytes. `serve/published.rs` forwards a `--publish NAME=PAIR` binding to that pair's node, which terminates TLS with its own certificate. `serve/docs.rs` serves `/health`, `/relays.json`, `/trace` and `/llms-full.txt`; `serve/probe.rs` serves two unauthenticated probe endpoints; `serve/forward.rs` serves `GET /connect/<host>/<port>`; `serve/brake.rs` brakes four paths. No source file serves a static site, holds a key for a name it does not own, or issues a delegated credential.

## Entries

| Capability | Status | What is missing |
| --- | --- | --- |
| A static site per published name | absent | the site tree and the name routing |
| Delegated handshake, server side | absent | the temporary credential and its chain |
| Delegated handshake, client side | absent | verification against the same chain |
| Unauthenticated surfaces removed | absent | the removal and the allow-list test |
| Certificate hygiene per deployment | partial | the per-name rule |

## Rules

- COVER-1: one listener, name-based routing. A published name gets a static tree. An unknown name gets the site's own 404, not ours.
- COVER-2: the page is a page: `index.html`, working assets, `robots.txt`, a plausible `Server` header, ordinary timing.
- COVER-3: no response body on any unauthenticated path names PodUtils, the version, or the contract.
- DELEG-1: the server holds a certificate for a name it owns, or an ACME account for one. It holds no key for a name it does not own.
- DELEG-2: on authentication, answer with a temporary credential that validates against the same chain and the same name. On any other connection, answer as the static site.
- DELEG-3: the delegation belongs in `pod-tls`, not in a road. A road-level refusal string for the shared-name case should not need to exist.
- SURF-1: `/health`, `/trace`, `/llms-full.txt`, `/relays.json` and `/v1/probe/*` leave the public listener. Keep them on the unix socket.
- SURF-2: the token mint is the only public endpoint, and it answers only a `POST` with a body.
- SURF-3: a test enumerates the router and fails when a new unauthenticated route appears without an allow-list entry.
- CERT-1: one name per relay, from a public CA, renewed automatically. No wildcard shared across deployments.
- CERT-2: a name whose node is gone fails closed. A lapsed name is worse than no name.

## Gate

- `curl https://<cover>/` returns the page with a valid chain; `/health` on the cover name returns the site's 404.
- An unauthenticated probe to the tunnel name gets a valid chain and a plausible page; an authenticated client gets the tunnel; a capture of both shows one certificate.
- A test fails when the temporary credential has a different issuer or validity window.
- The router enumeration test fails when a new public route is added.
- Two deployments present different chains and different names.

## Relations

PodUtils/podnet#168 asks the serve path to bound what it accepts before authentication and to drop capabilities. This group is the surface half of that request. PodUtils/podnet#466 scopes the relay contract that the cover site sits in front of.
````
