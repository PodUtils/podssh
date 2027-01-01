The first stable release, `v1.0.0` (milestone M9): its publication, and the
check of its published assets from end to end, with no human.

# T-250: Publish v1.0.0, the first stable release

**Source:** the operator's rulings of 2026-10-08 (`docs/decisions.md`): one
release only, `v1.0.0`, after every entry except the relay's; no beta, no
release between entries, and one tag, checked before and after.
**Category:** release
**Milestone:** M9
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podssh has no release. Testers use the CI artifact of a push, and the work
of M3 to M8 and of the backlog reaches users only with a release.

## Premise

Read: `.github/workflows/release.yml` builds and checks the binaries, and
publishes them for a tag (`docs/development.md`, section "Release builds").
A release run is long, and it takes CI from the work: the operator wants one
release, at the end. Provenance (T-210), signed checksums (T-211) and the
new targets (T-218) are inputs.

## Approach

1. Inputs: each entry of `TODO/` is done, except the entries that wait for
   the relay's operator (`TODO/PROGRESS.md`); T-210, T-211 and T-218 are
   done; the gate is green; the check of T-251 passed before the tag.
2. Set the version to `1.0.0` in `Cargo.toml`. Write docs/releases/v1.0.0.md:
   what works, the targets, how to check a download, and the entries that
   wait for the relay. The draft notes of the dropped beta can help
   (`git show b1b111b:docs/releases/v0.1.0-beta.1.md`).
3. Tag `v1.0.0` once, and push the tag. Do not tag a candidate first: one
   release run only.
4. Run the check of T-251 on the published files. A defect found then is a
   new entry: repair it, and publish `v1.0.1` by the same steps.
5. Comment on and close each GitHub issue whose entries are done
   (`TODO/RULES.md`). Update the install lines of `README.md`,
   `docs/STATUS.md` and `TODO/PROGRESS.md`.

## Decision

The operator ruled on 2026-10-08: tag `v1.0.0` directly, checked before the
tag on the gate's artifact and a local build, and after it on the published
files; a defect found then goes into `v1.0.1`. A release candidate lost: it
costs one more release run.

## Prove

```sh
gh release view v1.0.0 -R Azathothas/podssh --json isPrerelease,assets --jq '.isPrerelease, (.assets | length)'
sh scripts/release-check.sh v1.0.0; echo "exit=$?"
```

The release is not a prerelease, and has a binary for each target,
`SHA256SUMS` and the signatures. The check of T-251 exits 0 on the published
files, and its result is in `docs/STATUS.md`.

## Start condition

Each entry of `TODO/` is done, except the entries that wait for the relay's
operator, the entries that the operator holds (Q32) and the work parked
behind them (`TODO/PROGRESS.md`), and the check of T-251 passed before the
tag.

## Done

2026-11-01, partial: step 2. The version 1.0.0 in `Cargo.toml` and both lock files, the README's
`T=v1.0.0`, and `docs/releases/v1.0.0.md`: the files, how to check a download, the sizes of the
dry run of `4e79a1f` (the code of `v1.0.0-beta.4` but for the version), what works, how it was
checked, and what is not in it (the relay's operator's items, Q32's holds, T-328 and T-376, the
outside refusals of railway.new and the IRC networks, the platforms' signatures). `podssh
--version`: `podssh 1.0.0`; the CLI's tests of update, binary_streams and doctor: 7, 13 and 16
passed; the banner's test passed. The tag waits for `v1.0.0-beta.4` (after 2026-11-02 01:44 UTC)
and for the whole release check at this commit (T-251).

2026-11-03, done. Step 3: `v1.0.0` is tagged at `35a0d19` and published, not a prerelease
(https://github.com/Azathothas/podssh/releases/tag/v1.0.0, 2026-11-02 02:07:07 UTC), by the
release workflow's `publish` on the branch `release/v1.0.0` at that commit (run 41374973405)
and the tag's run (41374990313), once the check of T-251 had passed at that commit; twelve files:
the eight binaries, `SHA256SUMS`, its signature, the provenance and the licenses. Step 4: `sh
scripts/release-check.sh v1.0.0`, from a worktree of the tag on this cloud session's host, with
cosign 3.1.4 and gh, and the ACTIONS rows' runs at `35a0d19`, the tag's run, and the proofs
(41376232083) and update (41376235134) after the publication: 43 passed, 6 skipped (each named),
PASSED, exit 0. Among the rows: the sources (the twelve files, the signature of `SHA256SUMS` by
`release.yml` at `refs/tags/v1.0.0`, the provenance of each of the eight binaries, each against
its sum), the short form and the sandbox's check on the published binary, `update --check`,
throughput (the relay's loop: p50 1.81 MiB/s), `cp` of 200 MiB (53 s up, 78 s down),
`reverse.two`, `iroh.n0`, headscale, and the 19 ACTIONS rows; the skips: railway (T-422),
`irc.live` (each network turned the relay's address away, T-425; `irc.image` passed), the direct
throughput cell (Q38), `serve.box` and `reverse.boxes` (Q32), the tailnet (Q40). Its table is in
`docs/STATUS.md`, "The release check". The row `update.check` named the binary by its temporary
path, so the script now strips the run's directory from that line. No defect of `v1.0.0` was
found by the check; those of its testers (GitHub #83 to #111) go into `v1.0.1` (T-584). Step 5:
the issues of the testers were closed with their entries; the install lines name `v1.0.1` since
T-584's step 1.

# T-251: The check of a release from end to end, with no human

**Source:** the operator's rulings of 2026-10-08 (`docs/decisions.md`): what
"verified end to end" means, and that it runs before the tag and after it.
**Category:** measurement
**Milestone:** M9
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The release workflow checks each binary's links and builds, and runs no
session. Nothing runs the binaries of a release against real servers before
users do.

## Premise

Read: the release workflow checks `NEEDED` and the interpreter with
`readelf`, and the C runtime with `dumpbin` (`.github/workflows/release.yml`).
The gate runs the binary against OpenSSH and Dropbear in a container, and
CI keeps the static binary of each push as an artifact (`scripts/gate.sh`).
The box models the target sandbox (`scripts/test_in_box.sh`).
`scripts/sandbox-check.sh` measures one host (T-006).

## Approach

1. A script, scripts/release-check.sh, with two sources of binaries: before
   the tag, the artifact of the gate's last push and a local Windows build
   (`--local`); after the tag, the published files of a tag (`TAG`), with
   `SHA256SUMS`, the Sigstore signatures (T-211) and the provenance (T-210)
   verified first. Each check has a time limit; read each exit code
   directly.
2. The checks:
   - the commands of `README.md`, and `podssh doctor` (exit 0);
   - `podssh proxy github.com 22`: GitHub's banner through the live relay;
   - `podssh ssh -T git@github.com` with a throwaway key: `Permission denied
     (publickey)` through the relay;
   - a session with a pty, and an exec, to railway.new through the relay, and
     to a tailnet host with `--direct` (throwaway keys);
   - the reverse road: two sessions at once from one box to a node in another
     box (the script of T-085);
   - `podssh serve` in the box: `vi`, `less` and Ctrl-C (the route of T-248);
   - `podssh cp` of 200 MiB each way, with equal digests;
   - a session that survives a killed relay connection (T-156);
   - `podssh pipe` with `stdio`, `exec:` and `unix-connect:`.
   - the live parts that the entries left to this check, each named in its
     `## Done`: among them the throughput run of T-157 with
     `PODSSH_THROUGHPUT_MIB=100` (500 MiB a direction in each cell, n0's iroh
     relays and the operator's SSH host: the operator, 2026-10-10, Q38), the
     IRC runs on undernet, libera and OFTC (Q39), the Tailscale runs with the
     auth key file of `.env/` (Q40), `scripts/chat-in-boxes.sh` (T-099), and
     `scripts/irc-in-image.sh` with its plant (T-252), whose step then joins
     the gate, and the exit status of an interactive login shell on a
     tailnet host with `--direct` (T-026): `exit 7` through `podssh ssh -tt`
     and through OpenSSH's `ssh -v -tt`, whose log names each `exit-status`
     request; its result corrects that row of `docs/STATUS.md`.
3. Hosts: this Windows host (the Windows binary, natively), a fresh Linux
   container, and the box like the target sandbox. The other targets: the
   short form (`--version`, `man --no-pager`, `keygen`, `proxy github.com
   22`) in the release run, on their own runners (T-218).
4. Record each result, with its source and the date, in `docs/STATUS.md`
   (a section "The release check").

## Decision

2026-11-01: the planted runs that the entries left to this check become files, one for each
plant: a file `ID.plant` in `scripts/plants/` (its entry, its group, the command of the check,
and the line that the failed run must print) with `ID.patch` beside it (the defect, a diff that
`git apply` takes) or a switch of its harness (`ENV`). `scripts/plant-each.sh` applies each, runs
its check with a time limit, reverts it, and passes only when each check failed and printed its
line; `.github/workflows/plants.yml` runs the groups in the build image (or, for a group named
`host...`, on the runner, for the box and the server images). Lost: the planted runs by hand,
edited and reverted in a session, which T-250 could not run again after the tag and which a
session's end loses half done; and a switch for each plant in the code, which would ship.

2026-11-01: the script of item 1, `scripts/release-check.sh`, with its catalog
(`scripts/release-check-catalog.sh`), its parts (`scripts/release-check-sources.sh`,
`scripts/release-check-here.sh`, `scripts/release-check-node.sh`, `scripts/release-check-actions.sh`)
and its reader of GitHub's public API (`scripts/release-check-api.py`):

- The sources. `--local --binary PATH`: the gate's static binary of the last push (the artifact
  `podssh-x86_64-unknown-linux-musl` of `.github/workflows/build.yml`; `gh run download` needs a
  login, so the script takes the file and fetches nothing), and a build of this host (`--build`
  PATH, else `cargo build --release` with the `RELEASE_FEATURES` of `.github/workflows/release.yml`);
  the tree is clean at the artifact's commit. `TAG`: the files of the release, from GitHub's
  download URLs as `README.md` fetches them (or `--dir DIR`, a copy). Then, before any binary runs:
  `SHA256SUMS` names the 8 binaries of the release once each; cosign checks its signature
  (`release.yml` at the tag); `sha256sum -c`; `gh attestation verify` of each binary with the
  bundle (`release.yml` at the tag, the tag's commit), as `.github/workflows/release-proofs.yml`
  does; the tag's commit from the API and from git agree; each Linux binary is static and of its
  machine. A missing cosign, gh or readelf is a FAIL. A row of the sources that fails stops the
  run: it prints "no check ran" and exits 1. That is the Prove's plant: a byte changed in a binary
  of `--dir` fails `sums.check`. Before the tag no `SHA256SUMS` exists: `sums.check` is a SKIP that
  records the artifact's digest and names T-250, unless `--sums FILE` gives one (the plant of
  `--local`). Lost: the digest of the artifact's zip from the API, which needs the zip, and so a
  login, and proves the zip, not the binary.
- One catalog of rows: the ID, the modes, the entry, the place, the limit and what makes it pass.
  A row that the run owed and did not make fails, so a check cannot drop out unseen, as the gate's
  steps cannot (`scripts/check-scripts.py`); `--list` prints the catalog. The states: PASS, FAIL,
  SKIP (only a row that the catalog marks, its reason naming the entry or question that holds it:
  T-248 and T-085, held by the operator, Q32; the operator's tailnet, Q40, where headscale stands
  in; the throughput run's direct cell, Q38), and ACTIONS.
- The ACTIONS rows: what GitHub's runners make (Windows and macOS, the box and the chat between
  boxes, WARP, Cloudflare's edge, the forwarders of GitHub #59, the live relay from GitHub's
  network, the planted defects, the 8 targets of the release, the proofs and `podssh update`). The
  script starts no run. A row with no `--actions-run NAME=ID` stays ACTIONS and says the command
  that starts its run. With one, the API's run and jobs, read with no token (gh's login only where
  the API refuses the address): the row passes only for a run of its workflow, completed, at the
  commit under check, whose named jobs each passed; a run of a tag's checks started on main counts
  once the release was published. Lost: starting the runs from the script, which needs a token
  that may start workflows and holds one process for up to an hour a run; and `gh run view`, which
  needs a login that a host may not have.
- The exit: 0 only when no row failed and each ACTIONS row was read; 1 when a row failed; 3 when
  none failed, but an ACTIONS row was not read or `--only` ran a part. Lost: 0 with ACTIONS rows
  listed, which a run that read no Windows result would pass.
