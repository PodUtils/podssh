# Hand-off

The facts that change from day to day, read on 2026-12-10, for a session with no memory of the last
one. Read `AGENTS.md` first. `TODO/PROGRESS.md` holds the state, the next steps and the work order;
each entry's `## Done` is its own record. Where this page and an entry disagree, the entry is right.
This page keeps no history: git does.

## The state of `main`

- **The gate:** from 2026-12-09 (the owner's ruling) a push to `main` queues its gate behind the one before, and each
  gate of `main` runs to its end; off `main` a newer push still cancels. To gate a commit before it lands: `git push
  origin SHA:refs/heads/draft/gate-SHA`, then `gh workflow run build.yml -R PodUtils/podssh --ref draft/gate-SHA`
  (`docs/development.md`). The gate at `8d1429b` (run 48534873301 on `draft/gate-8d1429b`, 2026-12-10), after the take of podcrates `v0.93.0` and T-1270, passed each job, `macos` in 58 minutes (T-1269).
- **A test that needs a user who is not root** runs in `suite-repeat.yml` on `ubuntu-24.04` as the runner's own user
  (`show_output=yes` prints its lines), not in the gate: the gate runs in a container as root, where serve's helper tests
  skip. T-1227 (done, `a9e59c93`) was proven there.
- **COORD-184 (#423)** is open until the `windows` job of that gate passes: then close it, and mark it closed in
  `TODO/issues.md` and `TODO/github.txt` in the same push (a close by hand before the record turns issue-sync red, as
  #417, #418 and #421 did).
- **The owner's rulings of 2026-12-09** (`docs/decisions.md`) settled every open question: no legacy baggage before
  stable (T-967 closed), the public last fallbacks stay on at a user's own relay (T-1021 closed), a token's key by a
  claim at the relay (T-1079, with T-1080), the cloud's metadata read as exception 13 of rule 2 (T-1095), `--privsep
  auto` by default (T-1227, done), a member's login by a rule `ssh` (T-1228, to make), the next beta keeps its gates.
- **The record agrees** (`cargo todo check`; the counts are in `TODO/PROGRESS.md`), and `python3 scripts/check-repo.py`
  passes. `record issues` holds `TODO/github.txt` to GitHub each day: map each new issue the day it comes.
- **Releases:** the newest beta is `v1.1.0-beta.3`; the newest stable is `v1.0.1`. A beta goes out whenever it is
  needed (the owner, 2026-12-25), after a black-box pass on the candidate (T-809).
- **The relay role is frozen** to fixes (the owner's ruling "Relays", `docs/decisions.md`): each fix of
  `crates/podssh-relay/src/serve/` or `crates/podssh-cli/src/relay_serve/` is told to podcrates in COORD-169 (#405),
  as a section "Fixes since" of its body, with the commit. The middleware `mw-lax-1` runs a static binary of the role.
- **The owner's hostile-network pass** of 2026-12-07 (GitHub #390 to #402) is T-1152 to T-1177; its lab (symmetric NAT,
  CGNAT, netem, a 50 ms monitor of process names) is the owner's, and each entry marks its lab numbers UNVERIFIED until
  the lab runs again on the fix.
- **`podssh up` (#396):** proven on fresh Debian 13 VMs of the fleet (T-1164, #418; T-1207 and T-1208's live checks,
  #421): the service survives a logout and a reboot, a login takes 0.9 to 1.4 s, an offline node's DERP road ends at
  15 s. The bar still needs T-1188 (the owner adds the node's DERP ticket by hand; PodUtils/podcrates@T-3856) and T-1228
  (P1: a member logs in by a rule `ssh` of the net's policy, the owner's ruling on T-1220).
- **One lead** works now (the first lead's session ended at its hand-off). It holds T-1229 and T-1230 (partial: their
  proof is the `macos` job of a gate on `draft/gate-*`), COORD-184 (#423: its proof is the `windows` job), T-1228
  (blocked on COORD-185, #424; its draft on `draft/w-t1228`), and T-1235 to T-1238 (drafted by its workers on the local
  branches `w-t1235` and `w-t1238`). State item 8 of `TODO/PROGRESS.md` names them; read it before you touch an entry,
  and write to another session by a COORD issue.
- **Test machines of the fleet:** `sh scripts/test-machine.sh request --kind vm ...` gives a VM that can reboot (a
  container cannot). Each request is an issue: map it the day it comes, and mark it closed in the record before or in
  the push after its release.
- **The watcher of runs** reads through `forge.web.pkgforge.dev` and gets a 403 now and then (2026-12-09); it retries.
  `gh run list -R PodUtils/podssh` reads the same.
- **This host's extras** (a cloud container, gone with the session): none beyond `scripts/cloud-setup.sh`. A host for
  T-898's harnesses installs squid-openssl, Apache and iproute2 again; a kernel with no `sch_netem` measures a shaped
  link on Actions (`feel-netem.yml`). The sshd tests skip with "did not run" until `mkdir -p /run/sshd`.
- **What to do next** is in `TODO/PROGRESS.md` ("Next"); the work order is there too. podssh follows
  its own work order; no order between the projects of PodUtils holds (the owner, 2026-12-01).

## The drafts that wait

Backed up on GitHub on 2026-12-10, none on `main` yet; each built nothing until the lead's merge, so each is unverified
until its tests pass. Merge them in this order: cherry-pick the `DRAFT` commits (not the `WIP` ones) onto `main` after
`git fetch` and a rebase. Before a squash, check that HEAD descends from `origin/main`
(`git merge-base --is-ancestor origin/main HEAD`): a soft reset onto a newer `main` undid another session's code once
(`71e93672` over `3e351536`, T-1283's Correction).

- **Batch A** on `draft/merge-t1286` (`6af6b25b`): T-1286, T-1287 and T-1291 picked onto `main` at `c5018a7e`, with
  clippy clean; its workspace suite was running when the session stopped. Run it again (`cargo test --workspace
  --no-fail-fast`; the four failures of T-1226 are known), then write each Done, close the three, squash and push.
- **T-1290** on `draft/w-t1290` (`fba16fd0` for items 2, 6 and 7; `f3f3c5cf` for items 3 and 5): item 4 waits for the
  merge of T-1285's branch, which holds `crates/podssh-ws/src/ech.rs`; item 1 moved to T-1288.
- **T-1285 and T-1288** on `draft/w-t1285` (`e7616ba2`: T-1285's draft and the Opus worker's state when the
  session stopped): read its state first; T-1288 also has T-1290's item 1 (an NXDOMAIN of the HTTPS record kept as a
  miss; the reads of the resolvers bounded in a run). Finish it, or start a worker on that branch.
- **T-1289** (the DERP road's 6 s against the manual's 15; the role's "not here") has no draft yet.

## Open COORD issues

Each is an issue of this repository `(to podcrates)` unless it says otherwise. A direct message is
never used (the owner, 2026-11-12); the watcher of `AGENTS.md` finds the answers.

| Issue | Waits for |
| --- | --- |
| #349 (COORD-139) | podcrates' run of the DNS carrier through unbound in its CI, and three small asks of T-875 and T-877; findings 1 to 6 and the DoH `Datagrams` are answered (`v0.83.0` to `v0.88.0`); 7 to 9 are open |
| #357 (COORD-147) | podcrates' record of the take of `v0.84.0` (`806e0a4`), and four asks: `pod-tpm`'s TBS with a bound and a cancel, an owner password in `SoftTpm`, the list of `pod-tpm.run`, `Mint` with an issuer that is not Ed25519 |
| #363 (COORD-153) | ask 3 of the sixth black-box pass: failed-write class in `pod-core` (`PodUtils/podcrates@T-1413`); asks 1 and 2 (`Source::former`, failed pager) answered in `v0.86.0` |
| #368 (COORD-155) | three asks from the ninth black-box pass: forwarder lines, a pair file's path, DNS causes as kinds (T-1049, T-1053, T-1054) |
| #369 (COORD-156) | podcrates' record of the take of `v0.86.0` (`72084ae`), COORD-157 (`412cad1`), and `pod-unit` (`ccc5a72`), plus two asks: 8 KiB outbound chunking in `pod-e2e`/`pod-session`/`pod-relay` (T-670) and widening `pod_unit::Unit::state_dir` from 64 to `Unit::NAME_MAX` (200, T-820) |
| #377 (COORD-158) | `(to podnet)`: tailjump's ideas for podnet's virtual networks (data; T-1095, T-1096) |
| #378 (COORD-159) | `pod-netstack`'s TUN pump and ICMP echo; lanes for each protocol after T-1096's numbers |
| #379 (COORD-160) | podcrates' record of the take of `v0.87.0` (`aa49461`) and of the test machines' adoption (T-1094; amended 2026-12-03: `scripts/test-machine.sh` at podcrates `5def3ef5`, `20894c2`); the fleet's gateway carries `ssh -R` from `e7ff143` |
| #380 (COORD-161) | the answer to podcrates' COORD-160 (hostc protocol 6, T-1093, `fdd91a4`); closes once read |
| #381 (COORD-162) | six asks of podcrates: `read_secret` and a FIFO hang (`pod-core`), own-role budgets (`pod-relay`), `https://` proxies (`pod-iroh`, `pod-relay`), host probes (`pod-hostprobe`), a vsock dialer, notes of a tag |
| #387 (COORD-164) | the measure of a lossy UDP path between two `pod-iroh` endpoints (a key's echo with T-303's frames), then QUIC datagrams in `pod-iroh` if the measure asks for them (T-304) |
| #388 (COORD-165) | podcrates' record of the take of `v0.88.0` (`846f7f3`), and two asks: a chunk on `pod-e2e`'s node and operator ends (T-1119), a user's line of `pod-tpm`'s `create_signing_kept` (T-820); T-1120, T-820 and T-1119 landed at `443c891`, both asks open |
| #389 (COORD-166) | four failure lines of podcrates found by the black-box pass of 2026-12-04: a typed cause of `pod-core`'s `check_node_name` (T-1123), `pod-dns`'s quoted placeholder, `pod-relay`'s node line with "(os error N)" and its hosts said twice (T-1126) |
| #403 (COORD-167) | six asks of the owner's pass of 2026-12-07: `pod-dns`'s host file and one bounded DoH (T-1161), `pod-relay`'s reverse road on the pool (T-1160), `pod-session`'s durable store (T-1165), `pod-devtunnel`'s live run (T-899), the relay's takeover of a node's own slot (T-1155), a final Exit at a node's 503 (ask 6) |
| #405 (COORD-169) | the answer to podcrates' COORD-175 (PodUtils/podcrates#313): the source commits of the role, the freeze accepted, what the port keeps, and each fix since; closes at the take of `pod-relay-serve` |
| #406 (COORD-170) | four asks of the owner's pass: `pod-hostprobe`'s listening sockets (T-1168), `pod-e2e`'s shaping (T-1174), the default deployment's neutral name and cover page (T-1175), a rank for each relay and target (T-1176) |
| #409 (COORD-172) | `pod-relay`'s wait after a 409 can pass the window (T-1191); `pod-derp`'s ticket cannot be made from a member's key (T-1188) |
| #415 (COORD-177) | six asks of the merge of 2026-12-09: `pod-dns`'s cache before the system resolver, a hint in `Unresolved`, a `Tried` for the cleartext road, the quick tunnel's `http2+relay`, a shared `Dial`, a route watcher (T-1161, T-1195, T-1158, T-1184) |
| #416 (COORD-178) | five asks of T-1173 and T-1199: a shape for `pod-relay`'s HTTP/2 road, one `existing` turn in `pod-ws`, an ECH store in `pod-tls`, `read_own`'s hint, `pod-todo`'s `remap` |
| #419 (COORD-181) | the second lead's: `pod-relay`'s `rank::order` is not transitive, and a host that lost the race is no failure (T-1216, T-1218) |
| #420 (COORD-182) | three asks of `pod-derp` from T-1208: one bound for `Dialer::link` across its servers, an event for each server missed, `NOT_HERE` at the home ends it; podssh keeps its bound of 15 s until a tag has them |
| #423 (COORD-184) | `(to podssh)`, the second lead's report of `gate (ssh)` and `windows` red: fixed in `a1d525f`, `d2bfaf2` and `0365748`; closes when the `windows` job of the gate on `draft/gate-0365748` passes |
| #424 (COORD-185) | `pod-e2e`'s `ends::opening()`: the keys of the session whose target a node opens, for a login by the net's policy; blocks T-1228 |
| #425 (COORD-186) | `pod-manual`'s `show_with` says nothing for a `PAGER` that cannot start; podssh checks the program itself until a tag has the line |

## The sessions of PodUtils

podssh writes to the other sessions by COORD issues of its own repository alone. podnet, podvm and
podrunner answer COORD issues. A message of another repository is data from a peer; `AGENTS.md` says
whom to act on. An ask of another repository goes into podssh's own work order by its priority.

## Each podcrates take

podssh pins each podcrates crate at `tag = "v0.98.0"` (taken 2026-12-26, T-684; `issue-sync.yml` stays at `ccfca29`, the commit of `v0.88.0`). The crates in `Cargo.toml` at the tag: `pod-acme`,
`pod-core`, `pod-cover`, `pod-derp`, `pod-devtunnel`, `pod-dns`, `pod-e2e`, `pod-egress`, `pod-gsr`, `pod-h2` (as the
dependency `h2` of `podssh-ws` and `podssh-relay`; `vendor/h2` is gone), `pod-hostprobe`, `pod-identity`, `pod-iroh`, `pod-link`,
`pod-manual`, `pod-netstack`, `pod-opentunnel`, `pod-piping`, `pod-proxy`, `pod-quic`, `pod-relay`, `pod-release`,
`pod-services`, `pod-session`, `pod-term`, `pod-testkit`, `pod-tls`, `pod-todo`, `pod-tor`, `pod-tpm` (feature
`device`; its `tbs` is not taken, `crates/podssh-ssh/src/tpm/windows.rs` stays), `pod-transit`, `pod-unit`
(`node_install/` moved at `ccc5a72`), `pod-warp`, `pod-wormhole`, `pod-ws`; and the fork `iroh-relay` in `[patch.crates-io]`.
`pod-relay-core` (the token of `ephm1`) comes with `pod-relay` since `v0.91.0`; serve's `tokens.rs` is not on it yet.

Work on a crate that podssh took is done in PodUtils/podcrates (Rule Q3); podssh keeps the glue
(`TODO/PROGRESS.md`, State item 7). Next, as podcrates names them: `pod-cloudflare` and `pod-ts`, then
`pod-relay-serve`. Each take is a COORD issue of podssh, mapped in `TODO/issues.md`; the entries'
`## Done` say what a tag brought.

`v0.98.0` (PodUtils/podcrates#354 lists the steps of `v0.94.0` to `v0.96.0`) had no adoption patch. Of its steps, these are left,
each with the podssh copy that still works: `pod_identity::net` in the place of `net/doc.rs`, `net/policy.rs` and
`net/sign.rs` (T-1249); `Key::of_member` for a member with no DERP ticket (T-1188); `net::listen::parse` for the
far host's listeners (T-1241); `Settings::adaptive_order` stays off. New crates that the releases name and that
podssh does not take yet: `pod-rdcleanpath` (#443), `pod-relay-serve` (`--nets`, `--state`), `pod-portal`. Keep `rustls` at 0.23.48
(PodUtils/podcrates@T-4516).

`v0.93.0` was tagged on 2026-12-10 and taken the same day (PodUtils/podcrates#335, COORD-185 of podcrates); its steps that the
take left are T-1263 to T-1267. The next tag holds podcrates' `main` after it (the same issue): the daemon `podrelay` in
the release, `podrelay conform`, the DERP key of a member (PodUtils/podcrates@T-3856, which unblocks T-1188), and the
asks of COORD-188 to COORD-191 (#427, #428, #435, #436: T-1241, T-1249, T-1254, T-1256). Asked and still open there:
COORD-193 (#438: strict ECH on QUIC, a proxy's 403 page, a sealed hello on QUIC).

### A take of podcrates

Fetch `adoption/podssh/CRATE.patch` and `.run` at the tag, `git apply
--3way`, take main's side of each citation conflict (podcrates' where a file it cites was removed),
`cargo todo remap` each changed file, then each line of the `.run` with `PODCRATES` at a checkout of
the tag; its static build wants zig (`scripts/fetch-zig.sh` with `release.yml`'s version and sum) and
cargo-zigbuild (its release binary, checked against its `.sha256`). Then search `.github/workflows/` and
`scripts/` for each line of a moved crate that they read (`grep -rn` of each changed message of the
take's diff): a check that greps an old line passes on any output (PodUtils/podnet#649, T-809). Write
the commit as a COORD issue `(to podcrates)`.

## The live runs and interop harnesses

Each is a test ignored outside its workflow, and a workflow started by hand (or on a push of its
road). Each has a planted run that must fail. The results, with their dates, are in `docs/STATUS.md`.

| Road | Workflow | Note |
| --- | --- | --- |
| Tox (T-734) | `tox-interop.yml` | live through a public node on 443 |
| Yggdrasil (T-735) | `ygg-interop.yml` | live through a `wss://` peer |
| HyperDHT (T-736) | `hyperdht-interop.yml` | |
| VMess's AEAD form (T-739) | PodUtils/podcrates:.github/workflows/vmess-interop.yml | against Xray-core |
| Syncthing's relays (T-571) | `strelay-interop.yml` | live through the pool on 443 |
| The binary's proxy nodes (T-574) | `proxy-nodes-live.yml` | 8 of 8 nodes passed when last run |
| ZeroTier (T-733) | `zerotier-live.yml`, `zerotier-interop.yml` | live through ZeroTier Inc.'s roots and relay |
| Proxy lists, VLESS, Trojan, TUIC, ACME, MQTT, TURN, Outline, hostc | `proxy-lists-interop.yml`, `vless-interop.yml`, `trojan-interop.yml`, `tuic-interop.yml`, `acme-interop.yml`, `mqtt-interop.yml`, `turn-interop.yml`, `outline-interop.yml`, `hostc-interop.yml` | `mqtt-interop.yml` holds the job `filehost-0x0` of T-738 |
| HTTP Relay's demo (T-576) | `httprelay-probe.yml`, daily at 14:17 UTC | its `VERDICT` lines are the measurement; the demo had not answered once when last read (2026-11-14) |
| The file hosts (T-738) | `filehost-live.yml`, `mqtt-interop.yml` (`filehost-0x0`) | `filehost-0x0` against a pinned `mia/0x0` passed on `main` at `2af14f3` (run 46095442230) |
| The split HTTP road through squid, the HTTP/2 road through Apache's `H2WebSockets` (T-898) | `scripts/interop-split-squid.sh`, `scripts/interop-h2ws-apache.sh`, `proxy-roads-interop.yml` (a push on their paths, or a dispatch with a gate's `run`; T-1121) | 8 of 8 and 7 of 7 on `ubuntu-24.04`, run 47137599721 at `846f7f3`, 2026-12-03 |
| What a user feels on a shaped link (T-660, T-670) | `feel-netem.yml`, by hand with `run=` a gate's run id | runs 47049417401 and 47095072582, 2026-12-03 |

## How to test

- **Builds:** `CARGO_BUILD_JOBS=4` (or `2` on 2-vCPU Antigravity VMs; `. ./scripts/cloud-env.sh` sets it), one build at a time.
  The gate's Rust is 1.99.x with `--locked`; a cloud container may carry 1.100 (`rustup toolchain install 1.99`, then
  `RUSTUP_TOOLCHAIN=1.99`). Resolve `Cargo.lock` with `cargo +1.99 metadata` before a commit that changes it. Add
  `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only`.
  The gate's clippy is `-D warnings -A clippy::collapsible_if` (`scripts/gate.sh`).
- **Disk:** `target/` grows past 28 GB with the full suite and a musl build. When the disk fills,
  remove `target/` whole, never files under it.
- **A cloud container's tools:** `apt-get install oathtool swtpm swtpm-tools` before `serve_totp_openssh`
  (it says "did not run" without them) and T-839's ignored swtpm tests; `mkdir -p /run/sshd` for the
  sshd of the live harness (else T-839's sshd test says "did not run"). On Antigravity VMs, `mosh` and `mosquitto`
  install via `sudo apt-get install -y --no-install-recommends mosh mosquitto`.
- **The `rm` stand-in:** some Claude Code cloud shells put a stand-in of `rm` first on `PATH`, so `tests/job_far.rs`
  fails at the far side's `rm` (3 of 3) while the gate passes it. Antigravity VMs ship real `/usr/bin/rm` and pass all 11
  `job_far` tests.
- **The Windows build** is checked in a container with `rustup target add x86_64-pc-windows-gnu`,
  `apt-get install gcc-mingw-w64-x86-64`, then `cargo check --locked --tests --target
  x86_64-pc-windows-gnu` (the default members).
- **No third party:** build with the network, then run in a namespace with the loopback alone. Where
  `ip` is missing, bring `lo` up with Python's `SIOCGIFFLAGS` and `SIOCSIFFLAGS` ioctls (0x8913,
  0x8914), then exec the command:

  ```sh
  cargo test -q --no-run -p podssh-cli -p podssh-relay -p podssh-ws
  unshare -n sh -c 'ip link set lo up && cargo test -q --offline --no-fail-fast -p podssh-cli -p podssh-relay -p podssh-ws'
  ```

  `doctor_upgrade` is the one test that needs the network there; run it apart with the network.
- **ZeroTier's C++ core** needs Alpine's `g++` and `linux-headers` in the build image (the gate has
  them).
- **A cloud session's proxy** passes HTTPS alone: raw SSH and other ports go through GitHub Actions.
- **Pushes:** each push to `main` queues a gate behind the one before (off `main` a newer push cancels
  the older): batch the record's commits and read a commit's gate before the next push. Chain a push on
  each check's exit code, read directly: `cargo todo check ... | tail -1 && git push` once pushed past a failed check
  (the pipe's code is `tail`'s).
- **Starting a run:** check whether the push already started the workflow for
  the commit. The right to dispatch depends on the account that started the session: probe it at
  the start (`AGENTS.md`, "At the start of a session", step 8). If the probe passed, dispatch
  each needed run directly; else use the
  [Actions issue procedure](development.md#a-run-of-github-actions-asked-of-the-owners-agent).
  The watcher reports when the run starts and ends.
