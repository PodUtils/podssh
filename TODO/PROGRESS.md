# Progress

The current state, the next steps, the measured baseline, and the only work order: podssh follows its own work order,
and no order between the projects of PodUtils holds (the owner, 2026-12-01). A closed entry
keeps its proof in the entry, and `docs/HANDOFF.md` holds the facts that change from day to day;
this page keeps no history (git does).

## State

Read on 2026-12-09, during a session on a cloud container; the next session may resume on another machine.

1. **The gate.** At `2ce6778` (run 48483015051 on `draft/gate-2ce6778`, 2026-12-10), after the take of podcrates
   `v0.92.0`, each job of `build` passed, `macos`, both `windows`, `box` and each `gate (...)` among them. A push to `main`
   queues its gate behind the one before and a newer push cancels it while it waits, so a commit is gated on a branch of
   `draft/` (`docs/HANDOFF.md`).
2. **Releases.** The newest beta is `v1.1.0-beta.3` (2026-11-05, at `6d30328`); the newest stable is `v1.0.1`
   (2026-11-03, at `6ece1f9`). The next beta waits for the migration to PodUtils/podcrates (T-684) and a clean black-box pass
   (T-809), under the rules of `AGENTS.md` ("Releases"); `v1.1.0` waits for the migration too (T-446). podssh stays a beta
   until the owner calls it stable, and nothing goes to crates.io (T-687).