- On this host, for each binary: `scripts/release-short.sh --net`, `scripts/sandbox-check.sh`
  (`doctor --full`, `proxy github.com 22`, `ssh -T` and `-tt` to GitHub's refusal, the prompts,
  OpenSSH with podssh as its ProxyCommand) and README's first steps. On the binary that ships (the
  artifact, or the published binary of this host's machine): `pipe` with `exec:cat` and with
  `unix-connect:` to a server of Python's; a pty and an exec to railway.new through the relay; a
  node of the live relay in front of this host's sshd, one session and then two at once, and `cp`
  of 200 MiB each way through it (the reverse road on one host: T-085's two boxes are held); a node
  of the iroh road through n0's relays (Q50); the same static binary in a fresh container of the
  box's Alpine on this host's network; `podssh update --check` after the tag; `podssh chat --irc`
  on OFTC, else libera, else undernet (Q39), where one network that takes the relay's address
  passes, as which networks take it is theirs to say (`docs/irc.md`); `scripts/irc-in-image.sh`
  in the build image; `scripts/ts-headscale.sh`, where exit 3 (only the live relay's three runs
  left to `actions.headscale`) passes; and T-157's throughput run at 100 MiB a run with n0's
  relay. The build of this host runs the first three: the live runs, each of minutes and of
  hundreds of MiB through the relay, run once, on the binary that ships. Lost: each run on each
  binary, twice the time and the relay's bytes for a build that ships nowhere.
- The runs that wait for undernet's route (T-095's pair, T-097's 1 MiB, T-098's idle session) run
  against ngircd in the build image, a server that podssh did not write; the public networks get
  the binary's one short run (Q39). undernet throttles the relay's one address (465, measured on
  2026-11-01).
- railway.new: its output holds a claim URL, so no line of it is shown or kept. Its refusal of an
  anonymous visitor fails the row, with that reason: a check that did not run is no pass.
- The forward cell of the throughput run through the relay's loop is a row of its own, which
  fails while `crates/podssh-cli/tests/throughput_live.rs` has no such cell.
- Each podssh of a check has a home and a cache of the run: its relay token is minted, used and
  removed with the scratch directory, and a pair is revoked at the end, also at an early exit. The
  table holds no path of the host: each path of the command line is PATH.

## Prove

```sh
sh scripts/release-check.sh --local; echo "exit=$?"
```

The script exits 0 only when each check passes on each host. Planted
defect: change one byte of a checked binary; the checksum step must fail,
and nothing runs. T-250 runs the same script on the published files.

## Start condition

Each entry of `TODO/` is done, except the entries that wait for the relay's
operator, the entries that the operator holds (Q32) and the work parked
behind them (`TODO/PROGRESS.md`).

## Correction

2026-10-09 (the operator's decision of that day, `docs/decisions.md`):
from T-136 on, an entry closes with the native tests, and the other parts
of its Prove wait for this entry. Before the release check, run them: the
whole gate in the build image (`sh scripts/dev.sh check`, the interop
against OpenSSH and Dropbear with it), then each planted defect that the
`## Done` of such an entry names as waiting. A failure is repaired, and its
entry gets a `## Correction`, before the tag.

2026-10-30 (T-218): the short form of item 3 is `scripts/release-short.sh
BINARY --net`, and each job of the release runs it on the binary's own
platform. The script of item 1 keeps the name scripts/release-check.sh.

2026-10-31, the operator's rulings of that day (`docs/decisions.md`) and the
study of stand-ins. The check runs from a cloud session, where item 3's
Windows host is not:

- the Windows and macOS parts run on GitHub's runners (windows-2025,
  macos-15), where the console checks already run (`.github/workflows/build.yml`),
  and the container parts (a fresh container, the box, `chat-in-boxes.sh`,
  `irc-in-image.sh`) with Podman here or on an ubuntu runner, from a workflow
  started by hand;
- the Tailscale runs and T-026's exit status run against T-334's headscale,
  in place of the operator's tailnet and the key of `.env/`;
- the throughput run's forward cell goes through the relay's loop of Q42 at
  100 MiB a direction, as a lower bound, and the direct cell is named as not
  run; T-335's repair comes first, so that the relay cells cross a relay;
- T-062 runs with the loop.

## Done

2026-11-01, partial: begun. `scripts/plant-each.sh` and `.github/workflows/plants.yml`, and the
first plants: `t360-record-row` (T-360, a row of `TODO/github.txt` removed: `cargo todo check`
names #62; caught here, `sh scripts/plant-each.sh --here t360-record-row`) and
`t252-irc-plaintext` (T-252, the harness's switch). The runner's own plants, here: a check that
passes with its plant is MISSED, a patch that no longer applies is STALE, a failure without the
named line is MISSED, and the runner then exits 1.

The live runs of T-154 and T-155 here (`cargo test -p podssh-cli --test node_live -- --ignored`,
2026-11-01): each overflowed its test thread's stack, 2 MiB, as the layer resumed; the binary runs
its dispatch on a thread of 16 MiB (`crates/podssh-cli/src/main.rs`), and the tests now run the
layer on a thread of that size (`on_the_binarys_stack`). Then T-155's run carried 200 MiB each way
whole in 720 s, but with 0 moves where the test wants 6: through this host's egress each link
ended after about 40 s ("the link ended with no word from the far end"), 20 times, each resumed
within 1 s, so no link came near the relay's 64 MiB. The run from GitHub's network decides it:
`relay-live.yml` takes `node_live` now.

T-154's live run here after the repair: `an_idle_session_through_a_node_lives_10_minutes` passed in
604 s, a session idle 600 s through a node and echoed after the wait, with 2 lines of loss and
resume.

The IRC runs through the live relay here (T-091 to T-098; Q39, short runs, a throwaway nick and
channel each): `live_irc --target irc.undernet.org` registered (no IRCv3, so no echo to prove a
message: exit 70, as `docs/irc.md` says of undernet); libera answered 465 on 6667 after its MOTD,
and K-lined the relay's address on 6697 (`podssh chat --irc`, "Closing Link: ... (K-Lined)"),
where it worked on 2026-10-10; OFTC on 6697 joined a throwaway channel and sent (no
`echo-message`, as before), and lost the link on 6667 before `001`. The live pair of T-095 then
got 465 from undernet for both of its clients, its throttle of one address. The pair, 1 MiB on
undernet (T-097) and the idle session of T-098 wait for a route whose address these networks
take.

2026-11-01, later, from a cloud session: the plants of `draft/t251-plants` carried onto `main` at
`da543fd` (`draft/t251-plants-2`), the plant of T-153 made again against `closes.rs` (T-410 moved
`ReopenSession`). `plants.yml` on it (run 41305692603): the groups each-a, each-b, cli-tests,
record, ssh-keys, ssh-pty, ts, resume, resume-cli, irc and host-chat passed on GitHub's runners,
each plant caught.

The box like the target sandbox does not run on GitHub's runner: its probe of `/dev/tty` waited 40
minutes there, so it never measured podssh (T-415, with a diagnosis). It runs in this session
instead, as the Correction of 2026-10-31 allows: the session's only way out is a TLS-reading
proxy on its loopback, so `scripts/test_in_box.sh` now builds the images on the host's network with
that proxy's CA, the box's proxy carries each CONNECT that its policy takes on to it
(`scripts/box/proxy.py --upstream`, through `scripts/box/forward.py` on the podman bridge), and
podssh in the box trusts that CA, which the run says; `scripts/box/build-podssh.sh` passes the
proxy and its CA into the build image. Then the box matched the sandbox on every property, and
each run passed here: default and nolisten, `sandbox-check: 14 ok, 0 FAIL, 1 skip`; tt, the exit
status 7, vi, less, top and Ctrl-C. The plants of the groups host-box and host-nolisten run here.

2026-11-01: `scripts/release-check.sh` and its parts (the Decision of 2026-11-01), merged from
`draft/t251-release-check`, the section "The release check" of `docs/STATUS.md`, and its run in
`docs/development.md` ("Release builds"). Measured in this cloud session, each part on its own;
no whole run yet, as the tag's commit does not exist:

- `--list`, `--list --local` and `--list v1.0.0-beta.3`: each row of the catalog, with the NAME of
  each ACTIONS row and the command that starts its run.
- The sources after a tag, on `v1.0.0-beta.3` with cosign v3.1.4 and gh: each of the 12 files,
  the release's kind (a prerelease, as the tag's form wants), the tag's commit `54d89a0` as git
  says, `sums.names`, the signature of `SHA256SUMS` by `release.yml` at the tag, 8 binaries against
  `SHA256SUMS`, the provenance of 8 of 8, and 4 of 4 Linux binaries static, each of its machine;
  then `update.check`: "podssh update would replace ... with podssh-x86_64-unknown-linux-musl of
  v1.0.0-beta.3". The plant, one byte of a binary changed: `sums.check` FAIL, "no check ran",
  exit 1.
- Before the tag, with `main`'s static binary built with release.yml's features (`iroh,warp`):
  `short`, `sandbox`, `readme`, `pipe`, `reverse.two`, `iroh.n0`, `container.short`,
  `container.sandbox` and `cp.200mib` passed. `railway` failed: railway.new refuses an anonymous
  visitor for now (not podssh's). `irc.live` failed: the relay's exit address is K-lined at libera,
  G-lined at undernet, and OFTC's TLS ended (not podssh's; T-252's harness in the build image is
  the IRC check). `irc.image`: `scripts/dev.sh run -- sh /work/scripts/irc-in-image.sh` passed,
  ngircd over plain text and TLS, 4 tests, in 4 min 47 s. `throughput` and `throughput.loop`: the
  run at 100 MiB with n0's `use1-1` passed in 3,087 s, the cell through the relay's own loop with
  its figures (`docs/STATUS.md`, "Throughput, measured"); the row now wants the cell's figures, not
  its name. `headscale`: `scripts/ts-headscale.sh` exited 3, as the row passes it, in 7 min: 11 passed
  (tcp and relay mode, 1 MiB each way, the bound, an ephemeral node, exit 7, a DERP link dropped and
  back, no key in any output), and the live relay's 3 left to `actions.headscale`, as this host's
  egress shows the relay with a certificate of its own CA, which the fork's roots do not hold.
- A run with no `--build` began `cargo build --release` in its own worktree, beside a measurement
  and on a nearly full disk; it was stopped. The release check's run passes `--build` or has the
  disk and the time of a release build.
- The ACTIONS rows against real runs: `box.yml` (run 41314911742) and `plants.yml` (run
  41315851930) at `bb46515` were read through the public API with their jobs' names (`box (tt)`,
  `plants (copy)`), and refused for a check at `d123501` ("it ran at bb46515, not d123501"), one
  job named while it still ran. The run of each ACTIONS row at the tag's commit is the run before
  the tag.

The merge left `scripts/interop-ptyrun.sh`, a part of `scripts/interop.sh` that printed
`ssh.pty.driver`, out of `scripts/interop-baseline.txt`, and the gate failed at `fff2252` on
`cargo test -p podssh-todo --test interop` (run 41323161424: record, release, Windows and macOS),
which the merge did not run here; each interop row of the release step passed. The part now only
runs the driver, a `support` file, and `interop.sh` prints the driver's line again.

The box runs on GitHub's runner since T-415: `box.yml` at `bb46515` (run 41314911742), default,
nolisten, tt and chat each passed; `plants.yml` at `bb46515` (run 41315851930): each of the 16
groups passed, so each plant was caught, host-box and host-nolisten among them.

