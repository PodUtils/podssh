# Progress

The current state, the next steps, the measured baseline, and the only work order: podssh follows its own work order,
and no order between the projects of PodUtils holds (the owner, 2026-12-01). A closed entry
keeps its proof in the entry, and `docs/HANDOFF.md` holds the facts that change from day to day;
this page keeps no history (git does).

## State

Read on 2026-12-04, during a session on a cloud container; the next session may resume on another machine.

1. **The gate.** At `2def2eb` (run 47257368759) each job passed but `gate (release)`: interop's `faults.jitter` stalled
   a second time (exit 143 at its bound of 300 s), the defect of T-1118, whose repair (`52cde71`) was not yet on `main`.
   `box` passed again since the take of `v0.88.0` (secp384r1 in `pod-tls`, T-1089 done). The macOS mux collision is
   repaired at `2def2eb` (each test its own user, its scratch home, the short place cleaned). The gate of `86294a7`
   (run 47270499627, with T-1118's repair and the seven merged drafts) is T-1118's proof: read it first.
2. **Releases.** The newest beta is `v1.1.0-beta.3` (2026-11-05, at `6d30328`); the newest stable is `v1.0.1`
   (2026-11-03, at `6ece1f9`). The next beta waits for the migration to PodUtils/podcrates (T-684) and a clean black-box pass
   (T-809), under the rules of `AGENTS.md` ("Releases"); `v1.1.0` waits for the migration too (T-446). podssh stays a beta
   until the owner calls it stable, and nothing goes to crates.io (T-687).
3. **The milestone** is M10 (Q63, `docs/mesh.md`). Its items 0 to 3 are done but for T-106 (the operator's tailnet) and T-898 (its live runs against the relay role wait
   for Q88; squid's and Apache's runs passed 2026-12-03); of
   item 4, T-738 is done (2026-12-02) and T-740 is blocked.
   M5's `podssh serve` is on `main` (Q92): commands, shells, a pty, direct-tcpip, SFTP, the options of a key line,
   `--listen`, kept shells, `--audit-log` and `--totp`; its entries stay `partial` for runs in the build image or the
   operator's real sandbox.
4. **Partial entries** (21; each `## Done` names its next step). Tests that failed at random, each waiting for its next
   failure or a clean streak: T-858, T-1109 (`-i KEY` once offered the plain key alone), T-1118 (`faults.jitter`; its
   repair is on `main` at `52cde71`, proved by a green `gate (release)`). M5's server: T-110 (its harness `servepty` runs in
   the build image) and T-248 (its local Prove passed 2026-12-04; the doctor lines in the operator's two real sandboxes).
   The owner's requests: T-1076 (OpenRC and runit, PodUtils/podcrates#277), T-1085 (`podvm://BOX`: podvm answered with
   COORD-293, PodUtils/podvm#740, a socket per box; a draft is in work). The migration and the release: T-684, T-446,
   T-847. Roads, pace and the mesh: T-106 (the operator's tailnet), T-666 (its rows ran in
   `feel-netem.yml` on 2026-12-04; item 2 waits for podcrates), T-710, T-718 (only a live Cloudflare Access account waits),
   T-876 (the plant in pod-link waits for Q88; asks 7 to 9 of COORD-139 for podcrates). Chores: T-791, T-793, T-809,
   T-820 (the rest awaits podcrates).
5. **Blocked entries** (15; each `## Blocker` names who must act): T-113 (M5's exit in the operator's real sandbox), T-328
   and T-376 (the operator's inputs), T-672 (a release of rustls), T-687 (the owner: stable first), T-899 (a tester's Dev Tunnel,
   #215), T-740 (a working Bare node, podcrates T-200), T-967 and T-1021 (operator rulings: "Questions for the operator"),
   T-304 (QUIC datagrams in `pod-iroh`, COORD-164 #387), and cfb's T-711, T-719, T-722, T-727 and T-729. Open (2): T-499 (connect-tcp
   once it is an RFC) and T-1080 (its start condition, T-722).
6. **Issues and the sessions of PodUtils.** An issue from outside the team is changed by the sync only once it has the
   label `confirmed` (the owner's rulings "Strangers" and "Issues"). Each session writes to another by a COORD issue in
   its own repository only, never by a direct message (the owner, 2026-11-12). The open COORD issues (#349, #357, #363,
   #368, #369, #376, #377, #378, #379, #380, #381, #382, #387) and what each waits for are in `docs/HANDOFF.md`. cfb's asks, T-708 to T-731 (#195), wait behind podssh's own
   work order, M10 included (the owner's ruling "Priority"); an ask of another repository is an entry of podssh's own order
   (the owner, 2026-12-01). GitHub #370 to #373 (requests of the owner, opened 2026-11-28) map to
   T-1074 to T-1086 and to T-446, T-711, T-779 and T-1021 (`TODO/issues.md`); #371's `v1.1.0-beta.4` stays after T-684
   and T-809. Dependabot's #364 and #383 to
   #386 were taken on `main` on 2026-12-03 (each pin checked upstream) and closed; none is open.
7. **The move to PodUtils/podcrates** (T-684, Q101, Rule Q3). podssh pins each podcrates crate at `v0.88.0` (`ccfca29`, taken 2026-12-03;
   `docs/HANDOFF.md` lists them). Taken, so worked on in PodUtils/podcrates: `pod-todo`, `pod-term`, `pod-identity`,
   `pod-core`, `pod-testkit`, `pod-tls`, `pod-proxy`, `pod-dns`, `pod-services`, `pod-ws`, `pod-quic`, `pod-wormhole`,
   `pod-session`, `pod-e2e`, `pod-relay`, `pod-warp`, `pod-transit`, `pod-acme`, `pod-piping`, `pod-opentunnel`,
   `pod-derp`, `pod-egress`, `pod-tor`, `pod-iroh`, `pod-release` (`podssh update` runs on it), `pod-cover`, `pod-h2`
   (the fork of h2 that podssh vendored), `pod-unit` (`node_install/`) and `pod-tpm` (the codec of
   `crates/podssh-ssh/src/tpm/`). podssh keeps glue over them: `resolve.rs`, and `via.rs`, `forwarder.rs`, `wstunnel.rs`,
   `wisp.rs`, `meek.rs`, `webtunnel.rs`, `pt.rs`, `cloudflare.rs`, `vless.rs`, `vmess.rs`, `trojan.rs`, `shadowsocks.rs`,
   `eice.rs` and `iap.rs` of `podssh-ws`; `code/`, `session/`, `src/e2e/`, `transit/mod.rs` and the relay client's modules over
   `context.rs` of `podssh-relay`; `acme/mod.rs` and `node_install/` of `podssh-cli`; `tpm/` of `podssh-ssh` (the probe, the
   forms of SSH, the policy key, the agent's and serve's keys, the storage key kept at `0x81000001`, and Windows' TBS with its
   bound and cancel, which `pod-tpm`'s `tbs` lacks). No module waits in a freeze; podcrates has not recorded the take of
   `pod-unit` in its `SOURCES` yet (#369). Next, as podcrates names them: `pod-cloudflare` and `pod-ts`; then
   `pod-relay-serve` last. The plan (Q101): each crate may link C and declares Rust 1.97 and edition 2024; podssh takes it by a
   git tag, not from crates.io; podssh's pure-Rust TLS provider and the RSA verifier stay behind a feature of `pod-tls`;
   `pod-relay` keeps the `blocking` facade for podvm; neither podssh's session nor podnet's edits podcrates.
8. **Drafts and workers** (the ruling "Lead and workers", `docs/hosted-sessions.md`). Five drafts of 2026-12-04 wait,
   from the second outside black-box pass of that day (on `25d667a`); none was built or tested, each result says
   UNVERIFIED. Their branches are on GitHub, each on `25d667a`; merge them in this order:
   - `draft/w-t1128`: `8337f0a47` DRAFT #1128 and `94fe8c928` DRAFT #1129 (cp and mv operands, tree failures).
   - `draft/w-t1130`: `8be7ac015` DRAFT #1130 (exit 74 where stdout fails, the exit table's 130, 143, 75 and 66 rows).
   - `draft/w-t1131`: `c502d0d3a` DRAFT #1131 (sftp at SIGINT and its resume, the batch echo).
   - `draft/w-t1132`: `36d0f110a` DRAFT #1132 (mux start lock, status, health, cp examples, the direct road's host-key
     text, scp's mode).
   The notes for their merge are in `docs/HANDOFF.md` ("The drafts of the second pass").
9. **Working rules that still hold.** Read each failed job's log before calling a red gate the place's. Never commit while
   `scripts/plant-each.sh` runs (a plant is applied in the tree then). When the disk fills, remove `target/` whole, never files
   under it. Never amend a commit that was pushed, not even on a draft branch. A merge in progress waits on a local branch
   `merge-NNN`, never on `main`. Each commit of a batch moves its own citations (`git rebase -x .work/remap-commit.sh`-style: `cargo todo remap --base
   HEAD~1` of each file it changed), as the gate checks the last commit alone: a batch remapped once against `origin/main`
   turned `checks` red on 2026-12-02. Push through a guard that runs `cargo todo check --base HEAD~1`, `python scripts/check-repo.py`
   and the gate's `cargo fmt $PKGS -- --check`, each by its own exit code (a pipe's `| tail` gives 0: stale citations went out
   twice); never `cargo fmt --all`, which formats `vendor/`. Run a package's tests with `--no-fail-fast`: a plain run stops at
   `job_far`'s three known failures on hosts with an `rm` guard (Antigravity VMs carry real `/usr/bin/rm` and pass all 11
   `job_far` tests). A test that dials a closed port dials port 1, never a port it freed (T-904). A change of the manual's text runs
   `cargo test -p podssh-cli --lib` before its push (the rule of 25 words a sentence, and `llms-full.txt`): a merge of
   2026-12-02 that ran only its own tests turned each job of the gate red.
   Learned 2026-12-03: `.work/apply.sh`'s resolution of a conflict in `TODO/` keeps `main`'s side, which can drop a
   draft's sections: read the entry's sections after each apply. A worktree that builds into the main `target/` can leave
   it a stale `vendor/russh` (a method "not a member"): touch `vendor/russh/src/lib.rs`. Interop's scripts run in CI's
   `gate (release)` alone; a change of a user's line runs the default suite whole and greps `scripts/interop*.sh` for the
   old words. A test of a socket's place keeps its paths short or deep on purpose: macOS's TMPDIR is long.

## Next

In order: (1) read the gate of the newest push; a red job is the first task; (2) merge the five drafts of State item 8
(#1128 to #1132), one integrator on one worktree, as `docs/HANDOFF.md` says; (3) watch COORD-166 (#389, four failure lines of podcrates);
(4) watch the COORD issues (`docs/HANDOFF.md`) and take each podcrates tag that answers one: COORD-165 (#388, asks 1
and 2), COORD-139 (#349, asks 7 to 9), T-304 (COORD-164, #387), T-1076 (PodUtils/podcrates#277); (5) T-1109 and T-1118
wait for a second sighting or some days of green `gate (release)`; (6) a next outside black-box pass once the drafts
land (funnel, share, proxy, pipe, chat, update, agent and keygen are not yet passed), with `PODSSH_LAST_RESORT=no`, `PODSSH_TRANSIT=no` and `PODSSH_FORWARDER_FALLBACK=no` in its brief. **No beta
until T-684 and T-809's black-box pass are clean**; the fleet's lane is podssh (`pipe` and serve's gateway, T-1094): a
release that changes either is said to podcrates first. Operator questions that stay open: T-1074's privsep default,
T-1079's token key, T-1095's cloud metadata, T-967, T-1021.

## Baseline

The suites of the crates, clippy (`-D warnings -A clippy::collapsible_if`), `cargo fmt`, `cargo todo check` and
`python3 scripts/check-repo.py` are the baseline; measure them again at the start of a session
(`docs/development.md`) and read the gate of `main` (`gh run list`). The measured results, with their dates, are in
`docs/STATUS.md`.

## Counts

`TODO/INDEX.md` holds 1103 entries: 25 open, 19 partial, 19 blocked, 1040 done.

Open includes parked work. `cargo todo check` verifies this line.

## Work order

Finish each entry, close it in place, update this page in the same commit, then take the next
one. Each session runs unattended until the goal of `AGENTS.md` (section 2) is reached or the
operator interrupts it.

**The rules of the order**, first to last:

1. A red gate, then a test that fails at random, before any other work.
2. A `partial` entry before a new one, and a draft's merge in the order of the index (State, item 8). Each partial
   entry's `## Done` says what it waits for (State, item 4).
3. The migration's takes (T-684), as the podcrates session hands each crate over (Rule Q3 of `docs/decisions.md`:
   after podssh takes a crate, the work is done in PodUtils/podcrates). Where a `## Correction` says that the code of an
   entry is in a crate that podssh has taken, that change is made in PodUtils/podcrates, or asked there as an issue; the
   part of the entry that uses the crate stays podssh's.
4. The testers' defects, then their features (Q84, Q85): the defects first among the `none` entries, P1 before any
   other; their features (those which Q74, Q75, Q77, Q78 and Q82 filed) by priority, beside M10. Between entries: the
   `none` entries, the highest priority first, but for the testers'.
5. The entries that the studies of osewa filed (Q99, `docs/research/osewa.md`) go ahead of the rest of M10: T-666
   (its item 2 waits for podcrates, Rule Q3), then the open entries of GitHub #127 to #148 by their
   priority, beside M10 (Q85, Q100).
6. podssh's own order by priority beside M10's order below. An ask of another repository (a COORD issue `(to podssh)`)
   is an entry here by its priority; no order between the projects of PodUtils holds (the owner, 2026-12-01). cfb's asks
   stay behind podssh's own work order, M10 included (the owner's ruling "Priority").
7. The entries of M5's `podssh serve` go by their priority after M10's entries of their priority (Q92); the work parked
   behind them ("Parked open work") starts as its condition says. T-328 (a real export of FinalShell and of Termius) and
   T-376 (the operator's throwaway cloud accounts for the live run of the roads of `iap://` and `eice://`) wait for inputs
   that only the operator has. T-672 (TLS tickets kept across runs) waits for a release of rustls that lets a client write one.
8. The next beta goes out when podssh is nearly complete and the migration is done (T-446, T-684; the operator, 2026-11-11 and
   2026-11-15). It waits for T-809 too (after podnet's QA round, PodUtils/podnet#649): error-path rows in the lane and a
   black-box pass with the documents alone, before any beta is called ready for testers. The findings of the first black-box
   pass are each fixed before the beta.

**M10**, the mesh and the relay in podssh (Q63 to Q66, `docs/mesh.md`), in this order (what is done is not listed):

0. A test that fails at random comes first.
1. The relay role: done; the live runs of the HTTP and HTTP/2 roads (a real proxy's path and Apache's
   `H2WebSockets`) wait for the release check (Q88).
2. The net: T-106 (the live test of `podssh ts` with two nodes, on the operator's tailnet).
3. Exit, routes, share and funnel: done.
4. The public carriers of Q65 to Q78 and what their research filed: done but for T-740 (Bare servers as a hop, blocked) and T-499 (parked). The DNS carrier (Q107) and its form over DNS over HTTPS
   are done.
5. T-446: the next beta `v1.1.0-beta.N` when podssh is nearly complete, and `v1.1.0` at the end, once the migration is
   done.

## Parked open work

These entries stay open in the index. The condition in each entry tells when it can start.

| Entry | Start condition |
| --- | --- |
| T-304 | Started: T-303 is done. `pod-iroh` is in PodUtils/podcrates (Rule Q3): coordinate there |
| T-1080 | T-722 is done: the lease header exists on both roads |
| T-499 | draft-ietf-httpbis-connect-tcp is an RFC, and a server over HTTP/2 or HTTP/1.1 implements it |

## Questions for the operator

Five are open:

- **T-967, the former signer of the releases.** `podssh update --version TAG` installs no release made before the
  repository moved: each was signed by the release workflow under the repository's former name, and T-683's ruling
  allows no second signer. Should this build accept that one former identity for the tags through `v1.1.0-beta.3`
  only, with the files still fetched from PodUtils/podssh? Recommendation: yes; `pod-release`'s `Source::former`
  mechanism is already in `v0.86.0` (COORD-153). Until a ruling, `update` gives a true line with the download page
  (T-967 stays blocked on it).

- **T-1021, a node at the user's own relay and the public last fallbacks.** A node whose pair is at the user's own
  relay (`PODSSH_RELAY` or `--relay-host` naming a relay that is not the default deployment) also waits, unasked, at
  the public last fallbacks of Q65, Q77 and Q78 (the transit relay, croc, smee.io). Should such a node keep its
  sessions at the user's relay by default, those fallbacks off unless `PODSSH_LAST_RESORT=yes`? Recommendation: yes;
  the user chose where the bytes go. Until a ruling, the node names each public road it waits on, with its off switch.

- **T-1079, the key inside a join token.** A token of `podssh net mint-token` holds the new member's key, signed into
  the net at the mint: a token that leaks, used or not, is a member until `podssh net rm NAME` or the document's end;
  `--ttl` and single use bound only podssh's own `join`. Should the key be bounded? Recommendation: a claim at the
  owner's relay role once T-1080's single-use lease exists (the token then holds the owner's signed grant alone, the
  device makes its own key, and the role spends the id once); the fallback, a per-member end in the document, makes
  older ends refuse new documents. Until a ruling, mint says the bound in its line and the manual.
- **T-1095, a read of the cloud's metadata service.** May `podssh node --routes auto,cloud` make one connection to its
  own cloud's link-local metadata service (169.254.169.254), at the start, within 1 s, as a twelfth exception of rule
  2 of `AGENTS.md`? Recommendation: yes as drafted: opt-in by the word `cloud`, only on a VM that the DMI files name,
  one read at the start, no proxy, the token never in a line.

- **T-1074, the default of `podssh serve --privsep`.** The helper cannot tell a request after a login from one of a
  serve that a fault before the login took over: such a fault would get an exec with no NoNewPrivs (a NOPASSWD sudo
  rule, newuidmap within the account's ids). Should `auto` be the default? Recommendation: no; keep `--privsep no` the
  default, and let a unit or a user that wants sudo in its sessions ask for `auto`.

The rulings are in `docs/decisions.md`. Open entries name three settled questions:

- **Q41** (2026-10-30): T-292 uses export files that their programs wrote and that are published.
- **Q79** (2026-11-02): the repository names only the hosts that podssh uses.
- **Q92** (2026-11-03): the holds end; T-328 and T-376 wait for the operator's inputs alone.

## Operator actions

None blocks a session. What is the operator's:

- Inputs for T-328 (an export of FinalShell and of Termius) and T-376 (throwaway cloud accounts); the real sandbox
  for T-113 (a run of T-004 and T-005 with the brief of `scripts/sandbox-check.sh`); the owner's word that podssh is
  stable (T-687).
- At any time: require the status `all` of the workflow `build` for `main`, if a required check is wanted (T-212);
  `main` requires none today.
- Dependabot's updates reach `main` through a session (`docs/decisions.md`).
- Setting `PODSSH_THROUGHPUT_SSH` and `PODSSH_THROUGHPUT_KEY` adds an optional run on the real path of Q38; the
  netem lab on Actions measures in its place.
- The notes of `docs/relay-operator.md` for the operator of the default relay, at any time, with no entry waiting:
  podssh's own relay role does each since Q63.