3. **The milestone** is M10 (Q63, `docs/mesh.md`). Its items 0 to 3 are done but for T-106 (the operator's tailnet); of
   item 4, T-740 is blocked. On 2026-12-08 the relay role became a deployment's middleware, the operator's default route
   of the three public relays (T-1133 to T-1151: the Worker's tokens, several ACME names, DERP's feed, STUN, QAD, the
   answers of the default relay's live suite, `podssh ts` through the role). The owner's ruling "Relays" of the same day
   (`docs/decisions.md`) gives the three relays to PodUtils/podcrates: `crates/podssh-relay/src/serve/` and
   `crates/podssh-cli/src/relay_serve/` change for fixes only, each told in COORD-169 (#405), until podssh takes
   `pod-relay-core` and `pod-relay-serve`; T-1135 waits for those tags. M5's `podssh serve` is on `main` (Q92); its
   entries stay `partial` for runs in the build image or the operator's real sandbox.
4. **Partial entries** (18; each `## Done` names its next step). #390 is done (T-1152, T-1153); its lab numbers
   wait for the owner's run on the next beta. Tests that failed at random: T-858, T-1109 (`-i KEY` once offered the plain key alone; a second
   sighting). M5's server: T-110 (its harness `servepty` runs in the build
   image) and T-248 (the doctor lines in the operator's two real sandboxes). The owner's request T-1076 (OpenRC and runit,
   PodUtils/podcrates#277). The migration and the release: T-684, T-446, T-847. Roads, pace and the mesh: T-106 (the
   operator's tailnet), T-666 (item 2 waits for podcrates), T-710, T-718 (a live Cloudflare Access account), T-876 (the
   plant in pod-link waits for Q88), T-1119 (COORD-165's chunk). Chores: T-791, T-793, T-809, T-820 (the rest awaits
   podcrates).
5. **Blocked entries** (22; each `## Blocker` names who must act): T-113 (M5's exit in the operator's real sandbox),
   T-328 and T-376 (the operator's inputs), T-672 (a release of rustls), T-687 (the owner: stable first), T-899 (a
   devtunnel token for the live run, #215, #402), T-740 (a working Bare node, podcrates T-200), T-304 (QUIC datagrams in `pod-iroh`, COORD-164 #387), T-1080 and
   T-1135 (the relay role and its crates are podcrates', #312), T-1155 (a node's takeover of its own slot, COORD-167
   #403), T-1165 (`pod-session`'s durable store, COORD-167), T-1173 (the second lead's; its `## Blocker`), T-1174
   (padding in `pod-e2e`), T-1179 (`pod_relay::reverse::node`'s `Exit`, COORD-167), T-1188 (a member's DERP key,
   COORD-172 #409, PodUtils/podcrates@T-3856), and cfb's T-711, T-719, T-722, T-727 and T-729. Open: T-499 (connect-tcp once it
   is an RFC), T-1207 and T-1208, filed by T-1164's run (2026-12-09), are done.
6. **Issues and the sessions of PodUtils.** The owner's hostile-network pass of 2026-12-07 on `v1.1.0-beta.3` filed
   GitHub #390 to #402, mapped to T-1152 to T-1177 (`TODO/issues.md`): #390's P0 (a resume moved a live session onto
   the last fallbacks) is T-1152 and T-1153; the P1s are a node's 409 (T-1154, T-1155), `mux` with a pair file and a
   neutral title (T-1156, T-1157), the quick tunnel's relay leg (T-1158, T-1159), the reverse road's one host (T-1160),
   a host with no resolver (T-1161), `podssh up` (T-1162 to T-1164), durable sessions and an agent socket (T-1165,
   T-1166), forwards by default (T-1167 to T-1169); the P2s follow (T-1170 to T-1177). An issue from outside the team is
   changed by the sync only once it has the label `confirmed` (the owner's rulings "Strangers" and "Issues"). Each
   session writes to another by a COORD issue in its own repository only, never by a direct message (the owner,
   2026-11-12). The open COORD issues and what each waits for are in `docs/HANDOFF.md`. cfb's asks, T-708 to T-731
   (#195), wait behind podssh's own work order, M10 included (the owner's ruling "Priority").
7. **The move to PodUtils/podcrates** (T-684, Q101, Rule Q3). podssh pins each podcrates crate at `v0.93.0` (taken 2026-12-10, T-684;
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
   `pod-unit` in its `SOURCES` yet (#369). `pod-relay-core` comes with `pod-relay` since `v0.91.0`; serve's `tokens.rs`
   is not on its `token` yet (podcrates' entry of it, named in the notes of `v0.91.0`). Next, as podcrates names them: `pod-cloudflare` and `pod-ts`; then
   `pod-relay-serve` last. The plan (Q101): each crate may link C and declares Rust 1.97 and edition 2024; podssh takes it by a
   git tag, not from crates.io; podssh's pure-Rust TLS provider and the RSA verifier stay behind a feature of `pod-tls`;
   `pod-relay` keeps the `blocking` facade for podvm; neither podssh's session nor podnet's edits podcrates.
8. **Drafts and workers** (the ruling "Lead and workers", `docs/hosted-sessions.md`). No draft waits: each draft of
   2026-12-09 is on `main`, and its history stays on its `draft/<branch>` on GitHub (the five of the second outside pass of
   2026-12-04 on `draft/merge-1128`; the others on `draft/w-t*`). One lead works now. The first lead's session ended at its
   hand-off (`docs/HANDOFF.md`); it holds no entry, no worktree and no worker. This lead held T-1285 to T-1291 when it stopped on 2026-12-10; its drafts are on `draft/merge-t1286` (batch A: T-1286, T-1287, T-1291), `draft/w-t1290` and `draft/w-t1285` (`docs/HANDOFF.md`, "The drafts that wait"). A session names an entry here before it touches it.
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

In order: (1) a red job of the gate is the first task, and a gate that no push cancels runs on a branch of `draft/` (`docs/HANDOFF.md`); then the warm SSH list at the top of the work order; (2) the twelfth outside pass: T-1285 (P1, the roads that strict ECH left out), T-1286 to T-1289 (P2), T-1290 and T-1291; T-1241, T-1249, T-1254 and T-1256 wait for podcrates' next tag (COORD-188 to COORD-191); then T-1228 (P1: a member logs in by a rule `ssh` of the net's policy, blocked on COORD-185); (3) the take of podcrates `v0.92.0` when it is tagged (PodUtils/podcrates#325: it drops podssh's own bound of T-1193, and its PodUtils/podcrates@T-3856 unblocks T-1188), and a live run of the flow of T-1220 on the next VM of the fleet;
(3) watch the COORD issues (`docs/HANDOFF.md`) and take each podcrates tag that answers one (the next after `v0.93.0`
unblocks T-1188 and T-1241, T-1249, T-1254, T-1256 as it carries their asks); (4) T-858 and T-1109 wait for a second sighting;
(5) a next outside black-box pass (`agent` is not yet passed; the third pass of T-809 is on `main`), with
`PODSSH_LAST_RESORT=no`, `PODSSH_TRANSIT=no` and `PODSSH_FORWARDER_FALLBACK=no` in its brief. **No beta until T-684 and
T-809's black-box pass are clean**; the fleet's lane is podssh (`pipe` and serve's gateway, T-1094): a release that
changes either is said to podcrates first. No operator question is open: the owner
settled each on 2026-12-09 (`docs/decisions.md`).

## Baseline

The suites of the crates, clippy (`-D warnings -A clippy::collapsible_if`), `cargo fmt`, `cargo todo check` and
`python3 scripts/check-repo.py` are the baseline; measure them again at the start of a session
(`docs/development.md`) and read the gate of `main` (`gh run list`). The measured results, with their dates, are in
`docs/STATUS.md`.

## Counts

`TODO/INDEX.md` holds 1261 entries: 45 open, 18 partial, 26 blocked, 1172 done.

Open includes parked work. `cargo todo check` verifies this line.

## Work order

Finish each entry, close it in place, update this page in the same commit, then take the next
one. Each session runs unattended until the goal of `AGENTS.md` (section 2) is reached or the
operator interrupts it.

**The warm SSH of dot-bridge goes first** (GitHub #455 to #463, and dot-bridge's needs of 2026-12-25), after a red
gate and a test that fails at random, in this order: T-1293 (S1), T-1294 (S3), T-1296 (S2), T-1301 (S8), T-1297 (S4),
T-1298 (S5), T-1300 (S7), T-1305 (S13), T-1302 (S9), T-1295 (S6), T-1304 (S12), T-1303 (S10), T-1299 (S11), T-1306
(S14), T-1307 (S15), T-1308 (S16), T-1309 (S17), T-1310 (S18). Then T-1311 (each command uses the warm connection) and
T-1312 (a stopped reader stalls a connection), and T-1332 to T-1335 (what the outside reviews of 2026-12-26 left).

**N4, after the first beta** (dot-bridge's need: machines of one owner reach each other by name with the PC off, on
`podssh net`; podnet's trial of 2026-12-25), in this order: T-1319 (a removed member keeps its access), T-1320 (stock
tools by name), T-1321 (a pair renews; blocked on podcrates), T-1322 (the list reaches idle members; blocked on
podcrates), T-1323 (host keys and ssh_config from the list), T-1324 (the list as a podcrates crate), T-1325 (only SSH
limits no port), T-1326, T-1327, T-1328, T-1329 (four smaller faults), T-1330 (size and memory). T-1331 (the plant of a
moved line) is a red gate when the relay adds a line.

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
8. A beta goes out whenever it is needed (the owner, 2026-12-25), and waits for no migration. It waits for T-809
   (after podnet's QA round, PodUtils/podnet#649): error-path rows in the lane and a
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
5. T-446: a beta `v1.1.0-beta.N` whenever it is needed, and `v1.1.0` at the end, once the migration is
   done.

## Parked open work

These entries stay open in the index. The condition in each entry tells when it can start.

| Entry | Start condition |
| --- | --- |
| T-304 | Started: T-303 is done. `pod-iroh` is in PodUtils/podcrates (Rule Q3): coordinate there |
| T-1080 | T-722 is done: the lease header exists on both roads |
| T-499 | draft-ietf-httpbis-connect-tcp is an RFC, and a server over HTTP/2 or HTTP/1.1 implements it |

## Questions for the operator

None is open. The owner settled the six of 2026-12-09 the same day (`docs/decisions.md`): T-967 (no legacy baggage
before stable: no former signer), T-1021 (the public last fallbacks stay on at the user's own relay), T-1079 (a claim at
the relay role, with T-1080), T-1095 (the thirteenth exception of rule 2), T-1074 (`--privsep auto` by default: T-1227)
and T-1220 (a member logs in by a rule `ssh` of the policy: T-1228); and two of the repository: a gate of `main` runs to
its end (`build.yml`), and the next beta keeps its gates.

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