2026-11-01, the runs before `v1.0.0-beta.4`'s tag: the ACTIONS rows at `889fda2` (the product code
of `1bafa9d`): update, service, doh, hop, forwarders, quick tunnel, WARP, relay's backpressure,
headscale and release passed; node_live failed on railway.new's limit (T-422). The local run at
`74974dd` (the dry run's static binary, run 41341493345, and a release build here): 17 passed, among
them throughput and its loop cell (p50 1.96 MiB/s), headscale (exit 3 as the row wants), irc.image,
reverse.two and iroh.n0; failed: `sandbox` and `container.sandbox` (T-424, a real defect, repaired),
`irc.live` (T-425), `cp.200mib` (this host's disk filled: "No space left on device"). The rows
again at `4e79a1f` (run 41346815789's binary and a build here): 16 passed, `sandbox` 15 ok and
`container.sandbox` 14 ok, `cp.200mib` 200 MiB up in 53 s and down in 76 s with equal digests;
`irc.live` failed (T-425's repair came after it); `railway` a SKIP (T-422).

The runs at `e3f90ca`, the commit of 1.0.0 (2026-11-01): in Actions each passed but
`update-live.yml` (T-426); the local check, stopped once T-426 was found, had `irc.live` failing
on libera's stalled TLS (T-425) and `headscale` failing as `scripts/ts-headscale.sh` took its build
from `target/` while the run set `CARGO_TARGET_DIR` (the check runs from a worktree, and shares the
main build directory so as not to fill the disk): it takes the build from `CARGO_TARGET_DIR` now.

The whole run before the tag of `v1.0.0`, at `35a0d19` (2026-11-01, from a worktree of that commit,
the build directory shared): the release's dry run (run 41355870015, its static binary and its
`SHA256SUMS`) and a release build here, with each ACTIONS row's run at that commit:
`release-check: 40 passed, 5 skipped (each named above). PASSED.`, exit 0. The five SKIPs: railway
(railway.new's limit, T-422), the direct throughput cell (Q38), `serve.box` and `reverse.boxes`
(Q32), the tailnet (Q40, headscale stands in). Among the rows: throughput with its loop cell (p50
2.16 MiB/s), `cp.200mib` (up 55 s, down 79 s, equal digests), reverse.two, iroh.n0, headscale,
irc.image and irc.live (OFTC took it), and each of the 19 ACTIONS rows. The table is in
`docs/STATUS.md`, "The release check". The plant of the Prove, one byte of the artifact changed:
`sums.check` FAIL, "no check ran", exit 1. The run after the tag is T-250's.

# T-422: railway.new refuses anonymous visitors for hours, and two checks of the release fail on it

**Source:** the runs at `889fda2` (2026-11-01): `relay-live.yml` with `test=node_live` (run
41339253020), `ssh_to_a_node` failed, "railway.new limited this anonymous visitor (its exit 1)",
while the node dialled railway.new from GitHub's runner; and the release check's row `railway`
from this cloud session, through the relay, the same, as at each try since 2026-11-01 morning.
**Category:** defect
**Milestone:** M9
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The release check (T-251) passes only when each row does, and two of them wait on an outside
service's limit for anonymous visitors, which podssh cannot change: `v1.0.0` would wait on it.

## Premise

- Measured: `podssh ssh -T ... release-check@railway.new 'exit 3'` through the relay, from this
  session, exit 1 with railway.new's words of its limit (2026-11-01, 19:00 UTC); the node of
  `node_live` on GitHub's runner met the same, from another address.
- Read: `ssh_to_a_node` needs a server that runs `exit 3` for a key of the test behind the node,
  which OpenSSH's server on the node's own loopback is, as the release check's `reverse.two` row
  already uses (`scripts/release-check-node.sh`); the row `railway` needs a public server that runs
  a command for any key, through the forward road, which railway.new alone was.

## Approach

1. `ssh_to_a_node`: the node serves OpenSSH's server that the test starts on its loopback for this
   user and the throwaway key (`tests/live_harness/sshd.rs`); railway.new where no sshd is found.
   `relay-live.yml` installs `openssh-server` where the runner has none.
2. The row `railway`: railway.new's own words of its limit make the row a SKIP that says so and
   names where the exit status through the relay is checked (`reverse.two`, `actions.node`); any
   other failure stays a FAIL.

## Decision

2026-11-01: the row `railway` skips on railway.new's limit rather than waiting for it, since the
limit is an outside service's and comes back for hours; its two checks of the forward road's exit
status are not lost: `reverse.two` runs `exit 3` with a pty and without one through the live relay
against OpenSSH, and `actions.node` the same through a node from GitHub's network. Lost: a public
server of the operator's for the forward road (the SSH host of `PODSSH_THROUGHPUT_SSH` is allowed
for the throughput run alone, Q38), and a FAIL that waits for railway.new.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test node_live ssh_to_a_node -- --ignored --nocapture
sh scripts/release-check.sh --local --binary BINARY --build BUILD --only railway
```

Planted, an sshd without the test's key: `ssh_to_a_node` fails.

## Done

2026-11-01, here:

- `ssh_to_a_node` through the live relay against this host's OpenSSH: "podssh ssh node://root@lab
  'exit 3' (127.0.0.1:PORT): exit 3", and the SSH banner through `podssh operator`; passed in 6 s.
  Planted, the server's authorized keys not the test's: it failed, "the remote status through the
  node".
- `relay-live.yml` with `test=node_live` at `74974dd` (run 41341464543), from GitHub's network: 4
  passed; "podssh ssh node://runner@lab 'exit 3' (127.0.0.1:35735): exit 3", the banner through
  `podssh operator`, and 200 MiB each way through a node in 115 s with 8 moves.
- `irc.live` at `74974dd`: OFTC's TLS ended with no word ("tls handshake eof"), where a run at
  18:45 UTC was taken; libera K-lines and undernet G-lines the relay's address. The row tries OFTC
  three times, as its name gives one of several servers each time
  (`scripts/release-check-here.sh`).
- `sh scripts/release-check.sh --local --binary ... --build ... --only railway` at `74974dd`: `SKIP
  railway`, "railway.new refused this anonymous visitor, its limit (its words withheld): -tt: exit
  13; -T: exit 1; an outside refusal (T-422)"; the run's verdict INCOMPLETE, as `--only` gives.

# T-423: The test of a session's lock found it still held on macOS just after its holder went

**Source:** CI's job `macos` at `74974dd` (run 41341460569, 2026-11-01):
`session::tests::a_second_daemon_of_a_socket_is_refused_while_the_first_holds_it` failed at the
lock taken again after the first holder's drop: "another podssh session serves it (pid 20985)",
this process's own pid.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A test that fails at random keeps the gate red at the commit of a beta.

## Premise

- Read: the lock is `File::try_lock`, a `flock` on `w.sock.lock`
  (`crates/podssh-cli/src/node_install/lock.rs`); the test drops the first holder's `File`, then
  takes the lock again at once (`crates/podssh-cli/src/session/tests.rs`). The run on macOS found
  it held by this process; it passed at `0054e03` on macOS, and here 14 times of 14.
- Not located: no test of the library forks between an open and an exec (each spawn is a
  `posix_spawn` there), and the doctor's raw descriptors are each closed once.

## Approach

The test takes the lock again within 2 s of the drop, and fails with the holder's words after
them: a lock that stays held still fails it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib session::
```

Planted, the first holder kept: the test fails after 2 s.

## Done

2026-11-01: `cargo test -p podssh-cli --lib session::`: 14 passed. Planted, the first holder kept
alive (`let _kept = first`): it failed, "still held after its holder went: ... (pid ...)", in 2.1 s.
The cause on macOS is not located; the gate's job `macos` at the next push says whether it comes
again.

# T-424: `-M` leaves its control socket when its connection fails before the master serves

**Source:** the release check at `74974dd` (2026-11-01), its row `sandbox` and
`container.sandbox`: "FAIL the control socket of -M: it listened; the closed port gave 255 (want
255), and its socket went", a check that came with T-251's merge (`fff2252`).
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh ssh -M -S PATH HOST` whose connection fails leaves the socket file at PATH: the next master
on that path meets a stale file, and OpenSSH, which makes its socket only after the login, leaves
none.

## Premise

- Measured: `podssh ssh -v --direct -p 9 -N -M -S T/ctl 127.0.0.1`: exit 255, and `T/ctl` still
  there, with the builds of `7855981` and `74974dd`.
- Read: the socket is made before anything connects (`be_master`,
  `crates/podssh-cli/src/ssh/control_unix.rs`), as `-L` binds first; the master's loop removes it
  (`crates/podssh-ssh/src/mux/master.rs`), and runs only once connected, so a run that fails first
  never removes it.

## Approach

A guard made after the start of connection sharing (`control::Unserved`): when the run ends with
its control still in the slot, never taken by a master, the socket's file goes.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_control
sh scripts/sandbox-check.sh BINARY
```

Planted, no guard: the new test fails.

## Done

2026-11-01: `crates/podssh-cli/src/ssh/control_unix.rs` (`Unserved`) and its guard in
`crates/podssh-cli/src/ssh/mod.rs`. `cargo test -p podssh-cli --test ssh_control`: 4 passed, with
`a_master_whose_connection_fails_leaves_no_socket` (a closed port: exit 255, "ControlMaster:
listening on", and no file left). Planted, the guard taken out: it failed, "the socket of a master
that never served is still there".

# T-425: The public IRC networks turn the relay's address away, and the release check's row irc.live fails on it

**Source:** the release check at `74974dd` and `4e79a1f` (2026-11-01): `irc.live` failed, "no
network took the run": OFTC ended TLS with no word (three tries at `4e79a1f`), libera K-lines the
relay's address, undernet G-lines it (DNSBL); OFTC took a run at 18:45 UTC the same day.
**Category:** defect
**Milestone:** M9
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The release check passes only when each row does, and `irc.live` waits on the lists of three
networks that podssh does not keep: `v1.0.0` would wait on them.

## Premise

- Read: `docs/irc.md` says that libera, OFTC and tilde close before the welcome for the relay's
  addresses, and that "the relay's address changes with the networks' lists, not with podssh".
- Read: `irc.image` checks podssh's IRC client against ngircd over plain text and TLS
  (`scripts/irc-in-image.sh`), and passed at `74974dd`.

## Approach

When each try of `irc.live` ended before the welcome in the network's own words of a refusal
(`K-Lined`, `G-lined`, `DNSBL`, `banned`, or TLS ended before any line), the row is a SKIP that
says so and names `irc.image` and T-346 (a deployment on another provider, whose address the
networks may take); any other end of a try leaves a FAIL.

## Decision

2026-11-01: a SKIP on the networks' own refusal of the relay's address, as for railway.new's limit
(T-422): the client is checked against ngircd, and the networks' lists are theirs. Lost: a FAIL
that waits for three networks to change their lists.

## Prove

```sh
sh scripts/release-check.sh --local --binary BINARY --build BUILD --only irc.live
```

## Done

2026-11-01: `scripts/release-check-here.sh` (`c_irc_live`): each try's log is read for the words of
a refusal; with each try refused, `SKIP irc.live`.

- `--only irc.live` at `e3db9db` with `4e79a1f`'s binary: SKIP, "each network turned the relay's
  address away before its welcome: irc.oftc.net:6697 exit 69 (three times); irc.libera.chat:6697
  exit 77; irc.undernet.org:6667 exit 77".
- Planted, each try to a closed port (`127.0.0.1:9`, in a scratch worktree, never pushed): FAIL,
  "no network took the run: 127.0.0.1:9 exit 77; ...", as an end without a network's refusal is.
- At `e3f90ca` libera's TLS handshake through the relay did not end within its 30 s, where it had
  K-lined: a handshake that never ends is the network's silence, and counts as its refusal too;
  `irc.image` checks podssh's TLS against ngircd.

# T-426: `podssh update` of a build of a release, before the first release, says that it found no list

**Source:** `update-live.yml` at `e3f90ca` (run 41350697308, 2026-11-01), the commit of version
1.0.0 before its tag: on Linux, macOS and Windows, `podssh update --check` gave "no list of the
releases: GitHub's API lists no release of a version; the releases' feed lists no release of a
version" and 69.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A build of a release follows releases alone (T-375). Before the first release the lists hold
prereleases only, and `update` called that a list it could not have, exit 69: a check that
fails while nothing is wrong, and words that send a user to look at the network.

## Premise

- Read: `newest` in `crates/podssh-cli/src/update/mod.rs` gave `Unavailable` when each list was
  read but held no release that this build follows, as when no list was read at all.

## Approach

A list read with no release for this build to follow is nothing to do: the line says so, with
`--version TAG`, and the exit is 0. No list read stays 69.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test update
```

Planted, the old failure for a list read: the test fails.

## Done

2026-11-01: `newest` gives `None` for a list read with nothing to follow, and `update` says "the
list of releases holds no release (not a prerelease) newer than this build, 1.0.0: nothing to do
(--version TAG installs one)". `cargo test -p podssh-cli --test update`: 16 passed (a stable build
with prereleases listed: nothing to do, no file asked; no list served: "no list of the releases");
`--lib update::`: 21 passed. Planted, the old `Unavailable` for a list read: it failed.

# T-415: On GitHub's runner the box's /dev/tty probe waits 40 minutes, so box.yml measures nothing

**Source:** the runs of `box.yml` and of `plants.yml`'s host groups for T-251, 2026-11-01
(runs 41285485857 and 41306712198).
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On GitHub's ubuntu runner the box's probe of `/dev/tty` waits until the holder of the dead pty
ends, 40 minutes later, then reads an I/O error; the box then differs from the sandbox and
podssh is never measured in it. Each box run of `box.yml` and each plant of the groups `host-box`
and `host-nolisten` runs out of its time there, so the box can run only on a host like a cloud
session's (T-251).

## Premise

- Measured in `box.yml` at `2bc46dc` (run 41285485857): `DIFFERS /dev/tty box: dd: /dev/tty: I/O
  error`, 40 minutes after the box started.
- Measured by a diagnosis on the runner at `ed12dfd` (run 41306712198): rootful Podman, the box's
  seccomp profile, the dead pty bound at `/dev/tty` in `alpine:3`; after 3 s `dd` and busybox
  `timeout`'s watcher (in a session of its own) both sleep, nothing pending or blocked, SIGINT and
  SIGQUIT ignored; `dd` then waited until the holder ended at 120 s ("dd: /dev/tty: I/O error").
  Rootless Podman: `dd` exited 1 at once.
- Measured here (a cloud session, Linux 6.18, Podman 4.9.3, rootful), the same image, profile and
  command: `timeout 5` ended `dd` after 5 s (143), and the probe matched.

## Approach

Find why busybox `timeout`'s watcher never signals `dd` on the runner (its sleep, its `kill`, or
the pid it watches), from a diagnosis that prints the watcher's `/proc/PID/wchan`, its syscall
and `timeout`'s own exit; then a probe that does not depend on it (the shell's own background
`dd`, killed by the shell after 5 s), measured on the runner and here.

## Prove

```sh
# on GitHub's runner, from the workflow
gh workflow run box.yml -f run=default
```

## Correction

2026-11-01: busybox `timeout`'s watcher was not at fault, nor the shell's sleep. The probe that
killed `dd` itself (`b76a986`, run 41309639232) waited the same 40 minutes, and a diagnosis on
the runner (`71b183e`, run 41314338093: Ubuntu's kernel 7.0.0-1017-azure, rootful Podman 4.9.3)
showed why: inside the box, `kill -KILL` of its own `dd` failed with "Permission denied", and
`/proc/PID/wchan` read 0. Podman's default AppArmor profile does it, with no-new-privileges and no
capabilities: the same box with `--security-opt apparmor=unconfined` killed `dd` at once, as did a
plain container. This host has no AppArmor, so it never showed.

## Done

2026-11-01: `scripts/test_in_box.sh` and `scripts/chat-in-boxes.sh` run the box with
`--security-opt apparmor=unconfined` where `podman info` says that AppArmor is on, and say so; the
sandbox's record names no such profile, and no property that the box stands for depends on it.
`scripts/box/probe.sh` says a kill that the host refuses as a difference at once, and never waits
on it. `box.yml` on GitHub's runner at `bb46515` (run 41314911742): default (the box matched the
sandbox on every property; `doctor --full` 44 ok, 0 FAIL; `sandbox-check.sh` 14 ok, 0 FAIL, 1
skip), nolisten, tt and chat each passed, each in 5 to 8 minutes, where each ran out of its time
before. The chat run needed T-416 too.

# T-309: Publish the rolling betas `v1.0.0-beta.N`

**Source:** the operator, 2026-10-30 (`docs/decisions.md`, "Betas before
`v1.0.0`"): the testers in real sandboxes filed the issues from a beta, and
they test the current code only when a beta has it.
**Category:** release
**Milestone:** none
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

GitHub has no release and no tag since the history was replaced
(`docs/decisions.md`, "The repository is public"). The testers are agents in
real sandboxes that download a binary: with no release, none of the work
since 2026-10-08 reaches them.

## Premise

- Read: `.github/workflows/release.yml` builds static musl binaries for
  x86_64 and aarch64 and a Windows binary, and publishes them with
  `SHA256SUMS` for a tag `vX.Y.Z[-pre]`, as a prerelease when the tag has a
  suffix. Its job `publish` has never run: each run so far was by hand.
- Read: the body of a release is the notes file and git-cliff's list of the
  commits since the previous tag (`cliff.toml`). With no previous tag the
  list is the whole history: 342 commits, whose first lines hold about
  118,000 characters, and GitHub refuses a body of more than 125,000.
- Read: nothing compares the tag with the version of the crates (`Cargo.toml`,
  `version = "0.1.0"`), which `podssh --version` prints.
- Read: the SSH banner carries the version
  (`crates/podssh-ssh/src/run_config.rs:70`), and RFC 4253, section 4.2, allows no
  `-` in its software version.

## Approach

1. The version `1.0.0-beta.N` in `Cargo.toml` and the lock files; the banner
   with `_` for each `-`.
2. The workflow: each commit's line cut to 200 characters (`cliff.toml`), a
   check that the body is under GitHub's limit, and a check that the binary
   of a tag names the tag's version.
3. The notes, docs/releases/v1.0.0-beta.N.md: what works, the assets, how
   to check a download, and what a beta does not have yet (T-210, T-211,
   T-218, T-251).
4. Before the tag: the gate green on the commit, the release workflow and the
   changelog workflow by hand on it, and the local checks of its binary
   (`--version`, static, `man`, `doctor`, `proxy` and `ssh` through the
   relay).
5. The tag once; then the same checks on the published files, and the result
   in `docs/STATUS.md`.

## Decision

2026-10-30: a Claude Code cloud session's git may push branches and not
tags: `git push origin v1.0.0-beta.1` got HTTP 403 five times, where each
push of `main` passed. The release workflow therefore takes the tag as an
input of a run by hand (`publish`), checks it against the version and that
it does not exist, and publishes with `gh release create --target`, which
makes the tag at the commit that the run built and checked. Lost: the
operator pushing the tag from a machine (a person in the loop, for each
beta); a run by hand that checks out another commit than its own (the
workflow and the code it releases apart).

## Prove

```sh
gh release view v1.0.0-beta.1 -R Azathothas/podssh --json isPrerelease,assets --jq '.isPrerelease, [.assets[].name]'
```

The release is a prerelease with the three binaries, `SHA256SUMS` and
`THIRD-PARTY-LICENSES.md`. Each sum checks; the x86_64 binary prints
`podssh 1.0.0-beta.1`, has no dynamic dependency, and passes `doctor` and a
login attempt through the relay.

## Done

2026-10-30: `v1.0.0-beta.1` is published, a prerelease at `5c8d423`
(https://github.com/Azathothas/podssh/releases/tag/v1.0.0-beta.1, run
41054194363, at 12:26 UTC), and its files pass the Prove. The steps:

- The version `1.0.0-beta.1` in `Cargo.toml`; `cargo update -w` wrote it in
  `Cargo.lock` and `fuzz/Cargo.lock`, which also took tokio 1.54.1 and the
  `libc` of podssh-ws that it lacked.
- The banner is `SSH-2.0-podssh_1.0.0_beta.1`
  (`crates/podssh-ssh/src/run_config.rs:70`). `cargo test -p podssh-ssh --lib
  run::tests`: 6 passed, and the new test of the banner failed planted (the
  `-` kept: `SSH-2.0-podssh_1.0.0-beta.1`). `scripts/sandbox-check.sh:115`
  sent a `-` in its software version too: `podssh_sandbox_check` now.
- `cliff.toml`: each subject cut to 200 characters; after the cut, a name
  after `@` becomes code (the subjects hold `@NAME`, `@GROUP` and
  `@cert-authority`, which GitHub would read as mentions), then `#N` links.
  git-cliff 2.9.1, its release binary checked against its SHA-512: 343 of
  343 commits in 50,475 bytes, no mention outside code.
- `.github/workflows/release.yml`: each binary prints the version of
  `Cargo.toml`, and a tag must name it; the job `publish` runs by hand too,
  each step but `gh release create`, and keeps the files and the body as
  the artifact `release-dry-run`; the body stays under 120,000 bytes, else
  the list is cut at a line and is whole in `CHANGES.md`; git-cliff from
  `taiki-e/install-action`; `--verify-tag`. The comment on NASM said that
  aws-lc falls back without it: aws-lc-sys 0.45 stops (`builder/main.rs`,
  `use_prebuilt_nasm`) unless `AWS_LC_SYS_PREBUILT_NASM=1`. actionlint 1.7.7
  with shellcheck: clean. The body, made as the step makes it: 54,029 bytes;
  with the list three times, planted, 119,794 bytes and `CHANGES.md`.
- The notes: docs/releases/v1.0.0-beta.1.md.

- At `f5e06ca`: each job of the gate green (build, deny, secrets); by hand,
  the release workflow (run 41048945680: the three binaries, each printing
  `podssh 1.0.0-beta.1`; the job publish made `SHA256SUMS`,
  `THIRD-PARTY-LICENSES.md` and a body of 54,245 bytes, and its dry run's
  files), changelog and fuzz (10 s a target), each green. The x86_64 binary
  of that run, here: its sum, static-pie with no `NEEDED` and no `INTERP`,
  9,702,752 bytes, the manual (3701 lines, and the roff page), `doctor` 31
  ok, 0 FAIL, GitHub's banner through `podssh proxy` and the relay, and a
  login with a throwaway key refused (publickey, 255) after GitHub's Ed25519
  key was recorded.
- The tag was refused (HTTP 403; the Decision). The beta is published from
  a run by hand of the next commit, which carries T-316 as well.

- At `5c8d423`: each job of the gate green (build 16 of 16, deny, secrets);
  by hand, the release workflow's dry run (run 41051568231) and changelog,
  each green; its x86_64 binary passed the same local checks.
- The run that publishes (`publish=v1.0.0-beta.1`, run 41054194363) made the
  tag at `5c8d423` and the prerelease, with the three binaries, `SHA256SUMS`
  and `THIRD-PARTY-LICENSES.md`, and a body of 54,692 characters.
- The published files, by their public URLs, here: each of the five
  downloads; each sum checks; the x86_64 binary prints `podssh 1.0.0-beta.1`,
  is static-pie with no dynamic dependency, writes its manual (3702 lines),
  passes `doctor` (31 ok, 0 FAIL), carries GitHub's banner through `podssh
  proxy` and the relay, and a login with a throwaway key is refused
  (publickey, 255).
- The two Linux binaries of the run that publishes are the dry run's, byte
  for byte (equal sums); the Windows binary is not.
- The next betas follow the same steps (`docs/development.md`, "Release
  builds"), each after a batch of repairs that the testers should test
  again, at most one a day.

2026-10-31: `v1.0.0-beta.2` is published, a prerelease at `f7f97a5`
(https://github.com/Azathothas/podssh/releases/tag/v1.0.0-beta.2, the tag's run 41147977814),
with eight binaries, their provenance and the signature of `SHA256SUMS` (T-210, T-211). `main`
held newer commits by then, so the run by hand with `publish` ran on a branch at `f7f97a5`
(`beta/v1.0.0-beta.2`): the job `tag` tags the commit of its run, whatever its branch. Its
files pass the Prove, and the proofs of `.github/workflows/release-proofs.yml` (`docs/STATUS.md`).

2026-11-01: `v1.0.0-beta.3` is published, a prerelease at `54d89a0`
(https://github.com/Azathothas/podssh/releases/tag/v1.0.0-beta.3), by the run by hand with
`publish` on `main` (41261205053), whose job `tag` made the tag, and the tag's run (41261215707,
01:28 to 01:44 UTC), after the gate (run 41259529444), the dry run (41259544441) and the local
checks of its binary (`scripts/release-short.sh --net`) passed on that commit. Newer commits went
to `main` only once the dispatch was taken. Eight binaries, their provenance and the signature of
`SHA256SUMS`; iroh's road and WARP's in each (T-348, Q59). Its files pass the Prove. Here, by their
public URLs: the sums of the three that this host fetched; the x86_64 binary names `54d89a0`, is
static-pie, writes its manual (4850 lines), passes `doctor` (47 ok, 0 FAIL; the edge road waits for
`--full`), carries GitHub's banner through `podssh proxy` and the relay, and a login with a
throwaway key is refused (publickey, 255). Its `podssh update --check` names it the newest release,
and `podssh update --version v1.0.0-beta.2` on a copy checked beta.2's signed `SHA256SUMS` (the
workflow at the tag, Rekor's entry) and replaced the copy with beta.2's binary, byte for byte.
The proofs of `.github/workflows/release-proofs.yml` on a fresh runner (run 41262486970): `SHA256SUMS`
against each of the eight binaries; the provenance of each binary, and a changed copy refused
through the API and with `provenance.sigstore.json`; `SHA256SUMS` signed by the release workflow
at `refs/tags/v1.0.0-beta.3` (cosign 3.1.4 and 2.6.5; Rekor entry 3617465347), a changed copy and a
branch's identity refused; the short form on the published x86_64 binary; and that binary's
`podssh update` to its own release, which replaced it with its download.

2026-11-02: `v1.0.0-beta.4` is published, a prerelease at `4e79a1f`
(https://github.com/Azathothas/podssh/releases/tag/v1.0.0-beta.4, 01:59:36 UTC), by the run by
hand with `publish` on the branch `beta/v1.0.0-beta.4` at that commit (41374117059), as `main`
held newer commits, and the tag's run (41374153018, 01:45 to 01:59 UTC), after the gate (run
41346809898), the dry run (41346815789), the plants (41346818739) and the changelog (41374113963)
passed on that commit, and the release check's rows before its tag (T-251's Done, the runs before
`v1.0.0-beta.4`'s tag). Twelve files: eight binaries, `SHA256SUMS`, its signature, the provenance
and the licenses. After it, `release-proofs.yml` (run 41375376913) and `update-live.yml` (run
41375379843) passed.

# T-375: `podssh update`: the release for its own target, checked, in place of the binary

**Source:** the operator, 2026-10-31: "we will add self update soon", as an explicit command.
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A binary that was copied into a sandbox is never updated (Q48): a fix such as russh 0.65.0's
(T-356) reaches no binary in the field until its user copies a new one by hand.

## Premise

- Read: the operator's decision of 2026-10-31: an explicit command that fetches the release for
  its own target through the proxy, checks the signed `SHA256SUMS` and the binary's sum, and
  replaces itself at once; it never runs on its own (`docs/decisions.md:87`).
- Inferred: the release publishes each binary with its provenance and a signed `SHA256SUMS`
  (T-210, T-211), which a client can check before it runs anything that it fetched.

## Approach

1. `podssh update`, and `podssh update --check`, which only says what it would do: the latest
   release (or `--version TAG`), through the proxy, with its `SHA256SUMS`, its signature and the
   asset of the binary's own target, named as `podssh --version` names its target.
2. The check, before anything is written: the signature of `SHA256SUMS`, then the asset's SHA-256
   against its line. The Decision chooses how the signature is checked with no C in the binary's
   path: Sigstore's bundle of the release (T-211), or a second signature by an Ed25519 key whose
   public half is compiled in.
3. The replacement: the new binary beside the old one, its mode copied, then a rename over the
   running file; on Windows, the running file is renamed aside first, and removed at the next run.
   A failure at any step leaves the old binary as it was.
4. Never on its own: no run of another command checks or installs a release.

## Decision

2026-10-31: Sigstore's bundle of the release (T-211), checked in podssh with no network and no C.
The release publishes it already, and it needs nothing of the operator; podssh checks, in
update/sigstore.rs (in `pod-release` of podcrates since `v0.77.0`): the digest of `SHA256SUMS`; the leaf's ECDSA signature
of the file; the leaf's chain to Fulcio's root, compiled in from Sigstore's trusted root
(`trust/fulcio.pem`), at the time that Rekor gives; the leaf's identity (code signing, the URI of
`release.yml` at the tag, and GitHub Actions as its token's issuer); Rekor's signed entry timestamp
with Rekor's key (`trust/rekor.pem`); and the entry's body against the file, the signature and the
leaf. The signatures are podssh-ws's own ECDSA; x509-parser reads the certificates, with no
feature, so no ring.

The alternative that lost: a second signature by an Ed25519 key whose public half is compiled in.
It needs a key that the operator makes and keeps as a secret of the workflow, whose loss stops each
update and whose leak signs any binary, and a second scheme beside Sigstore's. What Sigstore's
choice risks: when Sigstore rotates Fulcio's CA, or moves cosign to Rekor v2 (with no signed entry
timestamp), the binaries of before refuse the new releases; the refusal says to download by hand,
and the release workflow checks each published release with its own `podssh update --check`, so
the change shows on the day it comes.

The release: `--version TAG`, else the newest of GitHub's API, else of the releases' Atom feed
(redundancy: the API allows 60 calls an hour to an address with no token); a prerelease only when
this binary is one, as the tag says (`-` in it, which is how the workflow marks one); never older
than this build unless `--version` names it. The binary of the target: the release's for this
build's architecture and system, the musl one on Linux whatever this build's libc.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib update::
cargo test -p podssh-cli --test update
```

Against a stand-in release on the loopback: a binary replaced and run; a planted sum, a planted
signature and a binary of another target are each refused, the old binary left as it was. Live, in
Actions: a beta's binary updated to the next beta.

## Correction

2026-10-31: no release before `v1.0.0-beta.3` has `podssh update`, so the Prove's live form, a
beta's binary updated to the next beta, can run first in the proofs of the release after beta.3:
`release-proofs.yml` runs it for each release from then on (the published binary updated to its own
release, and the binary of the release before updated to it). Until then, the live test in Actions
is `update-live.yml`: a build of the commit replaces itself with a published release's binary on
Linux, macOS and Windows, where the running file is renamed aside.

## Done

2026-10-31, commits `5877a00` and `1a46970`: `podssh update`, `--check` and `--version TAG`; the
check of the release's Sigstore bundle with roots compiled in (`update/sigstore.rs`); the fetch
through the proxy with bounded redirects (`update/fetch.rs`); the release from GitHub's API, else
its Atom feed, in semver's order (`update/release.rs`); and the replacement by a rename, on
Windows with the running file renamed aside (`update/replace.rs`). `cargo test -p podssh-cli --lib
update::` passed 19 and `cargo test -p podssh-cli --test update` passed 9: beta.2's own bundle
verifies and each tampered copy is refused; against the stand-in, a file replaced with its mode
and a new inode, which ran, and each planted sum, signature, leaf (tag, issuer, time, use,
Fulcio), Rekor and target refused, the old binary as it was. Five planted defects each failed a
test; the first plant of the chain did not, as its test read a later check's words, and now reads
the chain's own. Live on this host through its proxy: a copy of the build replaced itself with
v1.0.0-beta.2's published binary, which ran. In Actions, `update-live.yml` run 41199118452: on
Linux, macOS and Windows a build of `1a46970` checked the release's signature with its own roots
and replaced itself with v1.0.0-beta.2's binary for its target (7.9 MiB on Windows, where the
running `podssh.exe` was renamed aside to `podssh.exe.old`; 6.2 MiB on macOS), which ran as
`podssh 1.0.0-beta.2 (f7f97a58...)`. Its first run (41197067974) found that macOS has no
`timeout(1)`, and the build's first run at `5877a00` that a Windows checkout turned the fixture's
LF into CRLF; each is repaired in `1a46970`. The beta-to-beta form runs in `release-proofs.yml`
from the release after `v1.0.0-beta.3` (the Correction).

# T-396: `podssh update` keeps the binary before it, and runs the new one once before it takes its place

**Source:** the operator, 2026-11-01: the study of Nemo-010/d-mon (T-389's Source); its eighth
finding.
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

An update replaces the binary that the installed node runs; a new binary that does not start on
this host (a libc, a CPU feature, a defect) ends the node at its next restart, and nothing is left
to go back to.

## Premise

- Read, at `ea2bd4f`: on Unix the new file is renamed over the old, and no copy of the old stays
  (update/replace.rs:95 (in `pod-release` of podcrates since `v0.77.0`)).

## Approach

Before the rename: run the new file with `--version` (10 s), and refuse it when it fails or names
another version. Keep the old one as `podssh.prev` beside it. `podssh update --rollback` puts it
back. The supervisor of T-390 starts `podssh.prev` after 5 failed starts of the new binary in a
row within 2 minutes, with a line.

## Decision

- **The trial is `--version` of the new file, where it will run**, beside the old one, before
  anything of the old one moves (update/trial.rs (in `pod-release` of podcrates since `v0.77.0`)): it starts the binary,
  its loader and libc, and its first line, `podssh VERSION`, must name the release asked for.
  Lost: a run of `podssh doctor` or of a node (each needs a network, and minutes); no run at all
  (the entry's Problem).
- **`podssh.prev` on Unix is a hard link to the old file, else a copy**, made before the rename
  that unlinks it (update/keep.rs (in `pod-release` of podcrates since `v0.77.0`)): a link costs no space and no write. On
  Windows the running file, which only a rename may move, becomes `podssh.prev.exe`, the name with
  the extension that Windows runs; when that name is held by a running binary (a supervisor's
  fallback), the file goes to `podssh.exe.old` as before T-396, and the line says that nothing is
  kept. A copy that cannot be kept stops no update: the new binary ran here, and the line says that
  `--rollback` has none.
- **`--rollback` swaps the two**: the kept file over this binary in one rename, once it answered
  `--version` here, and this one kept in its place, so that nothing is lost and a second rollback
  goes forward. Lost: a rollback that deletes the newer binary. With nothing kept, 69; with a kept
  file that does not run, 65 and nothing changes.
- **The supervisor's half waits for T-390.** `update::keep::fallback(EXE)` gives `podssh.prev`
  when it is there and answers `--version`, and changes no file: the supervisor of T-390, after 5
  failed starts of the new binary in a row within 2 minutes, starts it with the same words and a
  line. T-390's Approach says so; this entry gives the function, and `replace::running` reads the
  path of a binary that an update replaced while it ran (`PATH (deleted)` on Linux), which the
  supervisor will be.
- **The tests on Windows**, where no small program of the test's own runs, give the stand-in
  release a trial that says the release's version (`Options::trial`); the real trial runs on each
  system on the podssh of this build, and on a file that is no program.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test update
cargo test -p podssh-cli --lib update::replace
cargo test -p podssh-cli --lib man::notes
```

## Done

2026-11-01: drafted (`worktree-agent-aac2458476d4808b9`), merged, built and run the same day; at the
merge the supervisor of T-390 took `keep::fallback` (below).

- The new file runs once as `podssh --version`, with no input, within 10 s, its exit code read
  directly, again for 5 s while another thread holds it open (ETXTBSY); a file that does not start,
  ends with another code, or names another version is removed and refused, 65
  (update/trial.rs (in `pod-release` of podcrates since `v0.77.0`), update/replace.rs (in `pod-release` of podcrates since `v0.77.0`)).
- The old one is kept as `podssh.prev` (`podssh.prev.exe`), `podssh update --rollback` puts it back
  and keeps the other (update/keep.rs (in `pod-release` of podcrates since `v0.77.0`), `crates/podssh-cli/src/flags/update.rs`),
  `keep::fallback` names it for T-390; the manual's notes of `update` and its FILES; `docs/cli.md`;
  `docs/STATUS.md`.
- `cargo test -p podssh-cli --test update`: 16 passed (7 of them new, in
  `crates/podssh-cli/tests/update_keep/mod.rs`:
  `a_new_binary_that_does_not_run_here_is_refused_and_the_old_one_stays`,
  `a_new_binary_that_fails_or_names_another_version_is_refused`,
  `the_trial_reads_the_version_of_this_build`, `a_trial_that_does_not_end_is_killed_at_its_bound`,
  `rollback_puts_the_kept_binary_back_and_keeps_the_other`,
  `the_command_rolls_back_the_binary_that_runs_it`,
  `the_binary_before_an_update_is_kept_beside_it`; the release's stand-in binary answers
  `--version` now, and `the_newest_release_replaces_the_binary_which_then_runs` finds the kept one).
- `cargo test -p podssh-cli --lib update::`: 21 passed (`update::replace`'s 6, 2 of them new:
  `a_new_file_that_its_trial_refuses_leaves_the_old_binary_alone`,
  `the_kept_and_the_temporary_names_keep_the_extension`).
- Planted, each failed its tests: the trial skipped in `replace` (3 tests); the version not
  compared (2 tests); no `keep::keep` (2 tests). Clippy `-D warnings` here and for
  `x86_64-pc-windows-gnu`: clean.
- The supervisor of `--restart` (T-390): after 5 runs in a row that ended within 10 s of their
  start, it starts the binary that `keep::fallback` names, with a line
  (`crates/podssh-cli/src/detach/supervise.rs`, `falls_back`, its unit test passed). On Linux it
  starts its own image (`/proc/self/exe`) first, which an update does not replace; elsewhere the
  file at its path, which it does.
- Not measured: an update of a release's binary to the next one on each system (T-251's checks of
  a release), and the Windows half of the swap on a runner.

# T-507: `update` to a release with no `--rollback` names `--rollback` as the way back

**Source:** the report of the operator's testing agents on `v1.0.0` (`35a0d19`), 2026-11-02 (T-500's
Source): its issue 07 (`07-update-rollback-advice.md`) and its ledger's L-37.
`podssh update --version v1.0.0-beta.3` checks the release's signature, runs the new binary once,
replaces itself, and ends with "the binary before it is .../podssh.prev: podssh update --rollback
puts it back"; the binary of beta.3 says "unknown flag '--rollback'" (64). The kept binary is
there, so nothing is lost. Read at `01e371e`.
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

After an update to a release older than `--rollback`, the one way back that podssh names cannot be
run by the binary now in place, and the user must know that a `mv` does it.

## Premise

- Read, before this entry's change: the last line named `--rollback` for each release
  (`crates/podssh-cli/src/update/mod.rs:271-275`, now the line of T-507), once the new binary took
  the old one's place (`crates/podssh-cli/src/update/mod.rs:269-270`); an older release is allowed
  with `--version` (`crates/podssh-cli/src/update/mod.rs:240`).
- Read: `--rollback` came with T-396, first in `v1.0.0-beta.4`
  (`docs/releases/v1.0.0-beta.4.md:119-120`); beta.3 has `update` and no `--rollback`
  (`docs/releases/v1.0.0-beta.3.md:101`), and the betas before it have no `update`.
- Read: the new binary runs once, with `--version` alone (update/trial.rs:1-8 (in `pod-release` of podcrates since `v0.77.0`)),
  and the update knows its version before the swap.
- Read, before this entry's change: `--rollback` says its own line of the binary that it put back
  (update/keep.rs:107-115 (in `pod-release` of podcrates since `v0.77.0`), now with the move of T-507).

## Approach

1. The line always names the way that needs no podssh: "the binary before it is P: mv P EXE puts
   it back" (on Windows, `move /Y P EXE`), and `podssh update --rollback` beside it only when the
   version now in place has it: 1.0.0-beta.4 or later, a constant beside the row of `--rollback`.
2. When it has none: "podssh VERSION has no update --rollback: mv P EXE puts the binary before it
   back".
3. The line of `--rollback` names the same `mv`, for a later update to an older release.
4. The manual of `update` says that the way back is the kept file, and that `--rollback` is in
   1.0.0-beta.4 and later.
5. Tests in `crates/podssh-cli/tests/update.rs`, with its stand-in release: an update to a version
   before beta.4 names `mv` and no `--rollback`; to a later one, both.

## Decision

The version decides, not a run of the new binary's `update --help` (the report's second way): the
trial runs `--version` alone, so that no other code of a binary runs before it is in place, and the
first version with `--rollback` is a fact of this repository. Lost: a second run, which would also
read the help's words as a contract.

(The draft, 2026-11-02.) Each line starts "the binary before it is P:", the words of before, and
then names the move, so that a script that read the path keeps it: "P: mv P EXE puts it back;
podssh 1.0.0-beta.3 has no update --rollback", and "P: podssh update --rollback puts it back, and so
does mv P EXE". Lost: the Approach's "podssh VERSION has no update --rollback: mv P EXE puts the
binary before it back", which moves the path out of its place. On Windows the move is `cmd /c move
/Y "P" "EXE"`: `move /Y` alone is cmd's, and PowerShell's `move` (Move-Item) refuses `/Y`; through
`cmd /c` both shells run it. Lost: `move /Y` bare, the Approach's. The paths are quoted for a POSIX
shell (`snippets::quote`), as a home with a blank is common. The constant `ROLLBACK_SINCE`
(`crates/podssh-cli/src/flags/update.rs`) is tied to the notes by a test: the first of
`docs/releases/v1.0.0-beta.1.md` to `v1.0.0-beta.4.md` that names `--rollback` is the constant's.
After `--rollback`, the version of the binary now in place is the one that its trial said; a line
that names no version names the move alone.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test update -- rollback
```

Planted: the check of the version always true: the test of the update to beta.3 fails.

## Done

Drafted 2026-11-02 by an agent in a worktree, which built nothing; merged and measured by the main
session on 2026-11-03.

- update/keep.rs (in `pod-release` of podcrates since `v0.77.0`): `has_rollback` (a version of `ROLLBACK_SINCE`,
  `1.0.0-beta.4`, or later; the constant beside the row of `--rollback` in
  `crates/podssh-cli/src/flags/update.rs`, exported by `crates/podssh-cli/src/flags.rs`),
  `moved_back` (`mv P EXE`, quoted; on Windows `cmd /c move /Y "P" "EXE"`), and `way_back`, the
  last line of an update (`crates/podssh-cli/src/update/mod.rs`): the move always, and `podssh
  update --rollback` only for a version that has it. The line of `--rollback` names the move to go
  forward again, and `--rollback` only where the binary that it put back has it, by the version that
  it said. A binary before that was not kept: "there is none to put back".
- The manual: the notes of `update` (`crates/podssh-cli/src/man/notes_update.rs`, a paragraph THE
  WAY BACK) and FILES (`crates/podssh-cli/src/man/data.rs`, the entry of `podssh.prev`, its one
  line); `docs/cli.md` ("podssh update", a bullet of the way back).
- Tests in `crates/podssh-cli/tests/update_keep/mod.rs`:
  `the_way_back_names_rollback_only_for_a_release_that_has_it` (an update from beta.2 to beta.3 of
  the stand-in release names the move and no `--rollback`; then to `v1.0.0`, both, and the kept
  binary is beta.3's), `rollback_came_with_the_release_that_the_constant_names` (the release notes,
  the boundary of the versions, this build, the quoting of a path with a blank), and
  `rollback_puts_the_kept_binary_back_and_keeps_the_other`, whose second line names the move and
  no `--rollback` for its kept binary of beta.2 (on Windows, this build's, both); in
  `crates/podssh-cli/tests/update.rs`, `the_newest_release_replaces_the_binary_which_then_runs`
  now holds the move for beta.3 and no `--rollback`. `cargo test -p podssh-cli --test
  update`: 18 passed on Linux, the three of `-- rollback` among them; `--lib update::`, 21; `--lib
  man`, 66; `--test flag_table`, 9. Windows: CI's build at the push.
- Planted: `scripts/plants/t507-rollback-always.plant` (`has_rollback` true for each version):
  `sh scripts/plant-each.sh --here t507-rollback-always`: caught, the test of the way back failed.
- The citations of `crates/podssh-cli/src/update/mod.rs` and `keep.rs` in this entry's Premise were
  moved by hand, and those of `docs/cli.md` in each entry; `cargo todo remap` from the tree
  before the draft confirmed them. rustfmt and clippy of `podssh-cli` with `-D warnings`, all
  targets: clean.

# T-584: Publish `v1.0.1`, the repairs of the testers' defects

**Source:** the operator's ruling Q87 (2026-11-02, `docs/decisions.md`): `v1.0.1` goes out
unattended once the testers' defects pass the checks of a release, then the next beta.
**Category:** release
**Milestone:** none
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The repairs of the defects that the testers of `v1.0.0` found (GitHub #83 to #111, the bundle and
the relay sweep of 2026-11-02) are on `main` and in no release: a user of `v1.0.0`, and `podssh
update`, still get each defect.

## Premise

- `TODO/release.md:40` says "new entry: repair it, and publish `v1.0.1` by the same steps.", the
  steps of T-250.
- `docs/development.md:1074` says "0. The version of the tag in `Cargo.toml` (`version`), then".

## Approach

1. The version 1.0.1 in `Cargo.toml`, then `cargo update -w` for `Cargo.lock` and
   `fuzz/Cargo.lock`; the tag's notes in `docs/releases/`: each repair with its entry, what
   waits, and how to check a download, as `v1.0.0`'s.
2. Before the tag: the gate green at the commit, the release workflow and the changelog workflow
   by hand on it, and the release check (T-251) on the gate's artifact and a local build.
3. The tag once, by the release workflow's input `publish`; then `release-proofs.yml`,
   `update-live.yml` and the release check on the published files.
4. The README's install lines and `docs/STATUS.md`; then `v1.1.0-beta.1` (T-446), no earlier
   than a day after the beta before it.

## Decision

The issues that the testers filed after the triage of #83 to #111 (GitHub #112 to #124, from
2026-11-02 17:53 UTC, among them two defects of the reverse road, #112 and #114) go into the
release after `v1.0.1`, not into it: `v1.0.1` goes out with the repairs that its commit holds,
which have passed their checks. Holding it for them lost: the repairs of the defects of #83 to
#111 would reach no user for another day or more, while Q87 names the defects of that triage, and
a tag that never moves makes the next release the place of a later repair either way.

## Prove

```sh
gh release view v1.0.1 -R Azathothas/podssh --json isPrerelease,assets --jq '.isPrerelease, (.assets | length)'
sh scripts/release-check.sh v1.0.1; echo "exit=$?"
```

The release is not a prerelease, with a binary for each target, `SHA256SUMS` and the signatures;
the check of T-251 exits 0 on the published files, and its result is in `docs/STATUS.md`.

## Done

2026-11-03, partial: step 1. The version 1.0.1 in `Cargo.toml` and both lock files
(`fuzz/Cargo.lock` also took `rcgen` and `yasna`, which T-447 had added to the workspace), the
README's `T=v1.0.1`, and `docs/releases/v1.0.1.md`: each repair with its entry and issue, the
files, how to check a download, and what is not in it. `podssh --version`: `podssh 1.0.1`; the
CLI's tests of `update`, `binary_streams`, `doctor`, `man_page` and `flag_table`: 18, 7, 13, 10
and 9 passed, and its lib, 652. Step 2 next: the gate at this commit, the release workflow and the
changelog workflow by hand on it, and the release check.

2026-11-03, step 2. At `3bb42ea` the gate's step `release` failed (`interop: 610 passed, 3
failed`, red since `7abebd2`, T-563's push) and `plants.yml` missed three plants (29 caught, 3
missed); `warp-live.yml` and `quick-tunnel-live.yml` each failed once on WARP's side and passed
again (T-585's Correction). The repairs, tests and the record alone, so the binaries' code is
`3bb42ea`'s: the three fault tests that lean on the list's order take an empty record each
(T-563's Done), and the plants of T-430, T-431 and T-453 install Python in the build image,
which has none, where their tests had said they did not run. The tag's commit is `6ece1f9`, with
the notes' sizes (the dry run's binaries are of the same sizes at both commits) and how it was
checked. At `6ece1f9` each of the 21 runs passed: the gate (41574534079), deny and secrets, the
release workflow (41574553380) and changelog by hand, plants (41574559699), update, box,
headscale, relay-live's node_live (41574576966) and live_backpressure (41574579880), WARP, the
quick tunnel, the forwarders, hop, DoH, service, via, wstunnel, Go's x/crypto/ssh and cgroup.
`sh scripts/release-check.sh --local` from a worktree at `6ece1f9`, on the dry run's static binary
and a release build here (`podssh 1.0.1 (6ece1f9...)`), with each of those runs: 43 passed, 6
skipped (each named), PASSED, exit 0; its table is in `docs/STATUS.md`, "The release check".
Among its rows: throughput (the relay's loop: p50 1.68 MiB/s), `cp` of 200 MiB (48 s up, 70 s
down), `reverse.two`, `iroh.n0`, headscale, `irc.image`; the skips are those of `v1.0.0`'s
(railway, `irc.live`, the direct cell, Q32's two, the tailnet). Step 3: `release.yml` with
`publish=v1.0.1` on the branch `release/v1.0.1` at `6ece1f9` (run 41584435178), as `main` takes
the record meanwhile.

2026-11-03, done. `v1.0.1` is tagged at `6ece1f9` and published, not a prerelease
(https://github.com/Azathothas/podssh/releases/tag/v1.0.1, 05:45:58 UTC), by the tag's run
(41584450122): twelve files, the eight binaries of the dry run's sizes, `SHA256SUMS`, its
signature, the provenance and the licenses. After it, `release-proofs.yml` (run 41585851581) and
`update-live.yml` with `tag=v1.0.1` (run 41585854741) passed. `sh scripts/release-check.sh
v1.0.1` on the published files ran its first 20 rows: 19 passed (the twelve files, no prerelease,
the tag's commit, the version, the sums' names, the signature by `release.yml` at
`refs/tags/v1.0.1`, each binary against its sum, the provenance of 8 of 8, static, the short
form, the sandbox's check, the README's steps, `pipe`, the fresh container's two, `update
--check`, `irc.live` through OFTC, `irc.image`, headscale) and railway was a SKIP (T-422). It was
stopped there by the operator's ruling Q88 (2026-11-03): its long rows (throughput, `cp` of 200
MiB, `reverse.two`, `iroh.n0`) and its ACTIONS rows wait until podssh is stable; the code of the
tag passed them before the tag. Step 4: the README names `v1.0.1` since step 1; `v1.1.0-beta.1`
follows with the merges after it (T-446).

# T-847: Each release of podssh also on ghcr.io, by digest, beside its GitHub assets

**Source:** the owner's ruling "ghcr.io" (2026-11-19), relayed by podrunner's COORD-102 (PodUtils/podrunner#312):
each project publishes its CLIs and assets on ghcr.io, so that a consumer (podrunner, githome, cfb) takes each from one
registry, by digest.
**Category:** release
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

podssh publishes its release binaries and assets as GitHub release assets alone. podrunner pins its dependencies by
ghcr.io digest beside their SHA-256, and asks each project to publish there too.

## Premise

`.github/workflows/release.yml` builds, signs and uploads the release assets to the GitHub release; it pushes nothing to
a registry. `docs/decisions.md` holds the ruling "ghcr.io".

## Approach

1. Wait for the coordinator's confirmation of one form for all projects (PodUtils/podrunner#312 asks podcrates). The form
   asked: one small image per architecture (`FROM scratch`, the static binary at a fixed path), `linux/amd64` and
   `linux/arm64` under one multi-arch index, which `docker pull` and `crane export` take; `oras` only for an asset that
   is not a binary.
2. Add the push to `release.yml` (`packages: write`), keyless-signed or attested as the GitHub assets are, under
   `ghcr.io/podutils/podssh` with the release's tag.
3. The release notes name each pushed digest beside the asset's SHA-256. The GitHub assets and the installers stay.
4. Run the workflow by hand with no tag first (as `docs/development.md`, "Release builds", says), then at the next beta.

## Decision

2026-11-19. The form is the coordinator's (COORD-142, PodUtils/podcrates#236, call C789), which podnet already uses:
one `FROM scratch` image for each Linux architecture that podssh releases (amd64, arm64, armv7, riscv64), the binary at
`/usr/local/bin/podssh`, the three `org.opencontainers.image.*` labels, one multi-arch index at the release's tag, the
index's provenance attested in the registry, and after the push each image's binary compared with its release asset by
SHA-256. macOS and Windows binaries stay GitHub assets alone: an OCI image of them has no runtime that a consumer named.
The recipe is `packaging/ghcr/Dockerfile`, not under `images/`, which holds the pinned base images alone
(`scripts/check-repo.py`, one `FROM` line each). Lost: a reusable workflow of podcrates (none exists; podnet's job is
its own), and `oras` (no consumer names an asset that is not a binary).

## Prove

```sh
crane digest ghcr.io/podutils/podssh:TAG
crane export --platform linux/amd64 ghcr.io/podutils/podssh:TAG - | tar -tf - | grep podssh
```

## Done

Partial, 2026-11-19: the job `image` of `.github/workflows/release.yml` and `packaging/ghcr/Dockerfile`. Its dry run
(the workflow by hand with no tag) builds the four images and runs the amd64 one: run 44446055538 at `d1ef7b6`, 2026-11-19, each job green;
the four images built (amd64 29.9 MB, arm64 22.6 MB, armv7 23.8 MB, riscv64 23.2 MB) and the amd64 one said
`podssh 1.1.0-beta.3 (d1ef7b6...)`; nothing pushed. The push, the comparison
and the attestation run at the next tag (after T-684). At that first push, the package `ghcr.io/podutils/podssh` may be created
private: an admin of PodUtils sets it public once (COORD-142).

# T-850: `podssh update` on `pod-release` of PodUtils/podcrates; podssh's copy of the update goes

**Source:** podcrates' COORD-145 (PodUtils/podcrates#240), its podcrates' entry 880: `pod-release` takes podssh's update (the rulings
Shared code).
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The self-update of podssh (`crates/podssh-cli/src/update/`: the Sigstore verifier, the versions, the fetch, the replace
of the running binary, the kept binary, the trial run) has a second copy in podnet. podcrates v0.77.0 holds the better
of the two as `pod-release`, and podssh must take it and drop its own.

## Premise

`crates/podssh-cli/src/update/` held `sigstore.rs` (with `sigstore_tests.rs` and `trust/`), `release.rs`, `fetch.rs`,
`replace.rs`, `keep.rs`, `trial.rs` and `mod.rs`; `pod-release` has each of them (`README.md`, "Adoption map"). Its
fetch goes through a `pod_proxy::Client`, which podssh-ws builds with podssh's way out ([`getter`]); that client takes the
trust of its TLS context, not of each request, so `--ca-file` needs a context of its own.

## Approach

1. Take `pod-release` (feature `fetch`) at v0.77.0, and pin each other podcrates line of the workspace to the same tag.
2. Remove the six modules and `trust/`; `update/mod.rs` keeps the flags, the lines of each step, the exit codes (a
   `pod_release::Error` to its sysexits code), `trust()` and the mark of a detached node; `update/way.rs` keeps the lines
   of the way back (`way_back`, `moved_back`, the lines of `--rollback` from `RolledBack`).
3. The steps are `update::newest`, `signed`, `binary` and `install`; `--rollback` and the supervisor's fallback call
   `keep::rollback` and `keep::fallback` with `Expect { program: "podssh", .. }`; `remove_aside` takes the path of
   `replace::running()`.
4. `podssh-ws` gives the client for `--ca-file` (`client::getter_trusting`, `tls::context_for`).
5. The tests keep what is podssh's own (the lines, the exit codes, the flags, the stand-in release, the trial on this
   build's binary); those of the moved internals live in `pod-release`.

## Prove

```sh
cargo test -p podssh-cli --lib update
cargo test -p podssh-cli --test update
```

## Done

Partial, 2026-11-19: merged, built and run here. Moved to `pod-release`: `sigstore.rs`, `sigstore_tests.rs`, `trust/`,
`release.rs`, `fetch.rs`, `replace.rs`, `keep.rs` and `trial.rs` of `update/`; `update::Failure` is `pod_release::Error`
(a release that is not there is `NotFound`, still 69). New: `update/way.rs` (podssh's lines of the way back),
`podssh_ws::client::getter_trusting` and `podssh_ws::tls::context_for` (the `--ca-file` trust of the fetch). Changed
lines: the signature's refusal begins `the signature of SHA256SUMS:`; the trial's bound says milliseconds. The test
stand answers the release list at `per_page=30`, as `pod-release` asks. `roxmltree` and `x509-parser` stay
(`config import mremoteng`, `status`); the plant `t507-rollback-always` patches `update/way.rs`.
`cargo test -p podssh-cli --lib update`: 4 passed; `--test update`: 18 passed; `--test update_offline --test detach
--test node_detach` and `--lib detach`, `--lib node_upgrade`, `-p podssh-ws --lib`: each passed; clippy clean.
Then, 2026-11-19: `release.yml` writes `release-index.json` with podcrates' `release-index.py` (its `scripts/`) at `v0.77.0`
(got by `scripts/install/get-core.sh`, checked by its SHA-256) before `SHA256SUMS`, which holds its line, so the one
signature signs it; `release-proofs.yml` checks the index against the tag and each `podssh-*` file, and
`scripts/release-check-sources.sh` reads the installer, the bundle and the index as lines beside the binaries. The proof
step, run on a stand-in release: passed; with a changed file and with another tag: failed. Done, 2026-11-20: `release.yml`
by hand at `0661ded` (run 44571898795): each job passed; its `publish` job got `release-index.py` at `7cbe674` by its
SHA-256 and wrote `SHA256SUMS` with 11 lines (the 8 binaries, the installer, the offline bundle and
`release-index.json`). The gate at `0661ded` (run 44571876363): each job passed. `release-proofs.yml`'s new step runs at
the next tag.


# T-1086: A slim build profile for small bootstrap hosts

**Source:** GitHub #373 (the owner, 2026-11-28), requirement 4
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The release binary carries each road, ZeroTier's C++ core among them, so a host with little bandwidth or disk gets
a large binary for a first install.

## Premise

- Read on 2026-12-01: `crates/podssh-cli/Cargo.toml` has no feature named `slim-serve`; the release's features are
  `release.yml`'s `RELEASE_FEATURES`.

## Approach

A feature profile `slim-serve` (with `--no-default-features`) without C++ and without the rarely used carriers, a
static musl binary that `scripts/check-static.sh` passes, and its size in the release notes.

## Decision

- `slim-serve` turns on no road: it is the build with no feature, as a named profile, and two switches at run time
  (`crates/podssh-cli/src/slim.rs`). The default features of podssh-cli are empty already, so the slim binary is the
  release's binary without `RELEASE_FEATURES` (iroh, WARP, ZeroTier). That is where the large saving is: iroh's
  about 200 crates, WARP's smoltcp and MASQUE, and ZeroTierOne's C++ core with no `g++` in the build.
- Lost: gating the roads that podssh-cli turns on in each build (the last fallbacks of Q78, QUIC, ACME, the cover
  site, the S3 and DNS carriers, croc, DERP, the short code). Each is used without a gate in many files of
  podssh-cli (`grep -rl 'podssh_relay::pinggy' crates/podssh-cli/src`: 29 files; opentunnel and piping 12 each);
  new gates there are a refactor of their own, each with a refusal of 70, and they wait as the follow-ups below.
- Lost: a compile error for `slim-serve` with a road's feature beside it. A build with `--all-features` would then
  fail; the documents say to use it alone instead.
- `podssh update` in the slim binary takes `podssh-slim-TARGET`: an update that put the full binary on a small
  host would undo the choice. The trial of the new binary (`--version` says `podssh`) is the same.
- `scripts/release-short.sh --slim` inverts its two road checks: iroh and WARP must exit 70 with "slim build" in
  the line.
- The slim binary is built for x86_64 and aarch64 musl only, on the native runners of the job `linux`. armv7 and
  riscv64, cross-compiled with cargo-zigbuild, are a follow-up: the same job with `--slim` beside each, about 5 min
  each.
- Follow-ups (estimates from the dependencies, not measured; the release profile is fat LTO and `opt-level`
  for size, and each road stays reachable by its dispatch at run time, so LTO keeps it):
  - QUIC (`quick`, `quic` of podssh-relay; noq and pod-quic): the quick tunnel's QUIC, `--tuic`, `--hysteria` and
    the race to the role's QUIC. About 1 to 1.5 MiB.
  - The last fallbacks of Q78 in podssh-relay (opentunnel, pinggy, serveo, ssh-http, localtunnel, hostc, bore,
    smee, piping, filehost, croc with num-bigint): pure Rust, about 0.5 to 1 MiB together.
  - `relay serve --acme` and `--cover` (pod-acme, pod-cover) and `status`'s x509-parser (asn1-rs, der-parser,
    nom): about 0.3 to 0.6 MiB.
  - The carriers of pod-link (S3's SigV4, the DNS road), the short code (pod-wormhole: SPAKE2, its MQTT board) and
    DERP (pod-derp, NaCl's box): about 0.3 to 0.6 MiB.
  - `config import mremoteng` (roxmltree) and `session capture` (vt100): about 0.1 to 0.2 MiB.
  - The armv7 and riscv64 slim binaries.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo build --release -p podssh-cli --no-default-features --features slim-serve
cargo test -p podssh-cli --no-default-features --features slim-serve --lib -- slim:: update::tests::
cargo test -p podssh-cli --lib slim::
cargo test -p podssh-cli --test iroh_not_built --test warp_not_built --test chat_cli
# In the build image, as release.yml's job linux-slim:
RUSTFLAGS=-Ctarget-feature=+crt-static cargo build --locked --release --target x86_64-unknown-linux-musl \
  --target-dir target/slim -p podssh-cli --no-default-features --features slim-serve
sh scripts/check-static.sh target/slim/x86_64-unknown-linux-musl/release/podssh
sh scripts/release-short.sh target/slim/x86_64-unknown-linux-musl/release/podssh --slim
```

## Correction

- The Premise holds: `crates/podssh-cli/Cargo.toml` had no `slim-serve`, and `release.yml`'s `RELEASE_FEATURES` is
  `iroh,warp,zerotier`. It omits one fact: podssh-cli's `default` features are empty, so `--no-default-features`
  alone changes nothing. Each road that a build with no feature has is compiled in without a gate of podssh-cli
  (podssh-relay's features are fixed in its dependency line), so the Approach's "without the rarely used carriers"
  is the release's optional roads here, and the carriers that each build has are the follow-ups of the Decision.

## Done

Drafted 2026-12-02 by a drafting agent; not run in the draft (nothing was built or run).

- Changed: `crates/podssh-cli/Cargo.toml` (the feature `slim-serve`), `crates/podssh-cli/src/slim.rs` (new: the
  asset's name, the words of a refusal, and the unit tests), `crates/podssh-cli/src/lib.rs`,
  `crates/podssh-cli/src/update/mod.rs` (`asset` takes the slim binary in the slim build; `full_asset`),
  `crates/podssh-cli/src/ssh/iroh.rs` and `crates/podssh-cli/src/ssh/cloud/warp.rs` (the refusal names the full
  binary in the slim build), `crates/podssh-cli/src/relay_serve/roads.rs` (its iroh refusal is `iroh::not_built`'s),
  `.github/workflows/release.yml` (the job `linux-slim`, the artifact `podssh-slim-TARGET`, the sizes in the notes,
  the installer without the slim binaries), `scripts/release-short.sh` (`--slim`), `scripts/gate.sh` (clippy of
  the slim build in the step `lint`, its unit tests in the step `tor`), `docs/development.md`.
- The tests: `slim::tests` (the slim build's asset name and hint, and each refusal of a road of the full binary:
  one line that names the feature, with "slim build" in the slim build alone); `update::tests` (the full asset's
  names, and this build's own); the existing `tests/iroh_not_built.rs`, `tests/warp_not_built.rs` and
  `tests/chat_cli.rs` (exit 70 at each caller; their checks are by `contains`, so the added words keep them).
- Result: not run in the draft: the build of the Prove, the static check, the slim binary's size against the full one,
  `release-short.sh --slim`, clippy of the slim build and its unit tests, and the run of `linux-slim` on Actions.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1083, T-1086, T-1085 and T-1074 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`, and of the slim build (`--no-default-features --features slim-serve`): clean after its own lines; rustfmt: clean; two files past 500 lines split at the merge (`serve_where.rs` from `serve.rs`, `server/drive.rs` from `server/mod.rs`); `cargo test --locked --no-fail-fast` of the default members: 4,679 passed, the failures the manual's rule of 25 words (sentences of these entries split), `llms-full.txt` (written again), `job_far`'s three of the shell's `rm` stand-in, and T-1098; `podssh-cli --lib` then 1,463 passed. the slim build's clippy, as `scripts/gate.sh` runs it: clean. Not yet run: `release.yml`'s job `linux-slim` (its static musl binaries, `check-static.sh`, `release-short.sh --slim` and the sizes in the notes), at the next run of the release workflow.

2026-12-03: `release.yml` by hand at `db2f1e4` (a dry run, run 47049421649): the jobs `linux slim
x86_64-unknown-linux-musl` and `linux slim aarch64-unknown-linux-musl` passed. Each binary is static
(`check-static.sh`: no NEEDED entry and no program interpreter, a static PIE); `release-short.sh --net --slim` on
x86_64: `--version`, the manual (15,358 lines), keygen, `iroh:x` and `warp://` refused with 70 with the full binary
named, and `proxy github.com 22` through the live relay; on aarch64 its checks of the slim build passed too. Sizes:
the slim x86_64 binary 27,993,600 bytes, aarch64 20,984,744; zipped as artifacts, 12,748,457 against the full
binary's 15,373,685. The Prove holds whole.

# T-1196: `podssh update --check` at the newest release checks no signature, and says nothing to do where the newest could not be installed

**Source:** the third outside black-box pass of T-809 (two testers with a debug binary of `main` at `7930635`, README, `docs/` and `podssh man`, no source; this host's loopback, the default relay and OpenTunnel), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

At the newest release, `podssh update --check` printed "is the newest release: nothing to do" and checked no signature;
the manual says `--check` "names the release, checks its signature, and names the file that it would replace". The newest
release, `v1.1.0-beta.3`, is signed under the repository's former name, which this build refuses (65) when asked for by
tag (T-967), so "nothing to do" hides that the newest release could not be installed. Reproduced twice.

## Premise

- Read: `update` in `crates/podssh-cli/src/update/mod.rs`: `pod_release::update::plan` gives `UpToDate` where this build's
  version is the newest's, and that arm printed "is the newest release: nothing to do" and returned before `steps::signed`,
  `--check` or not. `moved` (T-967) wraps only the `signed` call, so it never ran at the newest. Confirmed by reading;
  the reproduction is the testers' (UNVERIFIED here).

## Approach

1. `--check` checks the signature of the release that it names, also at the newest, and says what it found: "signed as
   expected", or the refusal's line and its code (65 under T-967's rule).
2. Or, if a check at the newest must not fetch, the manual says so and the line says "the signature is not checked at the
   newest"; decide by what the manual promises (record it in `## Decision`).
3. A test with a stand-in release index: the newest, signed and not.

## Decision

`--check` at the newest release checks its signature (the first of the Approach's ways), as the manual promises: with this
build at the newest, `--check` fetches `SHA256SUMS` and its bundle, checks them as for any tag, and says "podssh V is the
newest release, signed as expected: nothing to do"; a refusal is the line and the code of any other check (T-967's line
for a release before the move, 65). It reads no binary and replaces nothing. A plain `update` at the newest stays "nothing
to do" with no fetch: it promises no check, and the existing test pins that no `SHA256SUMS` is asked. Lost: the second
way (the manual and the line say that the newest is not checked): it would keep a "nothing to do" that hides a newest
that this build cannot install, which is what the testers found. Lost: a check when this build is newer than the newest
(a build of `main`): it names no release to install, and a refusal there would fail a build that needs nothing.

## Prove

`cargo test -p podssh-cli --test update` (or the update module's tests): both rows
(`check_at_the_newest_release_checks_its_signature`: signed as expected; signed under the old name, refused with 65).

## Done

2026-12-09, Linux x86_64, Rust 1.99.0, merged with the batch of 2026-12-09. `update` (`crates/podssh-cli/src/update/mod.rs`) checks the signature at the
newest release under `--check` (`at_newest`): "signed as expected: nothing to do", or the refusal's line and its code;
a plain `update` at the newest still fetches nothing. The notes of `update` in the manual say so. Measured: `--test
update` with `check_at_the_newest_release_checks_its_signature` (the newest signed as expected; signed under the former
name, refused with T-967's line and 65), the cli lib suite (1615), `--test man_page`, clippy `-D warnings`: passed.

Found by the gate after the push (`windows-arm`, `cab3f6b` to `d7ec6d8`): the operator smoke's row `update` wanted 0 or
1 of `update --check`, and the newest release now gives 65 under T-967. The row passes that 65 when its line is the
refusal of a release signed before the move (`v1.1.0-beta.3` or older), and fails each other 65
(`scripts/smoke-operator.py`). The stub of `agent_relay.rs` re-exported `with_agent`, unused on Windows: allowed there.

# T-1393: The `image` job of `release.yml` fails on its check of the pushed image, so the image has no attestation

**Source:** the tag run 52554989111 of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The image is pushed, and the job ends before it attests it and writes its digest into the release.

## Premise

- Measured, 2026-12-29: `cannot overwrite digest`. `docker create --platform` by the digest of the index fails on the runner for the second
  platform, which `scripts/pull-image.sh:19` already tells. The job is `image` (`.github/workflows/release.yml:790`).
- Read from the registry: all four platforms hold the released files. A new run of the job takes the workflow of the tag and fails the same way.

## Approach

Check each platform by the digest of its own manifest, taken from the index. Attest after that.

## Prove

The job passes on a test tag or a dry run that reaches the check, and fails on a planted wrong file. The run of `.github/workflows/release.yml` shows it.

## Done

2026-12-29, not yet in a run at GitHub: `scripts/check-image.sh` pulls each platform by the digest of its own manifest and asks that the index
holds no platform beside the files. A dry run of `release.yml` pushes to a registry on the runner (`images/registry`) and takes the same way
to the end of the check. Tried on a Linux host with four small files: right files pass, a wrong file and a platform with no file fail.
2026-12-30: the dry run 52752522351 took the whole way of the check on a runner, and so did the tag run 52831282456, where the images equal
the files. Then the attestation failed with "No credentials found for registry ghcr.io": the step before it had logged out. A dry run leaves
that step out. The early logout is gone. Next: the tag run of the next release stores the attestation and checks it.
A new run of the tag's job cannot repair the images of `v1.1.0-beta.5`, as it takes the workflow of the tag. A workflow of its own on `main`
could: it compares the images with the published files, as `scripts/check-image.sh` does, and then attests their digest. Its signer is then
that workflow and not `release.yml`, which the release page would have to say.

2026-12-31: that workflow is `.github/workflows/image-attest.yml`, by hand on `main` with the tag as input. It also asks that each published
file has its provenance from `release.yml` at the tag, and that each image holds what `packaging/ghcr/Dockerfile` makes and no more
(`scripts/check-image-shape.sh`). The two checks of an image ran on a Linux host against a local registry. The workflow has not run.
2027-01-01: the workflow ran for `v1.1.0-beta.5` (run 53082007528) and attested its image. The `image` job of the tag run 53195702638 of
`v1.1.0-beta.6` is green, and `gh attestation verify oci://ghcr.io/podutils/podssh:v1.1.0-beta.6 --owner PodUtils` names `release.yml` at the
tag as the signer.

# T-1394: The release files are built with two versions of Rust

**Source:** a check of the compiler of each file of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A fault of one compiler meets some files and not others, and a test on one says less about another.

## Premise

- Measured, 2026-12-29: Windows and macOS files carry Rust 1.101.0, which `release.yml` pins (`.github/workflows/release.yml:392`). Linux
  files carry 1.99.1, from the build image that is pinned by its digest.

## Approach

One version for each target: move the build image, or give the Linux jobs the same toolchain.

## Prove

Each file of a dry run names the same compiler. Read with `rustc` marks of each file of `.github/workflows/release.yml`'s dry run.

# T-1424: Two files of a release are not in `SHA256SUMS`

**Source:** podcrates' check of the files of v1.1.0-beta.5, 2026-12-30, no issue
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Who checks a download by `SHA256SUMS` learns nothing about `THIRD-PARTY-LICENSES.md` and `provenance.sigstore.json`.

## Premise

- Measured, 2026-12-30: `v1.1.0-beta.5` has 17 files and 13 lines in `SHA256SUMS`. Without a line are these two, `SHA256SUMS` itself and its
  signature. At `f2c296501`, line 635 of `.github/workflows/release.yml` named `podssh-*` and `release-index.json` alone.
- podcrates says that the same is true for podnet.

## Approach

One form for podssh and podnet, agreed with podnet's session: a line for each file but `SHA256SUMS` and its signature. The provenance is made
before the sums then, or the notes say why it has no line.

## Prove

A dry run of `.github/workflows/release.yml` compares the names in `SHA256SUMS` with the files that it would publish, and fails for one that
is missing and not on the list of two.

2026-12-31, not yet in a run at GitHub. `.github/workflows/release.yml` writes the body (and `CHANGES.md`) and the provenance before
`SHA256SUMS`; the sums and `release-index.json` name each file. `scripts/check-sums-names.sh` compares the names with the files, also in a
dry run. `.github/workflows/release-proofs.yml` asks for the lines from `v1.1.0-beta.6` on. The `podssh update` of `v1.1.0-beta.5` and the
installer look up single lines, so more lines do not stop them (read in pod-release `v0.100.0` and in the installer's core, not run).
`pod-release` refuses a line that the index does not name, so the index names the files too. Tried on a Linux host with small files.

## Done

2027-01-01: `v1.1.0-beta.6` has 17 files and 15 lines in `SHA256SUMS`, each right; without one are the sums and their signature. The dry run
53187878085, the tag run 53195702638 and `release-proofs.yml` 53200949019 passed. `podssh update` of `v1.1.0-beta.5` takes the release on
Linux, macOS and Windows (`update-live.yml` 53200952875).

# T-1443: update swaps the binary with no check of the installed services

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A service of `serve` or `node` that does not start with the new binary locks its owner out of a machine.

## Premise

- Read: `crates/podssh-cli/src/update/mod.rs` swaps the file and looks at no installed service; the notes of `v1.1.0-beta.5` say so.

## Approach

Before the swap, the new binary reads the settings of each installed service and says which would not start. It stops the update then,
with a way to force it; `--rollback` stays.

## Prove

A service with a setting that the new binary refuses: the update stops with one line and the old binary stays. Run with
`cargo test -p podssh-cli`.
