The work on the repository, CI and the releases: the work record,
Dependabot, the build image, the developer script, the changelog, secret
scanning, the provenance and signatures of releases, parallel CI, the box and
Windows in CI, formatting and lints, the checks of the dependencies, the
minimum Rust versions, more release targets, and the gate's own checks. It is
not milestone work (milestone `none`). The main sources are GitHub #27 and
GitHub #33.

# T-204: Adopt the todo model, with a Rust checker in the gate

**Source:** the operator, 2026-10-08: turn the GitHub issues and the sandbox
reports into trackable entries with the todo model of the operator's template
(`Azathothas/TEMPLATE:docs/methodology/work-todo.md`), with the checker in
Rust and in the gate, and no shell script for it. The floors of the reader
follow GitHub #33.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The work was in three places: the open checkboxes of `docs/ROADMAP.md`, the
rows of a defects page (`git show 3ee70dc:docs/defects.md`), and 28 GitHub
issues. There was no single order,
and nothing compared two of them. A count or a status could disagree between
files with no failure.

## Premise

Read: the template asks for a writer that moves a status and derives each
count from the rows, and a reader that asserts that the counts agree with the
rows, that no status disagrees between the index and the entry, that each row
has an entry and each entry a row, that each reference resolves, and that
each cited path and line exists. The reader runs as a gate.

## Approach

1. `crates/podssh-todo` (no dependencies): `check` (the reader), `set
   T-NNN STATUS` (the writer, which refuses `done` without dated evidence and
   `blocked` without a blocker), `counts` and `next`. The alias `cargo todo`
   is in `.cargo/config.toml`.
2. The reader also checks the form of each entry, the work order (no done
   entry), the questions that blocked entries wait for, and `docs/ROADMAP.md`
   (no open checkbox; each id under a milestone has that milestone). It fails
   when the index has no rows or the roadmap is missing.
3. Two gate steps in `scripts/gate.sh`: the checker's tests, then `check`.
   `scripts/check-repo.py` also checks the links of `TODO/`.
4. The record: `TODO/INDEX.md`, `TODO/PROGRESS.md`, `TODO/RULES.md`,
   `TODO/issues.md` and the area files. The rows of the defects page became
   entries, and the page was removed. The open items of `docs/ROADMAP.md`
   name their entries. `AGENTS.md` starts each session at
   `TODO/PROGRESS.md`.

## Prove

```sh
cargo test -p podssh-todo
cargo todo check
python scripts/check-repo.py
```

The tests include 29 plants, each a disagreement that the reader must find,
and the control record, which must pass. Two plants are floors (GitHub #33):
an index with no rows, and a missing roadmap. A reader that finds nothing to
check fails; it does not pass. `check` prints the counts that the rows give.

## Done

2026-10-08, in the commit that adds `TODO/INDEX.md` (`git log --diff-filter=A
-- TODO/INDEX.md`). Results on Windows: see `docs/STATUS.md`, "Build, tests,
CI", the row of the work record.

# T-205: Dependabot for cargo, GitHub Actions and the build image (GitHub #27)

**Source:** GitHub #27 (the operator, 2026-10-08), which asks for proper
Dependabot.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Nothing tells the operator that a dependency has a new release or a fix. A
fix in russh, rustls or tokio reaches podssh only when someone runs
`cargo update` by hand. The actions of the workflows and the build image do
not change either.

## Premise

Read:

- `.github/` holds only `workflows/`: there is no Dependabot configuration.
- Measured with grep on `HEAD`: `Cargo.lock` holds 478 packages, 438 of them
  from crates.io, and no git source.
- The workflows use four actions, each by a major tag:
  `actions/checkout@v5` (`.github/workflows/build.yml` line 30 at `7c70aa7`),
  `actions/upload-artifact@v7` (`.github/workflows/build.yml` line 89 at `1a3e7b6`),
  `actions/download-artifact@v8` (`.github/workflows/release.yml` line 405 at `1a3e7b6`) and
  `ilammy/setup-nasm@v1` (`.github/workflows/release.yml` line 345 at `1a3e7b6`, "uses: ilammy/setup-nasm@v1").
- The build image is a variable in two workflows and in a shell script
  (`.github/workflows/build.yml` line 15 at `19ca632`, `.github/workflows/release.yml` line 23 at `19ca632` and
  `scripts/dev.sh` line 60 at `e1ba5ba`). Dependabot's docker ecosystem reads the `FROM` lines
  of Dockerfiles, not such variables (from GitHub's documentation as known;
  to verify).
- `vendor/tailscale-rs` has its own `Cargo.lock`, and its patches apply to a
  fixed upstream state (`vendor/patches/`). The build resolves the fork's
  dependencies in the root `Cargo.lock`.

## Approach

1. Add .github/dependabot.yml, version 2, with a weekly schedule:
   - `cargo` at the root: one group for minor and patch updates, one pull
     request for each major update, at most 5 open pull requests;
   - `github-actions` at the root: one group;
   - `docker`: the directory that T-206 makes the one source of the build
     image. Do this item after T-206;
   - no entry for `vendor/tailscale-rs`.
2. Each pull request of Dependabot runs the whole CI: the gate, the plant and
   the live check. The no-C steps of the gate (`scripts/gate.sh:198-214`) judge
   each update of a library crate's dependencies.
3. Dependabot alerts and security updates: on since 2026-10-08, turned on
   with `gh api` and the operator's approval (`gh api
   repos/Azathothas/podssh/automated-security-fixes` gives `enabled: true`).
4. An update can need a newer Rust than a declared minimum: the job of T-217
   refuses it.
5. docs/development.md: how an update is judged and merged.

## Decision

A merged pull request of Dependabot makes a commit that names the bot (to
confirm at the first merge). `docs/decisions.md` attributes each commit to
the operator only. Recommendation: the operator applies a judged update as
the operator's own commit (`git cherry-pick`, then close the pull request), so
the rule stays as it is. Accepting the bot as an author lost: it changes a
standing decision, which only the operator can do.

## Prove

```sh
pipx run check-jsonschema --builtin-schema vendor.dependabot .github/dependabot.yml
test "$(gh pr list -R Azathothas/podssh --author app/dependabot --state all --json number --jq length)" -gt 0
```

The first command shows that the file is valid. The second, a week later,
shows that Dependabot opened pull requests, each with a CI run. Planted
defect: write `package-ecosystem: cargoo`; the schema check must fail.

## Correction

2026-10-09: this machine has neither `pipx` nor `check-jsonschema`, and the
work does not install a tool from PyPI on it. The first command runs in CI
instead, where the runner has `pipx`: a step of `.github/workflows/build.yml`
checks `.github/dependabot.yml` against the schema, then a copy with
`package-ecosystem: cargoo`, which must fail. The step itself fails if the
planted copy passes.

The state (partial), 2026-10-09: `.github/dependabot.yml` (cargo, one group
for minor and patch, at most 5 pull requests; the actions, one group; the
three images of `images/`, then under `.github/`, after T-206), the CI step, and the section
"Updates" of `docs/development.md` are written. Next: the step's result in
CI, then Dependabot's first pull requests.

## Done

2026-10-09, in the commit "Dependabot for the crates, the actions and the
pinned images", and closed in the commit "Secret scanning of the history".

- `.github/dependabot.yml`: the crates, weekly, minor and patch updates in
  one group, each major update alone, at most 5 pull requests open; the
  actions, in one group; the images of `images/`, then under `.github/`
  (since T-209 also the scanner's).
- The step "dependabot's configuration is valid" of
  `.github/workflows/build.yml` passed in run 37875200107: "ok -- validation
  done", then "the planted ecosystem failed, as it must".
- Dependabot opened 6 pull requests within minutes, each with a CI run:
  #37 (actions/checkout 5 to 7), #38 (the group of minor and patch updates,
  3 crates), #39 (cipher 0.4.4 to 0.5.2), #40 (blake2 0.10.6 to 0.11.0), #41
  (itertools 0.14.0 to 0.15.0) and #42 (chacha20 0.9.1 to 0.10.2).
  `gh pr list -R Azathothas/podssh --author app/dependabot --state all`
  gives 6. Each is judged and applied as `docs/development.md` ("Updates")
  says.

# T-206: B7: the build image is not pinned to a digest

**Source:** row B7 of the former defects page
(`git show 3ee70dc:docs/defects.md`), severity low.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The gate, CI and the release build in `docker.io/library/rust:1-alpine`. That
tag moves with each release of Rust and of Alpine. Two runs of the same commit
can use two compilers, and a release can differ from the gate run that judged
it. A new toolchain can also turn the gate red on a tree that did not change,
for example with new lints (T-215).

## Premise

Read:

- The reference is written in three places: `.github/workflows/build.yml` line 15 at `e1ba5ba`
  (line 14 says that it must equal the one in `scripts/dev.sh`),
  `.github/workflows/release.yml` line 23 and `scripts/dev.sh` line 60, both at `e1ba5ba`. No check makes
  them equal.
- The release builds aarch64 on an arm64 runner
  (`.github/workflows/release.yml:110-111`). So the pin must be the digest of
  the multi-platform index, not the digest of one platform's image.
- The box uses two more moving tags, `alpine:3.20` and `python:3.12-alpine`
  (`scripts/test_in_box.sh` lines 39-40 at `e1ba5ba`).
- `scripts/gate.sh:117-120` prints the toolchain of each run, so the logs show
  the drift.

## Approach

1. Read the digest of the index:
   `docker buildx imagetools inspect docker.io/library/rust:1-alpine`. Check
   that the index lists linux/amd64 and linux/arm64.
2. Keep the reference in one file: a Dockerfile of one line (proposed:
   .github/build-image/Dockerfile, a `FROM` line with the reference and its
   `@sha256:` digest). The two workflows and `scripts/dev.sh` read it from
   there. The docker ecosystem of T-205 then updates the digest.
3. A check in `scripts/check-repo.py`: the reference has `@sha256:` and 64 hex
   digits, and no workflow or script holds a second literal of the image.
4. Pin the two images of the box the same way.
5. Measure that wsl-toolkit takes a reference with a digest
   (`scripts/dev-wsl.sh:82` passes it to `--image`): `sh scripts/dev.sh images`.
6. Record the pinned toolchain in docs/STATUS.md ("Build, tests, CI"), and
   name the file in docs/development.md.

## Decision

2026-10-09: the three images live in one directory, each in its own
Dockerfile of one `FROM` line: `images/build/Dockerfile`,
`images/box/Dockerfile` and `images/box-proxy/Dockerfile` (under
`.github/` until T-308).
Dependabot's docker ecosystem (T-205) then takes one directory for each.
Lost: .github/build-image/Dockerfile alone, as step 2 proposed, with the
box's two images elsewhere: three places for one kind of fact.

The scripts read the `FROM` line with a small function (`image_of`, in
`scripts/dev.sh` and `scripts/test_in_box.sh`), which drops a CR and refuses
a reference with no digest (exit 78); `PODSSH_BUILD_IMAGE` still overrides
it. The workflows read it in a step of their own. `check-repo.py` skips
comment lines, so the notes that name `rust:1-alpine` as where a fact was
measured stay; a line that runs or pulls an image cannot name it by its tag.

## Prove

```sh
python scripts/check-repo.py               # the image is pinned, in one place
sh scripts/dev.sh images                   # the pinned image runs and prints its rustc
sh scripts/dev.sh check                    # the gate is green in the pinned image
```

Each command exits 0. The release workflow reads the same pin; its build is
checked once, in the run by hand of M9 before the tag (T-251), not before:
a release run takes CI from the work (the operator, 2026-10-08). Planted
defect: write the literal `rust:1-alpine` back into
`.github/workflows/release.yml`; `check-repo.py` must exit 1 and name the
file.

## Done

2026-10-09, in the commit "The build and box images, pinned to digests in
one place".

- The digests of the three multi-platform indexes, read from Docker Hub's
  registry on 2026-10-09: `rust:1-alpine` `sha256:0cce0a5e…` (linux/amd64,
  linux/arm64/v8, ppc64le, riscv64), `alpine:3.20` `sha256:d9e853e8…` and
  `python:3.12-alpine` `sha256:1b668429…` (each with linux/amd64 and
  linux/arm64/v8).
- `.github/workflows/build.yml` and `.github/workflows/release.yml` have no
  `BUILD_IMAGE` literal; a step reads the Dockerfile into `$GITHUB_ENV`.
  `scripts/dev.sh` and `scripts/test_in_box.sh` read their images the same
  way; the help of `dev.sh` and a message of `scripts/ts-derp-prove.sh` name
  the Dockerfile. `.gitattributes` keeps the Dockerfiles LF.
- `scripts/check-repo.py`, check 5: each Dockerfile holds one `FROM` pinned
  to `@sha256:` and 64 hex digits, at least one exists, and no workflow or
  shell script names an image by its tag outside a comment.
- Prove: `python scripts/check-repo.py`: ok, 5 checks. `sh scripts/dev.sh
  images`: exit 0; wsl-toolkit pulled `rust@sha256:0cce0a5e…` and printed
  rustc 1.99.0 (b940084d7 2026-09-28), cargo 1.99.0, musl. `sh scripts/dev.sh check`: green in the pinned image, 13 min 49 s: each build and test step, interop 103 of 103, the man page in groff and mandoc.
  `sh scripts/test_in_box.sh` with the gate's binary of `b082b83`: the box built from the pinned `alpine:3.20`, its proxy in the pinned `python:3.12-alpine`; each property of the probe matched, `podssh doctor --full` 30 ok, `scripts/sandbox-check.sh` 7 ok, 0 FAIL, 1 skip; exit 0.
- Plants, each restored: the literal `docker.io/library/rust:1-alpine`
  appended to `.github/workflows/release.yml`: check 5 failed and named
  that file at the appended line (144), exit 1; the digest removed from the
  build image's Dockerfile: it failed and named that file, exit 1; no
  Dockerfile at all: it failed ("no image is pinned"), exit 1. The reader of
  the scripts, on a file with no digest and on a missing file: exit 1 with a
  message; on a CRLF file: the reference without the CR.
- The release workflow reads the same pin; its build is checked in the run by
  hand of M9 (T-251), as the Prove says.

# T-207: B8: `scripts/dev.sh` has about 600 lines

**Source:** row B8 of the former defects page
(`git show 3ee70dc:docs/defects.md`), severity low; the 500-line rule
(`docs/decisions.md`).
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`scripts/dev.sh` has 592 lines, more than the 500 that a source file may
have. The size check reads only the Rust files under `crates/`, so the script
grew with no warning, and another script can do the same. Its help also
describes steps of the gate that no longer exist.

## Premise

Measured: `wc -l scripts/dev.sh` gives 592.

Read:

- `scripts/check-repo.py` lines 100-110 at `912acd0` check only the Rust files under `crates/`.
- `scripts/dev.sh` lines 318-329 at `912acd0` define `step`, which nothing calls.
- The help (`scripts/dev.sh` lines 331-366 at `912acd0`) says that the gate builds the default
  members with `CC=/nonexistent`, and the release too (lines 339-342). The
  gate builds the library crates with `CC` and `CXX` set to `/nonexistent`,
  and the release with neither (`scripts/gate.sh:198-214`,
  `scripts/gate.sh:389-392`). The help omits the work record, interop, the man
  page, the C++ plant, and the subcommand `gate` (line 602 at `912acd0`).
- Stale comments, at `912acd0`: `scripts/dev.sh` lines 69-73 ("the default
  build"), lines 397-404 ("links the fork since 4b", "steps 4-5") and line
  462.
- CI parses `PodUtils/podssh:scripts/*.sh` with dash (`.github/workflows/build.yml:201-207`);
  `scripts/check-scripts.py:53-57` finds the scripts under `scripts/` at any
  depth.

## Approach

1. Remove the unused `step`.
2. Move the Windows transport into one file that `scripts/dev.sh` sources
   (proposed: scripts/dev-wsl.sh, directly in `scripts/`): the tool settings,
   `EXCLUDES` with its comments, `run_in_image`, the PowerShell bridge, `b64`,
   `preflight`, `wt`, `win_path` and `scratch_file` (lines 48-300 at `22c3b88` and
   352-377). Source it after the self-location (lines 37-46 at `22c3b88`). Keep each
   comment. Invariant: the text of the bridge does not change by one byte;
   compare the old and the new text with `cmp`.
3. Correct the help and the stale comments to the gate as it is
   (`scripts/gate.sh:137-426`).
4. Extend the size check of `scripts/check-repo.py` to the shell and Python
   files under `scripts/`, with a floor (T-223).
5. Drop the sentence on the exception from `docs/decisions.md`, and move it
   to Superseded: this work changes that fact (the operator's ruling of 2026-10-08).
   The decision itself stays.

Pitfalls: keep the new file directly in `scripts/`, so the dash loop of CI
reads it. `.gitattributes` gives it LF. The lock and its trap stay in
`scripts/dev.sh` (lines 540-559 at `22c3b88`).

## Prove

```sh
wc -l scripts/dev.sh scripts/dev-wsl.sh   # each 500 lines or fewer
python scripts/check-repo.py              # the size check now reads scripts/ too
python scripts/check-scripts.py           # both files are LF and parse under dash
sh scripts/dev.sh help                    # the help names the real steps of the gate, and gate
sh scripts/dev.sh check                   # the whole gate through the split script, green
```

Each command exits 0. Planted defect: a copy of a script in `scripts/` with
501 lines; `check-repo.py` must exit 1 and name it.

## Correction

2026-10-09: `wc -l scripts/dev.sh` gave 608, after T-206 and T-246. Like
`step`, the setting `PODSSH_PS_SCRIPT` was set and read nowhere; it went
too.

## Done

2026-10-09, in the commit "scripts/dev.sh in two files, each under 500
lines, and the size check reads the scripts".

- `scripts/dev-wsl.sh` (239 lines), which `scripts/dev.sh` sources after its
  self-location: the tool's settings, `EXCLUDES` and its comments,
  `run_in_image`, the PowerShell bridge, `b64`, the preflight, `wt`,
  `win_path` and `scratch_file`, each with its comments. `cmp` of the
  bridge's text, before and after: the same 1,438 bytes.
- `scripts/dev.sh` (386 lines): `step` and `PODSSH_PS_SCRIPT` removed. The
  help names each subcommand, `gate` too, says what `check` and `plant` run
  now, and prints the gate's steps from `scripts/gate.sh --list`, so that it
  cannot name a step that the gate does not have. The stale comments name
  the library crates, the step `libs` and the gate's one file.
- `scripts/check-repo.py`: the size check reads the shell and Python scripts
  under `scripts/` (28 today), with a floor of 15.
- `docs/decisions.md`: the exception moved to "Superseded". `docs/development.md`
  and the map of `AGENTS.md` name `scripts/dev-wsl.sh`; `docs/STATUS.md`.
- Prove: `wc -l`: 386 and 239. `python scripts/check-repo.py`: exit 0, "265
  Rust files under crates/ and 28 scripts under scripts/ read". `python
  scripts/check-scripts.py`: 14 scripts, LF, and each parses under dash. `sh
  scripts/dev.sh help`: the subcommands, and "The steps of the gate: lint
  libs msrv msrv_ssh msrv_ts record ssh ts release". `sh scripts/dev.sh
  check` through the split script, in 18 min 34 s: each step passed but
  `record`, whose checker found the four citations of `scripts/dev.sh`
  that ran past its new end, before their remap; after it, `sh
  scripts/dev.sh run -- 'sh /work/scripts/gate.sh record'`: green. Interop
  103 of 103. Plant, removed: a script of 501 lines in `scripts/`:
  `check-repo.py` exited 1 and named it.

# T-208: A changelog from the commits, and release notes from it (GitHub #27)

**Source:** GitHub #27 (the operator, 2026-10-08), which asks for automated
changelog generators.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A release has hand-written notes only. Nothing lists the commits since the
previous release, so a change that the notes forget is invisible to a user.

## Premise

Read:

- The job `publish` reads the notes from `docs/releases/`, and fails without
  them (`.github/workflows/release.yml:743-747`).
  No notes file exists yet; T-250 writes the first. The notes drafted for a
  beta that the operator dropped are in git:
  `git show b1b111b:docs/releases/v0.1.0-beta.1.md`.
- `actions/checkout@v5` fetches one commit by default
  (`.github/workflows/release.yml` line 121 at `7c70aa7`), which hides the history from a
  generator.
- Measured: `git rev-list --count HEAD` gives 27, and `git tag -l` gives no
  tag. The subjects are "scope: text" ("podssh ssh: ...", "gate: ...") or
  plain text ("Fix -4/-6, ..."); none is a Conventional Commit.
- `docs/decisions.md` (the documents in ASD-STE100): the documents give the
  current state, not history; git keeps the history.

## Approach

1. Add cliff.toml at the root, for git-cliff (a Rust tool). Parse the
   subjects with the patterns of this repository: `podssh COMMAND:` to
   "Commands"; `gate:`, `Workflows:` and a script's path to "Build and CI";
   `Docs` and `docs:` to "Documents"; `Fix` to "Repairs"; a last group,
   "Other", for the rest. Invariant: no commit is dropped (no `skip`, and the
   commits that are not conventional are kept).
2. In `.github/workflows/release.yml`, the job `publish`: fetch the whole
   history (`fetch-depth: 0`); install a pinned git-cliff; make the list of
   the commits since the previous tag; publish the notes file, then the list,
   as the body of the release.
3. On a run by hand, make the list of the commits since the last tag as an
   artifact, so that it can be read before a tag.
4. Link each "Fixes #N" of a commit to its issue in the list.
5. docs/development.md, "Release builds" (`docs/development.md:954-1101`): the
   body is the notes file and the generated list.

No new shell script: each step is a step of the workflow.

## Decision

Recommendation: make the list at release time, into the body of the release
and an artifact, and commit no CHANGELOG.md. A committed changelog copies the
history of git into a document, which `docs/decisions.md` rules out, and a
bot commit to update it breaks the rule that each commit is the operator's
(`docs/decisions.md`). A CHANGELOG.md that a workflow commits lost for these
two reasons.

## Prove

```sh
git cliff --config cliff.toml --unreleased --strip all > /tmp/changes.md
test "$(grep -c '^- ' /tmp/changes.md)" -eq "$(git rev-list --count HEAD)"   # no commit dropped
```

The count test exits 0. The release workflow's artifact is checked once, in
the run by hand of M9 before the tag (T-251), not before: a release run
takes CI from the work (the operator, 2026-10-08). After the first tag, compare with
`git rev-list --count TAG..HEAD` instead. Planted defect: give the
"Documents" parser `skip = true`; the count test must fail.

## Correction

2026-10-09: git-cliff is not installed on this machine, and the work does
not install a new tool here. The Prove's two commands run on a GitHub
runner instead, in `.github/workflows/changelog.yml`, which installs a
pinned git-cliff (2.9.1, which declares Rust 1.85 as the workspace does),
makes the list as an artifact (step 3, without a run of the release
workflow), compares the count with the commits since the last tag, and plants
a skipped group. The plant skips "Other", which is never empty: the
"Documents" group of the Prove can be empty between two tags, and its plant
would then prove nothing. Measured: 83 commits, no tag, no merge; the
groups take 7 (Commands), 4 (Build and CI), 5 (Documents), 1 (Repairs) and
66 (Other).

The state (partial), 2026-10-09: `cliff.toml`, the workflow, the release's
body (the notes file, then the list; `fetch-depth: 0` in the job `publish`)
and the section "Release builds" of `docs/development.md` are written.
Next: the first run of the workflow, by hand.

## Done

2026-10-09, in the commit "The list of the commits, for the body of each
release", and closed in the commit "Secret scanning of the history".

- `cliff.toml`, `.github/workflows/changelog.yml`, the job `publish` of
  `.github/workflows/release.yml` (the whole history; a pinned git-cliff;
  the body is the notes file, then the list) and `docs/development.md`.
- Prove, on a GitHub runner (the Correction): run 37876270327 of
  `changelog.yml` gave "listed 84 of the 84 commits since the first"; the
  planted skip of "Other" listed 17 of the 84, so the count can fail; the
  artifact `changes` holds the list (2949 bytes).
- The list in the body of a release is checked in the run by hand of M9,
  before the tag (T-251).

# T-209: Secret scanning with TruffleHog in CI (GitHub #27)

**Source:** GitHub #27 (the operator, 2026-10-08), which asks for TruffleHog.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The repository is public, with its whole history. Only three shapes of
credentials are checked, and only in the files of the current tree. A key of
another service (GitHub, Cloudflare, a cloud provider) in a commit, or a
credential that a later commit removed, is not found.

## Premise

Read:

- `scripts/check-repo.py:81-94` defines the shapes (a relay token, a Tailscale
  key, a private key block); `scripts/check-repo.py:190-211` scans the tracked
  files outside `vendor/`. It reads no history.
- `docs/decisions.md` (the repository is public): its history was
  replaced by one commit on 2026-10-08, so a scan of the whole history is
  cheap now.
- `.env/` holds the operator's live credentials. git ignores it, and
  AGENTS.md forbids to read or print it.
- TruffleHog prints the raw secret of a finding in its normal output (to
  verify with the pinned version). The CI logs of a public repository are
  public.

## Approach

1. A job `secrets` in `.github/workflows/build.yml`, beside the gate:
   `fetch-depth: 0`, and TruffleHog pinned by digest or by commit SHA.
2. The `git` mode only: the commits of the push or the pull request, and the
   whole history on `main` and on a weekly schedule. Never the `filesystem`
   mode: on a developer's machine it reads `.env/`.
3. JSON output into a file, with `--fail`; read the exit code directly. Then
   print only the detector, the file, the line, the commit, and whether the
   result was verified. Never print the raw fields.
4. Keep `check_secrets` of `scripts/check-repo.py`: it owns the shapes of
   podssh, which TruffleHog does not know (the relay token `ephm1.`).
5. docs/development.md: what to do on a finding. Revoke the credential first,
   because the history is public; then remove it. Never rewrite published
   history (AGENTS.md, section 6).
6. Fail on verified and unknown results; list unverified results as notes.
   The operator can choose to fail on them too.

## Decision

2026-10-09:

1. Its own workflow, `.github/workflows/secrets.yml` (each push to `main`,
   each pull request, each week, and by hand), not a job of
   `.github/workflows/build.yml`: a weekly scan there would run the gate too.
2. The scanner is pinned by the digest of its index, in
   `images/trufflehog/Dockerfile`: the one place of T-206, which
   Dependabot updates and check 5 of `scripts/check-repo.py` checks.
3. Each run scans the whole history, not only the commits of the push: the
   history is short since its rewrite on 2026-10-08.
4. The plant runs in the workflow, before each scan, in a repository of its
   own under the runner's temporary directory: a key that `ssh-keygen` makes
   there (`podssh keygen` would need a build first), scanned with no
   verification and with unverified results. TruffleHog must exit 183, its
   code for results found, and `scripts/secrets-report.py --expect
   PrivateKey` must find the detector. Lost: a plant run once by hand, which
   proves the scan once and not after each update of the image.
5. The scan does not run on this machine: the scanner's container would
   have the working tree, with `.env/`, mounted.
6. The first scan found 9 values that its URI detector could not verify:
   proxy URLs with a made-up user and password, at `proxy.example` or the
   loopback, in tests of the proxy parsers and in the fork. They are listed
   in `.github/secrets-allow.txt`, each by detector, file and line, and the
   commit that added it, with the reason; the same value in another commit
   is a new finding. Lost: no verification for the URI detector, or no scan
   of the tests, which would let a real proxy password through.

## Prove

```sh
test "$(gh run list -R Azathothas/podssh --workflow build.yml -b main -L 1 --json conclusion --jq '.[0].conclusion')" = success
```

The last run on `main`, with the job `secrets`, passed. Planted defect, in a
temporary repository outside the tree: commit a throwaway key that
`podssh keygen` made, run TruffleHog on it in `git` mode with no verification
and with unverified results, and check that it exits non-zero and names the
detector for private keys. Then delete the directory. The key is used nowhere
and never printed.

## Correction

2026-10-09: the scan is a workflow of its own (Decision 1), so the Prove's
command reads its last run on `main`: `--workflow secrets.yml` in place of
`--workflow build.yml`.

The state (partial), 2026-10-09: the workflow, the pinned image,
`scripts/secrets-report.py` (tested on synthetic findings: a verified or
unknown finding exits 1, an unverified one is a note, `--expect` tells a hit
from a miss, a missing file exits 2, and no raw, redacted or extra value is
printed) and the section "Checks" of `docs/development.md` are written.
Next: the first run of the workflow.

## Done

2026-10-09, in the commits "Secret scanning of the history", "The secret
scan reads the scanner's exit code under bash -e" and "The test values that
look like credentials, listed for the secret scan"; closed in the commit
"Advisories, licenses and sources of the dependencies, and the notices".

- `.github/workflows/secrets.yml`, `images/trufflehog/Dockerfile`
  (TruffleHog 3.97.9, by the digest of its index), `scripts/secrets-report.py`,
  `.github/secrets-allow.txt` (9 test values, Decision 6), and the section
  "Checks" of `docs/development.md`.
- The first run failed for a reason of the workflow itself: the runner's
  shell is `bash -e`, so the planted key's exit 183 ended the step before its
  code was read. Repaired with `|| rc=$?`.
- Prove: run 37876982750 of `secrets.yml` on `main`: success. The planted key
  was found ("unverified PrivateKey key:1", "a finding of PrivateKey"); the
  history gave 9 findings, each an allowed test value, and "0 verified or
  unknown". `gh run list --workflow secrets.yml -b main -L 1` gives
  `success`.

# T-210: Build provenance for each release binary

**Source:** GitHub #25 (Nemo-010, 2026-10-08), the request for provenance of
released binaries; the csshw report in GitHub #24
(`whme/csshw:.github/workflows/release.yml`), read in the report, not
verified here.
**Category:** release
**Milestone:** M9
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A downloaded binary carries no proof of its origin. `SHA256SUMS` comes from
the same job as the binaries, so it shows that a download is complete, not who
built it or from which commit. `podssh --version` names no commit, so a tester
cannot tie a binary to its source.

## Premise

Measured: `target/debug/podssh.exe --version` prints `podssh 0.1.0`, exit 0.

Read:

- The jobs `linux` and `windows` build the binaries, and `publish` adds
  `SHA256SUMS` and publishes them (`.github/workflows/release.yml:58-762`).
  The workflow has `contents: read` (`:45-46`); `publish` adds
  `contents: write` (`:619-620`).
- The KTM tester could not tell from an artifact which commit made it, and
  moved the checkout one commit ahead (the KTM report, section 1a; read in
  the report).
- `crates/podssh-cli/src/man/facts/tests.rs:85-106`: the drift test of the manual
  counts each quoted upper-case name with `_` in the sources as a variable
  (except `CARGO_` names).

## Approach

1. In the jobs `linux` and `windows`, after the checks of the binary, attest
   each binary with `actions/attest-build-provenance`, pinned by commit SHA,
   for a tag `v*` only. Give these jobs `id-token: write` and
   `attestations: write`. A run by hand makes no attestation.
2. Tell the user how to check, in `README.md` (`:63-64`) and in the
   release notes: `gh attestation verify FILE --repo Azathothas/podssh`.
3. Let `podssh --version` name the commit: the workflows set a variable at
   compile time (`option_env!`, no build script, no `git` call); a local build
   prints the version alone. In the same commit, add the name to the facts of
   the manual, or teach the drift test about names read at compile time.
4. One paragraph in the release notes on the Windows binary, which is not
   signed (SmartScreen warns about it).
5. Do this before T-250, so that the one release is attested.

## Decision

2026-10-30, a call of the research (the operator may change it): attest in the job `publish`, once,
for all the binaries (`subject-path: dist/podssh-*`), not in each of `linux` and `windows` as item 1
says. It satisfies the Prove, makes one attestation that names every subject, and keeps
`id-token: write` out of the jobs that run the project's build scripts. The job `publish` builds no
crate: `cargo-about` and `git-cliff` come as release binaries
(`.github/workflows/release.yml` line 414 at `1a3e7b6`, "tool: cargo-about@0.9.2"). Lost: attesting in each build
job, with its own `id-token: write` where the build scripts of every dependency run, and one
attestation for each binary. The attest step runs on a tag only (`if: startsWith(github.ref,
'refs/tags/v')`), as item 1 says, so that a run by hand makes none; and it comes before `gh release
create`, so that a failure stops before anything is published. The action is `actions/attest`, not
`actions/attest-build-provenance` (see the Correction).

2026-10-30, the calls of the session that wrote it:

- The tag's own run makes the proofs. A session whose git may not push a tag releases by a run by
  hand with the input `publish`; that run now only makes the tag (the job `tag`) and starts the
  workflow by hand on the tag (`gh workflow run release.yml --ref TAG`), as a tag that the job's
  token pushes starts no workflow, and a dispatch does (GitHub's documentation of `GITHUB_TOKEN`).
  The run on the tag builds, attests and publishes, so that each proof names the workflow at the
  tag. Lost: the proofs in the run on `main`, whose identity names `refs/heads/main`, which T-211's
  item 3 forbids; and a personal token that pushes the tag, a long-term credential in the
  repository's secrets.
- The attestation's bundle is published beside the files, as `provenance.sigstore.json`, for a
  check with `--bundle` (the Correction left it to this entry).
- `actions/attest` and `sigstore/cosign-installer` are pinned by commit, as item 1 asks; the
  other actions keep their major tags, as the workflow does.
- The steps run first in a trial workflow by hand on a throwaway file (`sigstore-trial.yml`), as
  T-218 tried each target: a first failure at a tag would leave a tag with no release, and a tag
  never moves.

## Prove

```sh
gh release download TAG -R Azathothas/podssh -p 'podssh-*'
gh attestation verify podssh-x86_64-unknown-linux-musl --repo Azathothas/podssh
gh attestation verify podssh-x86_64-pc-windows-msvc.exe --repo Azathothas/podssh
./podssh-x86_64-unknown-linux-musl --version     # names the commit of the tag
```

Each command exits 0, and each verification names the release workflow and
the commit of the tag. Planted defect: change one byte of a copy of a binary;
`gh attestation verify` must fail.

## Correction

2026-10-30, the research of that day (Read in the sources named; nothing was run, and the public
page for each action was read through a mirror of GitHub's API, so check each commit below against
github.com when the workflow is written). The Approach names `actions/attest-build-provenance`.

- `actions/attest-build-provenance` is a wrapper now: its README (v4.2.2) says "As of version 4,
  `actions/attest-build-provenance` is simply a wrapper on top of `actions/attest`", and that new
  implementations should use `actions/attest`. GitHub's own page shows `actions/attest@v4`. Use
  `actions/attest` v4.2.2 (commit `1e69f48acb82d1966a394da916b4c1698aa569d6`), pinned by that commit,
  as item 1 asks. (The wrapper is at commit `4d101475d8b20a2381f78447822ac1eab6504dd8`.)
- Permissions for a binary (GitHub documentation): `id-token: write`, `contents: read` and
  `attestations: write`. `publish` has `contents: write` today (`.github/workflows/release.yml:620`
  says "contents: write"), which includes the read. The README of `actions/attest` also lists
  `artifact-metadata: write`, "necessary to create the artifact storage record"; that record needs
  `push-to-registry: true`, which is for images, so a file subject does not need it (Inferred): add
  it only if the first run warns.
- Several files: `subject-path` "May contain a glob pattern or list of paths (total subject count
  cannot exceed 1024)", and one attestation then names all the subjects; `subject-checksums` takes a
  checksums file; the output `bundle-path` is the Sigstore bundle as JSON. In a public repository
  the attestation is free for every plan, and it is signed with the public-good Sigstore.
- To check (https://cli.github.com/manual/gh_attestation_verify): `--repo` or `--owner` is needed;
  the default predicate is `https://slsa.dev/provenance/v1`; stricter, `--signer-workflow
  Azathothas/podssh/.github/workflows/release.yml`, `--source-ref refs/tags/vX`, `--source-digest SHA`
  and `--deny-self-hosted-runners`. Item 2 and the Prove should name the first two, so that a
  verification "names the release workflow and the commit of the tag". Offline: `gh attestation
  download FILE -R OWNER/REPO` writes `sha256-<digest>.jsonl`; then `--bundle FILE.jsonl
  --custom-trusted-root trusted_root.jsonl` (the root from `gh attestation trusted-root`). With
  `--bundle` the repository name is checked against the certificate only, so a renamed repository is
  not caught. The job can copy `bundle-path` into `dist/` for the user (this entry decides).
- `actions/download-artifact@v8`, already in the job (`.github/workflows/release.yml` line 405 at `1a3e7b6`), fails by
  default when the digest of a file differs from what the build job uploaded ("Hash mismatches will
  now error by default", v8.0.0): that is a gain for the chain of custody here, with no change.
- Optional, and the operator's call: immutable releases (a setting of the repository) lock the tag
  and the assets and add a release attestation that `gh release verify TAG` checks. With rolling
  betas, a tag becomes permanent at its first release.
- Commits that the research found for the actions of this workflow, for the day it pins them
  (Read at the release API of each repository): `actions/checkout` v7.0.1
  `3d3c42e5aac5ba805825da76410c181273ba90b1`, `actions/upload-artifact` v7.0.2
  `cf430e030ddbb5b0abf93d22962f4752f3646cd9`, `actions/download-artifact` v8.0.2
  `9000827ccba6bdab643e8b6fd33ac0654aef8333`, `taiki-e/install-action` v2.88.0
  `86f7a0ffb25f40114606501a311ebcfaf882ea32` (it knows `git-cliff@2.9.1` and `cargo-about@0.9.2`),
  `ilammy/setup-nasm` v1.5.2 `72793074d3c8cdda771dba85f6deafe00623038b`. The workflow pins these by
  major tag today; whether to pin them by commit is a choice of this entry's session. All of them but
  `setup-nasm` run on Node 24 (Node 20 left the runners on 2026-09-23); `setup-nasm` declares Node 20
  and its issues 45 and 46 ask for Node 24, and the Windows job of `build.yml` still passed with it
  on 2026-10-13 (run 38435776219, read through the runs API).
- The snippet of the step, as the research drafted it (not run): `uses:
  actions/attest@1e69f48acb82d1966a394da916b4c1698aa569d6` with `id: attest`, `with: subject-path:
  dist/podssh-*`, after the step "checksums" and before `gh release create`.

## Done

2026-10-30, partial. Item 3: `podssh --version` names the commit of a release build. The
workflow gives the commit to the compiler as `PODSSH_BUILD_COMMIT`, read with `option_env!` in
`crates/podssh-cli/src/version.rs` (no build script, no `git` call), and `--version` prints
`podssh VERSION (COMMIT)`, as rustc names its own; doctor's header carries the same line. A local
build names none and prints `podssh VERSION` as before, and a value that is not a hex digest of 7
to 64 characters is no commit. The drift test of the manual skips a name that the compiler reads
(`env!`, `option_env!`), which is no variable of a run; the help of `-V` says that a release build
names its commit.

- Here: with `PODSSH_BUILD_COMMIT=$(git rev-parse HEAD)`, `cargo build` built again (cargo
  tracks the variable) and `--version` printed `podssh 1.0.0-beta.1 (224ccd272f7c...)`, doctor's
  second line the same with `, linux x86_64`; without it, `podssh 1.0.0-beta.1`.
- `cargo test -p podssh-cli --lib`: 372 passed; the integration tests `doctor`, `man_page`,
  `tree`, `plants`, `error_program` and `upgrade` passed (the upgrade and doctor read only the
  prefix `podssh `). clippy `-D warnings` and rustfmt clean.
- Planted: any value taken as a commit, and the test of the digest failed; the compile-time
  names read as variables, and both tests of the drift reader failed (`PODSSH_BUILD_COMMIT`
  "read but not in ENVIRONMENT").

The workflow's part (2026-10-30): `release.yml` gives `PODSSH_BUILD_COMMIT: ${{ github.sha }}`
to each build (a container with `-e`), the linux job requires `podssh VERSION (COMMIT)`, and
`scripts/release-short.sh` requires the commit where the variable names it, and else takes a
version with or without one. Here, on a build with the commit and one without: the five cases
(no commit and none named; the same commit named; a commit and none named; planted, no commit
where one is named, and another commit named) gave ok, ok, ok, fail, fail. The job `publish`
attests `dist/podssh-*` on a tag (`actions/attest` v4.2.2, pinned by commit) and publishes the
bundle as `provenance.sigstore.json`; the README tells how to check it (`gh attestation verify
--signer-workflow ... --source-ref refs/tags/TAG`) and that the Windows binaries are not signed
(item 4). actionlint clean.

- The trial (`sigstore-trial.yml`, run 41091530130): `actions/attest` attested a throwaway file
  and gave its bundle; `gh attestation verify` with the signer workflow and the ref passed, with
  the API and with `--bundle`, and failed for a changed copy and for another ref. So `publish` now
  checks each binary the same way after the attestation, before anything is published.
- The dry run at `758c691` (run 41091534313): each of the seven builds required `podssh VERSION
  (COMMIT)` and passed; the job `tag` was skipped, and `publish` passed with no proof, as a run
  on a branch makes none.

The Prove at the tag (2026-10-31). This host's `gh` has no valid token and no cosign, so
`.github/workflows/release-proofs.yml` runs it on a fresh runner (`docs/development.md`).

- `v1.0.0-beta.2` is published at `f7f97a5` (the tag's run 41147977814), which attested and
  checked each binary before `gh release create`.
- The proofs' run 41149070555, on the published files: `gh attestation verify` of each of the
  eight binaries, the Windows ones among them, with `--signer-workflow
  Azathothas/podssh/.github/workflows/release.yml`, `--source-ref refs/tags/v1.0.0-beta.2`,
  `--source-digest f7f97a5...` and `--deny-self-hosted-runners`, through the API and with
  `provenance.sigstore.json`: each passed. Planted, a copy of the x86_64 binary with one byte
  more: it failed both ways. The published x86_64 binary printed `podssh 1.0.0-beta.2
  (f7f97a58c5bc4940a886f7bc64ea3976798d0b7b)`.
- Here, on its public URL: its line of `SHA256SUMS` checks, it is static-pie, and `--version`
  names the same commit.


# T-211: Signed checksums for each release

**Source:** GitHub #25 (Nemo-010, 2026-10-08), the request for provenance of
released binaries (checksums).
**Category:** release
**Milestone:** M9
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`SHA256SUMS` is not signed. A person who can replace a binary on the release
page can replace the sums too. A user cannot check that the sums come from
the release workflow of podssh.

## Premise

Read:

- `.github/workflows/release.yml:650-655` writes `SHA256SUMS` with
  `sha256sum`, and the job published it with the binaries (lines 370-382 at
  `cdf9308`). No signature was published.
- The notes drafted for the dropped beta told the user that `SHA256SUMS`
  holds the sums (`git show b1b111b:docs/releases/v0.1.0-beta.1.md`, line 81 at `b1b111b`). `README.md:66-67` gives no step to check a download.
- AGENTS.md, section 4: a private key is a credential. The repository has no
  signing key today.

## Approach

1. In the job `publish`, after the sums: sign `SHA256SUMS` with the keyless
   signing of Sigstore (`cosign sign-blob` with a bundle; cosign installed by
   an action pinned by commit SHA) and `id-token: write`. Publish the bundle
   with the release.
2. Verify in the same job, before the release is published, with
   `cosign verify-blob`. Run the check once on a changed copy too, so that it
   is seen to fail.
3. The identity: the release workflow at a tag ref (`refs/tags/v`), never a
   branch, so that a run by hand on `main` cannot make a valid signature.
4. Tell the user how to check, in `README.md` and the release notes: first
   `sha256sum -c`, then `cosign verify-blob` with the identity and the issuer.
5. With T-210: the two proofs name the same commit; the notes say so.

## Decision

Recommendation: the keyless signing of Sigstore. No long-term key exists, so
no key can leak or need rotation, and the signature names the workflow and
the tag. minisign lost: its private key would be a long-term credential in
the secrets of the repository, although its check works offline with one
small tool. GPG lost for the same reason, and for its weight.

2026-10-30: the signature is made in the run on the tag, as T-210's Decision of that day says, so
that its identity is `https://github.com/Azathothas/podssh/.github/workflows/release.yml@refs/tags/TAG`
and a run by hand on `main` signs nothing. The README gives the exact identity of a tag, not the
regexp: a user checks one release.

## Prove

```sh
gh release download TAG -R Azathothas/podssh -p 'SHA256SUMS*' -p 'podssh-x86_64-unknown-linux-musl'
sha256sum -c SHA256SUMS --ignore-missing
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-identity-regexp '^https://github.com/Azathothas/podssh/\.github/workflows/release\.yml@refs/tags/v' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS
```

Each command exits 0. Planted defect: change one hex digit in a copy of
`SHA256SUMS`; `cosign verify-blob` must fail.

## Correction

2026-10-30: the Premise's "`README.md:66-67` gives no step to check a
download" no longer holds: the README's first step now checks a download of
a beta against `SHA256SUMS` (T-309). The signatures of this entry are still
missing; that step gains their check when they exist.

2026-10-30, the research of that day (Read in the sources named; nothing was run). It adds to the
Approach, and disproves no Premise.

- The tool. cosign v3.1.4 is the latest (2026-10-20); v2.6.5 is still released.
  `sigstore/cosign-installer` v4.1.2 (commit `6f9f17788090df1f26f669e9d70d6ae9567deba6`, 2026-05-07)
  defaults to cosign v3.0.6, verifies what it installs, and accepts any `cosign-release`; pin one
  (v3.1.4 is the draft's). The commit was read through a mirror of GitHub's API: check it at github.com
  when the workflow is written.
- The flags (cosign's documents at v3.1.4, v3.0.6 and v2.6.5). `sign-blob --bundle FILE` is required in
  v3 ("moved from optional to required"); `--new-bundle-format` is on by default in v3.0.x and a
  deprecated, hidden flag in v3.1.4: do not pass it with v3 (it is needed only with v2.6.x). `--yes`
  skips the prompts, and CI needs it. The keyless signing takes the job's own OIDC token, so the job
  needs `id-token: write`; give `publish` that and `attestations: write` for T-210, beside
  `contents: write` (`.github/workflows/release.yml:570` says "contents: write"). The convention for
  the bundle's name is `*.sigstore.json` (https://docs.sigstore.dev/cosign/signing/signing_with_blobs/).
- The identity. The certificate's subject alternative name is `https://github.com/{job_workflow_ref}`
  (https://github.com/sigstore/fulcio/blob/main/docs/oidc.md), so for a tag
  `https://github.com/Azathothas/podssh/.github/workflows/release.yml@refs/tags/v1.0.0-beta.1`; the
  issuer is `https://token.actions.githubusercontent.com`. `verify-blob` needs `--bundle`, one of
  `--certificate-identity` or `--certificate-identity-regexp` (Go's RE2), and one of
  `--certificate-oidc-issuer` or its regexp; `--trusted-root` is for a check offline. A beta tag has a
  suffix, so a regexp for users must allow it, for example
  `@refs/tags/v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$`; the Prove's regexp ends at `refs/tags/v`
  and needs no change.
- The order in `publish`: checksums, attest (T-210), sign and verify, then `gh release create`, so
  that a failure stops before anything is published. In the step, verify at once with the exact
  identity (item 2), and plant two failures that must both fail: a changed copy of `SHA256SUMS`
  (`sed 's/^./0/'`), and the identity of a branch (`@refs/heads/main`), which item 3 asks for. The
  step runs on a tag only, or a run by hand would sign a ref that is no tag. Copy the bundle of T-210
  into `dist/` for the user, so that the files and the proofs name one commit and one tag.
- What the user types (README and the notes, tags only): `gh attestation verify
  podssh-x86_64-unknown-linux-musl --repo Azathothas/podssh --signer-workflow
  Azathothas/podssh/.github/workflows/release.yml --source-ref refs/tags/v1.0.0-beta.1`, then
  `sha256sum -c --ignore-missing SHA256SUMS`, then `cosign verify-blob --bundle
  SHA256SUMS.sigstore.json` with the identity regexp and the issuer above.
- Cosign v3 writes the new protobuf bundle and uses Rekor v2 and the signing configuration by default
  (https://blog.sigstore.dev/cosign-3-0-available/, Read). Which verifier versions can check it was
  not tested: a user with cosign 2.x may need `--new-bundle-format` or an upgrade. Say "cosign 3.x" in
  the notes until a test says more; the first run of this entry tests it with cosign 2.6.5 if it can.
- Open: whether `actions/attest` needs `artifact-metadata: write` for file subjects (T-210's
  Correction reads that it does not); and whether to switch on immutable releases, the operator's call.

## Done

2026-10-30, partial. The job `publish` of `release.yml`, on a tag only: after the sums, cosign
v3.1.4 (installed by `sigstore/cosign-installer` v4.1.2, pinned by commit) signs `SHA256SUMS`
with Sigstore's keyless signing and the job's token (`cosign sign-blob --yes --bundle
SHA256SUMS.sigstore.json`), then checks it with the identity of the workflow at the tag, and
fails unless a copy with one hex digit changed and the identity of `refs/heads/main` are both
refused; all before `gh release create`, which publishes the bundle with the files. The README
gives the check (`cosign verify-blob` with the identity and the issuer), after `sha256sum -c`;
`docs/development.md` tells the release's steps. actionlint clean.

- The trial (`sigstore-trial.yml`, run 41091530130), the same steps on a throwaway file with
  this branch's identity: cosign v3.1.4 signed and "Verified OK"; a copy with one hex digit
  changed failed ("invalid signature when validating ASN.1 encoded signature"); the identity of
  another ref failed ("expected SAN value ...@refs/tags/v0.0.0-none, got ...@refs/heads/main").
  cosign 2.6.5 checked the bundle of cosign 3, with no flag and with `--new-bundle-format`: the
  notes say both.

The Prove at the tag (2026-10-31), in the proofs' run 41149070555 on the published files of
`v1.0.0-beta.2`.

- `sha256sum -c SHA256SUMS`: each of the eight binaries OK.
- `cosign verify-blob` with the identity
  `https://github.com/Azathothas/podssh/.github/workflows/release.yml@refs/tags/v1.0.0-beta.2`
  and GitHub's issuer: "Verified OK" with cosign 3.1.4 and with 2.6.5. This entry's regular
  expression form: "Verified OK".
- Planted, a copy of `SHA256SUMS` with one hex digit changed: it failed. The identity of
  `refs/heads/main`: it failed.


# T-212: Parallel CI, with the gate as the one source

**Source:** GitHub #27 (the operator, 2026-10-08), which asks for parallel CI.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

CI runs the whole gate in one job, one step after the other: the library
crates, the work record, the SSH client and the CLI, the Tailscale tests, the
static release, interop and the man page; then the plant and the live check
of the relay. A failure late in that list shows only after each earlier step,
and the job takes the sum of all the steps.

## Premise

Read:

- `.github/workflows/build.yml` lines 16-128 at `dacbf4a`: one job, `gate`,
  with a limit of 45 min. The gate is one `docker run`; the plant and the
  live check follow it.
- `.github/workflows/build.yml:3-7`: CI implements nothing of the gate again.
- `scripts/gate.sh` lines 5-6 at `dacbf4a`: the gate takes no argument. Its
  steps are at lines 80-184 there.
- `scripts/gate.sh:48-59`: one cargo job for each 3 GiB of free memory.
- AGENTS.md, section 4: on the operator's machine, one build at a time
  (`scripts/dev.sh:369-388` holds a lock).

Not measured: the wall time of a CI run. Measure it with `gh run list` before
the change.

## Approach

1. `scripts/gate.sh` takes optional step names: `libs`, `record`, `ssh`, `ts`
   and `release` (the static build, the check of the artefact, interop and the
   man page, which share one binary). With no name, it runs each step in
   order, as now; `--list` prints the names. Each step keeps `run`
   (`scripts/gate.sh:64-78`) and its rule for exit codes.
2. `.github/workflows/build.yml`: a matrix over the step names, each job
   `docker run ... sh scripts/gate.sh STEP`; the jobs `checks` (the
   repository checks and the live check) and `plant` run beside it. A last
   job, `all`, needs each job, and is the one required status.
3. A drift check in CI: the matrix equals the output of `--list`, so that a
   new step cannot miss CI.
4. Caches: the cargo registry (mounted into the container) and `target/`,
   with a key from the build image (T-206), the step and the hash of
   `Cargo.lock`. No cache for `ts` if it passes the size limit of the cache.
5. The jobs of T-213 to T-217 join this workflow as parallel jobs.
6. Record the wall time before and after in docs/STATUS.md; update the gate
   in docs/development.md.

Pitfall: `sh scripts/dev.sh check` stays sequential under its lock. Parallel
runs are for CI runners only.

## Decision

Recommendation: a matrix of the gate's own steps, so that CI runs exactly
what a developer runs. Jobs with their own cargo commands lost: they copy the
gate, and a copy drifts (`.github/workflows/build.yml:3-7`).

2026-10-09. The matrix: a first job, `plan`, reads the build image and `sh
scripts/gate.sh --list`, and the job `gate` takes its matrix from that list.
CI has no list of its own, so it cannot drift from the gate. The drift check
of step 3 is therefore on the gate's one list: `python
scripts/check-scripts.py` fails when a function `step_NAME` is not in
`STEPS`, or a name in `STEPS` has no function, and two planted copies of the
gate (one of each) must fail it at each run. A matrix written in the
workflow, with a check that it equals `--list`, lost: it is a second copy,
kept equal by a check, where one copy needs none.

The caches of step 4: none. With no cache, a run takes 6 min 10 s from start
to end, against 10 to 15.5 min before; the longest job is `release` (5 min
52 s: the static build, interop and the man page). A cache of each step's
`target/` would have to share the 10 GB of the repository's caches between
seven steps and each branch of a pull request, and a restore that misses
costs its download. Caches lost while the run is this short; a slow run
brings the question back. The downloads of crates are short: the job
`record` takes 29 s, its downloads included.

`all` needs each job, and fails when one did not pass, also when one was
skipped or cancelled. `main` has no protection today; requiring `all` there
is the operator's choice (`TODO/PROGRESS.md`, "Operator actions").

## Prove

```sh
sh scripts/dev.sh run -- 'sh scripts/gate.sh --list'    # the step names, in the build image
gh run list -R Azathothas/podssh --workflow build.yml -L 1 --json conclusion,createdAt,updatedAt
```

The list equals the matrix, and the last run passed in less wall time than
before. Planted defect: remove `ts` from the matrix; the drift check must
fail.

## Correction

2026-10-09: since `cc386ce`, `.github/workflows/build.yml` also has the job
`windows` (T-214). Measured before the change, with `gh run list`: the last
12 runs of `build` on `main`, from `a9c9c2f` to `cc386ce`, took 10 min 3 s
to 15 min 27 s from start to end; 7 of them took more than 14 min. The
matrix comes from `--list` (Decision), so the plant of the
Prove (`ts` removed from the matrix) has no matrix to remove it from; its
two plants are in `scripts/check-scripts.py`.

## Done

2026-10-09, in the commit "CI runs each step of the gate in a job of its
own, at the same time".

- `scripts/gate.sh`: the steps `lint`, `libs`, `msrv`, `record`, `ssh`, `ts`
  and `release`, each a function, in `STEPS`. With no argument, each step,
  in order; with names, those, in the order given; `--list` prints them; a
  name that is not a step exits 64.
- `.github/workflows/build.yml`: the jobs `plan` (the image and the list),
  `gate` (a matrix over the list, `fail-fast: false`; the job `release`
  uploads the static binary), `plant`, `checks` (the repository checks, the
  configuration of Dependabot, the scripts, the live relay check), `windows`
  and `all`.
- `scripts/check-scripts.py`: the check of the steps, and its two plants at
  each run.
- `docs/development.md`: the steps, the one-step run in the container, and
  the jobs of CI.
- Prove: `sh scripts/dev.sh run -- 'sh scripts/gate.sh --list'`: the seven
  names, exit 0. `sh scripts/dev.sh run -- 'sh /work/scripts/gate.sh
  record'`: that step alone, green; `nosuch`: exit 64. `sh scripts/dev.sh
  check` with the new gate: green in 14 min 44 s, each step, interop 103 of
  103. CI run 37883856054, dispatched on a branch before the commit: each
  job passed, 6 min 10 s from start to end (`release` 5 min 52 s, `windows`
  5 min 31 s, `ts` 4 min 33 s, `ssh` 2 min 56 s, `lint` 2 min 39 s, `libs`
  1 min 57 s, `msrv` 1 min 8 s, `plant` 1 min, `record` 29 s). Plants: a
  function `step_extra` added to the gate: `check-scripts.py` exits 1 and
  names it; restored, exit 0.

# T-213: CI runs the box like the target sandbox

**Source:** GitHub #27 (the operator, 2026-10-08), which asks for a proper CI
test in a box replica.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The box like the target sandbox runs only by hand, on the operator's Podman
machine; its last record is for the binary of `aa9cfaa`. A change that breaks
podssh in the sandbox's profile (no DNS, no way out but a CONNECT proxy,
`bind` and UDP refused, no pty, no user entry) can reach `main`, and no run
sees it.

## Premise

Read:

- `docs/STATUS.md:501-515`: the box, measured by hand on 2026-10-08.
- `scripts/test_in_box.sh:313-316`: the box runs `probe.sh`, then
  `sandbox-check.sh` (or, with `BOX_RUN=tt`, the session of T-004), and the
  script exits with the code of the second.
  `scripts/sandbox-check.sh:85-332` prints the exit code of each step and does
  not fail on it (T-006). So today the box exits 0 when podssh fails in it.
- `scripts/box/probe.sh:181-186` exits 1 when the box differs from the sandbox
  in a required property (17 properties, `docs/STATUS.md:501`).
- The box needs a static binary; CI uploads one
  (`.github/workflows/build.yml:134-139`).
- The box uses `--disable-dns` (`scripts/test_in_box.sh:224`) and a mask on
  `/dev/pts` (`scripts/test_in_box.sh:324`). Nobody measured the Podman of a
  GitHub runner with them.
- The box reaches the live relay and `github.com` through its proxy.

## Approach

1. T-006 first: `scripts/sandbox-check.sh` must exit non-zero when a step
   fails.
2. A job `box` in `.github/workflows/build.yml`: it needs the job that builds
   the static binary, and downloads it; it prints `podman version` and fails
   when there is no Podman; it runs `sh scripts/test_in_box.sh` with the
   binary and a limit of 45 min; it keeps the log as an artifact.
3. A faithful box or no result: the job fails unless the probe printed 17
   `match` lines. Count them in the saved log, and read each exit code
   directly.
4. Pin the images of the box with the build image (T-206).
5. Credentials: the box mints a token and never prints it
   (`scripts/sandbox-check.sh:2-4`). Before the job is required, scan its
   first log with the token pattern of `scripts/check-repo.py:85`.
6. docs/STATUS.md (the box section) cites the CI run; docs/development.md says
   that CI runs the box.

Pitfall: the live path can drop a session (179 of 180 short sessions,
`docs/STATUS.md:547`). Run a failure again by hand and record it. Never retry
inside the job.

## Decision

Recommendation: the job is required. The box measures the properties of M3,
and a silent break in a sandbox costs more than a second run. A job that only
informs lost: a check that cannot fail the run is not a check.

## Prove

```sh
gh run download RUN_ID -R PodUtils/podssh -n box-log        # the log of the job box
test "$(grep -c '^match ' box.log)" -eq 17                  # the box was faithful
```

The run passed, with the job `box`, and its log has 17 `match` lines.
Planted defect: run the job by hand with the seccomp option removed (an input
of `workflow_dispatch`); the probe must exit 1, as in `docs/STATUS.md:502`,
and the job must fail.

## Correction

2026-10-08, counted in the probe of `HEAD` and in the log of the box: the
probe had 16 required properties, not 17, until the commit "The box has the
sandbox's dead /dev/tty; T-005 measured there". That commit added the 17th
(`/dev/tty`), so the count of 17 holds from then on. Since that commit, the
step "a prompt with nobody to answer it" fails the run of
`scripts/sandbox-check.sh`; since T-006, each step does. The dead
tty needs Python 3 and `setsid` on the Podman host (`scripts/box/deadtty.py`),
so the job of this entry must have both; nobody measured a runner for them.

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. Since T-245 the box's default profile, `sandbox-a`, has 19 required properties (`bind AF_UNIX unix`
and `bind AF_UNIX abstract` beside the 17), so the job counts 19 `match` lines. `box.yml` (by hand, each run of
the box) already builds the binary in the build image (`scripts/box/build-podssh.sh`) and runs the box with
rootful Podman, so the gate's job takes its steps; the planted defect of the Prove is the plant
`t245-landlock-dropped` (group `host-box`), whose probe exits 1. A known risk: one run of three here failed on
`doctor`'s check of the public Piping Server `piping.onrender.com` (no answer within 10 s); a failure of the job
for that is a test that fails at random, repaired first.

## Done

2026-11-13: the job `box` of `build.yml` (needs `plan`, for each push of code; the binary from the build
image, `sh scripts/test_in_box.sh` as root within 45 min, the log printed and kept as the artifact `box-log`, and
the job fails unless the probe printed 19 `match` lines and the box exited 0); `all` needs it. Its first run (gate of
`e47d508`): 19 of 19 `match` lines, sandbox-check 14 ok, exit 0. Its second (gate of `043bc6d`) failed as the known
risk said: doctor's check of the public Piping Server `piping.onrender.com` got no answer within 10 s, while
`ppng.io` answered in 340 ms. Repaired in doctor: the servers of one road (the Piping Servers, the mailboxes) are
written together, and where one answered, another's silence is unknown (`????`, its line naming the one that
answered), not a failure of the host; with none that answered, each stays a failure
(`doctor::carriers::tests::a_member_that_did_not_answer_fails_only_where_none_did`). Its third run, the gate of
`09d2e59` (run 43442847142): 19 of 19 `match` lines, sandbox-check 14 ok, doctor 63 ok and 0 FAIL, exit 0; the gate
passed. The Prove's planted defect is `t245-landlock-dropped`, caught by hand on this host (T-245).
# T-214: CI on Windows

**Source:** the triage of GitHub #27 (2026-10-08). Windows is a released
platform (`.github/workflows/release.yml:436-534`).
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

No CI run executes the tests of podssh on Windows. The release workflow
builds the Windows binary only for a tag or by hand, and runs no test. The
code for Windows only (the console, prompts through `CONIN$`, the branches of
the token cache that are not Unix) is measured only on the operator's
machine.

## Premise

Read:

- `.github/workflows/build.yml` lines 17-19 at `e892b0f`: one job, on `ubuntu-latest`.
- `.github/workflows/release.yml:436-534`: the Windows job installs NASM
  (line 76), builds, and checks for C runtime DLLs (lines 86-101); it runs no
  test.
- `docs/STATUS.md` line 230 at `9966ed4`: the default tests pass on Windows,
  run by hand.
  `docs/STATUS.md:272`: `scripts/interop-conpty.py` passes 14 of 14 against a
  Tailscale SSH server, by hand.
- `scripts/interop-conpty.py:219-275` needs a server with a POSIX shell,
  `stty`, `vi`, `less`, `top`, `seq`, `sed` and `/tmp`.
- The code for Windows: `crates/podssh-ssh/src/terminal/windows.rs`,
  `crates/podssh-ssh/src/prompt.rs:132`, and the `cfg(not(unix))` branches of
  `crates/podssh-relay/src/cache.rs:265-400`.

## Approach

1. A job `windows` on `windows-2025` (pinned, not `windows-latest`):
   checkout, NASM as in the release, `cargo test --locked --no-fail-fast` with
   `CARGO_BUILD_JOBS=4`, and `python scripts/check-repo.py`.
2. An SSH server on the runner for `scripts/interop-conpty.py`, on
   127.0.0.1, with a throwaway key that `podssh keygen` makes and the job
   deletes (see Decision). Run the script with `--direct`; 14 of 14 must pass.
3. With T-199: score the output with the Windows part of the baseline.
4. The plant: a podssh that does not restore the mode of the console must
   fail the three restore checks (as measured by hand, `docs/STATUS.md:272`).
   Run it once in CI, and record it.
5. docs/STATUS.md cites the CI run for the rows of Windows;
   docs/development.md names the job.

## Decision

The server for the console checks. Recommendation: the OpenSSH server of
MSYS2, if the runner image has MSYS2 (to verify), with vim, less and procps
(for `top`) from its package manager: one POSIX environment with each program
that the script uses. The OpenSSH server of Windows lost: it needs a POSIX
shell as its default shell, and it puts a second pseudo console between the
script and the shell. Checks by hand only lost: the restore checks guard a
defect of Windows that no Linux test reaches.

Step 3 (2026-10-09): T-199 brings the scorer and the baseline, and it is a
`backlog` entry, after M8; this entry is `none` work. So T-199 adds the ids
of `scripts/interop-conpty.py` to its baseline and scores this job's output.
Until then, `scripts/interop-conpty-msys2.py` scores its own run: each of the
14 checks must print `ok` (a deleted check fails the count), and with the
plant exactly the three restore checks must fail. Keeping this entry
`partial` until T-199 lost: the job and its plant run at each push, and
nothing of this entry would be left to do but the step that T-199 owns.

## Prove

```sh
cargo test --locked --no-fail-fast       # in the job windows: each default test passes
python scripts/interop-conpty.py target/debug/podssh.exe podtest@127.0.0.1 --direct -p 2222 -i KEY -o StrictHostKeyChecking=accept-new
```

The tests pass, and the console script prints 14 `ok` lines and exits 0. The
plant of step 4 must fail the three restore checks.

## Correction

2026-10-09: the job is a second job of `.github/workflows/build.yml`, beside
the gate, so that each push and each pull request runs it. The release's
Windows job still runs on `windows-latest`; this one is pinned to
`windows-2025`, as step 1 says.

The server of step 2 is in a script, `scripts/interop-conpty-msys2.py`,
which the job and a developer with MSYS2 run the same way. Its port is a
free one of 127.0.0.1, not 2222, so that two runs on one machine do not
collide. `-o UserKnownHostsFile` keeps the host key in the run's directory.
The image `windows-2025` has MSYS2 at `C:\msys64`, not on `PATH` (its
readme, and the run).

## Done

2026-10-09, in the commits "Each repository check has a floor, and fails on
an empty tree" (the job, step 1) and "CI runs the console checks on Windows,
against MSYS2's sshd" (steps 2, 4 and 5).

- `.github/workflows/build.yml`: the job `windows` on `windows-2025`: NASM,
  the default tests, `python scripts/check-repo.py`, the console checks
  against MSYS2's sshd, and the same with the plant.
- `scripts/interop-conpty-msys2.py`: installs openssh, vim, less and
  procps-ng with pacman (`--install`), makes a user key with `podssh keygen`
  and a host key, starts MSYS2's sshd on a free port of 127.0.0.1 for one
  run, runs `scripts/interop-conpty.py` with `--direct`, stops the server
  and deletes the keys. `--plant` builds a podssh whose restore of the
  console finds nothing to restore, runs the checks with it, then puts the
  source back and builds again.
- `docs/development.md`: the job and the script. `docs/STATUS.md`: the rows
  of Windows cite the CI run.
- Step 3 goes to T-199 (Decision).
- Prove, CI run 37882386744: `python scripts/interop-conpty-msys2.py --install
  target/debug/podssh.exe`: 14 of 14 (33 s, pacman included); `--plant`: the
  three restore checks failed and no other (46 s, both builds included); the
  keys were deleted after each run. The default tests: 814 passed, 0 failed,
  19 ignored. The run was dispatched on a branch before the commit; `main`
  runs the same job at each push.

# T-215: rustfmt and clippy in the gate

**Source:** the triage of GitHub #27 (2026-10-08).
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The gate runs neither `cargo fmt --check` nor `cargo clippy`. The format of
the code is not consistent, and nobody knows the lints that clippy gives. A
lint that points at a defect (an unused result, a wrong comparison) is never
seen.

## Premise

Measured with awk over `git ls-files 'crates/*.rs'` (216 files, comment lines
not counted): 686 lines are longer than 100 characters, the default
`max_width` of rustfmt, in 114 files; 119 lines are longer than 120. So the
code is not in the default style of rustfmt.

Read:

- `scripts/gate.sh` lines 55-166 at `528bb64` have no step for rustfmt or clippy. There is no
  rustfmt.toml and no clippy.toml.
- One `allow` for clippy exists (`PodUtils/podssh:crates/podssh-ws/src/client.rs:337`).
- Files near 500 lines: `crates/podssh-cli/src/flags.rs` (469),
  crates/podssh-transport/src/socket.rs at `e8bbd4d` (458),
  `crates/podssh-cli/src/tree.rs` (454). Formatting can make a file longer.

Not measured (no build here): the changes of rustfmt, the warnings of clippy,
and whether `rust:1-alpine` has the components rustfmt and clippy.

## Approach

1. Measure first, and record in docs/STATUS.md: `cargo fmt --all --check`
   with the default style and with `max_width = 120`; `cargo clippy` with
   `--all-targets`, for the default members and with
   `--features podssh-cli/ts`.
2. Choose the style (see Decision), and write it in rustfmt.toml. Keep
   `wrap_comments = false`: comments must not change.
3. One commit that only formats. Then run `python scripts/check-repo.py`, and
   split each file that went over 500 lines, in the same commit.
4. Repair each warning of clippy, or allow it at the item with a comment that
   says why. Never allow a lint for a whole crate.
5. Two steps at the start of `scripts/gate.sh` (they are fast):
   `cargo fmt --all --check`, and clippy with `-D warnings`. When the image
   lacks a component, add it with `rustup component add`.
6. T-206 first. With a moving toolchain, a new release of Rust adds lints and
   turns the gate red on a tree that did not change.

## Decision

Recommendation: the `max_width` with the smallest measured change that keeps
each file at 500 lines or fewer, written in rustfmt.toml. The default style
lost if it rewrites most files or pushes files over 500 lines; the
measurement of step 1 decides.

2026-10-09, measured with `cargo fmt` on the packages of the workspace (not
`--all`, which would also format the fork in `vendor/`), each run on a
clean tree and then undone:

| Style | Files changed | Lines added / removed | Files over 500 lines |
| --- | --- | --- | --- |
| the default (`max_width = 100`) | 242 | 12,460 / 3,197 | 14 |
| `max_width = 120` | 235 | 8,040 / 2,530 | 7 |
| `max_width = 140` | 228 | 5,897 / 2,585 | 4 |
| `max_width = 160` | 219 | 4,232 / 2,955 | 3 |
| 120, `use_small_heuristics = "Max"` | 202 | 2,265 / 2,718 | 1 (`flags.rs`, 684) |
| 140, the same | 195 | 1,886 / 3,924 | 1 (`flags.rs`, 672) |
| 160, the same | 211 | 1,802 / 4,800 | 1 (`flags.rs`, 510) |

Chosen: `max_width = 120` with `use_small_heuristics = "Max"`, the smallest
change in all (lines added and removed). `flags.rs` is tables, one flag to a
row, which rustfmt spreads over many lines: its module is skipped
(`#[rustfmt::skip]` on `pub mod flags;`), and so are the table of closes
and the tables of `-o` keywords, each at its constant. After that: 201 files
(1,678 lines added, 2,540 removed), and no file over 500 lines (`pair.rs`
has 500). Lost: a wider line, which joins more lines (more removed than
added) for long lines to read; the default style, which puts 14 files over
500 lines.

The state (partial), 2026-10-09: the format is one commit. Of the citations
of the formatted files in the record, `cargo todo remap` moved 555 and moved
167 more by their ends (only lines inside them were reflowed); the 44 that
named a reflowed line were moved by their tokens (the characters other than
whitespace of each file before and after, aligned), and four of them read
again by hand. `cargo test --no-fail-fast`: 814 passed, 0 failed, as before.
Next: clippy, then the two steps of the gate.

## Prove

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
python scripts/check-repo.py     # no file over 500 lines after the format
sh scripts/dev.sh check          # the fmt and clippy steps of the gate pass
```

Each command exits 0. Planted defects: `if v.len() == 0 {}` in a test must
fail clippy (`len_zero`); two spaces before an `=` must fail the fmt step.

## Correction

2026-10-09, `wc -l`: the files near 500 lines changed after the Premise was
read. `crates/podssh-cli/src/tree.rs` is 358 lines (T-051 moved `Parsed` to
`parsed.rs`); `crates/podssh-cli/src/flags.rs` is 482;
crates/podssh-transport/src/socket.rs at `e8bbd4d` is 480 (T-071);
`crates/podssh-cli/src/dispatch.rs` is 480; `PodUtils/podssh:crates/podssh-ws/tests/rfc6455.rs`
is 486. Measure again before the format.

2026-10-09: the gate of CI failed at its step of clippy on the push of this
entry (runs 37879663510 and 37880012628). The Prove ran clippy on the
Windows host only, with Rust 1.98. clippy 1.99 of the build image found a
loop over one element (`single_element_loop`) in
`crates/podssh-probe/tests/relay_facts.rs`, which clippy 1.98 passed, and
three clones made into a slice (`cloned_ref_to_slice_refs`) in
`crates/podssh-relay/tests/cache.rs`, in a test for Unix only, which clippy
on Windows does not compile. Repaired in the commit "clippy 1.99 of the build
image gives no warning": the copies are a named list, filtered;
`std::slice::from_ref`, as in the rest of that file. clippy 1.99 in the build
image, with `--keep-going` over each target: no other warning.
`docs/development.md` now says that the gate's clippy is the one that
counts.

## Done

2026-10-09, in the commits "The code in one format: rustfmt, 120
characters, short items on one line" (the format alone) and "clippy gives no
warning, and the gate checks the format and the lints".

- clippy, measured on each target of the packages of the workspace: 47
  warnings. `cargo clippy --fix` repaired 32 (copies of a slice, `mem::take`,
  `div_ceil`, `then_some` on cheap values, a byte string, an elided
  lifetime); by hand: a loop over pairs, a `while let`, two type aliases, a
  guard that a test held across an `await` (now in a block of its own), an
  `async fn` for the timed signer, a doc comment that was a plain comment,
  and three assertions on constants, which a `const` block now checks when
  the tests compile. Allowed at the item, with the reason: `KeyFile`, read
  once for each run (`large_enum_variant`), and two functions of the live
  IRC example, whose arguments are its knobs (`too_many_arguments`). With
  the feature `ts`: no warning.
- `scripts/gate.sh`: the components rustfmt and clippy, then `cargo fmt
  -- --check` for each package, then clippy with `-D warnings`, for each
  target and with the feature `ts`, before the builds.
- Prove: `cargo fmt -- --check` (each package): exit 0. `cargo clippy
  --locked --all-targets -- -D warnings`: exit 0; with `--features
  podssh-cli/ts`: exit 0. `python scripts/check-repo.py`: exit 0, no file
  over 500 lines. `cargo test --no-fail-fast`: 814 passed, 0 failed, 19
  ignored. Plants, restored: `if v.len() == 0 {}` in a test of
  `podssh-probe`: clippy exits 101 (`len_zero`); `PLANTED  : u8` with two
  spaces: the format check exits 1. The gate's run is in CI, on the push.

# T-216: Advisories and licenses of the dependencies, checked in CI

**Source:** the triage of GitHub #27 (2026-10-08); the advisories of iroh
(`docs/design.md:1506-1508`) show that a dependency can get one.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

No check reads the dependencies for security advisories, licenses or sources.
A dependency with a known vulnerability, a license that podssh cannot ship, or
a crate from an unknown source can come in with an update of the lockfile.
The release binaries also ship with no license notices.

## Premise

Measured with grep on `HEAD`: `Cargo.lock` holds 478 packages, 438 from
crates.io; the others are crates of the workspace and of the fork. There is no
git source.

Read:

- The licenses that the release binary links, as the manifests in the local
  cargo registry declare them: aws-lc-sys 0.45.0 "ISC AND (Apache-2.0 OR ISC)
  AND Apache-2.0 AND MIT AND BSD-3-Clause AND ..."; webpki-roots 1.0.9
  CDLA-Permissive-2.0; russh 0.64.1 Apache-2.0.
- BSD-3-Clause and Apache-2.0 ask that a binary copy carries the notices. The
  release publishes the binaries and `SHA256SUMS` only (lines 108-136 at
  `22c3b88`).
- The fork already has a configuration for cargo-deny
  (`vendor/tailscale-rs/deny.toml:1-35`): an allow list of licenses, one
  ignored advisory with its reason, crates.io only.
- podssh is 0BSD (`LICENSE`).

## Approach

1. deny.toml at the root: allow each license that `cargo deny list` reports,
   by name; crates.io as the only source, with unknown git sources and
   registries denied; duplicate versions as a warning; each ignored advisory
   with a reason and a date, as the fork does.
2. A job `deny` in `.github/workflows/build.yml`, with cargo-deny pinned, on
   each push, each pull request and a daily schedule, because an advisory can
   appear when the tree does not change. Check the default graph and the graph
   with all features (the fork comes with `ts`).
3. Notices: make a file of third-party licenses for each release (cargo-about,
   a Rust tool), publish it with the binaries, and name it in the notes.
4. docs/development.md, the section "Checks" (`docs/development.md`): the command.
   `SECURITY.md`: how an advisory is handled.

## Decision

Recommendation: cargo-deny. One configuration checks advisories, licenses,
duplicates and sources, and the fork already uses it. cargo-audit lost: it
checks advisories only.

## Prove

```sh
cargo deny --locked check advisories licenses bans sources
cargo deny --locked --all-features check licenses sources
```

Both exit 0, and the next release has a file of notices. Planted defect:
remove `CDLA-Permissive-2.0` from the allow list; the license check must fail
on webpki-roots.

## Correction

2026-10-09, the Decision's details:

1. Its own workflow, `.github/workflows/deny.yml` (each push to `main`, each
   pull request, each day, and by hand), not a job of
   `.github/workflows/build.yml`: a daily schedule there would run the gate
   each day. cargo-deny 0.20.2 comes as a release binary checked against its
   checksum (`taiki-e/install-action`), not built on each run.
2. The allow list has the licenses that the graph needs, by name, but not
   LGPL-2.1-or-later: its one crate (r-efi) is offered under MIT too, and a
   crate under LGPL alone would not fit a static binary. MPL-2.0 is an
   exception for one crate, dyn-eq, which only the Tailscale fork (feature
   `ts`) brings. Duplicate versions are a warning; path dependencies are
   allowed as wildcards, as the workspace and the fork are paths.
3. The notices: `about.toml` and `about.hbs` make `THIRD-PARTY-LICENSES.md`
   for the graph of `podssh-cli` with its default features, as the release
   binaries are built; the job `publish` makes it with cargo-about 0.9.2 and
   names it in the body of the release.

The state (partial), 2026-10-09: `cargo deny --locked --offline check
licenses bans sources`: exit 0 ("bans ok, licenses ok, sources ok"), and with
`--all-features check licenses sources`: exit 0. Plant, restored: without
`CDLA-Permissive-2.0`, the license check exits 4 and rejects webpki-roots.
`cargo about generate` made the notices here: 321,621 bytes, 60 sections,
aws-lc-sys, russh and webpki-roots among them. The advisories need the
RustSec database, which the first run in CI reads. That run (37877273469)
found RUSTSEC-2023-0071, the Marvin timing attack on the private-key
operations of `rsa`, which has no fixed version: `podssh-ws` only verifies
RSA signatures, but an RSA user key signs through it. The advisory is
ignored in `deny.toml` with that reason, the gap is in `SECURITY.md`, and
T-257 moves RSA signing to aws-lc-rs. Next: the run with the ignore.

## Done

2026-10-09, in the commits "Advisories, licenses and sources of the
dependencies, and the notices", "An advisory of rsa, read and ignored with
its reason; RSA signing is an entry" and "An unmaintained proc-macro of the
Tailscale fork, ignored with its reason"; closed in the commit "The
repository check finds a listener outside its allowance".

- `deny.toml`, `.github/workflows/deny.yml` (cargo-deny 0.20.2, each push,
  each pull request, each day), `about.toml` and `about.hbs` (cargo-about
  0.9.2 in the job `publish`, `THIRD-PARTY-LICENSES.md` named in the body of
  each release), `docs/development.md` ("Checks") and `SECURITY.md` (how an
  advisory is handled; the gap of RSA signing).
- The advisories read in CI: RUSTSEC-2023-0071 (Marvin, `rsa`; no fixed
  version; T-257) and RUSTSEC-2024-0436 (`paste` unmaintained; a build-time
  proc-macro of the Tailscale fork), each ignored with its reason and date.
- Prove: run 37877656949 of `deny.yml`: "advisories ok, bans ok, licenses ok,
  sources ok", and with every feature "licenses ok, sources ok". Here, the
  same license, ban and source checks: exit 0. Plant, restored: without
  `CDLA-Permissive-2.0` the license check exits 4 and rejects webpki-roots.
- The notices: made here from the graph of the release binary (321,621
  bytes, 60 sections); the first release publishes them (T-251 checks the
  release's files).

# T-217: The declared minimum Rust versions, checked in CI

**Source:** the minimum versions that the manifests declare
(`docs/development.md:8-11`), measured by hand on 2026-10-08 (the note beside
`rust-version` in `Cargo.toml`).
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The manifests declare minimum Rust versions, but the gate builds only with the
newest stable Rust of its image. An update of a dependency, or a new call of
the standard library, can break a declared minimum, and no run sees it. A user
who builds from source with that Rust then gets a compile error.

## Premise

Read:

- `Cargo.toml`, the workspace's package table: `rust-version = "1.88"`, with
  the note that the library crates passed `cargo check --all-targets` on
  Rust 1.88.0 (measured 2026-10-08).
- `crates/podssh-ssh/Cargo.toml:6-8` and `crates/podssh-cli/Cargo.toml:6-8`:
  1.89, the minimum of russh 0.64.1. `crates/podssh-ts/Cargo.toml:5-6`: 1.92,
  the minimum of the fork.
- `scripts/gate.sh:117-120` prints the one toolchain of the gate.
- The workspace uses the resolver "2", which ignores `rust-version` when it
  picks versions.

## Approach

1. A job `msrv` in `.github/workflows/build.yml`, one entry for each declared
   version: 1.88 for the library crates and each crate that takes the
   workspace's value (podssh-todo too); 1.89 for podssh-ssh and podssh-cli;
   1.92 for podssh-ts with its feature. Run `cargo check --locked
   --all-targets`, so that the committed lockfile is what is checked.
2. Read the versions from the manifests in the job; do not write them again
   in the workflow.
3. Build in `rust:1.88-alpine` and the same family for each version, so that
   the C toolchain for aws-lc is the gate's.
4. `incompatible-rust-versions = "fallback"` in the
   resolver table of `.cargo/config.toml`, so that `cargo update` prefers
   versions that keep the minimums. The updates of T-205 then fail less often.
5. docs/STATUS.md, "Build, tests, CI": one row for each version, with the date
   and the run.

## Decision

2026-10-09: steps of the gate, not a job of the workflow. `msrv_ssh` and
`msrv_ts` join `msrv` in `scripts/gate.sh`, so that a developer's gate runs
them too, and CI runs each in a job of its own (T-212). rustup fetches each
toolchain into the build image, so the C toolchain of aws-lc is the gate's:
step 3 asked for the image family of each version for that reason, and one
image gives it with no second pin. An image for each version lost: three
more pins, and C toolchains that differ from the gate's by their dates. Two
steps rather than one: the check of the fork takes minutes, and alone it
would be the longest job of CI.

## Prove

```sh
cargo +1.88.0 check --locked --all-targets -p podssh-ws -p podssh-relay -p podssh-transport -p podssh-core -p podssh-terminal -p podssh-probe -p podssh-todo
cargo +1.89.0 check --locked --all-targets -p podssh-ssh -p podssh-cli
cargo +1.92.0 check --locked --all-targets -p podssh-ts -p podssh-cli --features podssh-cli/ts
```

Each command exits 0, and the job runs the same three. Planted defect: call
`std::fs::File::lock` (stable since Rust 1.89; confirm in its release notes)
in a library crate; the check with 1.88 must fail.

## Correction

2026-10-09 (T-081): the workspace declares Rust 1.85 now, not 1.88. The library crates and
podssh-todo passed `cargo check --locked --all-targets` on 1.85.0, and two steps of
`scripts/gate.sh` check them on the declared version at each run. Step 1 keeps the checks of 1.89
(podssh-ssh, podssh-cli) and 1.92 (podssh-ts); the job may take the check of the library crates
over from the gate. The plant for 1.85: a call stable since 1.86 (`Vec::pop_if`) fails it with
`E0658`.

The checks of 1.89 and 1.92 are steps of the gate (Decision). So the Prove
runs as `sh scripts/dev.sh run -- 'sh /work/scripts/gate.sh msrv msrv_ssh
msrv_ts'`, and the plant of 1.89 is a call stable since 1.90, as `File::lock`
is stable on 1.89.

2026-11-05. The three commands of the Prove check crates at a declared minimum Rust, and name
`podssh-transport` (moved into `podssh-relay` by T-082) and `podssh-terminal` (now `pod-term` of
PodUtils/podcrates, T-684). The rule and its steps are retired (T-685, `docs/decisions.md`,
2026-11-05): the gate has no step `msrv*`, and each crate declares Rust 1.97, edition 2024.

## Done

2026-10-09, in the commit "The gate checks each crate on the minimum Rust
that it declares".

- `scripts/gate.sh`: `rust_version` reads each manifest's version in the
  gate's shell, and fails on one that is not 1.x. The step `msrv_ssh` checks
  `podssh-ssh` and `podssh-cli` on their versions (1.89); `msrv_ts` checks
  `podssh-ts` and the CLI with the feature `ts` on the adapter's (1.92).
- `.cargo/config.toml`: `incompatible-rust-versions = "fallback"`.
- `docs/development.md`: the three versions, their steps, and the policy of
  updates. `docs/STATUS.md`: a row for each version.
- Prove: `sh scripts/dev.sh run -- 'sh /work/scripts/gate.sh msrv msrv_ssh
  msrv_ts'`: each check exited 0 (1.85, 1.89 twice, 1.92), green in 6 min
  37 s. Plants, together, then restored: `u32::checked_sub_signed` called in
  `podssh-ssh`: both checks on 1.89 exited 101 with `E0658`
  (`mixed_integer_ops_unsigned_sub`); `podssh-ts` declaring 1.91: the check
  exited 101, as cargo names each crate of the fork that requires rustc
  1.92.0. CI runs the two new steps as jobs from the push of this commit.

# T-218: More release targets: macOS, Linux armv7 and riscv64, and Windows aarch64

**Source:** the iroh-ssh report in GitHub #18 (static musl binaries for more
architectures; its issues 51 and 57), read in the report, not verified here.
The operator's ruling of 2026-10-08: v1.0.0 ships these targets
(`docs/decisions.md`).
**Category:** release
**Milestone:** M9
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A release has three binaries: static Linux for x86_64 and aarch64, and
Windows for x86_64. A Raspberry Pi with a 32-bit system, a Mac, a Windows
machine on ARM and a FreeBSD host get none. Their users must build podssh,
with a C toolchain for aws-lc.

## Premise

Read:

- `.github/workflows/release.yml:107-111`: x86_64 and aarch64 musl, each on a
  native runner in `rust:1-alpine`. `.github/workflows/release.yml:436-534`:
  Windows x86_64 with a static C runtime.
- The check of each platform: `readelf` for `NEEDED` and `INTERP`
  (`.github/workflows/release.yml:133-139`), `dumpbin /dependents` on Windows
  (`:501-526`).
- The binary needs a C compiler for aws-lc (`docs/development.md:11-14`); the
  library crates need none.
- Some code reads facts of Linux. The terminal check reads `tty_nr` from
  `/proc/self/stat` when it can (`crates/podssh-ssh/src/terminal/ctty.rs:24`),
  and does without it when it cannot (`crates/podssh-ssh/src/terminal/ctty.rs:37-38`).
  `doctor` reads `/proc` too. These need a run on each new system.

## Approach

One target for each commit, each with a build, a check of its links, and a run
of the binary:

1. `armv7-unknown-linux-musleabihf` (a Raspberry Pi with 32 bits): static, the
   `readelf` check, and a run under QEMU (`--version`, `man --no-pager`,
   `keygen`, then `keygen -y`).
2. `aarch64-apple-darwin` and `x86_64-apple-darwin` on macOS runners:
   `otool -L` lists system libraries only. Run the default tests there first.
3. `aarch64-pc-windows-msvc` on a Windows runner for ARM: the `dumpbin` check;
   aws-lc on Windows for ARM64, to measure.
4. `riscv64gc-unknown-linux-musl`, where the gate's image family builds it.
   `x86_64-unknown-freebsd` stays for later.
5. For each target: a row in the table of binaries of the release notes,
   the README, and the attestation of T-210. The draft notes of the dropped
   beta have such a table (`git show b1b111b:docs/releases/v0.1.0-beta.1.md`).

Invariant: no target ships that no run executed.

## Decision

Recommendation: build each new Linux target in the image family of the gate
under QEMU, where that image exists for the platform, so that there is one
toolchain. `cross` and `cargo-zigbuild` lost: each brings a second C
toolchain that the gate never judged. Measure the build time first: QEMU is
slow, and the job limit is 60 min (`.github/workflows/release.yml:113`).

2026-10-30, the calls of this entry's session:

- armv7 builds with Alpine's own rust in a `linux/arm/v7` container, as the
  Correction's plan A says: the gate's image has no `arm/v7`, and Alpine is
  the same family of musl and toolchain. The arm64 runner ran the container
  natively, so the probe keeps QEMU as the fallback only.
- Each target first runs in a trial workflow of its own (`targets.yml`, by
  hand), and moves into `release.yml` only when it passed there; the trial
  then goes, as each of its jobs lives on in the release. Lost: trying each
  target in `release.yml` at once, which would leave the release red while
  a target failed, as each did at first.
- Each binary runs the short form of T-251's check on its own platform
  (`scripts/release-short.sh`): T-251 names it, and one script serves each
  system. Lost: a step written again for each job.
- The default tests run on the arm64 Mac in the gate (`build.yml`, job
  `macos`) on each push, as they run on Windows; the release builds and runs
  both Mac binaries. Lost: the tests in the release only, which would find a
  defect of macOS at a release, as the trial found three; and both Macs in
  the gate, as the Intel image is the last of its kind and slower, and the
  arm64 Mac reaches the same code.

2026-10-30, the operator (`docs/decisions.md`): riscv64 is cross-compiled
with `cargo-zigbuild`, and only its run is under QEMU. This overrides, for
riscv64, the first recommendation above (one toolchain, `cargo-zigbuild`
lost): the build under QEMU passed, but in 88 minutes, which each release
would wait for. The cross build runs in the gate's own image on a native
runner (its rustc and `rustup target add`), with zig 0.16.0 from
ziglang.org, checked by the sum of its download index, and `cargo-zigbuild`
0.23.4, built from crates.io with `--locked`; versions under two weeks old
lost (zig 0.17.0, `cargo-zigbuild` 0.24.0). The binary runs on the runner
through the handler of binfmt that QEMU registers, as the pull of a second
platform of one image fails ("cannot overwrite digest").

## Prove

```sh
gh workflow run release.yml --ref main      # builds and checks each target, publishes nothing
gh run download RUN_ID -R Azathothas/podssh -n podssh-armv7-unknown-linux-musleabihf
```

The run passes for each target, and each artifact ran under its check.
Planted defect: build one target without `+crt-static`; its static check must
fail.

## Correction

2026-10-30, the research of that day (Read in the sources named, through a mirror of GitHub's API for
repository pages; nothing was built; Inferred is marked). It changes the Decision's reach and gives
a plan for each target. The workflow keeps the names `podssh-<target>` for its artifacts (a build
job of artifact v4 or later may not repeat a name), so `subject-path: dist/podssh-*` of T-210 and the
sums of the job `publish` take each new file with no change; the job `publish` then lists each
new job in `needs`.

**What aws-lc needs.** `Cargo.lock` has aws-lc-sys 0.45.0 and aws-lc-rs 1.18.1 (1.19.0 was released
on 2026-10-28). A build without FIPS needs a C compiler and nothing else: the requirements pages
(https://aws.github.io/aws-lc-rs/requirements/index.html) say "CMake: Never required", and Go and
bindgen are not needed ("universal pre-generated bindings"; since 1.15.0, 2025-11-12, which removed
the bindgen need for armv7 and riscv64: issues 890 and 874 of `aws/aws-lc-rs`). On main, not on 0.45.0
itself (so it holds there only by Inference), the builder compiles assembly for arm, aarch64, x86,
x86_64 and ppc64le, and for another architecture such as riscv64 it warns "No target-specific source
found" and compiles the portable C. Windows on ARM64 needs a C compiler, clang-cl, and no NASM.
macOS needs the Xcode command line tools only.

**The Decision's reach.** `images/build/Dockerfile:4` says "linux/amd64 and linux/arm64",
and the comment is stale for riscv64: the pinned digest is an index, and the index read through
`mirror.gcr.io` lists linux/amd64, linux/arm64, linux/ppc64le and linux/riscv64. So the same image
runs `--platform linux/riscv64` under QEMU. There is no `linux/arm/v7` variant of `rust:1-alpine`
(the official image has amd64, arm64v8, ppc64le and riscv64 for Alpine), so "where that image exists"
leaves armv7 out of the Decision; the plan below takes Alpine's own toolchain for it.

**One commit for each target** (the plans are drafts; none ships without a run):

- `aarch64-apple-darwin`: `runs-on: macos-15`, a native `cargo build --locked --release --target
  aarch64-apple-darwin -p podssh-cli`; no cmake, Go or NASM. Check that `otool -L` lists paths under
  `/usr/lib/` and `/System/Library/` only, then run `--version`, `man --no-pager`, `keygen` and
  `keygen -y`.
- `x86_64-apple-darwin`: `runs-on: macos-15-intel`, native, and the runner runs the binary. Read:
  `macos-15-intel` is "the last available x86_64 image from Actions" and lasts until August 2027
  (`actions/runner-images`, issue 13046), so a release after that needs a cross build from arm64 (the
  Rosetta need of a run is untested). Do not use `macos-14`, which retires on 2026-11-02 (issue
  13518 there); `macos-13` retired on 2025-12-04. The labels `macos-26` and `macos-26-intel` exist.
- `aarch64-pc-windows-msvc`: `runs-on: windows-11-arm`, no NASM step, `RUSTFLAGS:
  -Ctarget-feature=+crt-static`, `cargo build --locked --release -p podssh-cli`. The image has LLVM
  22.1.8, Visual Studio 2022 with `VC.Llvm.Clang`, Rust 1.99.0, CMake and Ninja; aws-lc needs clang-cl,
  found in PATH or in Visual Studio; if it is not found, set `CC: clang-cl`. The `dumpbin` step of
  the Windows job looks only under `Hostx64\x64`
  (`.github/workflows/release.yml` said "Hostx64\x64\dumpbin.exe", line 126 at `ae8447f`): for ARM search
  `bin\Hostarm64\arm64\dumpbin.exe` first, then any `bin\Host*\*\dumpbin.exe` (the layout of the
  ARM image is Inferred). aws-lc-rs's own CI builds this target on an x64 runner and runs cargo-xwin
  on `windows-11-arm`. Add a Windows ARM row to `build.yml` later.
- `armv7-unknown-linux-musleabihf`: Rust tier 2 with no host tools, so there is no rustup toolchain
  to run on 32-bit ARM; aws-lc-rs tests `arm-unknown-linux-musleabihf` and
  `armv7-unknown-linux-gnueabihf` with `cross`, not this target. Plan A: `runs-on:
  ubuntu-24.04-arm`; probe `docker run --rm --platform linux/arm/v7 alpine:3.24 uname -m`, and where
  it fails use `docker/setup-qemu-action` (v4.2.0 `96fe6ef7f33517b61c61be40b68a1882f3264fb8`; v4.4.0
  exists). The arm runners' CPU, Neoverse N2, "supports AArch32 at EL0" (Arm's TRM 102099) and
  projects run armv7 containers on it, but another project says that is not guaranteed: probe at run
  time. Inside the container: `apk add --no-cache build-base rust cargo` (Alpine 3.24 `main/armv7` has
  rust and cargo 1.96.1) and a host build with `RUSTFLAGS=-Ctarget-feature=+crt-static`; the output is
  `target/release/podssh`, and Alpine's triple is `armv7-alpine-linux-musleabihf`, so name the
  artifact by hand. Check with the same `readelf` step as x86_64, and run the binary in an armv7
  container. Plan B, which the Decision rejected, for native speed: `ghcr.io/cross-rs/armv7-unknown-
  linux-musleabihf:main`, or `cargo-zigbuild` (its CI covers x86_64, aarch64 and Apple, not armv7).
  The release profile is `opt-level = "z"`, `lto = true`, `codegen-units = 1`
  (`Cargo.toml:197` says "opt-level"; the profile is at the lines around it): the link on a 32-bit
  rustc may run out of address space, and under QEMU it is slow. Measure first.
- `riscv64gc-unknown-linux-musl`: Rust tier 2 with host tools. Plan A: `runs-on: ubuntu-24.04`,
  `docker/setup-qemu-action` with `platforms: riscv64`, `docker run --platform linux/riscv64
  "$BUILD_IMAGE"` with the image that the job already reads from the Dockerfile, a host build with no
  `--target`. There is no hosted riscv64 runner. aws-lc-rs's own CI covers riscv64 with glibc, and
  needs `-Wno-string-compare` with GCC 11; Alpine's GCC is newer (not needed: Inferred). Plan B:
  `ghcr.io/cross-rs/riscv64gc-unknown-linux-musl:main` (musl GCC and qemu inside).
- The job's own limit. `timeout-minutes: 60` is the repository's choice
  (`.github/workflows/release.yml:113` says "timeout-minutes: 60"); GitHub's limit for a hosted job is 6
  hours. Set the QEMU jobs up to 360 for the first measurement, and lower it to the measured time.
- Public repositories: the standard hosted runners are free and unlimited; the Linux and Windows arm64
  runners (4 vCPU) are generally available for them (changelog of 2025-08-07).

Not measured, and the first runs answer them: whether the arm runner runs `linux/arm/v7` containers
natively today; whether aws-lc-sys 0.45.0 (not main) builds on armv7 musl and riscv64 musl with no
cmake and no bindgen; the time of the riscv64 build under QEMU and the memory of the armv7 link;
Intel macOS after August 2027 (cross build with Rosetta, or drop the target).

## Done

2026-10-30, partial. The workflow release targets (`targets.yml`, by hand only, publishing
nothing; it went once each of its jobs moved into `release.yml`) builds each new target on its own platform, checks its links (`otool -L` on
macOS, `dumpbin` on Windows, `readelf` on Linux), and runs it with `scripts/release-short.sh`, the
short form of T-251's check: `--version` against `Cargo.toml`, the whole manual, `keygen` with no
passphrase, then `keygen -y`, which must give the same key, and with `--net` GitHub's SSH banner
through the live relay (`podssh proxy github.com 22`). macOS runs the default tests first. armv7
builds with Alpine's own rust in a `linux/arm/v7` container of `images/armv7/Dockerfile` (alpine
3.24, pinned to the digest of its index, which has `arm/v7`), on an arm64 runner, natively where a
probe finds 32-bit ARM, else under QEMU. riscv64 builds in the gate's own image under QEMU.

- The script, here on a debug build: four ok, with and without `timeout(1)` (macOS has none, and a
  killer in the background stands in); with four planted binaries (another version, another key
  from `keygen -y`, a manual of one line, a proxy that gives no banner), each run failed and left
  no scratch directory.
- `aarch64-pc-windows-msvc`, run 41074530703: built in 286 s with no NASM; the native ARM64
  `dumpbin` (Visual Studio 18, MSVC 14.44.35207) reads `AA64 machine (ARM64)`, and the binary
  needs only the system's DLLs (bcrypt, bcryptprimitives, crypt32, kernel32, ntdll, secur32,
  advapi32, user32, oleaut32, ws2_32 and one `api-ms-win-core-synch`), no C runtime; the short
  form passed. The build warned of six items of `node_install/text.rs` unused on Windows,
  repaired under T-121.
- armv7 and riscv64, runs 41074530703 and 41075369345: the pull of the image held the runner's
  own platform, and `docker run --platform` stopped with "cannot overwrite digest";
  `scripts/pull-image.sh` now pulls the platform that `PULL_PLATFORM` names. Then each build
  stopped at "cannot produce proc-macro for `clap_derive`": `+crt-static` with no `--target`
  reaches the proc-macros of a musl host. Each build now names its host triple as `--target`
  (Alpine's is `armv7-alpine-linux-musleabihf`). The arm64 runner ran the `linux/arm/v7` container
  natively: the probe passed, and no QEMU was set up.

- The repaired jobs, run 41076578398: armv7 built natively in 344 s, `ELF 32-bit LSB pie
  executable, ARM, EABI5 version 1 (SYSV), static-pie linked` (`hard-float ABI`), no `NEEDED`
  and no `INTERP`; in the `linux/arm/v7` container the short form passed (`--version`, 3795 lines
  of the manual, `keygen -y` with the same `ssh-ed25519` key, and `SSH-2.0-` from GitHub through
  the live relay). Windows on ARM passed again (build 284 s, the short form 42 s).
- macOS, run 41080813567, after the repairs of T-034 and T-146: on `macos-15` (arm64) the default
  tests passed in 414 s and the build took 199 s; on `macos-15-intel` the tests took 1400 s and the
  build 571 s. `file` reads `Mach-O 64-bit executable arm64` and `x86_64`, and `otool -L` lists
  CoreFoundation, `/usr/lib/libiconv.2.dylib` and `/usr/lib/libSystem.B.dylib` only, on both. The
  short form passed on both; `wc -l` of macOS pads its count with spaces, which the script now
  strips.
- So `release.yml` builds these four, each with its check and the short form, beside the three
  of before, whose jobs now run the short form too: the job `linux-armv7`, the matrix `macos`, and
  the job `windows`, now a matrix of x86_64 (NASM) and aarch64 (no NASM; `dumpbin` of
  `Hostarm64\arm64` first, then any host's; `/headers` checks the machine). The job `publish` needs
  each. Their jobs left the trial, which keeps riscv64 alone. `build.yml` runs the default tests
  on the arm64 Mac at each push (the job `macos`, in `all`'s needs). The README names the new
  files and how a Mac fetches one with no quarantine; `docs/development.md` lists the binaries
  and the checks. The release notes' table of binaries comes with the notes of beta.2 (T-309), and
  the attestation of T-210 takes `dist/podssh-*`, each new file with it.

- riscv64 under QEMU, run 41076578398: the build in the gate's image took 5287 s (88 min),
  and the binary passed the short form under QEMU in 41 s. So the operator's call: the cross
  build of `cargo-zigbuild` (the Decision), tried in `targets.yml` first.
- The Prove's dry run of `release.yml` at `224ccd2` (run 41087466860): each of the seven jobs and
  `publish` passed; the files of the artifact `release-dry-run` hold the seven binaries
  (`file`: Mach-O arm64 and x86_64, PE32+ Aarch64 and x86-64, ELF aarch64 static, ELF armv7
  static-pie, ELF x86-64 static-pie), `SHA256SUMS` (each sum checks), the licenses and the body.
  The x86_64 binary passed the short form here with `--net`.

- The cross build of riscv64 in the trial: the first run stopped at "cannot produce proc-macro"
  in the install of `cargo-zigbuild` (run 41091523632), as `+crt-static` with no `--target`
  reached the musl host's proc-macros; the install now clears RUSTFLAGS. The second stopped at
  `cargo zigbuild --version`, which the subcommand does not take (run 41093257619). The third,
  run 41093657124: zig 0.16.0's download matched its sum, `cargo-zigbuild` 0.23.4 built in about a
  minute, and the build took 305 s in all, where QEMU took 5287 s; the binary is static (no
  `NEEDED`, no `INTERP`), and on the runner, through QEMU's handler of binfmt, it passed the short
  form: `podssh 1.0.0-beta.1 (4fb1728...)`, 3795 lines of the manual, `keygen -y` with the same
  key, and GitHub's banner through the live relay.
- So `release.yml` builds riscv64 as the job `linux-riscv64`, and `publish` needs it; the trial
  workflow `targets.yml` goes, as each of its jobs now lives in the release. The README, the
  notes of beta.2 and `docs/development.md` name the binary.

- The Prove's dry run at `3992dc3` (run 41095138291): each of the eight builds passed, and
  `publish`; its artifacts hold the eight binaries, each of which ran under its check on its own
  platform, and `release-dry-run` the files that a tag publishes.

Waits for T-251: the planted build without `+crt-static`, whose static check must fail.

# T-219: The no-C gate also stops C++

**Source:** the operator's commit `a378863` (2026-10-08).
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The gate built the library crates with `CC=/nonexistent` only. The `cc` crate
reads `CXX` for a C++ file, so a library crate with a C++ dependency passed
the gate on any host that has a C++ compiler. The no-C rule held only because
`rust:1-alpine` has no C++ compiler (the commit message says so).

## Premise

Read, in the tree as it is now:

- `scripts/gate.sh:127-218`: the library crates build and test with
  `CC=/nonexistent` and `CXX=/nonexistent`.
- scripts/plant.sh, read at `d4e186d` (T-685 replaced it with the plant of the static check): a
  crate in a temporary path whose build script
  compiles one C++ file with the `cc` crate. With both variables set, the
  build must fail at `/nonexistent`; the control, with `CC` alone, must not
  stop there.
- `docs/development.md:339-341` states the rule with `CXX`, and
  `docs/STATUS.md:969` records the measurement. Rule 4 of
  `docs/architecture.md` named `CC=/nonexistent` only; it was repaired in the
  same change as the record.
- `.github/workflows/build.yml:149-157` runs the plant on each push.

## Approach

Done in commit `a378863`:

1. `scripts/gate.sh` sets `CXX=/nonexistent` beside `CC` for the build and the
   tests of the library crates.
2. `scripts/plant.sh` plants the C++ crate and checks that the build fails at
   `/nonexistent`. Then it runs the control with `CC` alone, and checks that
   the build does not stop there. This shows that `CXX` is what stops it.
3. docs/development.md and docs/STATUS.md record the rule and the measurement.

## Prove

```sh
sh scripts/dev.sh plant     # C twice, C++ at CXX=/nonexistent, the C++ control, the clean tree
```

The plant prints its verdict (its last line, at `d4e186d`) and exits 0. CI runs
the same script in its step "the no-C rule is load-bearing".

## Done

2026-10-08, commit `a378863` ("gate: the no-C rule also stops C++
(CXX=/nonexistent)"). Measured with `sh scripts/dev.sh plant` in
`rust:1-alpine`: the C plant failed twice for the right reason, the C++ plant
failed at `CXX=/nonexistent`, the control with `CC` alone was not stopped
there, and the clean tree built (`docs/STATUS.md:969`). The CI run of
`eacd94e`, which contains `a378863`, passed, with its step "the no-C rule is
load-bearing".

# T-223: `scripts/check-repo.py` passes when it finds nothing to check (GitHub #33)

**Source:** GitHub #33 (2026-10-08), part 1; reproduced here on 2026-10-08.
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Each check of `scripts/check-repo.py` reports `ok` when it finds no problem,
also when it found no file to check. With no `crates/` directory the 500-line
rule passes; with no Markdown the link check passes; with no tracked file the
credential check passes. A guard that scanned nothing must fail, not pass.

## Premise

Measured: a verbatim copy of `scripts/check-repo.py` in an empty git
repository (one `README.md`, no `crates/`) printed four `ok` lines and exited
0. With a planted file crates/x/src/big.rs of 501 lines, the same copy exited
1 and named the file. Each exit code was read directly.

Read:

- `scripts/check-repo.py:129`: the size check walks `crates/` with `rglob`; a
  missing directory yields nothing. (#33 cites line 56 at `22c3b88`; the walk is at 57
  now.)
- `scripts/check-repo.py` lines 100-129, 132-153 and 156-161 at `e892b0f`: the links, the credentials and the line
  endings have no floor either.
- `scripts/check-repo.py` lines 230-249 at `e892b0f`: `main` passes when each list of problems is
  empty.
- The model of a floor: `PodUtils/podssh:crates/podssh-relay/tests/default_relay.rs:61`
  asserts that the sweep read more than 20 files.
  `scripts/check-scripts.py:152-155` already fails when it finds no script.
- The counts today: 216 tracked Rust files under `crates/`, 24 live Markdown
  files on disk, 827 tracked files, 11 shell scripts.

## Approach

1. Each scan counts the files that it read, and its check fails below a
   floor, with a message that names the count and the floor: Rust files under
   `crates/`, at least 100; Markdown files, at least 10; tracked files, at
   least 300; shell scripts, at least 5. Each floor is far below today's count
   and far above zero.
2. The floor is judged before the problems, so that a check cannot report
   `ok` for a scan that did not happen.
3. A plant in the same script: a mode `--plant-empty` runs the checks on an
   empty temporary directory and must exit 1. The control is the real tree,
   which must exit 0. CI runs both, as it does for the relay check
   (`.github/workflows/build.yml:253-278`).
4. With T-207: the size check also reads `scripts/`, with its own floor.
5. The checker of `TODO/` gets its own floor in its own change; this entry
   does not plan it.
6. docs/development.md, "Checks": one line on the floors.

## Prove

```sh
python scripts/check-repo.py                  # the real tree: each check reads its files, exit 0
python scripts/check-repo.py --plant-empty    # an empty tree: exit 1, each check names its floor
```

The first command exits 0 and prints each count; the second must exit 1.
Planted defect: set one floor to 0; `--plant-empty` then exits 0, and the CI
step must fail on that.

## Correction

2026-10-09: the credential check reads the tracked files outside `vendor/`,
377 of them today, not the 827 of the whole tree: a floor of 300 would be
close to the count, so it is 150. Since T-206 and T-224 the script has two
more checks, the pinned images (at least one Dockerfile) and the listeners
(at least 100 Rust files); each has its floor too.

## Done

2026-10-09, in the commit "Each repository check has a floor, and fails on
an empty tree".

- `scripts/check-repo.py`: each check counts the files that it read, judges
  its floor before its problems (100 Rust files, 10 Markdown files, 150
  tracked files, 5 shell scripts), and prints the count. `--plant-empty` runs
  the six checks on an empty git repository: it exits 1 when each failed, and
  0, naming the check, when one passed.
- `.github/workflows/build.yml`: a step after the checks, which fails unless
  `--plant-empty` exits 1. `docs/development.md`, "Checks": the floors.
- Prove: `python scripts/check-repo.py`: exit 0, with 265 Rust files, 43
  Markdown files, 377 tracked files and 13 shell scripts read.
  `python scripts/check-repo.py --plant-empty`: "each of the 6 checks failed
  on an empty tree", exit 1. Plant, restored: `MIN_SHELL_SCRIPTS = 0`:
  `--plant-empty` exited 0 and named "shell scripts are LF".

# T-224: The gate finds a listener in the source: a scan with an allow-list (GitHub #33)

**Source:** GitHub #33 (2026-10-08), part 2; a scan of this kind in
`willykeenan/warren:tests/network_audit.rs` and floors in
`l0ng-ai/tty7:.github/scripts/check-host-boundary.sh` (read in the report).
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A rule of podssh for the client is: no listener, unless the user asks for it
and a probe at run time allows the bind. No step of the gate checks it. A
change that adds a `TcpListener::bind` to a crate passes each check, and only
a reviewer can see it.

## Premise

Read: the rule as written is rule 3 of `docs/architecture.md:301-318` (the
bind check of `podssh doctor` is the one exception), rule 3 of
`docs/target-environment.md:99-103`, and rule 2 of AGENTS.md, section 5. The
operator ruled on 2026-10-08 (`docs/decisions.md`): Q1 allows a local
listener when the user asks for it and a probe at run time allows the bind
(T-038, T-039, T-124, T-186, and `podssh agent` in T-034); Q10 allows a race
of relay hosts (T-220), more than one outbound connection for a moment, which
is not a listener.
`scripts/check-repo.py` lines 133-138 at `e1ba5ba` has four checks, and none reads a socket
call; `scripts/plant.sh` plants C and C++ only.

Measured with grep over `git ls-files 'crates/*'`: three files hold a
listener or a bind. `crates/podssh-cli/src/doctor/unix.rs` line 151 at `48a8744` and line 226 at `22c3b88`
are the bind probes of `doctor`, which close at once and never listen
(`crates/podssh-cli/src/doctor/mod.rs` lines 15-16 at `48a8744`). The test servers are in
`PodUtils/podssh:crates/podssh-ws/tests/dial.rs:129` and
`PodUtils/podssh:crates/podssh-ws/tests/hostname_verification.rs:55`. No file uses
`UdpSocket`, `UnixListener` or `socket2`. The model of a sweep with a floor
that skips comments and test modules is
`PodUtils/podssh:crates/podssh-relay/tests/default_relay.rs:25-63`.

## Approach

1. A table, each row with a pattern, the rule that it protects ("no listener
   unless the user asks for it and a probe allows it"), and the files
   allowed: `TcpListener`, `UnixListener`, `UdpSocket`, `bind(` (with
   `libc::bind`), `listen(` and `socket2`. Allowed today: `bind(` in
   `crates/podssh-cli/src/doctor/unix.rs` only, and each pattern in the
   `tests/` directory of a crate (servers on 127.0.0.1 for tests). `listen(`
   is allowed in no source file today.
2. The scan reads each `.rs` file under `crates/` and skips comment lines
   (`crates/podssh-cli/src/doctor/mod.rs` line 15 at `48a8744` names `bind()` in a comment). A
   floor comes first: the scan fails when it read fewer than 100 files (T-223).
3. A plant at each run: the same scan over a temporary tree with one
   `TcpListener::bind` in the `src/` of a library crate must report it, or the
   check fails as vacuous. The control: the real tree passes, with exactly the
   allowed hits.
4. Each listener that the ruling on Q1 allows joins the allow-list in the
   commit that adds it (T-038, T-039, T-124, T-186, T-034). Its row names the
   flag that asks for it and the probe that allows it. No such file exists
   yet. The scan reads no outbound call, so T-220 needs no row.
5. docs/development.md, "Checks": the scan and its table. A rule that still
   says "never a listener" (in docs/architecture.md, docs/target-environment.md
   or AGENTS.md) changes to the rule as ruled, in the same commit.

## Decision

Recommendation: a fifth check in `scripts/check-repo.py`, as #33 proposes. It
runs before any build, on the host and in the first step of CI, beside the
floors of T-223. A Rust test beside
`PodUtils/podssh:crates/podssh-relay/tests/default_relay.rs` lost: it runs only after a build,
and its sweep and its floor are easy to repeat in Python.

## Prove

```sh
python scripts/check-repo.py     # the floor, the plant found, the real tree with the allowed hits only
```

It exits 0 and prints the count of files read and the allowed hits. Planted
defect: add `let _l = std::net::TcpListener::bind("127.0.0.1:0");` to a file
under `crates/podssh-ws/src/`; the check must exit 1 and name the file and the
rule.

## Correction

2026-10-09: the measurement is older than the reverse road. Measured again
with `git grep` over the Rust files under `crates/` (265): outside a crate's
`tests/`, only `bind(` in `crates/podssh-cli/src/doctor/unix.rs` (twice);
in `tests/`, six files hold a server on the loopback (`podssh-ws`: `dial.rs`,
`hostname_verification.rs`, `caller_tls.rs`, `plain_loopback.rs`;
`podssh-relay`: `blocking_plain.rs` and `stand_in/mod.rs`). No file uses
`UnixListener`, `UdpSocket`, `listen(` or `socket2`. `scripts/check-repo.py`
had five checks before this one.

## Done

2026-10-09, in the commit "The repository check finds a listener outside its
allowance".

- `scripts/check-repo.py`, check 6: the table of patterns with the files that
  each may stand in outside `tests/`, the rule it protects, the floor of 100
  files, and a plant at each run (one `TcpListener::bind` in
  `crates/podssh-ws/src` of a temporary tree must be found). It prints the
  files read and the uses within the allowance.
- The documents already state the rule as ruled (`docs/architecture.md:301-318`,
  `docs/target-environment.md:99-103`, `AGENTS.md`, section 5): nothing to
  change there. `docs/development.md`, "Checks": the scan.
- Prove: `python scripts/check-repo.py`: exit 0, "265 Rust files read; 32
  uses of a listener's pattern within the allowance". Plant, restored:
  `std::net::TcpListener::bind("127.0.0.1:0")` appended to
  `crates/podssh-ws/src/lib.rs`: exit 1, and the check named the file, the
  line, each pattern (`TcpListener`, `bind(`) and the rule.

# T-244: Code comments break `AGENTS.md` rule 6, and some name files and facts that are wrong

**Source:** the reports of the writers of the record (2026-10-08), measured
again here; rule 6 of AGENTS.md, section 5.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Rule 6 forbids stop-sign markers, session history and line numbers of
documents in the code. The code has thousands of each kind. Some comments
also name files that do not exist, or state wrong facts, and a reader who
trusts them acts on a wrong fact.

## Premise

Measured with Python over the tracked files outside `vendor/`:

- The stop-sign marker (U+26D4) is on 3608 lines of 130 of the 227 Rust files
  (4694 times). It is also in `Cargo.toml` (13), three crate manifests,
  `crates/podssh-probe/facts/relay-facts.toml` (11), the comment lines of
  `crates/podssh-core/tests/fixtures/grammar.txt` (8), `scripts/dev.sh` (34),
  `scripts/ts-derp-prove.sh` (4), `scripts/check-scripts.py` (7),
  `scripts/check-relay-spec.py` (2) and `.gitattributes` (6). Other markers:
  U+26A0 (7, in podssh-transport), U+2B50 (3, in podssh-terminal), U+1F6D8
  (`scripts/dev-wsl.sh:130-139`).
- 340 markers are in string literals: 326 in tests, 14 in `src`, one of them
  in a message for users (crates/podssh-transport/src/backpressure/mod.rs line 157 at `e8bbd4d`).
- 266 lines in 42 code files hold a line number of a document; 188 lines in
  63 files name a work item of an earlier session (E02, E16).

Read, names of files that do not exist, at `f32334c`: docs/spec/06-cli.md
(`crates/podssh-cli/src/flags.rs` lines 3, 12 and 404-406, and four more
files); docs/TODO/cli/surface.md (`crates/podssh-cli/src/flags.rs` line 103,
`crates/podssh-cli/src/suggest.rs` line 9); docs/TODO/protocol/ssh-core.md
(`PodUtils/podssh:crates/podssh-terminal/src/window.rs` lines 42-44); docs/spec/01-relay-protocol.md
(`crates/podssh-core/src/irc/limits.rs` line 8,
`crates/podssh-probe/facts/relay-facts.toml` lines 3-5); a root RULES.md with lines
138-142 (crates/podssh-transport/src/lib.rs line 4 at `e8bbd4d`); check-todo.py
(`scripts/check-scripts.py` lines 12 and 25). The link to `SCP_FLAGS`
(`crates/podssh-cli/src/flags.rs` line 110) names a constant that does not exist.

Read, wrong facts:

- crates/podssh-transport/src/error.rs lines 18-25 at `e8bbd4d` and lines 38-78 cite rows of the
  relay's document by line, each 35 lower than the row in the pinned copy
  (line 135 there is line 170 of
  `crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt`).
- crates/podssh-transport/src/backpressure/mod.rs lines 4-22 at `e8bbd4d` gives the reverse
  path's backpressure (1011, 1 MiB, the frame dropped: line 185 of that copy)
  as the forward path's. For the forward path, `docs/relay.md:825-837` says
  1013 at 2 MiB, with no frame dropped. The comment on the SSH window said
  the same as `backpressure/mod.rs` (`crates/podssh-ssh/src/run.rs` lines
  25-28 at `80f20bf`); T-024 corrected it.
- The comment "THE BUILD RULE" in `Cargo.toml` lists the no-C crates without
  `podssh-relay`; `crates/podssh-cli/Cargo.toml` line 3 at `f32334c` names a `--doctor` flag.

## Approach

1. Remove the four markers, each with its space, from the code, the
   manifests, the scripts, `.gitattributes` and the IRC fixture's comments.
   Remove no word and no line, so each comment keeps its meaning and each
   file its length (rule 5). Change the test messages with the code.
2. Replace each line number of a document with its section's name or the
   fact, and each name of an earlier work item with what it means.
3. Replace each missing file with the document that holds the fact now
   (`docs/cli.md`, `docs/relay.md`, `docs/terminal.md`, `TODO/RULES.md`).
   `SCP_FLAGS` becomes plain text until `scp` has flags (T-139).
4. Correct the wrong facts: the forward path's backpressure (with T-201),
   `podssh-relay` in the list of `Cargo.toml`, `doctor` as a command.
5. A check in `scripts/check-repo.py` refuses, in each code file (`.rs`,
   `.toml`, `.sh`, `.py`, `.gitattributes`, fixture comments), the four
   markers, a line number of a document (`NAME.md:N`), and a path under
   docs/spec/ or docs/TODO/. A floor first (100 code files, as in T-223), and
   a plant at each run. Documents stay out: `AGENTS.md` names the marker.
6. Work crate by crate; each commit passes the gate.

Pitfalls: `crates/podssh-core/tests/fixtures/grammar.txt` keeps its CRLF
bytes (git stores it with `-text`); edit it as bytes. Change the line endings
of no file.

## Prove

```sh
python scripts/check-repo.py      # the new check: the floor, the plant found, no marker in code
RUSTDOCFLAGS='-D rustdoc::broken_intra_doc_links' cargo doc --no-deps --locked
sh scripts/dev.sh check           # the gate, with the changed messages
```

Each command exits 0; the second shows no link to a missing item. Planted
defect: put one U+26D4 into a comment of `crates/podssh-ws/src/frame.rs`;
`check-repo.py` must exit 1 and name the file and the line.

## Correction

2026-10-09, measured again after T-082 removed `podssh-transport`: 3,301
markers on 2,727 lines of 117 code files; 47 lines with a line number of a
document, 147 with the name of an earlier work item, and 18 with a path under
docs/spec/ or docs/TODO/, 201 lines in all, 132 of them in `podssh-cli`. The
U+26A0 markers went with `podssh-transport`. The tests of the record's
checker (`crates/podssh-todo`) hold Markdown locations such as
"TODO/INDEX.md:3" as data: the check of step 5 leaves that crate out.

"THE BUILD RULE" of `Cargo.toml` names `podssh-relay` already. Three
declarations of `[workspace.dependencies]`, `chacha20`, `cipher` and
`poly1305`, served the SSH client that was written by hand before russh, and
no crate uses them: they went with their comment, which named a file that is
gone.

## Done

2026-10-09, in the commits "The code carries no stop-sign markers" (step 1)
and "Code comments name what they mean, and a check keeps the rule"
(steps 2 to 5).

- Step 1: the 3,301 markers, as the state above says.
- Steps 2 and 3: 291 lines of 59 files. In `podssh-cli`, 207 lines: 200
  drafted by a helper that read the code and the documents, each draft checked
  against the current line and each cited section and quote against the
  document, and 7 more here; 84 lines of the other crates and the scripts were
  written here. A line number of a document became its section (`docs/cli.md`,
  "Exit codes"; `docs/architecture.md`, "Design rules"; `docs/development.md`,
  "Rules for tests"; `docs/decisions.md`, "Product"), or the fact; each name
  of an earlier work item became what it meant (the exit codes, the relay's
  facts, the TLS connector, the manual, the `--timeout` gate, IRC,
  Tailscale...); each missing file became the document that holds the fact
  now. No line of a comment was added or removed.
- Step 4: the forward path's backpressure went with `podssh-transport`
  (T-082); `podssh-cli`'s description names the command `doctor`, and the
  comments that named `--doctor` and `doctor --exit-codes`, neither of which
  exists, name `Fault::name` and the table; `SCP_FLAGS` is plain text; the
  three unused declarations of `Cargo.toml` are gone. The review found more:
  the remedies of two prompts named `--accept-new` and `--relay`, which are
  not flags of podssh (now `-o StrictHostKeyChecking=accept-new`, and
  `--relay-host` or `PODSSH_RELAY`); `podssh ts HOST` said that the SSH
  client is not built (it is; an SSH session over the tailnet is not); and
  the Prove's `cargo doc` found eight intra-doc links to items that do not
  exist or are ambiguous, in `podssh-core`, `podssh-relay`, `podssh-ssh` and
  `podssh-terminal`, two of them stating wrong facts (`Replies::Unknown`,
  `PayloadPlan::due`).
- Step 5: `scripts/check-repo.py`, check 7: no code file holds a marker, a
  line number of a document, or a path under docs/spec/ or docs/TODO/; the
  record's checker, one test of `podssh-probe` and `check-repo.py` itself may
  name the last two. 334 code files read (floor 100); three planted lines,
  one of each kind, must be found at each run.
- `docs/development.md`: the check. `docs/STATUS.md`: the repository checks.
- Prove: `python scripts/check-repo.py`: exit 0, "334 code files read; 3
  planted lines found". Plant, removed: one U+26D4 in a comment of
  `crates/podssh-ws/src/frame.rs`: exit 1, naming the file and the line.
  `RUSTDOCFLAGS='-D rustdoc::broken_intra_doc_links' cargo doc --no-deps
  --locked`: no broken link. `sh scripts/dev.sh check`: green in 18 min, each
  of the nine steps, interop 103 of 103. `cargo test --no-fail-fast`: 823
  passed before the remap of the record.

# T-245: The box refuses each bind, but sandbox A allows an AF_UNIX bind

**Source:** the report of the writer of `TODO/pipe.md` (2026-10-08); the
measurement of sandbox A (T-001); the operator's ruling on Q1
(`docs/decisions.md`).
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The box like the target sandbox refuses each bind, of each family. Sandbox A,
where podssh was measured, refuses a bind of AF_INET and allows one of
AF_UNIX. The ruling on Q1 lets podssh listen when a probe allows the bind, so
the box must show both cases: a probe that allows the bind, and one that
refuses it. Today it shows only the second.

## Premise

Read:

- `scripts/box/seccomp.json:11-18`: `bind` fails with EACCES for each socket,
  whatever its family.
- `docs/STATUS.md:538`: in sandbox A, `bind` is refused for AF_INET and
  allowed for AF_UNIX. In the KTM report (read there), `doctor` printed
  `Permission denied (os error 13)` for AF_INET, and "bound" for an AF_UNIX
  path and for the abstract namespace.
- `docs/target-environment.md:25`: for listening, "The probe did not measure
  it".
- `scripts/box/probe.sh:109-118` checks an AF_INET listen only, and expects the
  refusal. `doctor` probes both families
  (`crates/podssh-cli/src/doctor/host.rs:48-49`).
- A seccomp filter compares the arguments of a call as numbers. It cannot read
  the address that `bind` gets through a pointer, so it cannot refuse AF_INET
  and allow AF_UNIX.

## Approach

1. Two profiles of the box. `sandbox-a`, the new default: an AF_INET bind
   fails with EACCES; an AF_UNIX bind (a path, and the abstract namespace)
   succeeds. `strict`, the box of today: each bind fails.
2. For `sandbox-a`: drop the `bind` rule from that profile's seccomp file, and
   refuse a TCP bind with Landlock (its TCP bind right, Linux 6.7 or later; to
   confirm), set by a small helper of the box before podssh starts. The helper
   belongs to the box, not to podssh. UDP stays refused at `socket`, as now.
3. Probe the host kernel for the Landlock version first. When it is too old,
   stop with a message: no silent fall back to `strict`.
4. `scripts/box/probe.sh`: one more property, an AF_UNIX bind (a path and the
   abstract namespace), bound in `sandbox-a` and refused in `strict`. The
   AF_INET check stays.
5. `scripts/test_in_box.sh` takes the profile (default `sandbox-a`). Both
   profiles run `scripts/sandbox-check.sh`, and the two bind lines of
   `doctor` must match the profile.
6. The entries that listen after a probe (T-038, T-039, T-124, T-186, T-034)
   test both profiles: the listener works in one, and the refusal is clear in
   the other. T-213 runs both profiles in CI.
7. `docs/target-environment.md` (the row "Listening") and the box section of
   `docs/development.md` state the measured facts and the two profiles.

Pitfall: do not set the Landlock scope for abstract sockets; sandbox A allows
them.

## Decision

Recommendation: Landlock for the AF_INET refusal. It refuses a TCP bind with
EACCES, as sandbox A does, and leaves AF_UNIX alone. A seccomp filter with a
supervisor that reads the address (user notification) lost: it needs a
process outside the box. A box with no bind rule lost: it allows the AF_INET
bind that sandbox A refuses.

## Prove

```sh
sh scripts/test_in_box.sh --profile sandbox-a path/to/podssh   # AF_UNIX bound, AF_INET refused
sh scripts/test_in_box.sh --profile strict path/to/podssh      # each bind refused
```

Each run exits 0, and the probe prints `match` for both bind properties of
its profile. Planted defect: run `sandbox-a` with the Landlock rule removed;
the probe must report `DIFFERS` for the AF_INET bind, and exit 1.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. The box takes its settings as variables (`BOX_RUN`, `BOX_SECCOMP`), not flags: the profile is
`BOX_PROFILE=sandbox-a|strict`, not `--profile`. The box's image has no Python and busybox's `nc` binds no AF_UNIX
socket, so the helper is a small C program built static in a stage of the image (`scripts/box/bindjail.c`), and
it also makes the probe's AF_UNIX bind (`bindjail try unix PATH`, `try abstract NAME`). Approach item 6 (the
entries that listen after a probe, in both profiles) is what `scripts/sandbox-check.sh` already records either
way; item 5's two runs are below, and `box.yml` gains the run `strict` (T-213 runs the box in CI).

## Done

2026-11-13.

- `scripts/box/bindjail.c`: `run CMD...` refuses each TCP bind by Landlock (`LANDLOCK_ACCESS_NET_BIND_TCP`, no rule
  added) and execs CMD; below ABI 4 it stops with 69, no fall back. Built here with `cc -static`: on this host
  (Landlock ABI 7) a TCP bind under it gave "Permission denied" and both AF_UNIX binds "bound"; busybox `nc -l`
  under it, "Permission denied".
- `scripts/test_in_box.sh`: `BOX_PROFILE`, `sandbox-a` by default (`scripts/box/seccomp-sandbox-a.json`, no rule of
  `bind`, and the box's commands under `bindjail run`) or `strict` (`seccomp.json`); `BOX_SECCOMP=nolisten` as
  before. `scripts/box/probe.sh`: the properties "bind AF_UNIX unix" and "bind AF_UNIX abstract".
- `sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh` (sandbox-a): exit 0; the probe
  `match` on each property, `bind` refused with Permission denied and both AF_UNIX binds bound; doctor's lines
  "listen AF_INET ... refused: Permission denied (os error 13)" and "listen AF_UNIX ... bound, listened and
  closed"; `pipe unix-listen:`, a session's socket, the agent and `-M` listened; `-L` refused with -W named;
  sandbox-check 14 ok, 0 FAIL. (A first run had one FAIL, doctor's check of the public Piping Server
  `piping.onrender.com`, no answer within 10 s; the next two runs reached it.)
- `BOX_PROFILE=strict`: exit 0; each bind refused, both AF_UNIX properties "refused: Permission denied (strict)";
  each listener refused with 77 or 255 and its reason; sandbox-check 14 ok, 0 FAIL.
- Plant `t245-landlock-dropped` (group `host-box`), sandbox-a with no Landlock rule, run by hand: the probe printed
  `DIFFERS bind box: punt!; sandbox: refused` and the box stopped, exit 1.
- `docs/development.md` (the box's properties) and `docs/target-environment.md` (the row "Listening") say the two
  profiles and the measured facts.

# T-246: `scripts/dev.sh` excludes each file named `agents.md` from the container copy, with no reason given

**Source:** a finding of the writer of `TODO/robustness.md` (2026-10-08),
while reading `scripts/dev.sh`.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`sh scripts/dev.sh check` copies the tree into a container without the files
named `agents.md`, and no comment says why. On Windows, where file names have
no case, the pattern can also match the root `AGENTS.md`. Then the gate in the
container reads another tree than CI does: a citation of `AGENTS.md` in
`TODO/` fails only there, and the ids that `AGENTS.md` names go unchecked
there.

## Premise

Read:

- `scripts/dev.sh` line 115 at `188f327` puts `agents.md` in `EXCLUDES`. The comments above it
  (lines 66-98) give a reason for each other pattern, not for this one. The
  line is in the first public commit, `9a03102`.
- `.gitignore` (lines 16-18) keeps a root `/agents.md` out of git, as "a
  lowercase duplicate of AGENTS.md created by the filesystem".
- The record's checker reads `AGENTS.md` for ids, and drops a missing file
  with no word (`PodUtils/podssh:crates/podssh-todo/src/refs.rs:43-48`). It accepts
  `AGENTS.md` as a cited root file (line 20). The gate runs the checker in the
  container (`scripts/gate.sh:291-298`). 22 lines of `TODO/` cite `AGENTS.md`.
- The area file that was TODO/agents.md is `TODO/machine.md` now.

Not known: whether `wsl-toolkit run --exclude` matches a pattern at any depth,
and with or without case.

## Approach

1. Measure: `sh scripts/dev.sh run -- 'ls -la /work/AGENTS.md /work/TODO'`.
   Plant a file docs/agents.md for one run, and see whether it reaches
   `/work`. Read the rules of `--exclude` in the help of `wsl-toolkit run`.
2. Remove `agents.md` from `EXCLUDES`: git already keeps a lowercase copy out,
   and the container must see the tree that CI sees.
3. If a pattern must stay, anchor it to the root, and give the reason in the
   comment above it.
4. In `scripts/gate.sh`, before the record's checker runs: fail when
   `/work/AGENTS.md` is missing, so a missing root file fails loudly.
5. `docs/development.md` lines 192-193 at `188f327` list what the containers do not get; name
   each excluded pattern there.

## Prove

```sh
sh scripts/dev.sh run -- 'test -f /work/AGENTS.md && test -f /work/TODO/machine.md'
sh scripts/dev.sh check     # the record's checker passes in the container too
```

Both exit 0. Planted defect: add `AGENTS.md` to `EXCLUDES`; the new step of
the gate must fail before the record's checker runs.

## Correction

2026-10-09, measured with `sh scripts/dev.sh run`: the pattern did not take
the root `AGENTS.md`, which reached `/work` (13,848 bytes); it matches a file
named `agents.md` in lower case at any depth, as a planted docs/agents.md
did not reach `/work`. So the gate read the same `AGENTS.md` as CI; the
pattern could only hide a lower-case `agents.md`, which this file system
cannot hold beside `AGENTS.md`, and which git ignores at the root.

## Done

2026-10-09, in the commit "The container gets the tree that CI gets, and the
gate needs AGENTS.md".

- `scripts/dev.sh`: `agents.md` is no longer in `EXCLUDES`.
- `scripts/gate.sh`: the step "the tree has AGENTS.md" (`test -f
  AGENTS.md`) before the record's checker.
- `docs/development.md`: each excluded pattern, with its reason.
- Prove: `sh scripts/dev.sh run -- 'cd /work && test -f AGENTS.md && test -f
  TODO/machine.md'`: exit 0. `sh scripts/dev.sh check` on this tree: each step
  exited 0 but the one of clippy, which the image's clippy 1.99 failed on a
  loop over one element in a test of `podssh-probe` (repaired in the commit
  "clippy 1.99 of the build image gives no warning"); the new step "the tree
  has AGENTS.md" exited 0, before the record's checker; interop 103 of 103.
  Plant, restored: `AGENTS.md` added to `EXCLUDES`: the same test in the
  container exited 1, as the gate's new step would.

# T-247: `podssh-cli` declares dependencies that it does not use

**Source:** the reports of the writers of the record (2026-10-08), measured
again here.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The binary crate declares four library crates that its code does not use, or
uses in an example only. Each one is built with the binary, enters each check
of the dependency graph (T-216, T-217), and tells a reader that `podssh` uses
it. Nothing stops the list from growing.

## Premise

Measured with grep over the `src`, `tests` and `examples` of `podssh-cli`:

- `podssh-terminal` (`crates/podssh-cli/Cargo.toml` line 33 at `cc386ce`) and `podssh-probe`
  (line 31): no use at all.
- `podssh-core` (line 30) and `podssh-transport` (line 34): used only by the
  example `crates/podssh-cli/examples/live_irc.rs` and its module
  `crates/podssh-cli/examples/live_irc/support.rs`.
- The crate has no build script, and no check in the repository looks for
  unused dependencies.

Read: `libc` (line 44) is used only in code under `cfg(unix)`
(`crates/podssh-cli/src/ssh/tokens.rs:235`, `crates/podssh-cli/src/ssh/tokens.rs:252`,
`crates/podssh-cli/src/ssh/resolve.rs:127`,
the module of `crates/podssh-cli/src/doctor/unix.rs`). T-060 decides whether a
command uses `podssh-probe`.

## Approach

1. Remove `podssh-terminal` and `podssh-probe` from the dependencies. The
   commit that uses one again (M5, T-060) adds it back.
2. Move `podssh-core` and `podssh-transport` to the dev-dependencies: an
   example can use a dev-dependency, and the binary does not declare them.
3. Move `libc` to the dependencies for Unix only, as
   `crates/podssh-relay/Cargo.toml:297` does; else the lint of step 4 fails on
   Windows.
4. The check: `#![cfg_attr(not(test), deny(unused_crate_dependencies))]` in
   `crates/podssh-cli/src/lib.rs`. rustc then refuses a dependency that the
   library does not use, in each build, with no new tool.
5. Update `Cargo.lock` in the same commit; the gate builds with `--locked`.

## Decision

Recommendation: the lint of rustc. It runs in each build and each test run,
on Linux and Windows, and the gate already builds this crate. cargo-machete
lost: it is one more tool, and it reads text, so it can miss a use through a
macro. cargo-udeps lost: it needs nightly Rust.

## Prove

```sh
cargo build --locked -p podssh-cli              # the lint passes: each dependency is used
cargo build --locked -p podssh-cli --examples   # the example builds from the dev-dependencies
cargo tree -p podssh-cli -e normal --depth 1    # none of the four crates is a normal dependency
```

Each command exits 0, also on Windows. Planted defect: add `podssh-terminal`
back to the dependencies; the first build must fail with
`unused_crate_dependencies`.

## Correction

2026-10-09: `podssh-transport` went with T-082, and the IRC example uses
`podssh-core`, `podssh-relay` and `podssh-ws`. Measured again over `src`:
`podssh-probe`, `podssh-terminal` and `serde` have no use (`serde_json` needs
no `serde` beside it), `podssh-core` serves the example only, and `libc`
serves code for Unix only, also in `crates/podssh-cli/tests/keygen.rs`,
under `cfg(unix)`.

## Done

2026-10-09, in the commit "podssh-cli declares only the dependencies that it
uses".

- `crates/podssh-cli/Cargo.toml`: `podssh-probe`, `podssh-terminal` and
  `serde` removed; `podssh-core` a dev-dependency (the example); `libc` a
  dependency for Unix only. `Cargo.lock`: three lines fewer.
- `crates/podssh-cli/src/lib.rs`: `#![cfg_attr(not(test),
  deny(unused_crate_dependencies))]`.
- Prove: `cargo build --locked -p podssh-cli`: exit 0. `cargo build --locked
  -p podssh-cli --examples`: exit 0. `cargo tree -p podssh-cli -e normal
  --depth 1`: none of the removed crates. `cargo test --no-fail-fast`: 814
  passed, 0 failed. `cargo clippy --all-targets -p podssh-cli -- -D
  warnings`: exit 0. Plant, restored: `podssh-terminal` added back: the build
  failed (exit 101) with "extern crate `podssh_terminal` is unused in crate
  `podssh_cli`". Windows is this machine; the Windows job of CI builds it too.

# T-249: A cited line that moved still exists, so the checker does not see a stale citation

**Source:** the session of 2026-10-08 that wrote this record (T-204). One
pass of edits to ten documents moved 255 citations of `TODO/`, and 12
citations of `docs/ROADMAP.md` were already one or two lines off, with no
failure.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

An entry cites a document or a source file at a line. When a line is added
above the cited line, the citation names another line, and
`cargo todo check` still passes. A reader then reads the wrong lines, and
starts the work from a false premise.

## Premise

- Read: `citations` (`PodUtils/podssh:crates/podssh-todo/src/refs.rs:94-137`) tests that the
  path exists with its exact case, and that the last line is not past the end
  of the file. It does not test what the line says.
- Measured on 2026-10-08: a script outside the repository moved the
  citations of `TODO/` after edits to ten documents, by a line diff of each
  document. It moved 255 citations, and listed the ones inside a changed
  block for review. Before that pass, 12 citations of the roadmap were stale
  from an earlier insertion; only a reading of each cited line found them.

## Approach

1. `cargo todo remap FILE...`: compare each file with its version in `HEAD`
   (`git show HEAD:FILE`), make a line diff with no new dependency, and move
   each `FILE:N` and `FILE:N-M` in `TODO/` by it. List a citation inside a
   changed block for review, and do not move it. Say so when `git` is
   missing; `check` does not need `git`.
2. A quote check in `check`: when an entry quotes the cited line in the same
   sentence (`` `FILE:N` says "TEXT" ``), the text must occur in the cited
   lines. Writers quote the lines that a claim depends on.
3. `TODO/RULES.md`: after an edit of a document or a file that entries cite,
   run `cargo todo remap` on it in the same change.
4. Plants for both in `crates/podssh-todo/tests/`, as for each other check.

## Decision

Recommendation: the remap writer and the quote check. The remap removes the
work by hand that left the 12 citations stale; the quote check guards the
claims that matter. A hash of each cited line, written into the entry, lost:
it makes the entries hard to read and to write.

The session that built it (2026-10-08) made these calls:

- **When.** Done after T-005 and before the other entries of M3: the work
  order puts the `none` entries between milestone entries, and each later
  change needs its citations moved. T-005 alone moved 69 by hand, and a
  second edit after a first remap moved some of them twice.
- **A second run is safe.** A line of a document is rebuilt from the same
  line in `HEAD` (the same text with the numbers of each citation set aside,
  also of the files that the run does not move), so a run after a second
  edit starts from `HEAD`'s numbers, not from the numbers of the first run. Moving from the numbers in the working tree lost: it moves a citation
  again on each run. A citation that cannot move keeps the numbers that it
  has now, so a citation that a person moved by hand stays.
- **All documents, and the bare `:N`.** The remap moves citations in `docs/`
  and the root documents too, and a bare `:N` that follows a citation of the
  file in its paragraph (the record writes `` `FILE:12` and `:40` ``). Only
  `TODO/`, as the Approach says, lost: a stale citation in `docs/` misleads
  as much.
- **A line diff of its own** (`PodUtils/podssh:crates/podssh-todo/src/diff.rs`): the longest
  common subsequence after the common head and tail, with no dependency.

## Prove

```sh
cargo test -p podssh-todo --test remap   # a line added above a cited line moves the citation; a change inside a cited range is listed
cargo test -p podssh-todo --test plants  # a quote that the cited line does not hold is found
cargo todo remap docs/ROADMAP.md         # on a clean tree: nothing moves
```

Planted defects: add a line above a cited line and skip the remap, then
change a quoted line; each test that guards it fails.

## Correction

The test targets `remap`, `plants` of `podssh-todo` moved to `pod-todo` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-todo` there runs them.

## Done

2026-10-08, in the commit "podssh-todo: remap moves the citations of an
edited file; a quote must hold". Measured on Windows:

- `cargo test -p podssh-todo`: 60 passed: 11 unit tests (4 of the line
  diff), 32 plant tests (the control and 31 plants, among them a quote that
  its line does not hold, and a quote over two lines), 9 tests of the
  remap, 7 tests of the writer, and the test of this record.
  `cargo clippy -p podssh-todo --all-targets -- -D warnings`: no warning.
- Planted: a remap that never moves fails 7 of the 9 remap tests (the two
  that pass expect no move); a quote check that never fires fails both quote
  tests; a key that sets aside only the numbers of the moved file fails the
  test of a line that cites two files.
- On the real edits of `d272ebb`, in a worktree at its parent with only the
  edited files taken from it, one run of `cargo todo remap` with the six
  files moved 67 citations and listed 11 for review. The result is the same
  as the citations of `d272ebb` except for those 11, where `d272ebb` has the
  moves made by hand. (One run moves each file of a line at once, so this
  measurement does not depend on the key of the two-file test.)
- `cargo todo remap docs/ROADMAP.md`: "moved 0 citations; 0 to review".
- `TODO/RULES.md`, `AGENTS.md` (rule 11) and `docs/development.md` name the
  command.
- 2026-10-08, later, found while T-007 used it: 54 citations were listed for
  review, most of them long ranges with one changed line inside, and their
  numbers were left stale. Now a range moves by its ends, and is listed for
  review when a line inside it changed; only a changed single line or end
  stays where it was. Also, the common tail of a diff took the closing `}`
  of a cited test for the `}` of tests added after it; each unchanged line
  now takes the earliest place that the same text allows. Each repair has a
  test that fails on the old code (`cargo test -p podssh-todo`: 12 unit
  tests, 10 remap tests).

# T-254: `cargo todo check` passes when a cited file was edited and `remap` was not run

**Source:** the session of 2026-10-09 (T-063). 45 citations of `docs/STATUS.md` named the wrong
rows, one or two lines off, with no failure.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

T-249 gave the record `cargo todo remap`, which moves the citations of an edited file. It runs
only when the writer remembers it. When it is forgotten, each citation of the file still names a
line that exists, so `cargo todo check` passes, and the citations name other lines from then on.

## Premise

Measured on 2026-10-09: rows were inserted into `docs/STATUS.md` by earlier changes (the command
table, then a row of the doctor) without a remap of that file. 45 citations of it named a
neighbouring row: the entries of IRC named the row of `podssh-cli` instead of `podssh-core`, and
those of Tailscale the row of `podssh-core`. Each one was found by tracing its line through the
history of its file to the row that it named when it was written. The check of a cited line
(`PodUtils/podssh:crates/podssh-todo/src/refs.rs`) tests that the line exists; a quote is checked only where an
entry quotes.

## Approach

1. `cargo todo check` asks git for the files that differ from `HEAD` (`git diff --name-only
   HEAD`), runs `remap` on them without writing, and reports each citation that would still move,
   with the command that moves it.
2. A citation that `remap` lists for review is not a failure: only a person can decide it, and
   `remap` lists it already.
3. With no git, no repository or no `HEAD`, the check is skipped, and the rest of `check` needs no
   git, as before.
4. A test with the texts of `HEAD` given, as the tests of `remap` do; a plant on this repository.
5. Refuse a range that ends before it starts, and a line 0: the repair of this entry once left
   `155-154`, which the check of a cited line passed.

## Decision

2026-10-09: `check` uses git when it can, which T-249 kept out of `check`. A check that runs only
when a writer remembers to run it is the defect itself, and `check` is what the procedure runs
before each commit. Lost: a hook before each commit, which a fresh clone does not install; a
second command, which is as easy to forget as `remap`. In CI the committed tree equals `HEAD`, so
the check finds nothing there; it guards the change before its commit.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-todo --test remap -- an_edit_with_no_remap_is_found_by_the_check
cargo test -p podssh-todo
cargo clippy -p podssh-todo --all-targets -- -D warnings
```

Plant on this repository: one line added at the top of a cited file, with no remap; `cargo todo
check` must exit 1 and name each citation of it, and exit 0 again when the file is restored.

## Correction

The test targets `remap` of `podssh-todo` moved to `pod-todo` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-todo` there runs them.

## Done

2026-10-09, in the commit "cargo todo check finds a citation that a forgotten remap left".

- `PodUtils/podssh:crates/podssh-todo/src/remap.rs`: `changed_since_head` (the files that differ from `HEAD` and
  exist; `None` when git cannot say). `PodUtils/podssh:crates/podssh-todo/src/check.rs`: `check` passes them to
  `check_with`, which runs `remap` without writing and reports each citation that would move:
  "cites FILE N -> M, as FILE changed since HEAD: run `cargo todo remap FILE`".
- `PodUtils/podssh:crates/podssh-todo/src/refs.rs`: a citation whose range ends before it starts, or that names
  line 0 at `4e817d7`, is a problem; two plant tests.
- `TODO/RULES.md` (citations), `docs/development.md` (checks) and the rows of `podssh-todo` and of
  the work record in `docs/STATUS.md` say so.
- Prove: `cargo test -p podssh-todo --test remap -- an_edit_with_no_remap_is_found_by_the_check`:
  1 passed (three citations found with the command; none with no git; none after the remap).
  `cargo test -p podssh-todo`: 65 passed. `cargo clippy -p podssh-todo --all-targets -- -D
  warnings`: no warning. `cargo test --no-fail-fast`: 795 passed, 0 failed, 7 ignored.
- Plants: a range `4-2` and a line `0`, planted in the record of
  `PodUtils/podssh:crates/podssh-todo/tests/plants.rs`, are found.
  `// planted` added at the top of `crates/podssh-ws/src/names.rs` with no remap: `cargo
  todo check` exited 1 with 6 problems, one for each citation of the file, each naming `cargo todo
  remap crates/podssh-ws/src/names.rs`; restored, it exited 0. While this entry was written, the
  check found its own missing remap of `PodUtils/podssh:crates/podssh-todo/src/refs.rs`.

# T-258: Line numbers written as plain text in the record are not moved

**Source:** the format of the code in T-215 (2026-10-09): `cargo todo remap`
moved each citation in backticks, and none written as plain text.
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The record moves a citation `FILE:N` and a bare `:N` after one when FILE
changes (`TODO/RULES.md`, "Citations move with their documents"). A line
number written as plain text after a citation ("line 179", "lines 178 and
334") is neither moved nor checked, so it can name a line that holds other
code. Some of them are readings at a commit that the entry names, and are
right for that commit only.

## Premise

Measured on 2026-10-09 with a scan of `TODO/` and `docs/`: 42 numbers
written as plain text follow a citation of a Rust file that the format of
T-215 changed. `PodUtils/podssh:crates/podssh-todo/src/refs.rs` reads citations in backticks
only.

## Approach

1. A check in `cargo todo check`: a plain "line N" or "lines N-M" after a
   citation of a file of the tree, with no "at `COMMIT`" after it, is a
   problem that asks for the bare `:N` form, which `remap` moves and `check`
   reads.
2. Rewrite the 42 and any others that the check finds: a reading at a named
   commit becomes a history form ("lines N-M at `COMMIT`"); a reference to
   the current tree becomes a bare `:N`, its number read again at the line.
3. A plant: a plain "line 3" after a citation must be found.

## Prove

```sh
cargo test -p podssh-todo
cargo todo check
```

Both pass, and the plant is found.

## Correction

2026-10-09: over the whole of `TODO/`, the check finds 119 numbers in plain
text after a citation, not 42; the scan of the Premise read the Rust files
that T-215 changed only. And a bare `:N` was moved by `remap` but read by
no check: `citation` takes a span that starts with `:` for no citation. The
check reads it now, in the file that the last citation of its paragraph
names, as `remap` does.

## Done

2026-10-09, in the commit "The record's checker finds a line number in plain
text after a citation, and reads each bare :N".

- `PodUtils/podssh:crates/podssh-todo/src/numbers.rs`: in each paragraph of `TODO/`, a
  "line N" or "lines N-M" (also "lines 3 and 5") outside code spans and
  quotes, after a citation, with no "at `COMMIT`" after it and no reading at
  a named commit before it, is a problem that names the two forms. Each
  bare `:N` names a line of the file that the last citation of its
  paragraph names. Code spans are read as CommonMark reads them, so a span
  of two backticks that shows a citation cites nothing.
- The 119 numbers, rewritten by a script: each became the history form
  "at `COMMIT`" of the commit that wrote it (the first commit whose file
  holds its text: 92), or a bare `:N` at today's line (27), when its entry is
  not done, its paragraph cites that one file, and each of its lines is the
  same now as then. By hand: the four call sites of T-220, written as bare
  numbers, are bare citations now beside the lines that moved with them.
- `TODO/RULES.md`: the rule, with its two forms. `docs/development.md`,
  `docs/STATUS.md` and `TODO/PROGRESS.md`: the check, and the count of the
  checker's tests.
- Prove: `cargo test -p podssh-todo`: 71 passed (15 unit tests, 37 plant
  tests). `cargo todo check`: the record agrees; before the rewrite, 119
  problems, the same 119 as the script's own scan, less one that a quote
  over two lines holds. Plants: "line 5" after a citation is found; a colon
  and the number 9 after a citation of a file of 5 lines is found; "line 9 at
  `0123abc`" and a colon and the number 4 pass. A character of more than one byte before a number made the
  first version panic; a test holds it now. `cargo clippy --all-targets -p
  podssh-todo -- -D warnings`: no warning.

# T-259: One dropped connection fails a live TLS test, and with it the gate

**Source:** the gate's run of 2026-10-09 after the markers of T-244: the step
`libs` failed once, and passed when it ran again with no change.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The live tests of `PodUtils/podssh:crates/podssh-ws/tests/live_handshake.rs` run in the gate
and in CI, each with one TCP connection and one handshake to the relay. The
relay's side drops connections at random (T-255), so one drop fails the
test, the step `libs`, and the whole gate, for no defect of podssh.

## Premise

Measured on 2026-10-09: in `sh scripts/dev.sh check`, the test
`the_negotiated_parameters_are_ones_this_provider_implements` failed with
"tls handshake eof" (`PodUtils/podssh:crates/podssh-ws/tests/live_handshake.rs` line 172 at `e3ea638`); the
step `libs` alone, run again at once, passed. Each live test of the file
opens its own connection, with no second attempt
(`PodUtils/podssh:crates/podssh-ws/tests/live_handshake.rs:31`, `live_enabled`).

## Approach

1. One helper in the file connects and shakes hands: up to three attempts,
   each bounded, when an attempt ends in an I/O error before the handshake
   reached a verdict (EOF, reset, a time limit); each failed attempt is
   printed.
2. A verdict is never retried: a refused certificate, a wrong name, or a
   suite that the provider does not offer fails at once, as now. So the
   plants still fail the first time.
3. `docs/STATUS.md`: the live TLS tests, and their attempts.

## Prove

```sh
cargo test -p podssh-ws --test live_handshake
cargo test -p podssh-ws --test hostname_verification
```

Each passes. Planted defect: a helper that retries a refused certificate
must make the wrong-hostname plant pass on its third attempt; the test that
counts the attempts on a verdict must fail.

## Correction

The test targets `live_handshake`, `hostname_verification` of `podssh-ws` moved to `pod-tls` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-tls --all-features` there runs them, with their names.

## Done

2026-10-09, in the commit "A live TLS test tries a dropped connection again,
and never a verdict".

- `PodUtils/podssh:crates/podssh-ws/tests/live_handshake.rs`: `dial`, the one way that each
  live test connects: TCP and the handshake, each bounded, in up to three
  attempts (`with_attempts`), with a pause of 1 s; an attempt that ended in
  EOF, a reset, an abort, a refusal of the connection, a broken pipe or a
  time limit is printed and tried again; `InvalidData`, the form in which a
  refused certificate or name arrives, is a verdict and is returned at once.
- `only_an_attempt_that_broke_is_tried_again`, with no network: a verdict
  is tried once, and each kind of break three times.
- `docs/STATUS.md`: the row of `podssh-ws`.
- Prove: `cargo test -p podssh-ws --test live_handshake`: 6 passed (the five
  live tests against the relay, and the offline one). `cargo test -p
  podssh-ws --test hostname_verification`: 3 passed. Plant, restored:
  `InvalidData` made a break: the offline test failed ("InvalidData: 3
  attempts"). In the build image, the steps `lint` and `libs`: green.

# T-260: The open pull requests of Dependabot, #37 to #42

**Source:** the pull requests of Dependabot (T-205), open on 2026-10-09.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Six pull requests of Dependabot waited: none was applied or closed, so the
updates they carry went nowhere, and two of them would change the fork in
`vendor/tailscale-rs`, which follows its own patches.

## Premise

Read on 2026-10-09 with `gh pr list` and `gh pr diff`:

- #37: `actions/checkout` from 5 to 7, in each workflow (12 uses). The notes
  of v7 change the checkout of a fork's pull request for
  `pull_request_target` and `workflow_run`, which no workflow here uses.
- #38: the group of minor and patch updates: `libc` 0.2.190, `tokio`
  1.53.2, `zerocopy` 0.8.62, in `Cargo.lock` only. Each check of its CI
  passed, the steps of each declared minimum Rust too.
- #39 (`cipher` 0.5) and #42 (`chacha20` 0.10): declarations of
  `[workspace.dependencies]` that no crate used, which T-244 removed.
- #40 (`blake2` 0.11) and #41 (`itertools` 0.15): `vendor/tailscale-rs/Cargo.toml`.

## Approach

1. Apply #38 and #37 as the operator's own commit (`docs/development.md`,
   "Updates"), and run the tests and CI.
2. Close #39 and #42: what they update is gone. Close #40 and #41: the fork
   takes no update of Dependabot's. Each with a comment that says why.

## Decision

The fork's major updates are closed by hand, as they come. A rule in
`.github/dependabot.yml` that leaves `vendor/` out lost for now: whether
Dependabot honours one for cargo is not measured here, and a rule that
does nothing reads as a guard.

## Prove

```sh
cargo test --no-fail-fast --locked
gh pr list -R Azathothas/podssh --state open --author app/dependabot
```

The tests pass, CI passes on the push, and none of the six is open.

## Done

2026-10-09, in the commit "Dependabot's updates of the crates and of the
checkout action".

- `Cargo.lock`: #38, applied with `git cherry-pick --no-commit`.
- `PodUtils/podssh:.github/workflows/*.yml`: `actions/checkout@v7`, each of the 12 uses.
- Prove: `cargo test --no-fail-fast --locked`: 824 passed, 0 failed, 20
  ignored. The six pull requests are closed after the push, each with its
  reason; #37 and #38 name the commit that applied them.

# T-266: The vi check of the Windows console job fails at random

**Source:** CI, the run of `cce8dce` (2026-10-09): the job `windows` failed
one check of `scripts/interop-conpty-msys2.py`, with a change that touched
no code of the client.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The check "vi edits and saves a file" of `scripts/interop-conpty.py` failed
once in CI (13 of 14 checks), and passed in the runs before and after with
the same client. A check that fails at random hides a real failure.

## Premise

Read: the check sends `vi FILE`, waits a fixed 2 s, then types its text,
Escape and `:wq` (`scripts/interop-conpty.py:231-237` at `cce8dce`). The
failed run's screen shows the typed text on the line after the command, as a
shell's echo shows it, and no output of the `cat` and the marker after it:
vi was not ready when the keys came, on a runner where it started in more
than 2 s.

## Approach

Wait for vi's own screen, its status line of a new file (`[New]`, or `[New
File]` in an older vim), up to 30 s, before typing; and fail the check,
with the screen, when it never comes.

## Prove

```sh
python scripts/interop-conpty-msys2.py --install
```

CI's job `windows` passes the check at the push of the repair, and at the
pushes after it.

## Done

2026-10-10. `scripts/interop-conpty.py`: the check waits for vi's status
line of a new file, up to 30 s, before it types, and fails with the screen
when the line never comes. The script runs only on Windows, in CI's job
`windows` (`scripts/interop-conpty-msys2.py` installs MSYS2's sshd and vim
on the runner), so the Prove is CI's: the run of the repair's push, and of
the pushes after it, recorded in `docs/STATUS.md`.
- CI, the run of `de847e1` (37979652921): the job `windows`, 14 of 14, and
  its planted podssh fails the three restore checks and no other; the whole
  run passed.


# T-268: A pull that Docker Hub refuses fails a job of CI before its check

**Source:** CI, the runs of `a6ef7ba` and `b932993` (2026-10-09): the
workflow `secrets` failed before its scan, also when run again, as Docker
Hub refused the pull of the scanner: "toomanyrequests: You have reached
your unauthenticated pull rate limit".
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Each job of CI that runs an image pulls it from Docker Hub with no account:
the scanner of `secrets`, and the build image of each step of the gate, of
`plant` and of the release. Docker Hub limits such pulls for each address,
and a runner shares its address with others: past the limit, the job fails
before its check runs, and the run is red for a reason that is not in the
code. A run of the release can fail in the same way.

## Premise

Read: each image is pinned to a digest in its Dockerfile
(`images/trufflehog/Dockerfile:3`,
`images/build/Dockerfile:6`), and at `b932993` each workflow gave
the reference to `docker run`, which pulls from Docker Hub (now
`.github/workflows/secrets.yml:75`, `.github/workflows/secrets.yml:89`,
`.github/workflows/build.yml:121-125`, `.github/workflows/build.yml:155-158`
and `.github/workflows/release.yml:126-129`). Measured on 2026-10-09, each
manifest asked for by its digest: Google's mirror of Docker Hub
(`mirror.gcr.io`) serves both images, the GitHub registry serves the
scanner, and Amazon's gallery of the official images
(`public.ecr.aws/docker/library`) serves the build image (HTTP 200 each).

## Approach

1. `scripts/pull-image.sh REF`: pull REF from its registry; else the same
   digest from `mirror.gcr.io`; else from `public.ecr.aws/docker/library`
   (an official image) or `ghcr.io` (another); two rounds, 30 s apart, each
   pull within 15 minutes; print the reference that served it.
2. Each workflow pulls through it, and gives the printed reference to
   `docker run`.
3. `secrets` shows that the mirrors work before they are needed: the
   scanner's digest, asked of a registry that does not exist, must come from
   a mirror.

## Decision

A mirror is safe: a pull by digest checks the digest of the manifest and of
each layer, so another registry gives the same bytes or none. Lost: an
account for Docker Hub (a secret in CI, and one more account to keep);
copies of the images in this repository's registry (a second place that
names each image, and work at each new digest); retries alone (the limit
lasts longer than a job, and a retry meets it again).

## Prove

```sh
PULL_DRY=1 sh scripts/pull-image.sh "$(sed -n 's/^FROM //p' images/build/Dockerfile)"
shellcheck -s sh scripts/pull-image.sh
python scripts/check-repo.py
```

The dry run prints the three references in order. At the push of the
repair, `secrets` passes its check of the mirrors and its scan, and each job
of `build` pulls its image.

## Done

2026-10-10. `scripts/pull-image.sh` pulls a pinned image from its registry,
else the same digest from `mirror.gcr.io`, else from
`public.ecr.aws/docker/library` (an official image) or `ghcr.io`, and
prints the reference that served it. The steps of the gate, `plant`, the
builds of the release and `secrets` pull through it, and run that
reference; `secrets` asks a registry that does not exist for the scanner,
and a mirror must serve it.
- Native: the dry run of each pinned image prints its three references in
  order, a bare name goes to `docker.io/library`, and a reference with no
  digest exits 64; `shellcheck -s sh scripts/pull-image.sh` and
  `python scripts/check-repo.py` pass.
- CI: the run of the push of the repair, recorded in `docs/STATUS.md`.
- CI, the runs of `5557c62`: Docker Hub refused each pull again, and
  `mirror.gcr.io` served the same digests: the scanner in `secrets`
  (37992185086), whose check of the mirrors passed, and the build image in
  each of the 11 steps of the gate and in `plant` (37992184997). Each
  workflow passed.

# T-272: The tests leave their scratch directories in the temporary directory

**Source:** The operator, 2026-10-10: the system disk of the developer machine was nearly full.
Measured the same day: 5245 entries named `podssh-*` in its temporary directory, 633 MB in all,
the oldest of 2026-09-28.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Each run of the tests leaves directories in the temporary directory, and nothing removes them.
On a developer machine they fill the disk, run after run.

## Premise

Read on `c0cdd2b`: `file` (`crates/podssh-ssh/tests/known_hosts.rs:32-39`) makes
`podssh-kh-PID-NAME` and never removes it; `scratch` (`crates/podssh-relay/tests/cache.rs:17-23`)
removes its directory before a test, not after it; `scratch`
(`crates/podssh-cli/tests/pair_harness/mod.rs:26-33`) makes a new name for each test, and nothing
removes it. Measured on 2026-10-10 in the temporary directory of the developer machine: 1097
directories `podssh-kh-*`, 164 for each test of the token cache, about 104 for each test of the
pair harness; 5245 entries `podssh-*` in all.

## Approach

1. A scratch directory that removes itself when it is dropped, also when its test fails, as a
   panic unwinds through the drop: one small type for each harness, as `Home` of
   `crates/podssh-cli/tests/ssh_config_file.rs`.
2. Each test that makes a directory or a file under `std::env::temp_dir()`, in each crate, takes
   the type, or removes its path at its end where the path must outlive a helper.
3. A check that fails when a run of the tests leaves a new `podssh-*` entry in the temporary
   directory: a step that counts the entries before and after `cargo test`, in the gate.

## Decision

Decision (2026-10-10): each helper hands its directory to `cleanup::at_test_end`
(`tests/cleanup/mod.rs` of its crate), which keeps it in a list local to the thread; the list
is dropped when the test's thread ends, and removes each directory then. libtest runs each test
on a thread of its own and joins it, so the removal is done before the test counts as done,
also for a test that failed. Lost: the guard of the Approach, a value whose drop removes the
directory. It changes each place that hands the path on, and in `scratch("x").join("y")` the
guard is a temporary, dropped at the end of the statement: the directory would go before the
test used it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test --workspace --no-fail-fast
```

The entries `podssh-*` of the temporary directory: as many after the run as before it. Planted:
a scratch type that does not remove its directory; the check fails.

## Done

2026-10-10, in the commit that closes this entry. Measured first: after one run of the tests,
72 entries `podssh-*` in the temporary directory, from seven helpers: the files of
`crates/podssh-ssh/tests/known_hosts.rs`, the token cache (`crates/podssh-relay/tests/cache.rs`),
the keys, relays and tickets of podssh-iroh, `crates/podssh-cli/tests/iroh_cli.rs` and the pairs'
harness (`crates/podssh-cli/tests/pair_harness/mod.rs`). Each hands its directory to
`cleanup::at_test_end`. In the gate, `tests` runs each step's tests as `run` does, lists the
entries `podssh-*` of the temporary directory before and after, and fails with each entry that
the run left (`scripts/gate.sh`).

Native, Windows 11: `cargo test --workspace --no-fail-fast`, 1164 passed, 0 failed, 38
ignored, and no entry `podssh-*` left in the temporary directory. Planted, the token cache's
helper without the call: 9 entries left, one for each of its tests that makes a directory. clippy
with `-D warnings` on the four crates' targets: no warning. Waits for T-251: the planted run of
the gate's check.

In CI at `84df12a` (run 38034478102), the check failed the step `iroh`: the run left
`/tmp/podssh-iroh-road-e2e-PID`, from `crates/podssh-cli/tests/iroh_road.rs`, whose tests need
the feature `iroh-test`, which the native run did not build. Its helper takes
`cleanup::at_test_end` too, in the commit after `a5a6c6f`; with the feature, natively, the test
passes and leaves nothing.

# T-276: The fork's own clippy warns, and no podssh build shows it

**Source:** T-104 (2026-10-10): clippy with the fork's own manifest.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh builds the Tailscale fork as a path dependency outside its workspace, and cargo caps the
lints of such a package, so no podssh build shows a warning of the fork. With the fork's own
manifest, clippy warns in the crates that podssh's patches change, and T-102 and T-103 said "no
warning" for them from podssh's builds.

## Premise

Read, at `ade87b9`: `cargo clippy --manifest-path vendor/tailscale-rs/Cargo.toml -p ts_derp -p
ts_runtime -p ts_http_util -p ts_tls_util -p ts_control -p tailscale --tests`: the `Err` of
`ts_derp::Error` is very large, on each function that returns it
(`vendor/tailscale-rs/ts_derp/src/client.rs` line 117, twelve more), from its WebSocket variant of
patch 0003; the variants of `DefaultIo` differ in size (`vendor/tailscale-rs/ts_derp/src/client.rs`
line 46, patch 0009); an `if` can be collapsed (`vendor/tailscale-rs/ts_runtime/src/lib.rs` line
135, patch 0011); and the proxy tests hold a mutex guard across awaits, six times
(`vendor/tailscale-rs/ts_http_util/tests/proxy.rs` line 80, patches 0013 and 0017).

## Approach

1. Box the WebSocket error in `ts_derp::Error`, with its `From`, and the WebSocket stream in
   `DefaultIo`.
2. Collapse the `if` in `ts_runtime`.
3. Give the proxy tests' `SERIAL` an async lock, as `crates/podssh-ts/tests/derp_proxy.rs` has.
4. Run that clippy with `-D warnings` in `scripts/ts-derp-prove.sh`, so the build image checks it.
   Add the patch and its row in `vendor/tailscale-rs/LOCAL-PATCHES.md`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo clippy --manifest-path vendor/tailscale-rs/Cargo.toml -p ts_derp -p ts_runtime -p ts_http_util -p ts_tls_util -p ts_control -p tailscale --tests -- -D warnings
cargo test --manifest-path vendor/tailscale-rs/Cargo.toml -p ts_derp -p ts_runtime -p ts_http_util -p ts_control
```

Plant: the WebSocket variant unboxed again; the clippy run must fail.

## Done

2026-10-10, in the commit that closes this entry. Patch `vendor/patches/0020-clippy.patch`, with
its row in `vendor/tailscale-rs/LOCAL-PATCHES.md`: `ts_derp::Error::WebSocket` boxes its error,
with a `From` for the unboxed one, and `DefaultIo::Ws` its stream; the example `ws_handshake`, which
matched through the error, reads the upgrade's status through the box; the netmon gate is one
`if`; the proxy tests' `SERIAL` is an async lock; two lines of patch 0019 are formatted.
`scripts/ts-derp-prove.sh` runs the clippy with `-D warnings` as step M0, and step M1d runs T-104's
fork tests, `reconnect` and `ping`, which T-104's Prove named and its commit did not add.
- Native, Windows 11: `cargo clippy --manifest-path vendor/tailscale-rs/Cargo.toml -p ts_derp -p
  ts_runtime -p ts_http_util -p ts_tls_util -p ts_control -p tailscale --all-targets -- -D
  warnings`: exit 0. Planted, the WebSocket variant unboxed again: exit 101, the large `Err` on each
  function of `ts_derp`. The fork's suites of the touched crates: 58 passed. `cargo test -p
  podssh-ts -p podssh-cli --features podssh-cli/ts --no-fail-fast`: 486 passed, 0 failed,
  25 ignored; clippy with `-D warnings` on podssh's crates: no warning. The twenty patches
  give the vendored tree byte for byte on all 41 touched paths.
- Waits for T-251: `scripts/ts-derp-prove.sh` in the build image.

# T-277: The record's check sees no citation that a commit left unmoved

**Source:** 2026-10-10: commit `dddcc8e` moved three cited lines of the doctor tests, and no check saw it.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`cargo todo check` finds a citation that an edit left behind only until the edit is committed:
it compares the tree with `HEAD`. A commit made despite its failure leaves the citations naming
other lines, and from then on no check sees it, the gate's in CI included, whose checkout equals
`HEAD`; `remap` cannot repair it either, as it too diffs against `HEAD` alone. On 2026-10-10,
commit `dddcc8e` moved the lines of `crates/podssh-cli/tests/doctor.rs` by seven, and three
citations in `TODO/machine.md` and `TODO/ws.md` named the wrong lines until `832149e` moved them
by hand. A second hole of the same check: a changed file that is not UTF-8 text, as a binary
fixture, made the remap fail, and the check passed over the failure, so that a change with such a
file was checked for no file.

## Premise

Read, at `832149e`: `PodUtils/podssh:crates/podssh-todo/src/check.rs` lines 80-83 give the check the files
changed since `HEAD` and their texts there, from `PodUtils/podssh:crates/podssh-todo/src/remap.rs` lines 51-67
(`git show HEAD:FILE`) and lines 72-84 (`git diff --name-only HEAD`). The check's `unmoved`
returns with no problem when the remap fails (`check.rs` line 114), and the remap fails on a file
that `fs::read_to_string` cannot read (`remap.rs` line 94). The gate runs the check on its
checkout (`scripts/gate.sh` line 235), where no file differs from `HEAD`.

## Approach

1. A global option `--base REV` of `podssh-todo`: `check` and `remap` read the texts before the
   edit from REV, and the files changed from `git diff --name-only REV`. `HEAD` stays the
   default. A base that is named and that git cannot read is a problem, not a check skipped.
2. A changed file that is not UTF-8 text is passed over with a note, and a remap that fails in
   the check is a problem.
3. CI's job `checks` fetches the last commit's parent and runs `cargo todo check --base HEAD~1`.
4. `TODO/RULES.md` and `docs/development.md` say how to repair a commit made without the remap.

## Decision

Decided in the work (2026-10-10):
- CI checks the last commit of a push against its parent, not the whole push against the commit
  before it: a diff over several commits can align repeated lines otherwise than each commit's
  own diff did, and would then fail on citations that each commit moved right. Each push here
  carries one commit. Lost: the push's whole range, for that reason; a check of each commit of
  the push in a worktree of its own, for its cost in each run.
- The step runs in the job `checks`, on the runner, not in the gate: the build image has no git,
  and in a developer's tree the gate's check against `HEAD` is the right one, as the tree holds
  the change that is not committed yet.
- A named base that git cannot read fails the check; the default base keeps its old leniency, as
  the build image has no git to ask.
- The tests with a real repository run git with no global or system configuration, so that no
  hook, signing key or line-end rule of the machine reaches them; with no git on PATH they say
  so and pass, as the gate's image has none, and the Windows job of CI runs them.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-todo
cargo todo check --root WORKTREE --base HEAD~1
```

The second, in a worktree at `dddcc8e`, must exit 1 and name the three citations; at `832149e`,
against `HEAD~1` and against `HEAD~2`, it must exit 0. Plants: `--base` ignored; a base that git
cannot read let pass; a changed binary file failing the remap again; a failed remap passed over.
Each must fail its test.

## Done

2026-10-10, in the commit that closes this entry. `podssh-todo --base REV`
(`crates/podssh-todo/src/lib.rs`): `check::check` and `remap` read the base through
`remap::git_at` and `remap::changed_since`; a named base that git cannot read is the problem
`--base: git cannot compare the tree with ...`, and the command that a problem names is
`cargo todo remap --base REV FILE`. A changed file that is not UTF-8 text is a note of the remap,
and a remap that fails in the check is a problem. CI's job `checks` checks out two commits and
runs `cargo todo check --base HEAD~1` (`.github/workflows/build.yml`). `TODO/RULES.md` and
`docs/development.md` say how to repair a commit made without the remap.
- Native, Windows 11: `cargo test -p podssh-todo`: 15 unit tests, 2 tests with a real repository
  (`PodUtils/podssh:crates/podssh-todo/tests/base.rs`), 37 plant tests, 13 tests of the remap, the test of this
  record and 7 tests of the writer: all pass. Planted, each fails its test: `--base` ignored
  (`HEAD` used); a base that git cannot read let pass; a changed binary file failing the remap
  again; a failed remap passed over.
- On this repository's history, in worktrees: at `dddcc8e`, `podssh-todo check` against `HEAD`
  exits 0, and with `--base HEAD~1` exits 1 and names the three citations, each with the move
  that `832149e` made by hand; `podssh-todo remap --base HEAD~1 crates/podssh-cli/tests/doctor.rs`
  there gives `TODO/machine.md` and `TODO/ws.md` byte for byte as `832149e` has them. At
  `832149e`, against `HEAD~1` and against `HEAD~2`: exit 0.
- `cargo test --workspace --no-fail-fast`: 1221 passed, 0 failed, 39 ignored.
- CI runs the new step from the push of this commit on.

# T-278: CI's `ubuntu-latest` moves to Ubuntu 26 from 2026-10-19: name the runners' systems through `v1.0.0`

**Source:** the notice of GitHub Actions on each Linux job of run 38076724277
(2026-10-11), "The ubuntu-latest label will migrate to Ubuntu 26 beginning
October 19, 2026" (`actions/runner-images:issues/14748`, read in the run's
annotations, not opened).
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Most jobs ran on `ubuntu-latest`, and the Windows release build on
`windows-latest`. From 2026-10-19 the first label means Ubuntu 26: each
runner's system would change during M9, and the checks of T-251 and the
release of T-250 would run on a system that no passing run of the gate met.
The builds run in the build image, pinned to a digest (T-206), so they do not
change; but the runner gives Docker, Python and the tools of each step, and a
change there can fail a step when each run belongs to the release.

## Premise

Read on `cafcdb4`:

- `.github/workflows/build.yml`: five jobs on `ubuntu-latest`, and the job
  `windows` on `windows-2025`, a named system.
- `.github/workflows/release.yml`: `ubuntu-latest` for x86_64 and
  `ubuntu-24.04-arm` for aarch64 in the matrix, `windows-latest` for the
  Windows build, and `ubuntu-latest` for the publishing job.
- `.github/workflows/changelog.yml`, `.github/workflows/deny.yml`,
  `PodUtils/podssh:.github/workflows/reverse-drops.yml` and `.github/workflows/secrets.yml`:
  `ubuntu-latest`.
- The last green run (38073235063, at `14f6cde`) ran its Linux jobs on the
  image `ubuntu-24.04` (version 20261004.327.1, in the job's log) and its
  Windows job on Windows Server 2025.

## Approach

1. Name `ubuntu-24.04` for each `ubuntu-latest`, and `windows-2025` for
   `windows-latest`: the systems of the last green run.
2. Dependabot (T-205) updates the actions, not the runners. After `v1.0.0`,
   a later move of the runners is a change of its own, with a run of the gate.
3. `docs/STATUS.md`, "Build, tests, CI": the runners, and the run that passed
   on them.

## Decision

Name the systems through `v1.0.0`. The alternative, to let the label move,
lost: a failure that the new system causes would come during M9, when each
CI run belongs to the release checks (`AGENTS.md`, section 2), and the
gate's result would mean another system from one push to the next. podssh's
users are not on the runner's system: the binaries are static, built in the
pinned image.

## Prove

```sh
grep -rn "ubuntu-latest\|windows-latest" .github/workflows/
```

No line. The next push's run passes each job, and each Linux job's log names
the image `ubuntu-24.04`.

## Done

2026-10-11. Each workflow names `ubuntu-24.04` or `windows-2025` (`0804e38`),
and the grep of the Prove finds no line. Run 38081754484, at `4dd52f8`, the
first push that carries the change, passed each job; its Linux jobs ran on
the image `ubuntu-24.04`. After `v1.0.0`, a move of the runners is a change
of its own, with a run of the gate.

# T-283: The console checks type into `less` and `top` before they have drawn

**Source:** CI, the run of `88493e3` (2026-10-11, run 38130453481): the job `windows` failed
`conpty.less` of `scripts/interop-conpty.py` against MSYS2's sshd, a check that passed in each run
before it.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The console checks typed `G` and `q` into `less`, and `q` into `top`, after a pause of a fixed
length, not after the program had drawn. On a slow runner the keys reached the shell's line
discipline before `less` had set its own modes, and `less` then read the first key of the next
command as its own: the shell ran `cho LESS-$((6+6))`. A check that fails at random hides a real
failure.

## Premise

Read, at `88493e3`: the check of `less` sends `seq 1 500 | less`, then `G` 1.5 s later and `q`
0.5 s after that (`scripts/interop-conpty.py`, lines 242-245); the check of `top` sends `q` 2 s
after `top` (lines 246-248). The check of `vi` waits for vi's status line before it types, for the
same reason (lines 232-236). The failed run's screen: `seq 1 500 | less`, then
`Gqecho LESS-$((6+6))` on the shell's line, then `-bash: cho: command not found`.

## Approach

Wait for what each program draws before each key: each line of `less` says `LINE-N`
(`sed 's/^/LINE-/'`), which the typed command does not hold, and `LINE-500` comes only after `G`;
`top` draws its load average. A workflow started by hand runs the console checks run after run on
`windows-2025`, the one runner that has the server, for the 20 runs of Q36.

## Prove

```sh
gh workflow run conpty-repeat.yml -f runs=20
```

The workflow passes 20 runs in a row, and the job `windows` of the push passes.

## Done

2026-10-11. `scripts/interop-conpty.py:242-256`: the check of `less` sends `seq` through
`sed 's/^/LINE-/'`, waits for `LINE-2`, sends `G`, waits for `LINE-500`, then sends `q`; the check
of `top` waits for its load average before `q`. The workflow `conpty-repeat`
(`.github/workflows/conpty-repeat.yml`), started by hand at `ff75425` (run 38131561933): 20 of 20
runs passed, each 14 of 14 checks, and the job `windows` of that push passed them too.

# T-286: Two tests of the record's interop share one scratch tree, and one removes it under the other

**Source:** the whole workspace's tests on Windows, 2026-10-11, during T-274:
`each_way_that_a_run_misses_the_baseline_is_named` of `crates/podssh-todo/tests/interop.rs` failed
once, and passed three times alone.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A test of the record failed at random. A check that fails at random hides a real failure.

## Premise

Read, at `262c7c0`: the scratch tree of a test is `podssh-todo-PID-NAME` in the temporary
directory (`crates/podssh-todo/tests/common/mod.rs`, lines 151-153), so two trees of one name in
one run are one directory, which each removes as it starts and when it drops (lines 194-197).
`scored` makes its tree under the name `score` (`crates/podssh-todo/tests/interop.rs:169-174`), and
two tests that run at once call it. Measured: 30 runs of the test binary, six at once, failed 5
times, each in a write of the tree, or with a baseline that a removal had taken away.

## Approach

Each tree gets a directory of its own: a count of the calls in the process in its name. The drop
of one test's tree then removes nothing of another's.

## Prove

```sh
cargo test -p podssh-todo --test interop
```

60 runs of the test binary, six at once, all pass; and 20 runs of the crate's tests in a row.

## Done

2026-10-11. `crates/podssh-todo/tests/common/mod.rs:153-156`: the name of each tree has a count of
the calls in the process. 60 runs of the test binary, six at once: 60 passed, where 5 of 30 failed
before; 20 runs of `cargo test -p podssh-todo` in a row: 20 passed.

# T-308: Dependabot's updates of the images fail: GitHub refuses each pull request it makes

**Source:** the run of 2026-10-13 at `922f1aa`: the job "docker in /.github/images/box, ..." of
the workflow "Dependabot Updates" failed, as it did on 2026-10-09 (twice).
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The digests of the images (`PodUtils/podssh:.github/images/*/Dockerfile`) are to move with their tags through
Dependabot (T-205). Each run of its docker ecosystem fails, so no image gets an update: the box's
Alpine 3.20 stays, where 3.24 exists.

## Premise

- Read in the log of the run (job 1624369194): each manifest request gets 401 and then, with
  the token of `auth.docker.io`, 200; that is Docker Hub's usual challenge, not the failure.
  Dependabot found `library/alpine` 3.24 for 3.20, and its `create_pull_request` got 400, "The
  request contains invalid or unauthorized changes"; the job then said
  `dependency_file_not_supported` and failed.
- Read, at `0b760dd`: the ecosystem's directories were `/.github/images/build`, `box`,
  `box-proxy` and `trufflehog` (`.github/dependabot.yml`, lines 32-38 at `0b760dd`). The jobs of
  cargo and of GitHub Actions passed in the same run.
- Inferred, not verified: GitHub refuses a change that Dependabot's docker job makes under
  `.github/`, as it refuses a change of `.github/workflows` to a job with no right to write them.

## Approach

1. Find the cause: the documentation of Dependabot and its issues for that message; a test with
   one image in a directory outside `.github/` (a branch, its own Dependabot run).
2. Repair it: move the images to a place where the job may change them, with each reader of
   their paths (`scripts/pull-image.sh`, `scripts/dev.sh`, `scripts/check-repo.py`, the
   workflows, the documents), or the change that the cause names.
3. Record a run of the job that passes, and the pull request it makes.

## Decision

The images move to `images/` at the root of the repository, with each
reader of their paths: the workflows `build`, `release` and `secrets`,
`scripts/dev.sh`, `dev-native.sh`, `dev-wsl.sh`, `cloud-setup.sh`,
`test_in_box.sh`, `chat-in-boxes.sh` and `ts-derp-prove.sh`, check 5 of
`scripts/check-repo.py`, `.gitattributes`, `.github/dependabot.yml` and
`docs/development.md`. Lost: one image as a probe outside `.github/` first,
a second place of an image that check 5 refuses, for a week of waiting;
`docker/` or `ci/images/`, as the images also serve the box and the scripts
on a developer's host, and `images/` is the shortest name that says what
they are.

## Prove

```sh
gh run list --workflow "Dependabot Updates" --limit 5
python scripts/check-repo.py   # each image is pinned, in one place
```

The docker job passes and opens a pull request that moves the box's Alpine. Planted: the old
directory again; the job fails as before.

## Correction

2026-10-30. The inference of the Premise has support, not proof: two reports
meet the same 400 in `create_pull_request`. In dependabot-core issue 11320
the service refuses a base image's update in a `Containerfile` and takes the
same file named `Dockerfile`, so it checks the paths that a change touches;
in composure-labs/dynamodb-guard issue 15 a uv update under .github/zizmor of that repository
gets the 400, and its author's theory, not verified, is that the service
refuses a change under `.github/` from an ecosystem other than
`github_actions`. Each Dockerfile here is named `Dockerfile`, so that check
of names passes, and the path is what is left. The move is the test.

## Done

2026-10-30. The images are in `images/` (`git mv`), and each reader names
them there; the docker job of Dependabot now opens its pull requests.

- Run 41067611245 of Dependabot's docker job, which the change of
  `.github/dependabot.yml` started, passed for `/images/box`,
  `/images/box-proxy`, `/images/build` and `/images/trufflehog`, and opened
  two pull requests: "Bump library/alpine from 3.20 to 3.24 in /images/box"
  (Azathothas/podssh#57) and "Bump trufflesecurity/trufflehog from 3.97.9 to
  3.99.7 in /images/trufflehog" (Azathothas/podssh#58). They wait for the
  operator, as the other pull requests of Dependabot do.
- The control: the same job on the same files under .github/images
  failed each week with the 400 (runs 38671632510, 39712028349 and
  40807131057, 2026-10-15 to 2026-10-29). A planted run, the files moved
  back, waits for the checks of the release (T-251).
- check 5 of `scripts/check-repo.py` passes, actionlint 1.7.7 is clean on
  `build`, `release` and `secrets`, each script parses under dash, and the
  dry pull of the build image names its three mirrors.

# T-310: The gate on a Linux host with no wsl-toolkit, and a cloud session made ready

**Source:** the operator, 2026-10-30: the dev scripts account for a Claude
Code cloud session, and make it ready for work hermetically and
idempotently (a Docker daemon, Podman, the other prerequisites).
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`scripts/dev.sh` reaches the build image only through wsl-toolkit from Git
Bash (`scripts/dev-wsl.sh`); on a Linux host its preflight stops each
container run with 127. A cloud container has Docker installed and not
running (it has no init system), and no Podman, OpenSSH, Dropbear, groff or
mandoc: there the gate, the box and the interop checks cannot run.

## Premise

Measured on 2026-10-30 in a Claude Code cloud container (Ubuntu 24.04, root,
4 CPUs, 15 GiB, PID 1 not systemd, cgroups v1 with a v2 mount):

- `dockerd` started by hand answers. A container on the host's network
  reaches crates.io, Alpine's mirrors and static.rust-lang.org through the
  session's proxy, once the host's CA bundle is in the image's store
  (`update-ca-certificates`), and keeps it after `apk add`.
- Podman 4.9.3 from apt: crun refuses each container ("cgroups in hybrid mode
  not supported"); with runc, cgroupfs and events in a file, it runs, with a
  bridge network.
- The host's Rust was 1.97.0; the gate's is 1.99.0.

## Approach

1. `scripts/dev-native.sh`: the transport of `scripts/dev.sh` for a host with
   Docker or Podman, with the contract of `scripts/dev-wsl.sh`: an ephemeral
   container of the pinned image, a copy of the tree without the excluded
   paths, and the run's own exit code; the host's network when its proxy is on
   the loopback, and the host's CA for the image's tools only.
2. `scripts/dev.sh` chooses the transport (`PODSSH_TRANSPORT`), and its
   `setup` runs `scripts/cloud-setup.sh`: each step probes first and changes
   nothing that is ready (the packages, the Docker daemon, Podman's settings,
   the pinned images, the gate's Rust, the repository's git identity);
   `--check` reports only.
3. `.claude/settings.json`: each tool allowed, `CARGO_BUILD_JOBS=4`, and no
   line of attribution; `.gitignore` for the worktrees and the local
   settings.
4. `docs/development.md` (section "A Linux host, or a cloud session") and
   `AGENTS.md` say it.

## Prove

```sh
sh scripts/cloud-setup.sh; echo "exit=$?"    # ready
sh scripts/cloud-setup.sh; echo "exit=$?"    # again: no step changes anything
sh scripts/dev.sh images; echo "exit=$?"
sh scripts/dev.sh run -- 'sh /work/scripts/gate.sh record'; echo "exit=$?"
python scripts/check-scripts.py
```

The second setup changes nothing; `images` prints the gate's toolchain; the
step `record` passes in the image through the native transport.

## Done

2026-10-30, in a Claude Code cloud container (Ubuntu 24.04, root, 4 CPUs).
`scripts/dev-native.sh` is the transport of `scripts/dev.sh` on Linux;
`scripts/dev.sh` chooses it by `PODSSH_TRANSPORT`, or by the host (`wsl` with
wsl-toolkit or a Windows shell, else `native`), and its `setup` runs
`scripts/cloud-setup.sh`. `.claude/settings.json` allows each tool, sets
`CARGO_BUILD_JOBS=4` and adds no attribution; `.gitignore` leaves out
`.claude/worktrees/` and `.claude/settings.local.json`. `docs/development.md`
("A Linux host, or a cloud session"), `AGENTS.md` (sections 3, 4, 6 and 7)
and `docs/decisions.md` ("Cloud sessions") say it.

- The steps were first done by hand in the container, then written as the
  script. Its first run wrote Podman's settings (cgroupfs, file events,
  runc), pulled the image of the box's proxy, and found the rest ready:
  exit 0. Its second run changed nothing: exit 0.
- `sh scripts/dev.sh images`: Linux x86_64, rustc 1.99.0, cargo 1.99.0,
  musl, cc present; exit 0, with no copy left in `.work/native/`.
- `sh scripts/dev.sh run -- 'sh /work/scripts/gate.sh record'`: gate green
  (record), in 14 s.
- `python scripts/check-scripts.py`: 56 scripts are LF and parse under dash;
  shellcheck finds nothing in the three scripts but SC1007, the repository's
  own `CDPATH= cd`.
- Not measured yet: a first run on a new container (the next cloud session
  measures it), a whole gate through the native transport, and the box
  (`scripts/test_in_box.sh`) with this Podman; the last two wait for T-251.

# T-312: The job `deny` fails from 2026-10-15: advisories against rustls, rustls-webpki, webpki-roots, tokio, crypto-bigint and ctutils

**Source:** CI, the workflow `deny` on `main`, each day from 2026-10-15 (run
40866539483 of 2026-10-29: "advisories FAILED, bans ok, licenses ok,
sources ok"); found at the start of the session of 2026-10-30.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo deny --locked check advisories` fails on RUSTSEC-2026-0346 to 0349
(rustls 0.23.45), RUSTSEC-2026-0382 (rustls-webpki 0.103.15),
RUSTSEC-2026-0381 (webpki-roots 1.0.9), RUSTSEC-2026-0386 (tokio 1.53.2),
RUSTSEC-2026-0387 (crypto-bigint 0.5.5 and 0.7.5, and 0.7.5 is yanked) and
RUSTSEC-2026-0385 (ctutils 0.4.3). podssh is a TLS tool: a beta must not
ship with these.

## Premise

Read in the advisories and in podssh's code (the research of 2026-10-30):

- rustls: podssh's client sets no ECH, has no session store, no brotli, and
  offers only X25519 and secp256r1 (`PodUtils/podssh:crates/podssh-ws/src/crypto/suites.rs`):
  not affected; 0.23.46 adds no crate.
- rustls-webpki builds the chains, and webpki-roots is the compiled-in
  trust: affected. 1.0.11 drops the emSign roots; the test of the roots
  compares `ROOTS_VERSION` and `ROOTS_PUBLISHED` (`crates/podssh-ws/src/tls.rs`)
  with `Cargo.lock`.
- tokio: `AsyncFd::new` and `try_new` are unsound and deprecated in 1.53.3;
  the replacement is the unsafe `AsyncFd::register`, whose error gives the
  descriptor back. podssh calls them in `crates/podssh-ssh/src/mux/afd.rs`
  and `crates/podssh-cli/src/pipe/serial.rs`, and clippy with `-D warnings`
  refuses a deprecated call.
- crypto-bigint 0.7.x and ctutils: podssh-ssh's RSA keys use them (Rust 1.87
  for the patched releases; podssh-ssh needs 1.89): affected, fixed by
  0.7.10 and 0.4.7.
- crypto-bigint 0.5.5 comes only through p256 and p384 0.13 in podssh-ws: an
  ephemeral ECDHE secret used once per handshake, and ECDSA checks of public
  data. No 0.5.x is patched, and the curves' 0.14 needs Rust 1.87, above
  podssh-ws's 1.85 (podbox's minimum), which only the operator raises.

## Approach

1. `cargo update` of rustls, rustls-webpki, webpki-roots, tokio,
   crypto-bigint 0.7 and ctutils; the workspace asks for tokio 1.53.3 or
   later.
2. `AsyncFd::register` at the two call sites, with a SAFETY comment each.
3. `ROOTS_VERSION` and `ROOTS_PUBLISHED` for 1.0.11.
4. `deny.toml`: RUSTSEC-2026-0387 ignored with its reason and the date read,
   for the copy of 0.5.5 only that the curves of podssh-ws bring.

## Prove

```sh
cargo deny --locked check advisories licenses bans sources; echo "exit=$?"
cargo test -p podssh-ws --test roots_version
cargo test -p podssh-ssh --lib mux::
cargo test -p podssh-cli --lib pipe::serial
cargo clippy --locked --all-targets -p podssh-ssh -p podssh-cli -p podssh-ws -- -D warnings
```

`deny` passes; the tests pass; clippy has no warning. Planted: the old
webpki-roots in the lock; the roots test and `deny` fail.

## Done

2026-10-30. `Cargo.lock`: rustls 0.23.46, rustls-webpki 0.103.16,
webpki-roots 1.0.11, tokio 1.54.1 (1.54.0 is yanked), crypto-bigint 0.7.10
and ctutils 0.4.7; the last two need Rust 1.87, and `cargo tree -i` finds
neither in a library crate. The workspace asks for tokio 1.53.3 or later.
`AsyncFd::register` in `crates/podssh-ssh/src/mux/afd.rs` and
`crates/podssh-cli/src/pipe/serial.rs`, each with its SAFETY comment;
`ROOTS_VERSION` 1.0.11 and `ROOTS_PUBLISHED` 2026-10-23 (crates.io's date);
`deny.toml` ignores RUSTSEC-2026-0387 with its reason, for the copy 0.5.5
that p256 and p384 0.13 bring to podssh-ws.

- `cargo deny --locked check advisories licenses bans sources` with
  cargo-deny 0.20.2, CI's: advisories ok, bans ok, licenses ok, sources ok;
  with `--all-features`: licenses ok, sources ok.
- `cargo test --no-fail-fast` on Linux: 2069 passed, 55 ignored, and 1 failed,
  the record's own test before the remap of this commit's documents; after
  it, `cargo test -p podssh-todo` passed. `cargo clippy --locked
  --all-targets` of each package but podssh-ts, `-D warnings`, clippy 1.99:
  no warning. `cargo fmt --check`: clean.
- Planted: `ROOTS_VERSION` back to 1.0.9; `the_recorded_roots_are_the_ones_built`
  failed. The old lock: CI's `deny` failed on it each day from 2026-10-15.
- For CI: the gate in the build image on these versions.

# T-330: Dependabot's major updates: sha1 0.11, vt100 0.16, x25519-dalek 3, aes-gcm 0.11

**Source:** Azathothas/podssh#44 (sha1 0.10.7 to 0.11.0), #45 (vt100 0.15.2
to 0.16.2), #46 (x25519-dalek 2.0.1 to 3.0.0) and #47 (aes-gcm 0.10.3 to
0.11.1), Dependabot, 2026-10-13; the operator's ruling of 2026-10-30
(`docs/decisions.md`): a session repairs what an update breaks, and commits
the update with the repair.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Four updates of a major version wait since 2026-10-13. Each may change an
API (Inferred from the majors; the work reads each). Three of them carry
podssh's own cryptography: the hashed
names of `known_hosts` and the cache's tokens (sha1, `podssh-ssh` and
`podssh-cli`), the key exchange of the end to end layer and of the
identities (x25519-dalek, `podssh-ws` and `podssh-relay`), and its AEAD
(aes-gcm, `podssh-ws`).

## Premise

- Read: `crates/podssh-ssh/Cargo.toml:23` and `crates/podssh-cli/Cargo.toml:212`
  ask for `sha1` 0.10.7, and the root `Cargo.toml:140` for `hmac` 0.12;
  `Cargo.lock` holds `sha1` 0.10.7 and 0.11.0, `hmac` 0.12.1 and 0.13.0,
  and `digest` 0.10.7 and 0.11.3, as russh 0.64.1 (vendor/russh/Cargo.toml)
  builds on the newer line, so the binary holds both lines today. podssh's `sha1`
  moves with its `hmac`, where the two meet (the hashed names of
  `known_hosts`): Inferred.
- Read: the root `Cargo.toml:145` asks for `aes-gcm` 0.10 and
  `Cargo.toml:151` for `x25519-dalek` 2;
  `PodUtils/podssh:crates/podssh-ws/src/crypto/aead.rs` and `PodUtils/podssh:crates/podssh-ws/src/crypto/kx.rs`
  hold the calls, with `PodUtils/podssh:crates/podssh-relay/src/identity/mod.rs` and
  `PodUtils/podssh:crates/podssh-relay/src/session/secret.rs`, and
  `PodUtils/podssh:crates/podssh-ws/tests/crypto_vectors.rs` their vectors.
- Read: `vt100` 0.15 (`Cargo.toml:115`) is the model of the terminal
  oracle (T-200) and of `podssh session` (T-186).

## Approach

1. One update at a time, each in its own commit, with its tests and its
   vectors: aes-gcm and x25519-dalek first (the vectors of
   `crypto_vectors.rs` must still hold byte for byte), then vt100 (the
   oracle's calibration against tmux), then sha1 with `hmac` 0.13, the
   line that russh builds on, which takes one line of `digest` out of the
   binary.
2. The minimum Rust of each crate against the gate's (1.85 for the library
   crates).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test crypto_vectors
cargo test --no-fail-fast
```

Each vector holds; each test passes. Planted: one byte of a key of the
vectors changed; its test fails.

## Correction

2026-10-30. Two facts that the Approach did not have. `crypto/aead.rs`
calls aes-gcm and chacha20poly1305 through one set of `aead` traits, and
aes-gcm 0.11 is on `aead` 0.6, so chacha20poly1305 moves with it, to 0.11
(on `aead` 0.6 too; Rust 1.85, Apache-2.0 or MIT), which Dependabot did not
ask for: it is the first step's. And Dependabot moved #45 from vt100 0.16.2
to 0.18.1 (2026-10-30): the second step takes 0.18.1.

2026-10-30, after the close and before the push. The gate's step `msrv`,
run here on Rust 1.85.1 (`cargo +1.85 check --locked` of the library
crates and podssh-todo), refuses the first step at resolution: aes 0.9.3
needs Rust 1.89 and ctutils 0.4.7 needs 1.87, and aes-gcm 0.11 and
chacha20poly1305 0.11 bring both into podssh-ws. The Done read the minimum
of each new crate, not of the crates that they bring. aes 0.9.2 and ctutils
0.4.2 hold 1.85, but ctutils before 0.4.7 has RUSTSEC-2026-0385 (T-312),
and the lock that russh's aes-gcm 0.11 shares would take the repair out of
each binary. So podssh-ws keeps aes-gcm 0.10 and chacha20poly1305 0.10,
`PodUtils/podssh:crates/podssh-ws/src/crypto/aead.rs` as before the first step, and
x25519-dalek 3 stays; #47 goes to T-333, which waits for the operator
(Q48). T-312's fact holds again: no library crate has ctutils.

The test target `crypto_vectors` of `podssh-ws` moved to `pod-tls` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-tls --all-features` there runs it, with its name.

## Done

2026-10-30, in three steps.

- aes-gcm 0.11.1 and chacha20poly1305 0.11.0 (`aead` 0.6), and
  x25519-dalek 3.0.0, in the root `Cargo.toml`. `crypto/aead.rs`: the nonce
  as an `Array` from its 12 bytes (`from_slice` is deprecated in `aead`
  0.6). `crypto/kx.rs`: x25519-dalek 3 no longer gives `StaticSecret` the
  trait `Zeroize`, but marks it `ZeroizeOnDrop`, which says the wipe on
  drop itself, so the guard that does not compile without the feature
  `zeroize` asks for that trait now; and its comment said that 2.0 clamps
  on construction, where both versions keep the bytes and clamp at each
  use (`mul_clamped`). The lock loses x25519-dalek 2.0.1; aes-gcm 0.10 and
  chacha20poly1305 0.10 stay, for the crates that still ask for them.
- `cargo test -p podssh-ws --test crypto_vectors`: 18 passed (RFC 7748
  6.1's X25519, each AEAD's round trip and its flipped bit). `cargo test -p
  podssh-ws -p podssh-relay --features podssh-relay/quick`: 427 passed, 0
  failed, in 75 binaries, of them the TLS 1.2 suites against OpenSSL
  3.0.13's `s_server`, each AES-GCM and ChaCha20-Poly1305 suite with
  records both ways, and TLS 1.3 with X25519 (`tls12.rs`, 9 passed); the
  CLI's lib 413; clippy `-D warnings`: clean; `cargo deny check licenses
  bans sources`: ok. Planted, one byte of the RFC's X25519 key: its test
  failed, and passed again without the plant.
- The second step: vt100 0.18.1 (Dependabot's #45), on vte 0.15. The size
  is a `NonZero<u16>` there, both ways: the model of the oracle
  (`PodUtils/podssh:crates/podssh-terminal/tests/screen/mod.rs`) and `podssh session`'s
  (`crates/podssh-cli/src/session/model.rs`) give it a row and a column at
  least, and read it back as numbers. The lock loses vt100 0.15.2, vte
  0.11.1 and `vte_generate_state_changes`, and unicode-width 0.1.14.
  `cargo test -p podssh-terminal`: each test passed, of them the
  calibration against tmux 3.4 (3, the corpus through both: the same rows
  and cursor), the oracle's 10, and the plants of the oracle's checks
  (8, each defect caught); the oracle's tests of podssh-ws (3) and
  podssh-ssh (5), `podssh-ssh --test silent_notice` (4), `podssh-cli --test
  session --test session_log` (8) and its lib's tests of `session` (31);
  the four ignored notice tests of `podssh-cli --test silent_notice`, which
  compare screens with the model: 4 passed. clippy `-D warnings` and `cargo
  deny check licenses bans sources`: clean.
- The third step: sha1 0.11.0 (Dependabot's #44) in podssh-ssh and
  podssh-cli, with hmac 0.13.0 in podssh-ssh, where the two meet (the
  hashed names of `known_hosts`, HMAC-SHA1), which takes `KeyInit` for its
  key now. The workspace's hmac 0.12 stays with sha2 0.10 in podssh-ws and
  podssh-relay (the TLS provider's HMAC and HKDF, the session secret's MAC),
  as p256 0.13, p384, rsa 0.9 and ed25519-dalek 2 still take sha2 0.10:
  the Approach's "one line of digest out of the binary" holds for the
  fuzz build only (it loses sha1 0.10.7), not for the release, where both
  lines stay until sha2 can move. `Cargo.lock` does not change: sha1 0.11
  and hmac 0.13 were in it through russh. `cargo test -p podssh-ssh`: 297
  passed, 0 failed, the hashed names among them, two lines that OpenSSH
  hashed and one name hashed as OpenSSH hashes it; planted, one character
  of that hash: its test failed, and passed again without it. `cargo test
  -p podssh-cli --test keygen_known_hosts --test ssh_config_file --test
  keygen` (29 passed, `%C` among them) and `--lib tokens`; against this
  host's OpenSSH 9.6p1: a file of two hosts hashed by `podssh keygen -H`,
  and `ssh-keygen -F` found each of them, `[alt.example.org]:2222` too, and
  no third. clippy `-D warnings` and `cargo deny check licenses bans
  sources`: clean.
- The minimum Rust of each new crate (crates.io, 2026-10-30): aes-gcm
  0.11.1, chacha20poly1305 0.11.0, x25519-dalek 3.0.0, vt100 0.18.1, sha1
  0.11.0 and hmac 0.13.0 1.85, vte 0.15.0 1.62.1: none above the library
  crates' 1.85, or podssh-ssh's and podssh-cli's 1.89. The gate's steps
  `msrv` and `msrv_ssh` run them on the push (this host has Rust 1.99 alone).
  Not so for the crates that they bring: the second Correction.
- The first step's aes-gcm 0.11.1 and chacha20poly1305 0.11.0, undone (the
  second Correction): the root `Cargo.toml` asks for the 0.10 line again,
  with its reason. `Cargo.lock` loses chacha20poly1305 0.11.0, and both
  locks hold the AEAD crates of `main` before T-330. On Rust 1.85.1 the
  library crates and podssh-todo check (`cargo +1.85 check --locked
  --all-targets`, as the gate's `msrv`), and on Rust 1.89.0 podssh-ssh and
  podssh-cli (`msrv_ssh`); `cargo test -p podssh-ws -p podssh-relay
  --features podssh-relay/quick` with `PODSSH_TEST_OPENSSL=1`: 427 passed, 0
  failed, the vectors and the TLS 1.2 suites against OpenSSL's `s_server`
  among them.
- Dependabot closes #44 to #46 once `main` holds the updates; #47 is T-333's.

# T-333: aes-gcm 0.11 and chacha20poly1305 0.11 in `podssh-ws`

**Source:** Azathothas/podssh#47 (aes-gcm 0.10.3 to 0.11.1), Dependabot;
T-330's second Correction (2026-10-30): the gate's step `msrv` refuses it.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Dependabot's #47 waits: aes-gcm 0.11.1, and chacha20poly1305 0.11 with it,
as `PodUtils/podssh:crates/podssh-ws/src/crypto/aead.rs` calls both through one set of
`aead` traits. Until then the binary holds two lines of AES and of GHASH:
0.10 for podssh's TLS provider and the layer's AEAD, 0.11 for russh's.

## Premise

- Measured (2026-10-30, Rust 1.85.1, the gate's `msrv`): with aes-gcm
  0.11.1 in podssh-ws, `cargo +1.85 check --locked` of the library crates
  stops at resolution: "aes@0.9.3 requires rustc 1.89", "ctutils@0.4.7
  requires rustc 1.87".
- Read (crates.io's index, 2026-10-30): aes 0.9.2 and ctutils 0.4.2 are
  the last of each line on Rust 1.85; ctutils before 0.4.7 has
  RUSTSEC-2026-0385 (T-312), so no lock of podssh takes an older one.
- Read: the library crates declare Rust 1.85, podbox's minimum
  (`docs/design.md:605-608`).

## Approach

1. Once the library crates may need Rust 1.89 (Q48): their `rust-version`,
   the gate's `msrv`, `docs/design.md` and `docs/development.md`.
2. Then aes-gcm 0.11 and chacha20poly1305 0.11, as T-330's first step had
   them: the nonce from its 12 bytes (`.into()`, as `from_slice` is
   deprecated in `aead` 0.6).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test crypto_vectors
sh scripts/gate.sh msrv
```

Each vector holds, and the library crates check on their declared minimum.
Planted: one byte of a key of the vectors; its test fails.

## Correction

2026-10-31. The blocker cleared: the operator ruled on Q48 that podssh is a
client first, and that no legacy constraint, such as podbox's older minimum
Rust, holds a dependency back (`docs/decisions.md`). The library crates
declare Rust 1.89.

2026-11-05. The gate's step `msrv` of the Prove is retired (T-685): the gate has no step at a
minimum Rust, and the crates declare the Rust of the day in edition 2024.

The test target `crypto_vectors` of `podssh-ws` moved to `pod-tls` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-tls --all-features` there runs it, with its name.

## Done

2026-10-31.

- The root `Cargo.toml`: `rust-version` 1.89 for the library crates and
  podssh-todo, its comment the ruling's reason; aes-gcm 0.11 and
  chacha20poly1305 0.11 (`aead` 0.6). `PodUtils/podssh:crates/podssh-ws/src/crypto/aead.rs`
  as T-330's first step had it: the nonce an `Array` from its 12 bytes.
  `Cargo.lock` and `fuzz/Cargo.lock` take chacha20poly1305 0.11.0 again,
  and podssh-ws the line of 0.11 that russh already brought.
- The lints of Rust 1.89 that clippy now applies to the library crates:
  `is_multiple_of` in the bundle's and the IRC transfer's base64, and
  `as_chunks` in the bundle's decoder and the SHA-1 of the WebSocket
  handshake; the same behaviour, each length checked first.
- `docs/design.md`, `docs/development.md`: the library crates' minimum is
  Rust 1.89, with the ruling.
- `cargo test -p podssh-ws --test crypto_vectors`: 18 passed (planted, one
  byte of RFC 7748's key: its test failed). `PODSSH_TEST_OPENSSL=1 cargo
  test -p podssh-ws -p podssh-relay --features podssh-relay/quick`: 437
  passed, the TLS 1.2 suites against OpenSSL's `s_server` among them;
  planted, a constant nonce for AES-GCM: 6 of the 9 suites against
  OpenSSL failed, as the round trip cannot see it. `cargo test -p
  podssh-ws -p podssh-core`: 354 passed; the CLI's lib 414. The gate's
  `msrv` as it runs: `cargo +1.89 check --locked` of the library crates
  and podssh-todo, `--all-targets`, with no C compiler: it passed.
  `cargo deny check`: advisories, bans, licenses and sources ok. clippy
  `-D warnings` over the gate's packages and with the features `ts` and
  `iroh-test`: clean.
- Dependabot closes Azathothas/podssh#47 once `main` holds aes-gcm 0.11.1.

# T-337: The publish job runs actions by tags that can move, before it attests the binaries

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 3 (and finding 8 for the
fallback of NASM).
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The README says that the release workflow proves where each binary comes from: the provenance of
each binary names the workflow and the commit of the tag. The job that attests and signs runs a
third-party action by a major tag after it downloads the binaries and before it attests them,
with the rights to write the release and to ask for an OIDC token. A tag that moves to an
attacker's commit could change `dist/` before the attestation, and the provenance would then
verify a binary that no build job made. Each other workflow takes its actions by tags too, and
two jobs of the release run an image of Docker Hub by the tag `latest`, with no mirror.

## Premise

- Read: `README.md:106-109` says "the release workflow also proves where each binary comes from".
- Read: the job `publish` needs each build job (`.github/workflows/release.yml` at `1a3e7b6`, lines 393-394) and holds
  `contents: write`, `id-token: write` and `attestations: write` (lines 396-399). After it downloads
  the binaries (line 405), it runs `taiki-e/install-action@v2` for cargo-about (lines 412-414), then
  the checksums (lines 421-426) and the attestation (lines 431-436). It runs the same action by its
  tag again for git-cliff (lines 492-494): after the signature of the checksums, and before
  `gh release create` (lines 546-554). The audit put both runs before the attestation; the second
  is after it.
- Read: the actions of the attestation and of cosign are pinned by commit
  (`.github/workflows/release.yml` lines 434 and 469 at `1a3e7b6`; `.github/workflows/release-proofs.yml:116`, `:119`).
  Each other `uses:` names a tag: `actions/checkout@v7`, `actions/upload-artifact@v7` and
  `actions/download-artifact@v8` in each workflow; `taiki-e/install-action@v2` also in
  `.github/workflows/deny.yml` line 27 and `.github/workflows/fuzz.yml` line 32; `ilammy/setup-nasm@v1`
  (`.github/workflows/release.yml` line 345, `.github/workflows/build.yml` line 222,
  `.github/workflows/conpty-repeat.yml` line 30); and `docker/setup-qemu-action@v4`
  (`.github/workflows/release.yml` lines 175 and 263), each at `1a3e7b6`.
- Read, through fetch.web.pkgforge.dev on 2026-10-31
  (https://github.com/docker/setup-qemu-action/blob/v4/action.yml): the action's `image` defaults
  to `docker.io/tonistiigi/binfmt:latest`. The riscv64 job runs it each time, and the armv7 job
  when the runner does not run 32-bit ARM (`.github/workflows/release.yml` lines 166-177 at `1a3e7b6`). No file of
  `images/` names the image, so the check of images (`scripts/check-repo.py:224-249`) does not
  see it, and its pull gets none of the mirrors of `scripts/pull-image.sh:9-13`.
- Read: T-210 found the commit of each action, and `TODO/repo.md:786-787` says "whether to pin
  them by commit is a choice of this entry's session"; no entry took it. `setup-nasm` declares
  Node 20 (`TODO/repo.md:788-790`); with no NASM, `AWS_LC_SYS_PREBUILT_NASM=1` asks aws-lc for its
  prebuilt objects (`.github/workflows/release.yml` lines 341-343 at `1a3e7b6`).
- Read: Dependabot updates the actions each week, in one group (`.github/dependabot.yml:27-34`).
  Inferred: it moves a pin by commit, and the version in its comment, as it moves a tag.
- Inferred (the audit's reading, with no source kept): the compromise of tj-actions/changed-files
  (CVE-2025-30066) was a tag moved to an attacker's commit. Each step of a job with
  `id-token: write` can ask for the job's OIDC token, so an action that runs in `publish` could
  sign other files as this workflow.

## Approach

1. Each `uses:` of each workflow names a commit of 40 hexadecimal digits, with its tag in a
   comment, as `actions/attest` is pinned (`.github/workflows/release.yml:663`): the commits of
   T-210's list, read again at each release's API on the day of the change.
2. A check in `scripts/check-repo.py`: each `uses:` under `.github/workflows/` names a commit. A
   copy with a planted `@v7` fails it, and its floor fails on an empty tree.
3. binfmt: `images/binfmt/Dockerfile` names `tonistiigi/binfmt` by its tag and its digest, and
   Dependabot's list of directories takes it (`.github/dependabot.yml:39-45`). The two jobs read it
   as the armv7 job reads its image (`.github/workflows/release.yml:238-245`), pull it through
   `scripts/pull-image.sh`, and run `docker run --privileged --rm IMAGE --install riscv64` (`arm`
   for armv7) in the place of the action. The step then checks that the kernel lists the handler
   (`/proc/sys/fs/binfmt_misc/qemu-riscv64`, or `qemu-arm`) before the binary runs.
4. The job `publish` installs no tool: a job `notes`, with `contents: read` only, installs
   cargo-about and git-cliff, writes `THIRD-PARTY-LICENSES.md` and the list of commits, and
   uploads them; `publish` downloads them with the binaries, and runs only actions pinned by
   commit (GitHub's own, and Sigstore's installer of cosign). The checksums cover the same files
   as today.
5. NASM: `setup-nasm` pinned by commit. The workflow's comment names `AWS_LC_SYS_PREBUILT_NASM=1`
   as its fallback, and one run by hand with it proves that the Windows x86-64 build passes with
   no NASM.
6. `docs/development.md` ("Release builds") says which actions each job runs, and why `publish`
   installs no tool.

## Decision

`docker run` of the pinned image won over the action with its `image` input set to the pinned
reference: one third-party action fewer, and the pull gets the mirrors. Pins by commit won over
tags with a review of each update: a tag can move after the review, and a commit cannot.

## Prove

```sh
python scripts/check-repo.py
python scripts/check-repo.py --plant-empty   # exits 1
gh workflow run release.yml --ref main       # a dry run by hand
```

The check fails on a copy of a workflow with one planted `uses: actions/checkout@v7`, and passes
on the tree. The dry run passes: `notes` runs with `contents: read`, `publish` installs no tool
and runs actions pinned by commit only, and the riscv64 and armv7 jobs register QEMU from the
pinned image.

## Done

2026-10-31. Each action that a workflow runs is named by its commit, and the
job that attests, signs and publishes runs no tool of a third party:

- The commits, read again at each repository's release API through
  forge.web.pkgforge.dev, each the commit of its major tag that day:
  `actions/checkout` v7.0.1 `3d3c42e5aac5ba805825da76410c181273ba90b1`,
  `actions/upload-artifact` v7.0.2 `cf430e030ddbb5b0abf93d22962f4752f3646cd9`,
  `actions/download-artifact` v8.0.2
  `9000827ccba6bdab643e8b6fd33ac0654aef8333`, `taiki-e/install-action`
  v2.88.1 `68a389c788b2cd04016ce8c80ee23b80d2ab3d68` (T-210 read v2.88.0),
  `ilammy/setup-nasm` v1.5.2 `72793074d3c8cdda771dba85f6deafe00623038b` (an
  annotated tag). 43 uses pinned in the 13 workflows, each with its tag in a
  comment.
- `scripts/check-repo.py` fails a `uses:` that names no commit: 47 read, all
  pinned; the copy of `deny.yml` with `actions/checkout@v7` failed it with its
  line; `python scripts/check-repo.py --plant-empty` exit 1, each of the 8
  checks failing on an empty tree.
- binfmt: `images/binfmt/Dockerfile` (`qemu-v10.2.3`, index
  `sha256:400a4873b838d1b89194d982c45e5fb3cda4593fbfd7e08a02e76b03b21166f0`,
  Docker Hub's `latest` that day), in Dependabot's list, and
  `scripts/binfmt.sh`, which mounts `binfmt_misc` where no init system did:
  on this host a handler registered with none mounted lived only in its
  container. Here, from a clean state, it registered `qemu-riscv64` from the
  pinned image (Docker Hub answered 429; `mirror.gcr.io` served the same
  digest), and beta.2's published riscv64 binary then ran on this x86-64 host
  (`podssh 1.0.0-beta.2 (f7f97a58c5bc4940a886f7bc64ea3976798d0b7b)`).
  Planted, an install of another architecture: the script failed, exit 1,
  "the kernel lists no /proc/sys/fs/binfmt_misc/qemu-riscv64".
- The job `notes` (`contents: read`) installs cargo-about and git-cliff and
  uploads `THIRD-PARTY-LICENSES.md` and the list of the commits; `publish`
  downloads them, and runs `actions/checkout`, `actions/download-artifact`,
  `actions/attest`, Sigstore's `cosign-installer` and
  `actions/upload-artifact`, each pinned, and no other tool. The checksums
  cover the binaries, as before.
- NASM: when `setup-nasm` cannot set it up, aws-lc takes its prebuilt objects
  (`AWS_LC_SYS_PREBUILT_NASM=1`), with a warning, in the release and in CI's
  Windows jobs; the release's input `nasm=prebuilt` asks for them.
- `docs/development.md` ("Release builds") says which actions each job runs,
  and why `publish` runs no other tool.
- The Prove: the release workflow by hand with `nasm=prebuilt` at `33d8253`
  (run 41166843026, 04:01 to 04:15 UTC), each job passed: `notes` made
  `THIRD-PARTY-LICENSES.md` (400,567 bytes) and the list of 29 commits;
  `publish` downloaded them, ran no tool, and kept the files and the body as
  the artifact `release-dry-run`; the riscv64 job's "QEMU for riscv64" ran
  `scripts/binfmt.sh`, and the binary ran under it; the Windows x86-64 job
  skipped `setup-nasm`, built with the prebuilt objects, and its binary needs
  no C runtime DLL and ran its release check. The armv7 runner ran 32-bit ARM
  itself, so that job's QEMU step did not run (its own branch of the script is
  the riscv64 one with `arm`).

# T-341: Nothing watches the upstreams of the vendored crates

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 6.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

russh, which parses each byte that a server sends, is a copy in vendor/russh with a patch; so
are iroh's relay client and the Tailscale fork. Dependabot moves none of them, and no test shows
that `cargo deny` matches an advisory to a crate that comes from a path. The next fix of russh
would get no pull request, and maybe no red job.

## Premise

- Read: `[patch.crates-io]` puts vendor/russh and `PodUtils/podcrates:vendor/iroh-relay/` in the place of their
  releases (`Cargo.toml` lines 218-220 at `80e26fc`); russh's entries of the lock files have no source and no
  checksum, as a path package has none (`vendor/README.md` lines 133-134 at `80e26fc`); Dependabot's file says that
  an update of russh moves the patch by hand (`.github/dependabot.yml` lines 7-9 at `80e26fc`).
- Read: the copy of russh is the release 0.64.1 (`vendor/README.md` lines 90-92 at `80e26fc`), iroh-relay is 1.4.1
  (`vendor/README.md:222-226`), and the Tailscale fork is upstream's commit `f4781c4` of
  2026-09-29 with podssh's patch set (`vendor/README.md:12-24`).
- Read, through fetch.web.pkgforge.dev on 2026-10-31
  (https://github.com/rustsec/advisory-db/blob/main/crates/russh/RUSTSEC-2026-0154.md):
  RUSTSEC-2026-0154, an allocation whose size a peer sets, in russh's agent client and server
  (CVSS: availability high), dated 2026-05-15, patched from 0.60.3; 0.64.1 has the fix. The audit
  gave its date as 2026-06-02.
- Read: `cargo deny` checks the advisories of the lock on each push and each day
  (`.github/workflows/deny.yml:7-13`, `:36-37`).
- Inferred: cargo-deny matches an advisory to a package of crates.io's source, and may pass over
  a path package. Not measured.

## Approach

1. A job in the weekly workflow `upstream.yml` (T-339), with `contents: read`: crates.io's newest
   release of `russh` and of `iroh-relay` (its API's `max_stable_version`), and the head of the
   default branch of `tailscale/tailscale-rs`, each against what `vendor/README.md` names. Each
   section of `vendor/README.md` gets a line "Upstream read: VERSION on DATE", the newest upstream
   that a session judged. The job fails when the upstream differs from both, and names each.
2. The plant: a test makes a copy of advisory-db's layout in a scratch directory, with one
   advisory for `russh` whose `patched` is `>= 0.64.2`, and runs `cargo deny check advisories`
   against it (`db-path`, no fetch). The run must fail and name russh; a control with `>= 0.64.1`
   passes.
3. If cargo-deny passes over the path package (the plant passes), the job reads cargo-deny's copy
   of advisory-db for each vendored crate itself, and fails on an advisory whose `patched` leaves
   out the vendored version; the plant then runs against that check.
4. `vendor/README.md` and `docs/development.md` ("Updates") say what each watch reads, and what a
   session does when one fails.

## Decision

The line "Upstream read" won over a job that stays red until the copy moves: a session reads the
new upstream, judges it (a release that does not touch what podssh uses can wait), records it,
and the job is green again. A watch of each commit of the fork's upstream lost to the same line:
the head of the fork's upstream moves often (Inferred).

## Prove

```sh
export CARGO_BUILD_JOBS=4
gh workflow run upstream.yml
cargo deny --locked check advisories   # with the planted db-path: exit 1; the control: exit 0
```

Planted: the weekly job's "Upstream read" line set to an old version; the job fails and names
the crate. The plant of the advisory fails as step 2 says.

## Correction

The Premise's guess was right: cargo-deny passes over a path package. An advisory planted for
russh with `patched = [">= 0.64.2"]`, in a scratch advisory-db at the directory that cargo-deny
names for its database, passed `cargo deny --locked --offline check advisories` with 0.64.1 in
vendor/russh, and the same advisory for base64 failed it; so Approach item 3 holds, and the
plant of item 2 runs against its check. Approach item 1 named the head of tailscale-rs: the watch
reads its latest release, as tailscale-rs publishes releases (v0.6.1 of 2026-09-18 is the newest;
the vendored commit of 2026-09-29 is past it) and its head moved on 2026-10-31 again. The first
reading found russh 0.65.0 of 2026-10-25, which T-356 judges and moves to.

## Done

2026-10-31. Live in Actions at `80e26fc`: `upstream.yml`, run 41172620958, the job `vendored`
read russh 0.65.0, iroh-relay 1.4.1 and tailscale-rs 0.6.1 from the APIs and passed, and its
plant exited 1 naming russh; `deny.yml`, run 41172617035, passed with both new steps. Here:

- `scripts/check-vendored.py`: crates.io's `max_stable_version` of russh and iroh-relay, and
  tailscale-rs's latest release on GitHub, against each copy's manifest and the line "Upstream
  read" of its section of `vendor/README.md`; a section and its copy go together, or the run
  exits 2. Offline, on the answers read through fetch.web.pkgforge.dev and forge.web.pkgforge.dev
  (russh 0.65.0, iroh-relay 1.4.1, tailscale-rs v0.6.1): exit 0; `--plant-read first`, the
  line of russh as 0.0.0, exit 1 naming russh; iroh-relay at 1.5.0, exit 1 naming it; an answer
  missing, exit 2. `.github/workflows/upstream.yml` has the job `vendored`, each Monday and by
  hand, with its plant.
- `scripts/check-vendored-advisories.py`: cargo-deny's copy of advisory-db, for each package of
  `Cargo.lock` and `fuzz/Cargo.lock` with no source but podssh's own (russh, iroh-relay and the
  33 packages of the Tailscale fork today), with deny.toml's ignores and Cargo's reading of each
  requirement. On the database of 2026-10-30: exit 0. On the scratch database, the advisory of
  russh patched from 0.64.2: exit 1 naming RUSTSEC-2099-0001 and russh 0.64.1; patched from
  0.64.1: exit 0. `--self-test`: 17 requirements, and planted databases on a planted lock
  (patched past the version: 1; at it: 0; unaffected: 0; withdrawn: 0; no patched release: 1;
  ignored in deny.toml: 0; no database: 2), each as it must; its own plant, an ignore of the wrong
  id, failed it. `.github/workflows/deny.yml` runs both after cargo-deny, on each push and each
  day.
- `vendor/README.md` has the lines "Upstream read" (russh 0.65.0, judged for T-356; iroh-relay
  1.4.1; tailscale-rs v0.6.1) and says what each watch reads; `docs/development.md` ("Updates")
  says what a session does when one is red.


# T-343: The release takes Zig from one site, builds armv7 with an unchecked rust, and runs an unpinned schema check

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 8.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The riscv64 job downloads Zig from ziglang.org alone, a site that gives no uptime guarantee. The
armv7 job builds with the rust that Alpine ships, while the minimum Rust of the crates may rise
(Q48). The check of Dependabot's file runs whichever `check-jsonschema` PyPI serves that day.
Each can stop a release, or the gate, for a reason outside podssh.

## Premise

- Read: the riscv64 job pins Zig's version and SHA-256 and downloads it from ziglang.org
  (`.github/workflows/release.yml:321-327`; its download, `.github/workflows/release.yml` lines
  247-249 at `1a46970`).
- Read, through read.web.pkgforge.dev on 2026-10-31
  (https://ziglang.org/download/community-mirrors/): "The ziglang.org website does not offer any
  uptime or speed guarantees, meaning that your CI will sporadically fail or have slower runs if
  it hardcodes it as a download URL." The mirrors that
  https://ziglang.org/download/community-mirrors.txt lists serve the same file names, and each
  download must be checked; the pinned SHA-256 checks the exact bytes.
- Read: the armv7 job installs Alpine's own `rust` and `cargo` (`.github/workflows/release.yml:258-266`),
  in Alpine 3.24 (`images/armv7/Dockerfile`); the CLI declares Rust 1.89
  (`crates/podssh-cli/Cargo.toml:8`), and Q48 lets the minimum rise (`docs/decisions.md:87`).
  Inferred: Alpine 3.24's rust is 1.89 or later, as the job built `v1.0.0-beta.2`.
- Read: `pipx run check-jsonschema` names no version (`.github/workflows/build.yml` lines 175 and
  177 at `1a46970`).
- Read: the signatures use Sigstore's public instance (`.github/workflows/release.yml:693-729`).
  Inferred (the audit): an outage delays a release, and a run again repairs it.

## Approach

1. Zig: a copy of the list of mirrors in `scripts/` (a text file), read in a random order; from
   each mirror `zig-x86_64-linux-VERSION.tar.xz?source=podssh-release`, checked by `ZIG_SHA256`;
   ziglang.org last. A mirror that gives other bytes is named and passed over. The weekly watch of
   T-341 compares the copy with ziglang.org's list.
2. armv7: before the build, the job compares `rustc -V` with the highest `rust-version` of the
   crates that the binary builds (from `cargo metadata`), and stops with both named when Alpine's
   is lower.
3. check-jsonschema: a pinned version (`pipx run check-jsonschema==VERSION`); the weekly watch of
   T-341 reads PyPI's newest.
4. Sigstore: no change; `docs/development.md` ("Release builds") says that a signing step that
   failed is run again.

## Decision

2026-10-31: item 2 compares the rustc with the highest `rust-version` that a crate of the
workspace in the binary's graph declares (`cargo tree -p podssh-cli --features ...`, its crates
with a path), not with each dependency's. The workspace's crates declare what their dependencies
need (Q48), which the gate's steps msrv check on each push; and a dependency above them still
stops the build, as cargo names both versions. The alternative that lost: each `rust-version` of
`cargo metadata`, whose JSON Alpine's image has no reader for (no jq, no python), and whose graph
holds the crates of each target and of the tests, so that a crate that the binary never builds
would stop the release.

## Prove

```sh
python scripts/check-repo.py
gh workflow run release.yml --ref main   # a dry run by hand
```

The dry run passes with ziglang.org's address planted as a name that does not resolve: a mirror
served Zig, with the same SHA-256. A planted `rust-version` above Alpine's stops the armv7 job
with both versions named.

## Done

2026-10-31, partial: `scripts/fetch-zig.sh` reads the 17 mirrors of `scripts/zig-mirrors.txt`
(ziglang.org's list of the day) in a random order, then ziglang.org. Against a server of the
test's own, with the origin's name planted not to resolve: in 6 runs of 6 it took the mirror of
the right bytes, named the one that served other bytes and the one with no file, and with neither
a good mirror nor the origin it exited 1. Live, with ziglang.org planted as `ziglang.invalid`: the
mirror zig.tilok.dev served zig 0.16.0 with the pinned SHA-256, in 5 s. `scripts/check-rustc.sh`
passed here (rustc 1.99.0, the 1.91 of podssh-iroh with the feature iroh, the 1.89 of podssh-cli
without), and with podssh-iroh's `rust-version` planted at 1.150 it exited 1, naming both; the
armv7 job runs it before its build. check-jsonschema is pinned at 0.39.0, PyPI's newest of the
day. `scripts/check-release-tools.py` passed, and each of its plants (a mirror, a pin) exited 1;
the weekly `upstream.yml` runs it and its plants. `docs/development.md` says that a signing step
that failed is run again.

2026-10-31, done: the dry run of the release workflow by hand at `7e7650b` (run 41199469920)
passed each job. riscv64's job took zig 0.16.0 from the mirror pkg.alexrp.com with the pinned
SHA-256 (`fetch-zig: zig-x86_64-linux-0.16.0.tar.xz from https://pkg.alexrp.com/zig`), and
built; armv7's job printed `ok   rustc 1.96.1, at least the 1.91 that podssh-iroh declares
(features: iroh)` before its build; each binary passed the short form of the release check.

# T-355: Dependabot's updates of 2026-10-30 and 2026-10-31, and the curves' 0.14

**Source:** Azathothas/podssh#57 (Alpine 3.20 to 3.24 for the box,
2026-10-30), #64 (h2, proptest, rcgen and unicode-width), #65 (base64 0.22 to
0.23), #66 (toml 0.9 to 1.1), #67 (chacha20poly1305 0.10 to 0.11 in the
vendored tailscale-rs) and #68 (p384 0.13 to 0.14), Dependabot, 2026-10-31;
the operator's ruling of 2026-10-30 (`docs/decisions.md`): a session repairs
what an update breaks, and commits the update with the repair.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Six updates wait, two of them of a major version that may change an API, and
one of them the curves of podssh's own TLS provider. The curves' 0.13 line
brings crypto-bigint 0.5.5, whose advisory `deny.toml` ignores only because
the curves' 0.14 once needed a newer Rust than the library crates allowed.

## Premise

- Read: the root `Cargo.toml` asks for `p256` 0.13 and `p384` 0.13 for
  podssh-ws's provider; `deny.toml` ignores RUSTSEC-2026-0387 for the
  crypto-bigint 0.5.5 that they bring (`TODO/repo.md:3905-3908` says why:
  the curves' 0.14 needed Rust 1.87, above the library crates' 1.85 then).
  T-333 raised the library crates to 1.89 (the operator's ruling of Q48).
- Read: #68 moves `p384` alone; `p256` stays at 0.13 in the PR, so the copy
  of crypto-bigint 0.5.5 would stay. #66 moves `toml` (the facts file's
  parser, podssh-probe) to the 1.1 line that iroh already takes, and drops
  the copies of toml 0.9 and winnow 0.7 from the lock. #65 moves `base64` in
  the root `Cargo.toml` and in `vendor/tailscale-rs/Cargo.toml`; #67
  `chacha20poly1305` in `vendor/tailscale-rs/Cargo.toml`, a fork with local
  patches (`vendor/patches/`). #64 changes the lock only. #57 changes
  `images/box/Dockerfile`.
- Inferred: each pull request is closed by Dependabot once `main` holds its
  version, as T-330's were.

## Approach

1. One update at a time, each built and tested with the crates that it
   reaches, each repair beside it: #64; #66 (the facts' tests and
   `podssh relay spec`); #65 (each crate that encodes base64, and the build
   with the feature `ts`); #67 with the feature `ts`; #57 (the box's run,
   `scripts/test_in_box.sh`, or its build where the run waits for T-251).
2. The curves: `p256` and `p384` 0.14 together in podssh-ws's provider (the
   key exchange and the checks of ECDSA signatures), against the provider's
   tests and the TLS of the live relay; then crypto-bigint 0.5.5 leaves the
   tree, and its line leaves `deny.toml`.
3. `cargo deny --locked check` with each feature; `docs/STATUS.md` records
   each version.

## Decision

base64 0.23 is taken with `default-features = false, features = ["std"]`, in podssh's crates and
in the fork. Its default `simd-unsafe` adds SIMD engines, unsafe code with a choice of CPU at run
time, which podssh never selects: each of its 23 uses is a `general_purpose` engine, whose code
0.23 keeps; without the feature the crate is built under `forbid(unsafe_code)`. Lost: the
defaults of Dependabot's pull request, which gain nothing for inputs of a few KiB. The feature
`iroh` turns it on anyway, through hyper-util's own request for base64 (reqwest's proxy), so
there the engines are compiled and still unused.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws -p podssh-probe
cargo test --workspace
cargo deny --locked check advisories licenses bans sources
cargo tree -i crypto-bigint@0.5.5   # no such package
```

Each test passes; `deny` passes with no ignore of RUSTSEC-2026-0387.
Planted: a P-384 signature of the relay's chain with one byte changed; the
provider refuses it on 0.14 as on 0.13.

## Done

2026-10-31: done. #64 (19e30fb), #66 and #65 (1a9aefe), #68 with p256 (48a8744), #57 (4594d62)
and #67, each pull request closed with a comment.

- #64, the lock alone: unicode-width 0.2.2 to 0.2.3, proptest 1.11.0 to 1.12.0, h2 0.4.19 to
  0.4.20 and rcgen 0.14.7 to 0.14.10, applied onto russh 0.65.0's lock. `cargo test --locked`:
  podssh-relay with quick and pair, podssh-terminal and podssh-ws, 732 passed; the CLI's unit
  tests, 415 passed. The pull request is closed with a comment.
- #66, toml 0.9 to 1.1 for the facts files of podssh-probe, the line that iroh already takes: the
  lock drops toml 0.9.12, toml_datetime 0.7.5 and winnow 0.7.15, and fuzz/Cargo.lock takes the
  same toml 1.1.6. `cargo test -p podssh-probe`, 18 passed; the CLI's `relay_spec`, 3 passed, and
  its live test against the relay's contract, 1 passed; `scripts/check-relay-spec.py`, exit 0.
- #65, base64 0.22 to 0.23, in the root and in the fork (patch 0024, described in
  `vendor/tailscale-rs/LOCAL-PATCHES.md`, with the missing row of 0023), with no default
  features (the Decision). The 24 patches applied to an export of the fork's pinned commit give
  the shipped tree (`diff -r -q` names `LOCAL-PATCHES.md` alone). `cargo test --locked`:
  podssh-ws, podssh-relay, podssh-ssh and podssh-probe, 769 passed in 95 binaries; podssh-cli,
  1006 passed in 117; podssh-ts, 54 passed. `cargo deny --locked check advisories licenses bans
  sources`: exit 0. base64 0.22.1 stays for pem 3, which tokio-rustls-acme takes under the
  feature `iroh`.
- #68 with p256: p256 0.14.0 and p384 0.14.0 together in podssh-ws's provider. The lock drops the
  curves' whole 0.13 line, crypto-bigint 0.5.5 with it (and elliptic-curve 0.13.8, ecdsa 0.16.9,
  sec1 0.7.3 and six more), as does `fuzz/Cargo.lock`; `cargo tree -i crypto-bigint@0.5.5`
  matches no package, and `deny.toml`'s ignore of RUSTSEC-2026-0387 is gone: `cargo deny
  --locked check advisories licenses bans sources`, exit 0, and with `--features iroh` and
  `--features ts`. The code: the key exchange's public point through `ToSec1Point`
  (`to_sec1_point`, which 0.14 names in place of `to_encoded_point`); the tests draw their keys
  through p256's own `Generate`, with its feature `getrandom` in the dev-dependencies only, and
  build a key from a slice with `from_slice`. podssh-ws, 228 passed in 33 binaries, among them the
  live handshakes with the relay, whose chain holds a P-384 intermediate; podssh-relay's QUIC
  edge, 3 passed; podssh-cli, 1006 passed in 117 binaries. The test of P-384 now refuses a
  signature with one byte of `s` changed too; planted, a P-384 check that accepts each signature:
  two tests failed.
- #57, the box's Alpine 3.20 to 3.24 (`images/box/Dockerfile`, by the digest of the pull
  request). Both images that `scripts/test_in_box.sh` makes from it build on 3.24.3 (here with
  the session's proxy and its CA added to the build's bundle): the box with `openssh-client`,
  now `openssh-client-default` 10.3_p1-r1, and curl 8.23.0; the target with `openssh-server`
  10.3_p1-r1, less 702 and `procps`, now `procps-ng`. podssh against that sshd, OpenSSH_10.3p1, in
  a container on the loopback with `--direct`: logged in with a throwaway key, ran a command, and
  carried 20 MB with equal SHA-256. The box's own run waits for T-251: its proxy reaches the
  internet itself, and this container's only way out is its own proxy.
- #67, chacha20poly1305 0.10 to 0.11 in the Tailscale fork (patch 0025, in
  `vendor/tailscale-rs/LOCAL-PATCHES.md`): with its feature `zeroize`, which 0.11 needs to wipe a
  key; `ts_control_noise`, which pinned 0.10 apart and takes the keys of `ts_noise`, moves too, so
  the pull request alone could not build. The Noise of control and of WireGuard on aead 0.6's
  `AeadInOut`; `PacketMut` is aead 0.6's `Buffer` too, beside crypto_box's aead 0.5. Found and
  repaired in the same patch: a control record shorter than its tag underflowed its split and
  ended the process; it is refused now. The fork's own lock moves its optional russh 0.60.3 to
  0.60.1, as 0.60.3 pinned aead's release candidate (podssh never turns it on); snow keeps
  chacha20poly1305 0.10.1 in podssh's lock, which wipes its keys with no feature. Tests: the
  fork's `ts_noise`, `ts_tunnel`, `ts_packet` and `ts_control_noise`, 49 passed, its
  `test_zeroize` compiling; the short record refused, and with the check planted away the test
  panicked; the port's calls on 0.10.1 and on 0.11.0 give the same bytes (RFC 8439 2.8.2, and
  2000 cases with WireGuard's nonce, in a scratch crate); `cargo test -p podssh-ts`, 54 passed;
  the CLI with the feature `ts`, `--test ts_probe` 12 passed and `--test ts_behave` 9 passed;
  the 25 patches applied to the pinned commit give the shipped tree.
- 2026-10-31, after the close: GitHub reported one Dependabot alert at the push of 93e8031. 0025's
  update of the fork's own lock had moved its optional russh (the feature `ssh`, never on in
  podssh) to 0.60.1 and russh-cryptovec to 0.59.0, under RUSTSEC-2026-0153 and -0154, patched from
  0.60.3, which pins the aead release candidate that chacha20poly1305 0.11 cannot share. Patch 0026
  moves the feature to russh 0.65, as podssh, with its `channel_open_session` on the open's
  handle, and the lock's rustls, rustls-webpki, webpki-roots, webpki-root-certs and tokio to
  podssh's versions: `cargo deny --manifest-path vendor/tailscale-rs/Cargo.toml --locked check
  advisories` passes, where it failed on twelve advisories (eight older than 0025). The feature
  and its example build, the fork's four crates 50 passed, podssh's lock is unchanged, and the 26
  patches give the shipped tree.
- 2026-10-31: Dependabot's #77, pageant 0.2.4 to 0.2.5 in `fuzz/Cargo.lock` (an indirect
  dependency of russh on Windows), where the root lock already had 0.2.5: made on `main` by
  `cargo update --manifest-path fuzz/Cargo.toml -p pageant --precise 0.2.5`, and `cargo metadata
  --locked` of the fuzz crate passes; the pull request closed with a comment.

# T-360: Nothing reads `TODO/issues.md`: issues #59 to #63 have no row, and no check compares the map with GitHub

**Source:** GitHub #71 (Nemo-010, 2026-10-31), its first rule that nothing enforces, and its
Approach item 1.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The record asks that each GitHub issue be mapped to its entries in `TODO/issues.md`, and nothing
reads the map. Five issues of 2026-10-31, #59 to #63, have no place in it, and no check went
red: a session that reads the map to learn which requests wait does not see them.

## Premise

- Read: `TODO/RULES.md:101-102` says "Map each GitHub issue to its entries in"; an issue closes
  when each of its entries is done, and the map then says so (`TODO/RULES.md:104-109`).
- Read: the checker knows `issues.md` as a file of the record that holds no entries
  (`PodUtils/podssh:crates/podssh-todo/src/model.rs:23`); it reads its ids and its citations, as in each file of
  `TODO/` (`PodUtils/podssh:crates/podssh-todo/src/refs.rs:22-35`), and no number of an issue.
- Read, on GitHub on 2026-10-31: #59 is a survey of the carriers that need no relay of the
  operator's, and #60 to #63 are its four requests (a relay template, SSH on port 443 as a hop, a
  Shadowsocks road, and WARP and Arti). The map names none of them, and its line of pull requests
  names #52, #53, #57, #58 and #64 to #68 (`TODO/issues.md:143-146`). The issue's amendment says
  that #59 to #63 have entries, T-352 and T-353: those two come from the study of carriers of
  2026-10-31 (`docs/carriers.md`), name no issue, and hold #63's two roads; #59 to #62 have none.
- Read: a weekly job of CI already reads the network for a watch of the tree, and stays red until
  a session moves the copy that it compares (`.github/workflows/upstream.yml`, T-341).

## Approach

1. A list of the repository's numbers, each an issue or a pull request with its state, in a text
   file of the record that `cargo todo check` reads; a session moves it when it maps an issue.
2. `cargo todo check` reads the numbers that the map names: the first cell of each row of its
   tables, the head of each paragraph of the requests with reports (`**#18, ...**`), and the line
   of pull requests with its ranges (`#37 to #50`). Each issue of the list has one place in the
   map; each pull request is in that line; a number in two places, or in none, is a problem that
   names it.
3. The State of a row begins with the state of its issue in the list, `open` or `closed`.
4. A scheduled job of CI (a workflow record-issues.yml), each day and by hand, as the watch of
   T-341: `gh issue list` and `gh pr list` against the list; a difference fails the job and names each number, and a session
   then maps it and moves the list. Its plant: a number dropped from the list.
5. The first finding of the check, #59 to #63: their triage, as `TODO/RULES.md` says, unless a
   triage of them is in the record first.

## Decision

The list in the tree won over a call to GitHub in `cargo todo check`: the gate runs with no
network and no token, and a check that needs GitHub is a check that the gate skips. The live
comparison runs in its own job, as the watch of the vendored crates does (T-341). Lost: GitHub at
each push alone, which leaves `cargo todo check` blind where a session runs it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-todo
cargo todo check
gh workflow run record-issues.yml
```

Planted: an issue's row removed from `TODO/issues.md`; the check names its number. A number
named twice; the check names it. A closed issue whose row says open; the check names it. In the
job: a number removed from the list; the run fails and names it.

## Correction

2026-10-31: #59 to #63 have rows in the map since the triage of this day (task "the triagers'
entries"), so Approach item 5 was done when this entry was taken: the first run of the check
found each of the five in its place. It found instead two issues with two places, #59 and #63,
a row each and the bold head of a paragraph of detail; the two heads now begin with words, and
the row is the place.

## Done

2026-10-31: `TODO/github.txt` lists each of GitHub's 77 numbers (53 issues, 24 pull requests)
with its state, made from GitHub's own lists of the day; `cargo todo check` holds the map to it
(`PodUtils/podssh:crates/podssh-todo/src/github.rs`): each issue in one place, a row of a table or the bold head
of a paragraph; each pull request in the map's line of them, its ranges read; the State of a row
beginning with the issue's state; and no number that the list does not hold.

- Tests: on the record's own files, the map agrees with the list; planted, a row removed ("issue
  #70 has no place in the map"), a row twice ("has 2 places"), a closed issue's row saying open
  ("is closed on GitHub, and its row says \"open\""), #77 out of the line of pull requests, and
  #70 out of the list ("the map names #70, which TODO/github.txt does not hold"): each named.
  `cargo test -p podssh-todo`, 93 passed; clippy `-D warnings` clean.
- The daily job `.github/workflows/record-issues.yml` runs `scripts/check-github-numbers.py`,
  which compares the list with `gh issue list` and `gh pr list` (a merged pull request is
  closed), and its plant: a number dropped, which must exit 1. Here, with GitHub's lists of the
  day as files: exit 0 ("holds GitHub's 77 numbers"); with #1 dropped, exit 1, naming it; with an
  issue #78 that the list does not hold, exit 1, naming it. Its first run on GitHub, by hand
  (run 41193184671 at 34ce8ab): passed, the list holding GitHub's numbers, and the plant exited 1.
- `TODO/RULES.md` says to move the list with each mapping, closing and pull request.


# T-361: A Prove may name a test target or a script that no longer exists, and the record's check passes

**Source:** GitHub #71 (Nemo-010, 2026-10-31), its second rule that nothing enforces, and its
Approach item 2.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`cargo todo check` asks of a Prove only that it holds a backtick. A Prove names its tests by
crate and target; when a target moves, the Prove of a done entry names nothing, and a session
that runs it again meets an error that the record did not show. Six done entries name a target
that does not exist today.

## Premise

- Read: the check of a Prove is that its body holds a backtick
  (`PodUtils/podssh:crates/podssh-todo/src/check.rs:325-329`); a line in a fenced block is no citation
  (`PodUtils/podssh:crates/podssh-todo/src/refs.rs:96-99`), and the commands of a Prove are in one.
- Measured on 2026-10-31, with a script of this triage over the `## Prove` of each entry: each
  `cargo test -p CRATE --test NAME` against the crate's `tests/` and its `[[test]]` targets, and
  each `scripts/` path. Five done entries name `-p podssh-transport` (T-071, T-072, T-073, T-075
  and T-076; the first is `TODO/transport.md:70`), a crate that T-082 moved into `podssh-relay`;
  T-136 names `--test cp_resume` (`TODO/copy.md:551`), which its Correction calls the unit tests
  of a module (`TODO/copy.md:574-577`). T-102 names a test of the vendored Tailscale fork, which
  exists (`vendor/tailscale-rs/ts_control/tests/logout.rs`). 41 open or blocked entries name the
  targets that their work will write.

## Approach

1. `cargo todo check` reads each `cargo test` line of the Prove of a done entry: each `-p CRATE`
   is a package of the workspace, of `fuzz/` or of `vendor/`, and each `--test NAME` a target of
   one of them, a file of its `tests/` or a `[[test]]` of its manifest; each `scripts/` path in
   the Prove's block exists. A problem names the entry, the line and the target.
2. An open, partial or blocked entry names the targets that its work will write: they are read
   once the entry is done, and `cargo todo set T-NNN done` refuses a Prove whose target does not
   exist, with its name.
3. A done entry keeps the Prove that ran: a target that moved is named, with where it went, in
   the entry's `## Correction`, and the check takes a target that the Correction names. T-071,
   T-072, T-073, T-075 and T-076 each get a Correction for the move of T-082; T-136's names its
   own already.
4. `TODO/RULES.md` says that a change which renames a test target corrects each done Prove that
   names it, as a citation moves with its file.

## Decision

A Correction for a target that moved won over an edit of the Prove: a Prove of a done entry is
what ran when the entry closed (`TODO/RULES.md:41-50`). Lost: a read of the Proves of open
entries too, whose targets the work has not written yet; and a run of each Prove, which is the
gate's work, not the record's.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-todo
cargo todo check
```

Planted: a done entry's `--test` renamed to one that does not exist; the check names the entry,
the line and the target. A `scripts/` path of a done Prove renamed; the check names it. The
control: the record with the five Corrections passes, and `cargo todo set` refuses to close an
entry whose Prove names a target that does not exist.

## Correction

2026-10-31: eight done entries named `-p podssh-transport`, not five: T-069, T-071, T-072, T-073,
T-074, T-075, T-076 and T-077, as the check reads each line of a Prove, its prose among them,
where the triage's script read its commands. Each has a Correction for the move of T-082 now.

## Done

2026-10-31: `cargo todo check` reads the Prove of each done entry
(`PodUtils/podssh:crates/podssh-todo/src/prove.rs`): each `-p`/`--package` of its `cargo test` commands is a
package of the tree (the workspace's crates, `fuzz/`, `vendor/` and its crates), each `--test` a
file of a `tests/` of one of them or a `[[test]]` of its manifest, and each `scripts/` path
exists; a target that the entry's `## Correction` names is taken. `cargo todo set T-NNN done`
refuses a Prove whose target does not exist, with its name.

- Its first run named the eight entries of the Correction above; each got a Correction for the
  move of T-082 into `podssh-relay`. T-136's `cp_resume` is taken, as its Correction names it.
- Tests (`PodUtils/podssh:crates/podssh-todo/tests/prove.rs`, on the checker's own tree, which now holds the
  manifest and a test of its package `x`): the control, and a `--test` that exists, pass; planted,
  a `--test gone` ("TODO/area.md:84: T-003: its Prove names the test target gone"), and a
  script that does not exist (check.sh of the tree's scripts), are named; a target that the Correction names is taken;
  `set` refuses to close T-001 with a Prove that names `gone`, and closes it once the target
  exists. `cargo test -p podssh-todo`, 101 passed; clippy `-D warnings` clean.
- `TODO/RULES.md` says that a change which renames a target corrects each done Prove.


# T-362: A claim that something is not built yet carries no date or entry, and a status beside an id is not checked

**Source:** GitHub #71 (Nemo-010, 2026-10-31), its five statements and its Approach items 4 and
5.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Four statements on the pages that a session reads first said that a built part did not exist:
reverse mode, the reverse node and operator, the run in a real sandbox, and the command of the
IRC client. Each citation near them resolved, so `cargo todo check` saw nothing. A claim of "not
yet" goes stale on the day its work is done, in a file that the work did not touch; so does a
status written beside an id, as "T-252, partial" of a done entry in `docs/STATUS.md`. The triage
of GitHub #69 to #72 corrected these; nothing finds the next.

## Premise

- Read, at `8554930`: `docs/architecture.md` said that "reverse mode does not exist yet";
  `docs/design.md` gave "A reverse node and operator" first of what podssh "does not yet have",
  and said that "the real sandbox is not run yet"; `docs/irc.md` said "No command uses the IRC
  client yet", with T-097 and T-098 as its known defects; `docs/STATUS.md` said "Over IRC too
  (T-252, partial)". Each part is built: the reverse road (`docs/STATUS.md:170`, `:179`), two runs
  in real sandboxes (T-001; `docs/STATUS.md:513-538`), and `podssh chat --irc` (T-252, done, as
  T-097 and T-098 are). Of the same kind: `docs/design.md`'s summary and the head of its section
  4, and the row of `podssh-terminal` in `docs/architecture.md`. The triage's commit corrected
  each in place.
- Read, by `grep -w yet` over `docs/`, `README.md`, `AGENTS.md` and `SECURITY.md` on 2026-10-31,
  after the corrections: 19 lines with no date and no id on them. Most are true today, as of the
  work that the operator holds (Q32); some state nothing of podssh, as "not whole yet"
  (`docs/cli.md:2449`) and "did not act on yet" (`docs/cli.md:2000`).
- Read: the checker reads the ids of these documents and the citations of `TODO/` alone
  (`PodUtils/podssh:crates/podssh-todo/src/refs.rs:22-35`); it reads no sentence of a document.
- Read: the fifth statement of GitHub #71, the comment of the facts file that the relay's frame
  cap is never compiled in, is T-342's: its Premise reads that line, and its Approach item 5
  corrects it with the code (`TODO/relay.md:2137-2140`).

## Approach

1. `cargo todo check` reads each line of `docs/`, `README.md`, `AGENTS.md` and `SECURITY.md`
   outside fenced blocks for the word "yet": its paragraph names an entry that is not done, or a
   date; else a problem names the line. A done entry named beside "yet" is a problem too: the
   claim is stale, or names the wrong entry.
2. A "yet" that states nothing of podssh's state is written with no "yet": four today
   (`docs/design.md` lines 14 and 779 at `93f11b3`; `docs/cli.md` lines 708 and 982 at `93f11b3`).
   The others that the first run finds
   get their entry or a date, or are corrected, in the same change.
3. A status written beside an id in those documents (`T-NNN, partial`, `(T-NNN, open)`) agrees
   with the index, unless its paragraph reads at a date or at a commit, as the record's readings
   do (`TODO/RULES.md:159-164`): "T-099, partial" of 2026-10-10 is such a reading
   (`docs/STATUS.md:919`).
4. `TODO/RULES.md` says it, beside the rules of citations.

## Decision

The word "yet" won over the issue's four phrases ("not yet", "does not exist yet", "No command
uses", "(not used yet)"), which miss "the real sandbox is not run yet", one of its own five; and
over a list of verbs of state, which misses "does not read it yet" (`docs/terminal.md` line 339
at `93f11b3`). A
claim that is true today passes with its entry or a date, which says when to read it again.
Lost: a check of truth, which no checker makes; the entry and the date make a stale claim
findable, not impossible.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-todo
cargo todo check
```

Planted, each in a copy of the tree: the four statements put back, and "T-252, partial"; the
check names each, and passes once each is restored. A "yet" with a done entry beside it; the
check names both.

## Done

2026-10-31: `cargo todo check` reads the claims of `docs/`, `README.md`, `AGENTS.md` and
`SECURITY.md` (`PodUtils/podssh:crates/podssh-todo/src/claims.rs`): each "yet" outside fenced blocks and code
spans is in a unit, a paragraph, an item of a list or a row of a table, that names an entry that is
not done, or a date or a commit, and a done entry beside it is named; each status beside an id
agrees with the index, unless its unit reads at a date or a commit. The release notes are
readings at their tags. A "yet" in a code span quotes what podssh prints, as `(not implemented
yet)` in `docs/STATUS.md`'s row of T-233, and claims nothing. Its first run named 19 lines, as the
Premise counted: four said with no "yet", as item 2 asked, and the others given their entry (T-107,
T-111, T-348), a date, or corrected; one was stale, `docs/STATUS.md`'s row of T-239, where `-W
/tmp/sock` works since T-040. `cargo test -p podssh-todo` passed 111: on the checker's own tree, a
"yet" with no entry or date, one beside a done entry, and a status that the index does not give,
each named with its line, and each passing once right. Planted on the real tree: the four
statements of GitHub #71 put back and "T-252, partial", each named, and the check passed once they
were removed; with the check disconnected, three of the four tests failed. `TODO/RULES.md` says
the rule.

# T-386: Dependabot's updates of 2026-11-01: the digest 0.11 line, rand 0.10 and Tailscale 1.104

**Source:** Azathothas/podssh#78 (the stand-in tailnet's tailscale image v1.98.10 to v1.104.4),
#79 (aws-lc-rs 1.19, aws-lc-sys 0.47, toml 1.1.8 and the rest of the minor and patch group),
#80 (rand 0.8 to 0.10), #81 (sha2 0.10 to 0.11) and #82 (hmac 0.12 to 0.13), Dependabot,
2026-11-01; the operator's ruling of 2026-10-30 (`docs/decisions.md`): a session repairs what an
update breaks, and commits the update with the repair.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Five updates wait. Three move the workspace's crypto crates to the line that russh, the curves'
0.14 and podssh-ssh's own `hmac` already take (digest 0.11, rand_core 0.10), and each of the three
pull requests alone cannot build: `hmac` 0.13 needs a hash of digest 0.11, `sha2` 0.11 needs an
`hmac` and an `hkdf` of digest 0.11, and rand 0.10 renamed the generator of the operating system.
The image's pull request moves the stand-in tailnet past the newest client version that its
headscale names.

## Premise

- Read: the root `Cargo.toml` asks for `sha2` 0.10, `hmac` 0.12, `hkdf` 0.12 and `rand` 0.8
  (features `std` and `std_rng`); podssh-ssh and podssh-cli ask for `hmac` 0.13, `sha1` 0.11 and
  `rand` 0.10 on their own, with a comment that the workspace's line stays for ed25519-dalek 2
  and snow. Each new version is in `Cargo.lock` already, for russh or the curves.
- Read: podssh-ws's RSA verifier takes `rsa` 0.9, whose `Pkcs1v15Sign::new` and `Pss::new` take a
  hash of digest 0.10 (`PodUtils/podssh:crates/podssh-ws/src/crypto/rsa_sig.rs`).
- Read: `images/tailscale/Dockerfile` pins v1.98.10, "the newest release whose capability version
  headscale 0.29.7 names in its table of client versions".
- Inferred: each pull request is closed by Dependabot once `main` holds its version, as T-355's
  were.

## Approach

1. #79, the lock alone: build, the tests of the crates that it reaches (aws-lc-rs for russh's
   keys, toml for the facts and Arti's configuration).
2. #81 with #82 and `hkdf` 0.13 together, in one step: each crate that hashes, MACs or derives;
   the RSA verifier keeps a hash of rsa 0.9's digest line under a name of its own until `rsa`
   0.10 is stable. The known answers of `PodUtils/podssh:crates/podssh-ws/tests/crypto_vectors.rs`, the TLS of
   the live relay, the DERP keys and the resumable layer's secrets.
3. #80: the workspace's `rand` 0.10 with the features that give the generator of the operating
   system and the thread's generator, one version for each crate.
4. #78: the harness `scripts/ts-headscale.sh` in Actions on the new image; taken if each run
   passes with headscale 0.29.7, else the pull request is answered with the run.
5. `cargo deny --locked check`; `docs/STATUS.md` records each version.

## Decision

The three crates of the digest line move together in one change (#81, #82 and `hkdf` 0.13,
with podssh-ws's `sha1` 0.11 for Shadowsocks' HKDF-SHA1), since none of them builds alone. Lost:
one commit for each pull request, as T-355 made; each pull request alone fails to compile.

rsa 0.9 keeps SHA-2 of its own digest line, `sha2-rsa` (`package = "sha2"`, 0.10), in podssh-ws's
RSA verifier alone. Lost: rsa 0.10, still a release candidate (0.10.0-rc.18 in the lock, for
another crate), which a verifier of each TLS handshake should not take; and the PKCS #1 prefix
and PSS by hand around a hash of 0.11, which would trade the crate's checked padding for code of
podssh's own. sha2 0.10 stays in the tree anyway, for ed25519-dalek 2 and snow.

`zeroize` on `sha2` and `hmac`, new to podssh: a hash's state, and so each HMAC's keyed inner
and outer states, is wiped when it is dropped, as T-377 asked of each cipher's key. Lost:
nothing measurable; the wipe is a write of a few hundred bytes for each dropped state.

rand 0.10 is one version for each crate, the workspace's, with `std` and `thread_rng` (which
brings `std_rng` and `sys_rng`), the set that podssh-ssh and podssh-cli took on their own.
Lost: `rand::RngCore` as the bound of podssh-ws's `fill_from`: it takes a `TryCryptoRng` now, a
fallible source that says it is fit for keys, which a planted source must declare too.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-core -p podssh-probe
cargo test -p podssh-cli
cargo deny --locked check advisories licenses bans sources
```

Each test passes, the known answers among them. Planted: one byte of an HMAC-SHA-256 key changed
in the known-answer test fails it on the new line.

## Done

2026-11-01: done. #79 (cfa2a64); #78, #80, #81 and #82 in the commit of this Done, each pull
request closed with a comment.

- #79, the lock alone: aws-lc-rs 1.18.2 to 1.19.0, aws-lc-sys 0.46.0 to 0.47.0, toml 1.1.6 to
  1.1.8 with serde_spanned 1.1.2, toml_parser 1.1.5 and toml_writer 1.1.3, and itertools 0.15 for
  one proc-macro crate. `cargo test --locked -p podssh-ssh -p podssh-probe` (russh's keys on
  aws-lc-rs, the facts files on toml): 323 passed, 1 ignored, in 14 binaries. `fuzz/Cargo.lock`
  takes the same versions.
- #81, #82 and #80 together (the Decision): the workspace's `sha2` 0.11 and `hmac` 0.13, each with
  `zeroize`, `hkdf` 0.13, and `rand` 0.10 with `std` and `thread_rng`; podssh-ssh and podssh-cli
  take the workspace's `hmac` and `rand` in place of their own; podssh-ws's Shadowsocks HKDF-SHA1
  takes `sha1` 0.11, and its RSA verifier SHA-2 of rsa 0.9's line as `sha2-rsa`. The code: rand
  0.10's `SysRng` and `TryRng` in place of `OsRng` and `RngCore` (podssh-ws's random source,
  the resumable layer's entropy, the QUIC reset key), `rand::rng().random_range` for the backoff's
  jitter, and `KeyInit` in scope for `Hmac::new_from_slice`. podssh-ws's `fill_from` takes a
  `TryCryptoRng`. The lock moves 11 dependency lines and drops no package: rand 0.8, hkdf 0.12 and
  sha2 0.10 stay for other crates; `fuzz/Cargo.lock` drops hmac 0.12 and hkdf 0.12.
- Found at the merge: podssh-ws's scan of its sources (`tests/random_source.rs`) refused `OsRng`
  outside `crypto/random.rs`, a name that rand 0.10 no longer has, so it would have passed a read
  of the OS anywhere. It refuses `OsRng`, `SysRng`, `rand::rng(`, `thread_rng` and `ThreadRng`
  now; planted, a `SysRng` in `crypto/hash.rs` failed it by name.
- Tests: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-core -p
  podssh-probe`, 1026 passed, 0 failed, 14 ignored, in 123 binaries (the RSA verifier against
  OpenSSL's signatures among them); `cargo test --locked -p podssh-cli`, 1178 passed, 0 failed,
  49 ignored, in 137 binaries. `cargo check` and clippy `-D warnings` of the workspace, and of
  podssh-cli with `iroh`, `warp`, `tor` and `ts`: clean; rustfmt: clean. `cargo deny --locked
  check advisories licenses bans sources`, plain and with each of `iroh`, `ts`, `tor` and `warp`:
  ok. Planted, an HMAC key with its first byte changed in podssh-ws's HMAC: 2 of the 18 known
  answers of `crypto_vectors` failed (RFC 4231).
- #78, the stand-in tailnet's tailscale image v1.104.4 (`images/tailscale/Dockerfile`, by the pull
  request's digest): `ts-headscale.yml` on the pull request's branch (run 41279767562), 14
  passed, 0 failed, 0 not run, the live relay's three runs among them, against headscale 0.29.7,
  whose table of client versions ends at an older release.

# T-594: `docs/STATUS.md` reads `main` and never says so: the exit node reads as working, and the release has none

**Source:** GitHub #121 (a tester's agent, 2026-11-02): with `podssh 1.0.0 (35a0d19)`,
`podssh exit --help` is an unknown subcommand and `node --help` has no `--exit`, where
`docs/STATUS.md` says that the exit node works (T-431); the tester planned on it, and found no
newer release. It asks for a line at the page's head, the release of each row, and words for an
unknown subcommand. Read at `3bb42ea`.
**Category:** docs
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A user reads `docs/STATUS.md`, plans around a command, and the newest release lacks it: the page
measures `main` and says so nowhere, nor which of its rows a release holds. An unknown subcommand
names no version and no way to a newer release. Docs.

## Premise

- Read: the page's head says that it "gives the measured state of podssh" (line 3 of
  `docs/STATUS.md` at `38f424c`), with no word of `main` or of a release; the README sends a
  reader to it for the measured state (lines 24-25 of `README.md` at `38f424c`).
- Read: the exit's row (`docs/STATUS.md:173`) says "drafted and merged 2026-11-02" and **Works**.
  Measured: its commit `0b07025` is not in `v1.0.0` (`git merge-base --is-ancestor 0b07025
  35a0d19` exits 1). The notes of `v1.0.1` (T-584, partial) say that it carries the work of M10
  that `main` holds since `v1.0.0` (`docs/releases/v1.0.1.md:5-6`).
- Read: an unknown subcommand's words list this binary's subcommands, with no version
  (`crates/podssh-cli/src/refuse.rs:167-170`).
- Read: `podssh serve` is M5 in `docs/ROADMAP.md:179`, and the operator holds its entries (T-107
  to T-113, Q32); the roadmap gives milestones, not releases, and its line says no hold.

## Approach

1. The page's head: "This page reads `main`. The newest release is `vX.Y.Z` (DATE, COMMIT); a row
   of work that it does not hold says unreleased in its first cell; `podssh --version` names a
   binary's commit". The README's pointer says the same in one sentence.
2. Each row of a command, a flag or a road names the first release that holds it, or
   `unreleased`. The release step of `docs/development.md` ("Release builds") moves each
   `unreleased` row whose commit the new tag holds (`git tag --contains`) to the tag's name, in the
   commit after the tag.
3. A check in `scripts/check-repo.py`: a row of the page's tables whose first cell has a date on
   or after the date that the head gives for the newest release, and no release's name, must say
   `unreleased`. It reads no git, so a checkout of depth 1 checks the same; its floor fails on an
   empty table, as each check's does (T-223).
4. An unknown subcommand's words end with the version and the way to a newer one: "this is podssh
   1.0.0 (35a0d19); a newer release may have it: podssh update --check". A binary cannot name a
   later release's commands, so no list of them.
5. The first line of M5 in `docs/ROADMAP.md` says that the operator holds its entries (Q32).

## Decision

For the operator to confirm (Q86), a rule of the documents: STATUS stays the page of `main`, its
rows marked by release, not a page of the release. Lost: a page of the newest release, which a
session could not update in each commit, as rule 6 of `AGENTS.md` asks; the release of each row
read by `git tag --contains` at each check, which a shallow checkout cannot answer; and a mark by
hand with no check, which goes stale as the claims of "yet" did (T-362).

The form of the mark and the reach of the check (2026-11-03, the draft): the mark is a label at
the head of the row's first cell, `` `v1.0.1`: `` or `` `unreleased`: ``, which a reader of a table
sees first and which leaves a quote of the row's text whole; a row with no mark is in `v1.0.0`.
The check holds each row whose first cell is dated 2026-11-02 or later, the first day after
`v1.0.0`'s commit, not only those of the newest release's date, so that the rows of `v1.0.1` and
`v1.1.0-beta.1` keep their marks; it fails a row that says `unreleased` with a date before the
newest release's, as the release step left it; and a mark must name a release that has its notes
in `docs/releases/`. A row with no date in its first cell (a command that `v1.0.0` holds, whose
later sentences have their own dates) needs no mark, and the head says that a sentence dated
after a release can tell of work that it lacks. Lost: the mark at the end of the first cell, which
a long cell buries; each date of a row read, which would mark a row of an old command
`unreleased` for one new sentence; and the head's own list of each release with its date, as the
notes of `docs/releases/` give the names and the head gives the newest one's date. An unknown
subcommand's last line names the build; a word shaped as a host, which no release would take as a
subcommand, gets none.

## Prove

```sh
export CARGO_BUILD_JOBS=4
python scripts/check-repo.py
cargo test -p podssh-cli --lib refuse
```

The check passes on the page with its marks. The words of an unknown subcommand name the
version and `podssh update --check` (the lib's tests of `refuse`). Planted: `t594-unmarked-row`
(a row of a date after the newest release, with no mark, in the page): the check fails, and names
the row's line.

## Correction

Read at `38f424c` (2026-11-03): since the entry was written, `v1.0.1` (`6ece1f9`) and
`v1.1.0-beta.1` (`5d95e5f`, published at 08:31 UTC) are out, and each holds the exit:
`git merge-base --is-ancestor 0b07025 6ece1f9` exits 0. The tester's case is now answered by an
update; the page still said nothing of `main` or of the releases, and T-584 is done. The words
that list the subcommands are at `crates/podssh-cli/src/refuse.rs:172-176`; the premise's lines are
the arm of an unknown word with no close subcommand. The build image has no Python, so the plant
installs it first (SETUP), as T-430's plant does.

## Done

Drafted 2026-11-03 (built nothing; the main session merges and measures it):

- `docs/STATUS.md`: the head says that the page reads `main`, names the newest release
  (`v1.1.0-beta.1`, 2026-11-03, at `5d95e5f`) and the newest that is not a beta (`v1.0.1`), the
  rule of the marks, `podssh --version` and `podssh update --check`, and that the release binaries
  build `iroh` and `warp`, not `ts` or `tor`; the summary names `v1.1.0-beta.1`. Each of the 49
  rows of work dated after `v1.0.0` begins with its first release, read from git (the commit that
  added the row, `git log --reverse -S`, then `git merge-base --is-ancestor` against `35a0d19`,
  `6ece1f9` and `5d95e5f`): 30 `v1.0.1`, 3 `v1.1.0-beta.1` (T-593, T-588, T-586), 16
  `unreleased` (T-595, T-561, T-562, T-489, T-483, T-488, T-590, T-474, T-472, T-481, T-485,
  T-587, T-589, T-591, T-564, and this entry's row). No row dated before 2026-11-02 came after
  `35a0d19`.
- `scripts/repo_status.py` (new) and `scripts/check-repo.py` (its check 11): the scan of the marks,
  with its floor of 100 rows and three planted rows in its own page (a row after the release with
  no mark, a stale `unreleased`, the mark of a release with no notes); `scripts/plants/t594-unmarked-row.patch`
  and `.plant`, a row dated 2026-11-04 with no mark at the end of the table of commands.
- `crates/podssh-cli/src/refuse.rs`: the refusal of an unknown subcommand ends with "This is podssh
  VERSION (COMMIT); a newer release may have it: podssh update --check", but for a word shaped as
  a host; the test `an_unknown_subcommand_names_the_version_and_a_newer_release`.
- `README.md`: its pointer says that the page is of `main` and that a row names its release.
- `docs/development.md`: the check in "Checks" and its floor; step 4 of "Release builds", the
  marks moved in the commit after a tag.
- `docs/ROADMAP.md`: M5's first line says that the operator holds its entries (Q32), and that no
  release has `podssh serve`.

Measured here, 2026-11-03: `python3 scripts/check-repo.py` passed (536 rows read, 52 marked,
three planted rows found); `--plant-empty` exited 1, each of the 11 checks failing on an empty
tree; with the plant's patch applied, the check failed and named the planted row's line, and the
patch reverted. At the merge (2026-11-03): `cargo test -p podssh-cli --lib refuse`: 79 passed;
`sh scripts/plant-each.sh --here t594-unmarked-row`: caught; the plant in the build image
(`plants.yml`, group `record`) waits (Q88). The rows that the work of 2026-11-03 added after this
draft's base were marked at the merge the same way, from git (`unreleased`, or `v1.1.0-beta.1` for
T-586's).

# T-597: Dependabot's updates of 2026-11-02: Python 3.15 for the box's proxy, the build image's digest, sha2 0.11.1 and simple-dns 0.13

**Source:** Azathothas/podssh#119 (`library/python` 3.12-alpine to 3.15-alpine in
`images/box-proxy`), #120 (`library/rust` `1-alpine` from the digest `0cce0a5` to `7e9e2d0` in
`images/build`), #122 (sha2 0.11.0 to 0.11.1, the minor and patch group) and #123 (simple-dns
0.12.0 to 0.13.0), Dependabot, 2026-11-02; the operator's ruling of 2026-10-30
(`docs/decisions.md`): a session repairs what an update breaks, and commits the update with the
repair.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Four updates wait. One of them cannot go alone: `podssh-iroh` takes the simple-dns that iroh-dns
builds with, so that its DNS packets and iroh's are of one type.

## Premise

- Read: `images/box-proxy/Dockerfile:3` pins `python:3.12-alpine` by its digest, the image of the
  box's CONNECT proxy (`scripts/box/proxy.py`), which `scripts/test_in_box.sh` and
  `scripts/chat-in-boxes.sh` build; `images/build/Dockerfile:6` pins `rust:1-alpine` by the digest
  `0cce0a5...`, the gate's image.
- Read: the workspace asks for `sha2` 0.11 (`Cargo.toml:142`), and the lock holds 0.11.0; 0.11.1
  needs Rust 1.88, under the workspace's 1.89 (`Cargo.toml:55`, Q48).
- Read: `PodUtils/podcrates:crates/pod-iroh/Cargo.toml` takes `simple-dns` 0.12, "the simple-dns that
  iroh-dns builds and reads with, so no crate is added"; iroh-dns 1.4.1, which the lock holds,
  takes simple-dns 0.12.0, the lock's only version.
- Inferred: Dependabot closes each pull request once `main` holds its version, as T-386's were.

## Approach

1. #122, the lock alone: the tests of each crate that hashes (podssh-ws's known answers, the
   relay's, the SSH client's).
2. #120: the gate in the new image (`sh scripts/dev.sh check`, one build at a time), then the
   digest committed.
3. #119: the box's proxy on Python 3.15, by `scripts/test_in_box.sh` and the chat in the boxes.
4. #123 waits for an iroh-dns that takes simple-dns 0.13; its pull request is answered with that
   reason, and `podssh-iroh`'s pin moves with iroh-dns's, as its comment says.
5. `cargo deny --locked check`; `docs/STATUS.md` records each version.

## Decision

#123 stays out until iroh-dns moves: a second simple-dns in the build would give `podssh-iroh` a
packet type that iroh-dns does not read, and one crate more. Lost: a patch of iroh-dns, a fork of
a crate for a minor update.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-core -p podssh-probe
sh scripts/dev.sh check
sh scripts/test_in_box.sh
```

Each passes on the new versions. Planted: one byte of an HMAC-SHA-256 key changed in the
known-answer test fails it on sha2 0.11.1, as in T-386.

## Done

2026-11-03.

- #122: `Cargo.lock` takes sha2 0.11.1 and nothing else. This host's cargo, with the workspace's
  `incompatible-rust-versions = "fallback"`, also moved `data-encoding-macro-internal`'s syn and
  `tempfile`'s getrandom to older versions in the same update; those two lines are kept as the lock
  had them. `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-core -p
  podssh-probe --no-fail-fast`: 1261 passed, 0 failed. Planted, one byte of the HMAC-SHA-256 key of RFC
  4231's first case: `crypto_vectors` failed at its digest.
- #120: `images/build/Dockerfile` takes the digest `7e9e2d0...` of `rust:1-alpine`, rustc 1.99.1
  (58cf8f9c3 2026-10-13). The gate in it, dispatched on `draft/t597-images` with the three updates
  (run 41621923591): each step passed but the test of `exit` that T-587 had left behind, which
  failed the same way at `main` and is repaired there (`00266ad`).
- #119: `images/box-proxy/Dockerfile` takes `python:3.15-alpine` by its digest `20a82db...`;
  `box.yml` on the same branch (run 41621928340): its four runs passed.
- #123 stays out, as the Decision says: iroh-dns 1.4.1 is still the newest, and takes simple-dns
  0.12; its pull request is answered with that reason.

# T-683: The move to PodUtils/podssh: the repository's name in the code, the manual, the workflows and the documents

**Source:** the operator, 2026-11-05: "repo will migrate to: https://github.com/PodUtils/podssh",
and the same morning: "we do not care about legacy clients or published binaries ... so we are free
to break and migrate" (`docs/decisions.md`, 2026-11-05).
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The repository moves to PodUtils/podssh. Its name is in the binary (`podssh update`'s feed and the
signer it accepts), in the pairing's AppID, in the README's install and attestation, in the
workflows and in the documents. After the transfer, GitHub's redirect hides each old name for a
time; a name left behind breaks once a repository takes the old place, and the update of a binary
built after the transfer refuses each release, whose signer names PodUtils/podssh.

## Premise

- Read: `Cargo.toml:56` sets `repository = "https://github.com/Azathothas/podssh"`;
  `crates/podssh-cli/src/update/mod.rs:146` takes the repository from `CARGO_PKG_REPOSITORY`.
- Read: update/sigstore.rs:30 (in `pod-release` of podcrates since `v0.77.0`) makes the signer's URI from that repository,
  and update/sigstore.rs:134 (in `pod-release` of podcrates since `v0.77.0`) refuses a leaf that does not name it.
- Read: `crates/podssh-relay/src/code/mod.rs:35` and `crates/podssh-relay/src/serve/mailbox/mod.rs:32`
  name the pairing's AppID `github.com/Azathothas/podssh/pair`.
- Read: 39 files of the repository name `Azathothas/podssh` (`git grep -l`).

## Approach

1. After the operator's transfer: `repository` names PodUtils/podssh, so the feed, the files and
   the signer that `podssh update` accepts are PodUtils/podssh's; the AppID becomes
   `github.com/PodUtils/podssh/pair`; the README, the manual, the workflows and the documents name
   PodUtils/podssh. Dated records keep the old name.
2. A test of `podssh update` names the repository of the build, and a check of the repository
   refuses `Azathothas/podssh` outside the dated records.

## Decision

No bridge release and no second signer: a released binary need not update across the move (the
operator, 2026-11-05). Lost: a bridge release before the transfer, whose verifier accepts both
names, which each tester's binary would have needed to keep updating; a binary of a beta is
installed again by hand.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli update::
python scripts/check-repo.py
```

A leaf of PodUtils/podssh's release workflow at the tag is accepted, one of `Azathothas/podssh` is
refused. Planted: the old name back in `Cargo.toml` fails the check of the repository.

## Start condition

The operator has transferred the repository to PodUtils/podssh.

## Done

2026-11-05. GitHub serves PodUtils/podssh (the start condition holds).

- `Cargo.toml`'s `repository` names PodUtils/podssh, so `podssh update` reads PodUtils/podssh's
  feed and files and accepts only the leaf of its release workflow; the pairing's AppID is
  `github.com/PodUtils/podssh/pair` (`podssh-relay`'s `code` and the role's mailbox); the README's
  install and attestation, `cliff.toml`, `scripts/release-check.sh`, `scripts/check-vendored.py`,
  the live test of `pipe_http.rs`, `docs/design.md`, `docs/development.md`, `docs/relay.md`,
  `docs/relay-operator.md` and the headers of `TODO/github.txt` and `TODO/issues.md` name it.
  Dated records keep the old name: `docs/releases/`, `docs/STATUS.md`, `docs/decisions.md`, the
  entries of `TODO/` and `vendor/`'s record of patches.
- Tests: `the_build_s_repository_refuses_the_old_name` (the bundle of `v1.0.0-beta.2`, signed under
  the old name, is refused under the build's identity) and `this_build_takes_the_leaf_of_podutils_alone`
  (this build's options name PodUtils/podssh; the stand-in release with a leaf of the old name is
  refused, the binary untouched). `cargo test -p podssh-cli --lib update::`: 22 passed;
  `cargo test -p podssh-cli --test update`: 19 passed.
- Check 12 of `python scripts/check-repo.py` (`scripts/repo_names.py`): no tracked file names the
  old repository outside the dated records; it passed (2,916 files read). Planted, the old name back
  in `Cargo.toml`: it failed and named `Cargo.toml:56`; `--plant-empty`: each of the 12 checks
  failed on an empty tree.
- The frozen files of Q3a (`docs/decisions.md`) hold no old name: no file of podcrates' imports
  changed.

# T-684: podcrates: the crates that podssh, podnet and podvm share, in PodUtils/podcrates

**Source:** the operator, 2026-11-05: "many of the crates will be shared with other projects here,
will go into https://github.com/PodUtils/podcrates"; podbox is renamed podvm; the list agreed with
podnet's session the same day (`TODO/PROGRESS.md`, Q101).
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** L
**Status:** partial

## Problem

podssh's library crates are the code that podnet and podvm need too: podvm was to pin
`podssh-relay`'s blocking facade by a git revision (T-081, T-085), and podnet planned to copy and own about 9,000 lines of
the resumable layer, the e2e channel and the identity (its research page on the copy of podssh's
code, section 4, in its own repository). A copy drifts; a git dependency on podssh brings `podssh-ws`, its own TLS, DNS and
WebSocket beside each project's, and podnet refuses git sources. One set of crates on crates.io,
each free of `podssh-ws`'s types, serves the three.

## Premise

- Read: `crates/podssh-relay/Cargo.toml:30` depends on `podssh-ws` with no feature; each road of
  the relay crate takes `podssh-ws`'s dial, TLS and WebSocket.
- Read: `PodUtils/podssh:crates/podssh-ws/src/crypto/rsa_sig.rs` is the one user of `rsa` 0.9, to verify RSA
  signatures; RUSTSEC-2023-0071 is a timing attack on the private key's operations.
- Read: `Cargo.toml` sets `publish = false` for the workspace, and `vendor/russh` and
  `vendor/ssh-key` are patched in by `[patch.crates-io]`, which a published crate cannot carry.
- Read: crates.io holds `podssh`, `podnet` and `podvm` (0.0.0, PodUtils, 2026-11-05); each `pod-*` name
  of Q101 answered 404 at <https://index.crates.io> the same morning.

## Approach

The list of Q101, in its waves, each crate built in PodUtils/podcrates by a session of its own,
from the sources of both repositories: the crates take a dialer and a rustls `CryptoProvider` from
the binary; a name of the wire or of a variable may change (the operator, 2026-11-05: no
compatibility with the released binaries for now). podssh then takes each crate from crates.io as it is published, in the place of its own
module, with the same tests.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay -p podssh-ws -p podssh-cli
sh scripts/plant-each.sh
```

For each crate that podssh takes: podssh's tests of the module it replaced pass on the crate, and
its plants are caught. No test against a released binary (the operator, 2026-11-05).

## Correction

2026-11-05. The blocker is gone: PodUtils/podcrates exists, its own session builds the crates, and
the owner reserved their names. Two rules of the Approach changed by the owner's rulings
(`docs/decisions.md`, "The crates of PodUtils/podcrates"): podssh takes each crate by a git tag of
PodUtils/podcrates (`pod-x = { git = "https://github.com/PodUtils/podcrates", tag = "vX.Y.Z" }`,
with that URL in `allow-git` of `deny.toml`), not from crates.io; and a crate may link C and
declares Rust 1.97, edition 2024 (T-685). The podcrates session hands over each crate as a patch of
podssh (owner/repo `PodUtils/podcrates:adoption/podssh/`), made at a commit of podssh's `main` and
green in podcrates' `adoption.yml`; podssh applies it on the day of the crate's release, runs its own
checks, and sends the podcrates session the new commit of `main`.

## Done

2026-11-05, partial. Of `v0.1.0` (`pod-todo`, `pod-core`, `pod-testkit`, `pod-term`,
`pod-identity`):

- `pod-todo`: `podssh-todo` is the checker of `pod-todo` with podssh's facts in `TODO/todo.toml`;
  its `interop` command stays in podssh. `cargo todo remap Cargo.lock`; `cargo todo check`: the
  record agrees; `cargo todo interop`: 741 ids of 56 harnesses meet the baseline;
  `cargo test -p podssh-todo`: 11 passed. The plant of T-272 still applies to its tests' scratch
  tree.

- `pod-term`: podssh-terminal is gone from the workspace; `podssh-cli`'s session model,
  and the terminal oracle's tests of `podssh-ws` and `podssh-ssh`, take `pod-term` (and
  `pod-testkit`'s oracle) by the tag `v0.1.0`. The gate, `AGENTS.md`'s map, the documents and
  `scripts/capture-terminal.py` (its captures now go to `.work/`, for pod-term's fixtures) follow.
  `cargo test -p podssh-ws --test terminal_oracle`: 3 passed; `cargo test -p podssh-ssh --test
  terminal_oracle --test silent_notice`: 5 and 4 passed; `cargo test -p podssh-cli --test
  silent_notice`: 1 passed, 6 ignored (live); `cargo test -p podssh-cli --lib session::`: 17 passed.

- `pod-identity` (with `pod-core`'s files and entropy): `podssh-relay`'s module `identity` re-exports
  `pod-identity` with podssh's places; `cache.rs` and `session/secret.rs` take `pod-core`. The
  citations of the files that left are written `PodUtils/podssh:PATH`, as of a tree before them.
  `cargo check -p podssh-relay --all-features --tests`: passed; `cargo test -p podssh-relay --test
  identity --test identity_file --test cache --test e2e --test e2e_faults`: 21, 10, 7, 10 and 10
  passed; `cargo check -p podssh-cli -p podssh-iroh --tests --features iroh,warp`: passed; clippy
  with `serve,plain-ws,quick,quic`: no warning.

Each crate of `v0.1.0` is taken.

- `pod-tls` (`v0.2.0`, which also moves each podcrates dependency to the one tag `v0.2.0` and the
  workspace's `rust-version` to 1.99, the stable of the day): podssh-ws's TLS (`crypto/`, `tls/`,
  `stores/`, `tls_server*`, `tls_wrap.rs`, `bundle.rs`, `ech/`) is pod-tls, behind thin wrappers that
  keep podssh's paths over one context (`podssh_ws::tls::context()`); podssh-relay's `tls_groups.rs`
  uses pod-tls's file of groups. Each command of the patch's trial passed here: the record,
  `check-repo.py`, the builds (default, `iroh,warp`), clippy (also with `ts` and with `tor`, which the
  trial left out), `cargo test -p podssh-ws --features plain-ws`: 405 passed; podssh-relay's 19
  targets with each feature: 623 passed; `-p podssh-ssh --test no_rsa_private_op`: 2 passed;
  podssh-cli's library and 14 targets: 1,113 passed; rustfmt. The static check of the binary is the
  gate's step `release`, in CI.

- `pod-proxy` (`v0.3.0`): podssh-ws's proxies (HTTP CONNECT, SOCKS5, their auth), MPTCP, the race,
  the cut, the low-water mark, the write limit, STUN and the GET client are pod-proxy; `dial.rs` and
  `http.rs` stay as glue that maps podssh's `ProxyChoice` and resolver ranks to pod-proxy's settings.
  A change of behaviour: `socks5://` now resolves the name in podssh and sends the address (curl's
  rule); `socks5h://` sends the name; the iroh road and `podssh ts` keep their own SOCKS5, which
  still sends the name. Each command of the trial passed: the record, `check-repo.py`, the checks
  and builds of the gate's features, clippy (also `ts` and `tor`), podssh-ws 342 passed, podssh-relay
  669, podssh-cli 1,226, rustfmt.

- 2026-11-06: the adoption of `pod-proxy` brought two regressions, repaired in T-690; the migration
  session paused at `ccfef9e` (`TODO/PROGRESS.md`, the checkpoint of 2026-11-06).

- `pod-dns` and `pod-services` (`v0.4.0`, podcrates `ad0f265`, its hand-off made at podssh
  `fd261a1`), taken by the session of podssh's own work on 2026-11-06 at `a992dfdd`: the patch
  applied with `git apply --3way` (ten conflicts, each a line cited in the record, and one of
  `node_quick.rs`, whose `edge_roads` this session had made `pub(crate)` for `podssh funnel` and the
  patch reads `edge::regions()`); each podcrates dependency names `v0.4.0`; podssh-ws's resolver is
  pod-dns behind `resolve.rs`'s glue, each service of another party a read of pod-services, and the
  workaround `PodUtils/podssh:crates/podssh-ws/src/dial/bare.rs` of T-690 gone (pod-proxy forwards vectored
  writes, podcrates T-065). Each command of the `.run` passed here but its last two: the record and
  `check-repo.py`; the checks and builds of the gate's features, `iroh,warp`, `tor` and `ts`;
  clippy; podssh-ws with `plain-ws` 308 passed, podssh-relay's targets 703, podssh-cli's library
  and 31 targets 1,234, podssh-warp 79, podssh-iroh 43, podssh-ts's `chain`, `convert` and
  `config` 19 (the test that was skipped runs); rustfmt; the toolchains of the workflows. With them,
  clippy with `ts` and with `tor`; and this session's new tests on the take (`net`, `chisel`,
  `node_piping`, `pipe`: 26 passed; `quick_publish` and `quick_exit`: 6; `vless`: 7). The static
  binary with zig and `check-static.sh` (the `.run`'s last two) did not run: neither zig nor
  `cargo-zigbuild` is on this host; the gate's step `release` builds the static musl binary and
  checks it, in CI.

  The gate of `ea5d4117` (run 42214300946) found one test that the `.run` did not name:
  `PodUtils/podssh:crates/podssh-relay/tests/default_relay.rs` wanted the default relay's one literal in
  `relay.rs`, which now reads it from pod-services (`ajam-relay`). The test now wants no literal of it
  in podssh's library code, and `relay::default_relay_host()` to give that name; planted, a literal
  in `relay.rs`'s library part fails it.

- podcrates `v0.5.0` (`7e73344`, COORD-007, PodUtils/podcrates#10), on 2026-11-06: each podcrates
  dependency moved from `v0.4.0` to `v0.5.0` (no API that podssh uses changed; no
  `pod_proxy::client::Request` is built as a struct literal here, so `body_idle` asks nothing).
  The 17 commands of v0.4.0's `.run` that run here, and clippy with `ts` and with `tor`: each exit
  0 (the record, `check-repo.py`, the checks and builds of each feature set, clippy, the tests of
  podssh-ws with `plain-ws`, podssh-relay, podssh-cli, podssh-warp, podssh-iroh and podssh-ts,
  rustfmt, the toolchains). On the way, the run found a test of T-491 that waited on itself
  (`a9418bcb`), and filled the session's disk, which a clean of `target/` freed.

- podcrates `v0.6.0` (`4aa2ee0`), on 2026-11-06: each podcrates dependency moved from `v0.5.0` to
  `v0.6.0`. Its `pod_proxy`'s `Response` gained `url` (the address of the last answer, after
  redirects, T-076): each literal of a `Response` in podssh's code and tests names `url:
  String::new()`. Its `pod-services` holds `onrender-piping` (COORD-004) and `tailscale-derp` and
  `tailscale-derp-map` (COORD-005). Under load, the run found a race of the node (T-684's
  `node_cut` test of a strict relay's 1003): a ping whose write broke on the closed socket ended
  the link before the node read the relay's Close, already sent; `reverse::closes::pending` now
  reads, for at most 200 ms and 8 frames, a Close that waits, and prefers it. The commands of
  v0.4.0's `.run` that run here, and clippy with `ts` and with `tor`: each exit 0;
  after the repair, `cargo test -p podssh-cli` (2,015 passed) and `cargo test -p podssh-relay`
  (466 passed), `node_cut` 6 runs alone and 3 under four busy cores, each passed.

- podcrates `v0.7.0` (`a13014d`), on 2026-11-09 (the owner: this session takes it; COORD-013,
  PodUtils/podcrates#37): each podcrates dependency moved from `v0.6.0` to `v0.7.0`, with no patch
  (no `adoption/podssh/` at the tag). Its `pod-proxy` client keeps idle connections (T-077 of
  podcrates): podssh makes one client for each request (`crates/podssh-ws/src/client/get.rs`,
  `getter`) and drops it after, so no idle connection waits beside a session (rule 2). Its
  `pod-core` has `Class::NotFound` (T-081): podssh's matches on `Class` keep a `_` arm. `cargo test
  --workspace --no-fail-fast` with Rust 1.99: 4,113 passed, 0 failed, 85 ignored. The features `ts`
  and `tor` are read again by the gate.

- podcrates `v0.8.0` (`f680113`), on 2026-11-09 (COORD-017, PodUtils/podcrates#41): each podcrates
  dependency moved from `v0.7.0` to `v0.8.0`; no patch for podssh. `pod_dns::Way` gained `kept`: podssh
  builds its `Way` with `kept: None` (`crates/podssh-ws/src/resolve.rs`), a connection for each
  question, so that no DoH connection waits beside a session (rule 2). `pod-core`'s new classes meet
  matches that keep a `_` arm. `pod-gsr` is new in it: T-707's Blocker is met. `cargo test --workspace
  --no-fail-fast` with Rust 1.99: 4,190 passed, 0 failed.

- podcrates `v0.15.0` (`27a4ccd`), `pod-wormhole` (podcrates T-022), on 2026-11-11
  (PodUtils/podcrates#54, COORD-029): `adoption/podssh/pod-wormhole.patch` applied with
  `git apply --3way` on `main` at `ea911a78` (made at `9975fe92`); two citations of
  `crates/podssh-relay/Cargo.toml` (in `TODO/repo.md` and `TODO/ws.md`) conflicted, main's side
  taken and remapped. `crates/podssh-relay/src/code/` keeps `exchange.rs` and `run.rs` (they go to
  `pod-relay`) and a thin `mod.rs` over `pod-wormhole`; each podcrates tag is `v0.15.0`. Each line of
  `adoption/podssh/pod-wormhole.run` with Rust 1.99 passed, with podcrates at the tag for its two
  checks of a consumer: the record, the repository checks, the builds of the default and the
  release's features, clippy (with all of podssh-relay's features), the relay's 593 and `pair_code`'s
  10, the CLI's 1,082 with `net_invite`, `relay_code` and `relay_code_role`, the plants that stay,
  rustfmt; and the release's features for x86_64 musl with zig 0.16.0 and cargo-zigbuild 0.23.4,
  static by `scripts/check-static.sh`.

- `pod-session` (podcrates T-020), the second take of `v0.15.0`, on 2026-11-11, after `pod-wormhole`
  (`adoption/podssh/pod-session.needs`): `adoption/podssh/pod-session.patch` applied with
  `git apply --3way`; six citation lines conflicted (`TODO/mesh.md`, `TODO/repo.md`,
  `TODO/resume.md`, `TODO/ssh.md`, `TODO/ws.md`): main's side taken and remapped, but in
  `TODO/resume.md`, where podcrates' side cites the removed client as `PodUtils/podssh:`. podssh-relay's
  `crates/podssh-relay/src/session/` is glue over `pod-session` (`budget.rs`, `handover.rs`, `mod.rs`:
  podssh's sink of the budget's lines with its words, and podssh's own `Movable`); `src/udp/`,
  `src/answer.rs` and `src/transit/link.rs` are re-exports; the layer's tests and their plants left
  podssh. Each line of `adoption/podssh/pod-session.run` with Rust 1.99 passed, with podcrates at
  the tag: the builds, clippy with all of podssh-relay's features, the tests of the layer's users in
  podssh-relay, podssh-cli and podssh-iroh, rustfmt, the two checks of a consumer, and the release's
  features for x86_64 musl with zig, static. Then `cargo test -p podssh-cli -p podssh-relay -p podssh-ws`
  in a namespace with the loopback alone: 3,279 passed, 83 ignored; `doctor_upgrade` passed with the
  network (2).

- podcrates `v0.16.0` (`60a675c`), on 2026-11-11 (PodUtils/podcrates#57, COORD-032): each podcrates tag
  moved from `v0.15.0`; no patch. For podssh it drops the four dead public Trojan nodes of `pod-services`
  (podcrates T-157; T-574 reads the short list); `pod-supervise` and `pod-broker`, which change, are not
  podssh's. clippy as the gate runs it (with all of podssh-relay's features), and `cargo test -p
  podssh-cli -p podssh-relay -p podssh-ws` in a namespace with the loopback alone: 3,279 passed, 83
  ignored; `doctor_upgrade` passed with the network (2).

- podcrates `v0.18.0` (`c284d3a`), on 2026-11-11 (PodUtils/podcrates#60, COORD-035): each tag moved from
  `v0.16.0` (`v0.17.0` changed nothing of podssh's). It brings podssh's asks of #186: `pod-services` names
  `localhost-run`, `localtunnel` and `bore` (podcrates T-171), so their roads are on by default;
  `pod-session` has `client::Rewound::new` (T-172), which takes the place of the private `Replay` of
  `crates/podssh-relay/src/localtunnel/route.rs`; and ssh-j's `host-key-sha256` (T-181), which the ssh-j
  road reads, so its host key is pinned. clippy as the gate runs it (with all of podssh-relay's
  features), and `cargo test -p podssh-cli -p podssh-relay -p podssh-ws` in a namespace with the loopback
  alone: 3,279 passed, 97 ignored; `doctor_upgrade` passed with the network (2).

- podcrates `v0.20.0` (`4daf31c`), on 2026-11-11 (PodUtils/podcrates#64, COORD-039): each tag moved from
  `v0.18.0` (`v0.19.0`'s breaks touch `pod-enter` and `pod-broker`, not podssh's). `pod-services` gives
  localhost.run its `host-key-sha256` (podcrates T-185; the road reads it, so the key is pinned), the service
  `sandhole` (T-186, for T-743) and the node `openbare-xyz` of kind `bare-node` (T-187, for T-740), which no
  code reads yet. clippy as the gate runs it, and `cargo test -p podssh-cli -p podssh-relay -p podssh-ws` in a
  namespace with the loopback alone: 3,288 passed, 100 ignored; `doctor_upgrade` passed with the network (2).
- podcrates `v0.21.0` (`ada3699`), on 2026-11-11 (PodUtils/podcrates#65, COORD-040): each tag moved from
  `v0.20.0`, 14 packages of podcrates in the lock and no other. For podssh, fixes with no change of API: a private
  store of `pod-core` writes `.NAME.PID.N.tmp`, so two threads that store one name no longer tear it, and a pin of
  `pod-identity` holds a lock of the process, so two pins at once keep both lines (podcrates T-195); `pod-incus` and
  `pod-broker` are not podssh's. `cargo test -p podssh-cli -p podssh-relay -p podssh-ws -p podssh-ssh -p podssh-todo`
  in a namespace with the loopback alone: 3,729 passed, 103 ignored, and 2 failed: `doctor_upgrade`, which needs
  the network, and `no_rsa_private_op`, which found `PrivateKeyWithHashAlg::new` in T-743's login outside
  `rsa_key.rs` (a key of Ed25519, but the rule is by the text): repaired at once by `podssh_ssh::throwaway_login_key`.
- podcrates `v0.22.0` (`93de04a`), on 2026-11-11 (PodUtils/podcrates#71, COORD-046): each tag moved from `v0.21.0`, and
  `pod-e2e` taken (podcrates T-021, call C55): `adoption/podssh/pod-e2e.patch` of the tag, applied with `--3way`; its
  conflicts were the tag lines of the manifests (the patch's side) and citations of `Cargo.toml` (podssh's side, then
  remapped). `podssh-relay`'s `src/e2e/` is now the glue of the process over `pod-e2e` (the node's events, the net's
  documents, the holds); the tests of the channel moved to podcrates; `e2e_layered.rs` stays. podssh's hints where it
  prints them: `--no-e2e` after `NotChannel`, `(podssh node --exit)` after `NO_EXIT` (`crates/podssh-cli/src/channel.rs`).
  `podssh-zerotier`'s `pod-services` moved too, which brings `zerotier-tcp-relay` (podcrates T-203). The checks of
  `adoption/podssh/pod-e2e.run`, in a namespace with the loopback alone, each passed: the record and `check-repo.py`;
  the builds of the default and of the gate's features; clippy of the four crates and of `podssh-relay` with each
  feature; the tests of `podssh-relay` (`--lib`, `e2e_layered`, `grant`, `quick_exit`, `relay_serve_once`,
  `routes_shared`, `bore_link`, `session_policy`, `session_relay_resume`, `reverse_layered`) and of `podssh-cli` (`--lib`,
  `channel_cli`, `chat_converse`, `cloudflare_layer_alive`, `node_moves`, `node_ask`, `node_routes`, `net`, `exit`,
  `node`); rustfmt; podcrates' checks of the consumer's toolchains and tests. Its musl build with zig waits for the
  release workflow, as this container has no zig.

2026-11-12, `pod-relay` (podcrates T-025, COORD-053, PodUtils/podcrates#85): taken from podcrates `v0.27.0`
(`547c6ee`), its `adoption/podssh/pod-relay.patch` made at podssh `75a5031` and applied with `git apply --3way` on
`main` 52 commits later: the conflicts were the tags of each `Cargo.toml` (v0.27.0 taken), the record's prose
(main's side, but where main's side cites a file that the patch removed), `pinggy/mod.rs` (podssh's `skips()` of
`ff2f7bac` kept, as the hand-off says) and `ssh/roads.rs` (main's croc place and its pair's last roads, with the
patch's process context). podssh-relay's modules of the relay client are glue over `pod-relay` (`context.rs`); 173
files of the moved code, its tests, plants and fuzz targets left. Each line of `adoption/podssh/pod-relay.run`
passed here: the record and `check-repo.py`; no definition of the moved code in podssh; the default build, the
check of the gate's features, the build of `iroh,warp`; the three clippy runs; `cargo test -p podssh-relay
--all-features`; `podssh-cli`'s 21 targets of the `.run` (1278 passed); rustfmt; podcrates' checks of the
consumer's toolchains (10 pins, none under 1.99) and tests (15 targets named, each exists); and the static binary of
the release's features built with zig (`iroh,warp,zerotier`, `scripts/check-static.sh`: static). That build needed
`-mevex512` for zig's clang on ZeroTier's AVX-512 AES path (`crates/podssh-zerotier/build.rs`): the trial at
`75a5031` had no ZeroTier in the release's features. And podssh's roads made since `75a5031` on the taken crate:
`derp_road` with the features `tox`, `yggdrasil` and `hyperdht` (13 passed, each against its reference server), and
clippy with them.

2026-11-12, podcrates `v0.28.0` (`4ce3625`, COORD-054, PodUtils/podcrates#86): each podcrates crate moved to it, no
change of API for podssh. It brings the services that podssh asked for: `tox-tcp-relay` (five relays on 443, each
key a fact `public-key-NAME` of its endpoint, which `crates/podssh-cli/src/tox.rs` now reads), `yggdrasil-wss-peer`
(two `wss://` peers on 443) and `hyperdht-bootstrap` (HyperDHT's three nodes); and drops a Trojan node that Q90's
live check found dead. Tests of each reader hold that no row of the catalog is left out
(`the_listed_relays_read_with_their_keys`, `the_listed_peers_read`, `the_listed_bootstrap_reads`). `cargo test -p
podssh-relay --all-features`: 55 targets, 631 passed; `cargo test -p podssh-cli --features
tox,yggdrasil,hyperdht,strelay --lib --test derp_road`: 1128 passed; clippy of the five crates with those features:
no warning.

2026-11-12, podcrates `v0.29.0` (`a4d3630`, COORD-055, PodUtils/podcrates#87): each podcrates crate moved to it; its
adoption folder for podssh holds no patch, and no change of podssh's code was needed. It brings `pod_wormhole::mqtt`
(#205, but the runs of `pod-relay` do not reach it yet: COORD-036, #210, for T-737), the bracketed `Host` of an IPv6
relay and one cache file for each host in `pod-relay` (one more mint and one more read of a pool after the take: the
old files are not read), `reverse::channel`, and drops `node-xhttp-78-17-39-129` from `pod-services` (#207).
`Failed::Unreachable` has new words ("no meeting point could be reached"); podssh quotes none of them. `cargo test
-p podssh-cli -p podssh-relay -p podssh-ws -p podssh-ssh --no-fail-fast`: 3404 passed, 0 failed, 87 ignored.

2026-11-12, podcrates `v0.30.0` (`613058c`, COORD-057, PodUtils/podcrates#89): each crate moved; no patch for podssh.
Two breaking changes: the notes of `pod_relay::open::open`, `cleartext::last` and `over`, and a layer's
`Dialer::link` take `Send` closures, so podssh's glue does too, and its callers whose sink is not `Send` (a `&mut dyn
Write`) say each note through a channel while the opener runs (`crates/podssh-cli/src/send_notes.rs`), not at its
end; and `code::run::Ends` has `brokers` and `resend` (`Ends::new`). It brings the brokers in the runs of a code
(#210, T-737) and the service `syncthing-relay` (#209, T-571). `cargo test -p podssh-cli -p podssh-relay -p podssh-ws
-p podssh-ssh --no-fail-fast`: 3454 passed, 0 failed, 87 ignored; `--features pair,code,serve --test pair_code`: 10
passed.

2026-11-12, podcrates `v0.31.0` (`45b145a`, COORD-058, PodUtils/podcrates#90): each crate moved; no patch and no
change of API for podssh. `cargo test -p podssh-cli -p podssh-relay -p podssh-ws -p podssh-ssh --no-fail-fast`: 3450
passed, 0 failed, 87 ignored. podcrates' next tag adds Serveo's `url-skip` of `console.serveo.net`: podssh's Serveo
road takes a private alias, never a URL of the banner, and the `ssh -R` road takes a name from its marker's line
alone, so neither changes.

2026-11-12, podcrates `v0.32.0` (`032e86f`, COORD-061, PodUtils/podcrates#93): each crate moved; no patch for podssh. It
brings `pod_proxy::stun`'s TURN integrity (#214), so T-621's `turn/msg.rs` now speaks through it (its HMAC, CRC-32 and
long-term key are gone; RFC 5769's vectors still pass, and coturn's road tests do), and `pod-services`' `smee-io` and
`hostc` (#213), so the smee.io road (T-741) is on by default. That showed a gap: a session that the race of a node's
roads starts (`ssh/roads.rs`, `ssh/cloudflare/layer.rs`) said what it found but never the layer's features, which
`layered.rs` says (`node_plain` failed on it); each path now says both (`no_resume::found_lines`). `cargo test -p
podssh-cli -p podssh-relay -p podssh-ws -p podssh-ssh --no-fail-fast`: 3492 passed, 0 failed, 87 ignored. The TURN test
once found coturn gone at its start: its port, picked by `free_port`, was taken by another test's listener before
coturn's bind, while the readiness loop's connect found that listener; the harness now checks that coturn itself
stays up, else tries another port (`turn_road`, 4 passed, twice).

2026-11-12, podcrates `v0.33.0` (`8edf8af`, COORD-064, PodUtils/podcrates#103): each crate moved; no patch for podssh.
New: `pod-turn` (the STUN codec, which `pod_proxy::stun` re-exports, so the TURN road needs only the tag) and
`pod-devtunnel` (#216, for T-755). Two changes of an API: pod-session's `End::GaveUp` holds a `GaveUp { cause,
reason }` (`layered.rs` reads `.reason`), and pod-identity's `KeyName` has a display form of a fingerprint, which a
net's member is now written in as given (`net/doc.rs`; `a_member_named_by_the_display_form_reads_back_as_that_name`).
`cargo test --workspace --no-fail-fast`: 3927 passed, 0 failed, 94 ignored.

2026-11-12, podcrates `v0.34.0` (`ee514e7`, COORD-065, PodUtils/podcrates#104): each crate moved; no patch for podssh, no
change of an API that podssh uses (the TCP carrier of `pod-link`, podnet's `ip.rs` settings and WARP's closed sessions are
podnet's). `cargo test --workspace --no-fail-fast`: 3929 passed, 0 failed, 94 ignored.

2026-11-13, podcrates `v0.35.0` (`311c6bb`, COORD-069, PodUtils/podcrates#127): each crate moved; no patch for podssh. New
for podssh: the kind `file-host` (`tmpfiles-org`, `litterbox`, `temp-sh`, `null-pointer-0x0`) and
`pod_wormhole::mqtt::Board` (`put`, `take`, `clear`), T-738's two asks (COORD-045). `Packet::Publish`'s new field `retain`
touches no code of podssh. `cargo test --workspace --no-fail-fast`: 3941 passed, 1 failed, 95 ignored: the failure,
`reverse_carrier`'s two sessions closed as stalled under the suite's load, is T-756, repaired in the test.

2026-11-13, podcrates `v0.36.0` (`408fb13`, COORD-071, PodUtils/podcrates#129): each crate moved; no patch for podssh,
but a change of the HTTP road's wire (podcrates' entries 476 and 477, for COORD-046, #221, and COORD-047, #222), so the
client and podssh's server of the road move together. The role's server (`serve/http_road/`) now holds its batches up
in `pod_relay::http_road::window::Up` and sends what the client requires: `X-Seq: N` on each answer that stores a
batch, first or again (`up`'s `204`; `x`'s `200` or `204`); `503` with `X-Refuse: full` and `Retry-After: 1` after
10 s of a full window, which does not move; `X-Refuse: unknown session` on the `404` of a session, `X-Refuse: not
allowed` on each `403` of the open; `400` for `fin=1` with no `total=`, and a total that differs from the bytes stored
ends the session `1002 count mismatch`; `X-Total`, the bytes down of the session, on each `410` of `1000`. The ignored
test of the serial form of `podssh ssh` (`podssh_ssh_carries_20_mib_each_way_over_the_serial_form`) runs again; a new
test of the role's side, `crates/podssh-relay/tests/http_road_role.rs` (4 tests), drives the server request by request.
Known: the client sends no `POST close` when the app drops its stream (podcrates' entry 478, open). `cargo test -p
podssh-relay --features serve,plain-ws --test http_road --test http_road_role`: 10 and 4 passed, a plant caught.
`--features quick,serve,plain-ws --test http_road_quick`: 2 passed. `cargo test -p podssh-cli --test http_road_cli`:
6 passed, the serial form's `ssh` among them.
`cargo test --workspace --no-fail-fast`: 3988 passed, 0 failed, 94 ignored. Clippy clean.

2026-11-13, podcrates `v0.37.0` (`3c5a086`, COORD-074, PodUtils/podcrates#134) and the take of `pod-warp` (COORD-075,
#135): `adoption/podssh/pod-warp.patch` (T-413 of podcrates, made at podssh's `286e98d3`) applied with `git apply
--3way`; 81 conflicts: 80 citations of the record and of `docs/research/osewa-paper.md`, which took main's side, and
`crates/podssh-warp/Cargo.toml` took the patch's (the glue's dependencies). `crates/podssh-warp` is one glue file
over `pod-warp` (podssh's way out, its proxy and its resolver); the record, the door file and the exit codes stay in
podssh-cli; the tests, the stand-in, the fuzz target and the interop harness of the moved code left podssh. Each pin
moved to `v0.37.0` (the patch named `v0.36.0`; v0.37.0 holds podcrates' T-480, a team's token and the base that
answered, which the glue needs). Each line of `adoption/podssh/pod-warp.run` with `PODCRATES` at the tag passed
(the record's three after a remap of each changed file): no moved file or item left, the build, `cargo deny check
bans sources`, `pod-warp` in the tree, the library build of the gate's features, clippy of the WARP feature and of
ZeroTier's crate, the tests of `podssh-warp`, `quick_edge_warp`, the CLI's `--lib` with `warp`, `warp_not_built`,
ZeroTier's `--lib`, `no_permissive_verifier`, rustfmt, and podcrates' checks of the consumers' toolchains and tests.
Its last two lines, the static build with zig of the release's features and `scripts/check-static.sh`, need zig,
which this host lacks: the gate's job `release` builds that binary. `cargo test --workspace --no-fail-fast`:
3933 passed, 0 failed, 94 ignored (the tests of the moved WARP code are podcrates' now).

2026-11-13, podcrates `v0.38.0` (COORD-076, PodUtils/podcrates#136): each pin moved; `pod_e2e::Error::NoSuite` is
new, and `judged` of `crates/podssh-cli/src/channel.rs` takes it beside `Handshake`, as the trial patch has it.
`cargo clippy --workspace --all-targets`: clean; `cargo test --workspace --no-fail-fast`: 3948 passed, 0 failed, 94
ignored.

2026-11-13, podcrates `v0.39.0` (COORD-077, PodUtils/podcrates#137): each pin moved, no change for podssh.
`cargo clippy --workspace --all-targets`: clean; `cargo test --workspace --no-fail-fast`: 3982 passed, 0 failed, 94
ignored.

2026-11-15, podcrates `v0.50.0` (`26fb91f`, COORD-104, PodUtils/podcrates#164), step 1 of COORD-071 (#248):
`pod-transit`, `pod-acme`, `pod-piping`, `pod-opentunnel` and `pod-derp`, from podssh at `b9c04657`. The five
patches of `adoption/podssh/` went on one after the other with `git apply --3way`; each conflict was the tag of a
manifest (`v0.50.0` taken), a crate that an earlier patch had added (kept), or a citation (main's, then moved to
its line by hand where the patch had changed the cited file). No commit of `main` after `b9c04657` touched a
frozen module, so no fix is lost. `transit/mod.rs` and `acme/mod.rs` stay as glue; `piping/`, `opentunnel/` and
`derp/` left podssh, with their tests, plants and workflows. Each of the 49 steps of the five `.run` files
passed (271 tests, 0 failed; `interop-acme.sh` 8 of 8 against Pebble; `cargo deny` bans and sources ok; the
consumer checks of podcrates: 7 pins at 1.99, 16 test targets). `cargo clippy --workspace --all-targets`:
clean; `cargo test --workspace --no-fail-fast`: 4046 passed, 0 failed, 87 ignored.

2026-11-15, podcrates `v0.51.0` (`7119770`, COORD-105, PodUtils/podcrates#172), step 2 of COORD-071, part 1:
`pod-egress` from podssh-ws at `2ffb7cd7` (via, the forwarders, Wisp, wstunnel, meek_lite, WebTunnel and Cloudflare's
Access client), with `adoption/podssh/pod-egress.patch` by `git apply --3way` after the take of `v0.50.0`. No commit of
`main` after `2ffb7cd7` touched those modules. The conflicts were the manifests alone: main's side with the tag moved
where the patch's older base lacked the crates of `v0.50.0`, the patch's for `podssh-ws` (it adds `pod-egress` and
drops `pod-services`, whose one use moved), and four pins that the patch's base did not hold, moved by hand. The
modules became glue files of 3 to 29 lines (`via.rs`, `forwarder.rs`, `wstunnel.rs`, `wisp.rs`, `meek.rs`,
`webtunnel.rs`, `pt.rs`, `cloudflare.rs`). The same tag bounds `pod-quic`'s failed reads (COORD-075, #253), so
T-787's test runs again and passes. Each of the 16 steps of `pod-egress.run` passed (289 tests with T-787's, 0
failed; the consumer checks of podcrates). `cargo clippy --workspace --all-targets`: clean; `cargo test
--workspace --no-fail-fast`: 3951 passed, 0 failed, 82 ignored (the moved tests left with their modules).

2026-11-15, podcrates `v0.52.0` (`7998b72`, COORD-106, PodUtils/podcrates#176), step 2 of COORD-071, parts 2 and 3:
VLESS (WebSocket and XHTTP), VMess's AEAD form, Trojan, Shadowsocks (AEAD and SIP022), EICE and IAP leave podssh-ws,
with `adoption/podssh/pod-egress-part2.patch` and `pod-egress-part3.patch` by `git apply --3way` on the take of
`v0.51.0`. No commit of `main` after `2ffb7cd7` touched those modules. The conflicts: the manifests, main's side with
the tag moved and, in `podssh-ws`, the features of both parts on `pod-egress`; four pins that the patches' base did not
hold, moved by hand; and one citation of `TODO/ws.md` (the split's file at podcrates, main's line of
`docs/STATUS.md`). Each of the 19 steps of the two `.run` files passed (287 tests, 0 failed). `cargo clippy
--workspace --all-targets`: clean; `cargo test --workspace --no-fail-fast`: 3837 passed, 0 failed, 82 ignored.
The gate of `94ee6ac` (run 43719624106, #264) failed in its step `ssh`: `tests/shadowsocks_cli.rs`, which needs
`ssserver` and so ran here as a skip, asserted the old name of the proxy, "the proxy 127.0.0.1:PORT"; pod-egress now
names it by `Proxy::label` of pod-proxy, "the proxy http://127.0.0.1:PORT", the scheme and the authority and never a
credential. The test's expectation follows the new form. Run in the build image with Alpine's `shadowsocks-rust`, as the
gate's step `ssh`: `cargo test -p podssh-cli --test shadowsocks_cli` 9 passed, 0 failed.

2026-11-15, podcrates `v0.53.0` (COORD-111, PodUtils/podcrates#185) and `v0.54.0` (`32f7a723`, COORD-113,
PodUtils/podcrates#188), taken together as a bump of the tag, no patch for podssh: `v0.53.0` carries COORD-078's fix (a link
that replaces another takes only a newer HTTP/2 connection, and a silent one leaves the pool; T-789) and drops one
`node-*` id of `pod-services`; `v0.54.0` carries `pod-lab` and `pod-manual` part 1 (T-791, T-790). `cargo build`,
`cargo clippy --workspace --all-targets`: clean; `cargo test --workspace --no-fail-fast`: 3837 passed, 0 failed, 82
ignored.

2026-11-15, podcrates `v0.55.0` (`e3c3e1d4`, COORD-115, PodUtils/podcrates#194) and `v0.56.0` (`93bf133a`, the same
issue), taken together as a bump of the tag, no patch for podssh: `v0.55.0` carries the sync of the issues (the owner's
ruling "Issues") and podssh's classes in `pod-lab` (T-791); `v0.56.0` adds the kind `reference` to `pod-todo` and the
sync, and changes no other crate. podssh turns the sync on: `issue_rules = "on"` in `TODO/todo.toml`, its map repaired
(the issues that the ruling opens again, the titles of the requests, #59's entries; PodUtils/podcrates#192), and
`.github/workflows/issue-sync.yml` calls podcrates' workflow at `v0.56.0`. On `v0.55.0`: `cargo clippy --workspace
--all-targets` clean, `cargo test --workspace --no-fail-fast` 3837 passed, 0 failed, 82 ignored; on `v0.56.0`, whose
only change of code is `pod-todo`: clippy clean, `cargo test -p podssh-todo` passed, `cargo todo check` agrees with the
rules on. `v0.57.0` (`0d6421c0`, the same issue) changes only podcrates' `issue-sync.yml`, which builds `pod-todo`
outside the caller's workspace (podcrates T-724): podssh's workflow calls it at `v0.57.0`, and the crates stay pinned
at `v0.56.0`, whose code is the same.

2026-11-16, podcrates `v0.58.0` (`ca1107f1`, COORD-116, PodUtils/podcrates#200), a bump of the tag with no patch for
podssh: the installer core of the owner's ruling "Installer" (`PodUtils/podcrates:scripts/install/core.sh`, for T-793), `podlab` as a
release asset with `run --allow-connect PORT` (T-791, COORD-086), and podnet's gaps of `pod-manual`; its breaking
changes are in `pod-manual` and `pod-lab`, which no crate of podssh depends on. `issue-sync.yml` is the same at the
tag, so the call stays at `v0.57.0`. `cargo clippy --workspace --all-targets` clean; `cargo test --workspace
--no-fail-fast` 3837 passed, 0 failed, 82 ignored.

2026-11-16, podcrates `v0.59.0` (`0e782114`, COORD-118, PodUtils/podcrates#204), a bump of the tag with no patch for
podssh: `pod-enter`'s volumes, podnet's two defects and a row of `pod-lab`; its one breaking change is in `pod-enter`,
which podssh does not use. `issue-sync.yml` calls podcrates' workflow at `v0.59.0`. `cargo clippy --workspace
--all-targets` clean; `cargo test --workspace --no-fail-fast` 3837 passed, 0 failed, 82 ignored.

2026-11-16, podcrates `v0.60.0` (`725b7297`, COORD-119, PodUtils/podcrates#206), a bump of the tag with no patch for
podssh: `pod-lab`'s network labs (T-791 runs them), `pod-hostprobe`'s rows, `pod-manual`'s `Rule::Needs` and `pod-enter`;
its breaking changes are in `pod-hostprobe`, `pod-lab` and `pod-manual`, which no crate of podssh depends on.
`issue-sync.yml` calls podcrates' workflow at `v0.60.0`. `cargo clippy --workspace --all-targets -- -D warnings -A
clippy::collapsible_if` (the gate's flags) clean; `cargo test --workspace --no-fail-fast` in a namespace with the
loopback alone 3833 passed, 4 failed, 82 ignored, and the 4 (`doctor_upgrade`'s one, `relay_serve`'s OpenSSH case
and two of `podssh-iroh`'s `endpoint::udp_tests`) passed with the network: 3837 in all.

2026-11-16, podcrates `v0.61.0` (`cbbd0168`, COORD-121, PodUtils/podcrates#209), a bump of the tag with no patch for
podssh: `podlab run --way-out` (a live lane in a network lab, T-791), `pod-hostprobe`'s rows that send a packet out,
podvm's fix of `chroot_usable`, and the installer core that checks the cosign signature of `SHA256SUMS` (T-793); its
breaking changes are in `pod-hostprobe` and `pod-lab`, which no crate of podssh depends on. `issue-sync.yml` calls
podcrates' workflow at `v0.61.0`. `cargo clippy --workspace --all-targets` with the gate's flags clean; `cargo test
--workspace --no-fail-fast` in a namespace with the loopback alone 3834 passed, 3 failed, 82 ignored, and the 3
(`doctor_upgrade`'s one and two of `podssh-iroh`'s `endpoint::udp_tests`) passed with the network: 3837 in all.

2026-11-16, podcrates `v0.62.0` (`b6b1f479`, COORD-122, PodUtils/podcrates#210), a bump of the tag with no patch for
podssh: `podlab run --serve PORT` (a server of the command behind each network class, podssh's ask of COORD-090, its
T-759; T-791 runs it), the far end's line of each resume, `session.resume` (podssh's ask of COORD-091, its T-767;
podssh's keepers send each event's text to the node's stderr, so T-780's test keeps it), the ids of podvm's user
namespace, and the proxy variables of other tools that a lab now sets or removes (T-760). Its breaking changes
(`pod_hostprobe::userns::map_line`, `pod_enter::Plan`, `pod_lab::Options`, the builder `by` of
`pod_session::far::Accepted`) meet no code of podssh. `issue-sync.yml` calls podcrates' workflow at `v0.62.0`.
`cargo clippy --workspace --all-targets` with the gate's flags clean; `cargo test --workspace --no-fail-fast` in a
namespace with the loopback alone 3834 passed, 3 failed, 82 ignored, and the 3 (`doctor_upgrade`'s one and two of
`podssh-iroh`'s `endpoint::udp_tests`) passed with the network: 3837 in all.

2026-11-16, podcrates `v0.63.0` (`d21fd638`, COORD-123, PodUtils/podcrates#211), a bump of the tag with no patch for
podssh: podvm's ids of a foreground run, the installer core for a copy of a tree, which also marks the core's own
`inst_version_ok` as podssh noted (#284), and `pod-manual`'s "needs one of"; its one breaking change
(`pod_manual::Rule::Needs`) meets no code of podssh. `issue-sync.yml` calls podcrates' workflow at `v0.63.0`, and
`get-core.sh` pins `core.sh` and `core-net.sh` of the tag (`pins.py` the same). `cargo clippy --workspace
--all-targets` with the gate's flags clean; `cargo test --workspace --no-fail-fast` in a namespace with the loopback
alone 3834 passed, 3 failed, 82 ignored, and the 3 (`doctor_upgrade`'s one and two of `podssh-iroh`'s
`endpoint::udp_tests`) passed with the network: 3837 in all.

2026-11-17, podcrates `v0.65.0` (`4122f398`, COORD-125, PodUtils/podcrates#215; `v0.64.0`, COORD-124, was not taken
apart, as `v0.65.0` came before its take ended): `pod-tor` and `pod-iroh` taken by their hand-offs
(`adoption/podssh/pod-tor.patch` and `pod-iroh.patch` at the tag, the first applied as the tag says, the second with
`PodUtils/podcrates:crates/pod-tor/` already gone): `PodUtils/podcrates:crates/pod-tor/`, `PodUtils/podcrates:crates/pod-iroh/` and `PodUtils/podcrates:vendor/iroh-relay/` leave podssh;
podssh-cli takes each with its feature and gives it its way out, TLS, resolver and proxy (`iroh_way.rs`); the root's
`[patch.crates-io] iroh-relay` names the fork of podcrates at the tag. Each podcrates dependency and `issue-sync.yml`
name `v0.65.0`; `get-core.sh` keeps `v0.63.0`'s pins, as `core.sh` did not change. The tag's breaking changes meet no
code of podssh (`Missed::Road` and `pod_manual::Command`'s fields are matched or built with a rest). A node of
`pod-relay` now ends after 60 s of `409` for its lost socket (podcrates' entry 805): podssh takes the hold, as podnet asked.
The `.run` of each: `check-repo.py`, no file of either crate, no manifest naming them; the build and clippy of the CLI
with `iroh`, `iroh-test` and `tor` and with none, with the gate's lints; `cargo test -p podssh-cli --features
iroh,tor --lib` 1207 passed; `--features iroh-test,tor --test iroh_road --test iroh_cli --test chat_iroh --test
pipe_iroh --test pipe_iroh_record --test pinggy_road --test opentunnel_road --test man_page --test tor_private`
passed; rustfmt; podcrates' `check-consumer-toolchains.py` and `check-consumer-tests.py` passed. The static musl
binary with the feature is the gate's `release` job.

2026-11-17, podcrates `v0.66.0` (`b3171179`, COORD-126, PodUtils/podcrates#216): no public API changed; for podssh,
`pod-devtunnel`'s management of tunnels (list, create, delete, add a port; the next steps of T-378). A bump of the
tag: each dependency and `issue-sync.yml` name `v0.66.0`; `get-core.sh` keeps its pins (`core.sh` did not change).
`cargo clippy -p podssh-cli -p podssh-relay -p podssh-ws -p podssh-ssh --all-targets` with the gate's lints clean;
`cargo test -p podssh-cli -p podssh-relay -p podssh-ws --lib` 1212, 399 and 81 passed; `--features devtunnel --lib
devtunnel` 3 passed.

2026-11-17, podcrates `v0.67.0` (`1d7e983c`, COORD-128, PodUtils/podcrates#218): no public API breaks. Taken with
podssh's parts: `pair::renew` reads the default relay's `400` that lists its reverse paths as no renewal (COORD-098,
#294), so `podssh relay conform`'s own reading of it goes (live against the default relay: 22 passed, 0 failed,
`ext.renew` a skip); `Route::unix` (COORD-099, #295): an exit of podssh refuses a host `unix:PATH` before any resolve
(`node_exit.rs`, a test, planted: the guard out fails it), while podssh's own opener of a Unix route stays, as
`pod-relay`'s `unix_target::connect` has no Windows path ("this system has no Unix socket for a route") where
podssh's reaches an AF_UNIX socket by WinSock: asked of podcrates (COORD-102); `pod-relay`'s node ends a session
when its local side did not read for 2 s or past 4 times its queue (its entry 837); `pod_core::files::replace_private`
for podssh's two writes of a private file and the record of spent grants is T-805. Each dependency and
`issue-sync.yml` name `v0.67.0`; `get-core.sh` keeps its pins.

2026-11-17, podcrates `v0.68.0` (`4efa6042`, COORD-129, PodUtils/podcrates#219): no public API breaks (`pod_session::Settings`
has `heartbeat`, `pod_relay::reverse::Handler` has `liveness`, `pod_ws::Way` has `headers`, each with a default). Taken
with podssh's parts: the liveness offer (T-712, COORD-104), the headers of Cloudflare Access on each road (T-718, COORD-105),
a Unix route on Windows (T-714, COORD-102), and webpki-roots 1.0.12 with one rsa (T-802, COORD-101). Each dependency and
`issue-sync.yml` name `v0.68.0`; `get-core.sh` keeps its pins. `cargo test -p podssh-ws -p podssh-ssh -p podssh-relay -p podssh-cli` 3619 passed, 0 failed; clippy (the gate's lints) and rustfmt clean.
podssh's answer is COORD-106.

2026-11-17, podcrates `v0.69.0` (`d85f2d24`, COORD-130, PodUtils/podcrates#220): its breaks touch nothing of podssh's
(`pod_core::text`'s clean text of a peer drops each escape sequence whole; `pod-cloudflare`'s stand-in is a feature, and
podssh takes no `pod-cloudflare`). The node `node-trojan-167-88-61-175` left `pod-services`; podssh names it nowhere.
`deny.toml` ignores RUSTSEC-2026-0542 (humantime, unmaintained), which only iroh and arti bring, as podcrates does. Each
dependency and `issue-sync.yml` name `v0.69.0`. `cargo test -p podssh-ws -p podssh-ssh -p podssh-relay -p podssh-cli` 3657 passed, 0 failed. podssh's answer is COORD-108.

2026-11-20, podcrates `v0.79.0` (`68fbc96`, COORD-149, PodUtils/podcrates#245): one break of podssh's, in a test:
`pod_release::sigstore::Roots` has `logs` and `tsa` in the place of `rekor` (podcrates' entry 964, Rekor v2), and
`crates/podssh-cli/tests/update_support/mod.rs` gives one log and no timestamp authority. `podssh update` now verifies a
release that cosign signs with Rekor v2. A leaf out of its time now reads "did not hold at the time of the signature"
(`tests/update.rs` follows); its line names an empty subject, as a leaf of Fulcio has none ("the signature of
SHA256SUMS:  did not hold ..."), asked of podcrates in podssh's COORD issue of the take. The dial errors of `pod-ws` and
`pod-proxy` name the target once (podcrates' entries 985 and 987); no test or script of podssh's quotes the old lines. Each dependency and
`issue-sync.yml` (at `68fbc96`) name `v0.79.0`. `cargo test --workspace --no-fail-fast`: 384 suites, one failed (that
line), then `--test update` 18 passed.

2026-11-20, podcrates `v0.80.0` (`62b8039`, COORD-150, PodUtils/podcrates#250): no change of podssh's code. Its breaks
touch no crate's API that podssh uses (`pod-enter`, `pod-broker`'s control, `pod-confine`, `pod-guest`, `pod-supervise`);
`pod_services` drops `pkgforge-qemu`, which podssh names nowhere. `podssh update`'s refusal of a chain names each
certificate by its place, its window and the time (podcrates' entry 1016, from COORD-130). `pod-unit` (from podssh's
`node_install/`) is T-820's next copy. Each dependency and `issue-sync.yml` (at `62b8039`) name `v0.80.0`.
`cargo test --workspace --no-fail-fast`: 384 suites, 3959 passed, 0 failed.

2026-11-21, podcrates `v0.81.0` (`0707cfa`, COORD-151, PodUtils/podcrates#254): no change of podssh's code. Its breaks
(`pod_control`'s wiped request, `pod_unit::install::Form::Service`, `pod_guest`'s QMP connect, `pod_supervise`'s logs)
touch no API that podssh uses; `pod_services` drops `hermeticbuild-qemu`, which podssh names nowhere. `pod_core::files::
replace` and `pod_unit::install::install_system` are T-820's next copies. Each dependency and `issue-sync.yml` (at
`0707cfa`) name `v0.81.0`. `cargo test --workspace --no-fail-fast` (after a disk that filled here, `target/` removed):
384 suites, 3955 passed, 4 failed. One was `serve_shell`'s start of a file open for writing, repaired (T-853). Three were
`tests/job_far.rs`, each at the far side's `rm -rf` of a job's directory ("failed to remove ..."), 3 runs in 3, where they
passed at `v0.80.0` here: since a restart of this session's worker, its shell puts a stand-in of `rm` of the harness first
on `PATH`, which the test's far side inherits; no code of the take touches the jobs. Not run without the stand-in here (a
change of the session's guard was refused). Decided by CI: the gate of Dependabot's #338 at `2ae2341` (`main` with its
bump, run 44876039757) passed `gate (ssh)`, `job_far` among it; its one red job was `gate (m6)`, T-780.

2026-11-24, podcrates `v0.82.1` (`0d7832b9`, COORD-152, PodUtils/podcrates#257), taken at `345d11fa`: the content of
`v0.82.0` (which has a tag and no run of its release workflow: no GitHub release, no assets) with what `main` gained
after it. Its `adoption/podssh/` holds `commit` and `repo` alone (podssh at `fd261a10`), no `.patch` or `.run`. Each
dependency, the `[patch.crates-io]` fork of `iroh-relay` and `issue-sync.yml` (at `0d7832b9`, `podcrates_ref: v0.82.1`)
name `v0.82.1`. It answers three asks of podssh's. (1) COORD-134 (#341, podcrates' entry 1102): the fork of `iroh-relay`
at 1.4.2, so the iroh family of Dependabot's #339 goes in: iroh 1.4.2, iroh-base 1.5.0, iroh-dns 1.4.2, iroh-relay 1.4.2
(the fork, built: `check-repo.py`'s check of the patches passes, no `[[patch.unused]]`), noq, noq-proto and noq-udp 1.5.0,
netwatch 0.20.2, netdev 0.47.0; `podssh-relay`'s and `podssh-cli`'s requirements follow (`iroh-relay` 1.4.2, `iroh-base`
1.5.0, `iroh-dns` 1.4.2, `iroh >=1.4.2, <1.5`), the lock resolved with cargo 1.99. (2) COORD-135 (#342): `keygen_change.rs`
on `Replace::write_checked`, and a test of pod-unit's check of podssh's words (T-820; the renderers of `node_install/`
stay, with why). (3) COORD-136 (#343): the control socket of `relay serve --cover` on `bind_staged`, `control_link.rs`
gone (T-857). Its other breaks touch no API that podssh uses (`pod_enter::Plan`, `pod_control`, `pod_cloudflare`,
`pod_job`); `pod_services` drops three `node-trojan-*` services and a relay of `syncthing-relay`, which podssh names
nowhere; no script or workflow of podssh's reads a line that it changes. Run here (Linux, Rust 1.100, 2026-11-24):
`cargo test --workspace --no-fail-fast` 408 suites, 4125 passed, 3 failed, 83 ignored; the 3 are `tests/job_far.rs`
at the far side's `rm` under this container's stand-in of `rm` first on `PATH`, as at `v0.81.0`. The gate's m6 step
(`cargo test --locked -p podssh-cli --features podssh-cli/iroh-test --test m6_exit -- --ignored --test-threads 1`): 11
passed in 705 s. With the feature `iroh-test`: `--lib` 1272, `--test iroh_road` 4, `chat_iroh` 1, `iroh_cli` 6,
`pipe_iroh` 2, `pipe_iroh_record` 2 passed; `-p podssh-relay --features serve,iroh-serve --test relay_meet` 4 passed (n0's
clients of iroh-relay 1.4.2 through the role), `--features serve,derp,iroh-serve --lib` 260 passed. clippy of the
workspace (all targets, `-D warnings -A clippy::collapsible_if`), of `podssh-cli` with `iroh-test` and of `podssh-relay`
with `serve,derp,iroh-serve,plain-ws`: clean; `cargo fmt --check`, `python3 scripts/check-repo.py` and `cargo todo check`:
pass. Not run here: the rest of the gate's iroh step (`podssh-cli`'s whole suite with `iroh-test`), the build image, and
macOS (the bind of the control socket through a link under `/tmp`).

Next: `pod-cloudflare` and `pod-ts` as podcrates names them, then `pod-relay-serve`.

2026-11-24, the take of podcrates `v0.83.0` (`5fd6fb7`, COORD-154, PodUtils/podcrates#259; no patch in
`adoption/podssh/`): each `pod-*` dependency names `tag = "v0.83.0"`, and `issue-sync.yml` runs at `5fd6fb7`. Its steps for
podssh: `pod-core`'s `Class::CantCreate` (73) and `Class::Internal` (70) are taken in `exitmap.rs` (T-820: `CantCreate`
and a session cut short now take pod-core's code; its guard test moved with them) and in the Dev Tunnels road's map;
the STUN default of `pod-services` has three servers (`stun.easybell.de` is new), and doctor's test names them;
`pod-term`'s feature `transfer` is on (T-831) and `Modes` with `Ring::modes_at` are there (T-161); `Unit::NAME_MAX`
needs no change here (podssh has no length check of its own); the DNS carrier's new fields touch only T-877's draft.
Run here (Rust 1.99.1): `cargo test --workspace --no-fail-fast`, 428 suites, 4284 passed, 4 failed (the 3 of `job_far`
at this container's `rm`, and `exitmap`'s guard, which named the new classes and is updated); rustfmt and the gate's
clippy clean; `cargo check --locked --tests --target x86_64-pc-windows-gnu` clean.

2026-11-25, the take of podcrates `v0.84.0` (`ca1d3e3`, COORD-155, PodUtils/podcrates#260), with its two trials of
`adoption/podssh/`, both cut at podssh `3001570`, before `main` merged more of T-839: each `pod-*` dependency names
`tag = "v0.84.0"`, and `issue-sync.yml` runs at `ca1d3e3`. (1) `pod-h2` (PodUtils/podcrates@T-1095, #340): podssh's vendored h2
and its line of `[patch.crates-io]` are gone; the dependency `h2` of `podssh-ws` and `podssh-relay` is `pod-h2`, the h2
of `pod-ws`; the patch applied clean. hyper's h2 of crates.io stays at 0.4.20 in the lock (`cargo update --precise`).
(2) `pod-tpm` (#351): the codec, the key file, the sequences, the transports of a device and of swtpm's socket and the
TPM in software leave `crates/podssh-ssh/src/tpm/`, which is glue over the crate (feature `device`). The patch did not
apply whole: its four removed files had changed on `main`, and `Cargo.toml` of podssh-cli, `tpm/mod.rs` and
`tpm/other.rs` conflicted. Kept from `main`, each with its test: `podssh agent`'s keys (`agent.rs`) and serve's host
key (`host.rs`) over `pod-tpm`'s `Transport`, their tests on `pod-tpm`'s `SoftTpm` through a shared opener
(`tpm/tests.rs`); the storage key kept at `0x81000001` where `TPM2_CreatePrimary` meets `TPM_RC_BAD_AUTH`
(`pod-tpm`'s `flow::create_signing` takes the parent it is given; the choice is podssh's `create_signing`), tested with
a transport that answers `TPM2_CreatePrimary` with `TPM_RC_BAD_AUTH`, and planted (the fallback removed, the check of
the parent removed: each fails the test); the refusal of a parent that is neither `0x40000001` nor `0x81xxxxxx` before a
command is sent; and the way to Windows' TBS (`windows.rs`, `tbs.rs`, over `pod-tpm`'s `Transport` now), as T-839's
Decision asks for tbs.dll loaded at run time and a bound of 30 s with `Tbsip_Cancel_Commands`, where `pod-tpm`'s `Tbs`
imports tbs.dll at the start of the process (raw-dylib) and bounds no command: its feature `tbs` is not turned on.
The probe's line of a TPM that does not answer keeps its cause. User-visible: a selection of PCRs reads `sha256:7` in
`keygen`'s lines and in a refusal, and a key under a policy key that no signed policy opens says "no signed policy for
this boot state". (3) `Class::Data` (65): the Dev Tunnels road's `code_of` gives it `EX_DATAERR`, and its test holds each
class of pod-core to a code of the manual's EXIT STATUS; `exitmap`'s row of `EX_DATAERR` names the class. (4) T-903:
the gateway signs with `Mint::sign_with` (its entry). (5) T-900 and T-834 are open: `v0.84.0` carries what each waited
for. T-877's DNS road already sets `handshake_quiet` and `hold` (`crates/podssh-cli/src/carrier_dns.rs:190`,
`crates/podssh-cli/src/carrier_dns.rs:88`). T-831's codec version 2 is left to its own entry. No script or workflow
names a moved file.

Run here (Linux, Rust 1.99.1): `cargo build`; clippy (`-D warnings -A clippy::collapsible_if`, all targets) of the
gate's packages, and with the features `ts`, `iroh-test`, `tor`, `warp`, `zerotier-test`, `gsr`, `devtunnel` (with
`devtunnel-standin`), `tox,yggdrasil,hyperdht,strelay,filehost` together, of the relay role (`serve,plain-ws,quick,quic`
and `serve,quick,piping,plain-ws`), and of `-p podssh-ssh -p podssh-cli --target x86_64-pc-windows-gnu`: clean;
`cargo fmt -p podssh-ssh -p podssh-cli -p podssh-relay -p podssh-ws --check`, `python3 scripts/check-repo.py`,
`cargo todo check`, and podcrates' `check-consumer-toolchains.py` and `check-consumer-tests.py`: pass.
`cargo test --no-fail-fast`: `-p podssh-ssh` 45 suites, 766 passed, 7 ignored; `-p podssh-ws` 16 suites, 101 passed;
`-p podssh-relay` 66 suites, 107 passed; `-p podssh-cli --lib` 1304 passed, and its 254 test targets in batches of 30
(the disk of this container holds a few GB) 1296 passed, 3 failed (`job_far`, at this container's stand-in of `rm`, as
before), 65 ignored. With swtpm 0.7 and OpenSSH 9.6p1: `-p podssh-ssh --test tpm_key -- --ignored` 4 passed, and
`-p podssh-cli --test keygen_tpm` 5 passed and with `--ignored` 2 passed (a login to sshd, again after a signed policy).
`podssh man --llms` gives `llms.txt` and `llms-full.txt` unchanged. Not run here: `cargo deny` (not installed), the
static build with zig and `scripts/check-static.sh` (no zig), a Windows host (the TBS way is checked by clippy for
Windows alone; the gate's `windows` job runs its test), and the doc tests of podssh-cli's batches.

The asks of podcrates, for a COORD issue `(to podcrates)`: (a) `pod-tpm`'s `Tbs` with tbs.dll loaded at run time from
System32, each command bounded by `Limits` with `Tbsip_Cancel_Commands` from another thread and the context broken
after, and the probe of `Tbsi_GetDeviceInfo` for a TPM 2.0, so that podssh drops `windows.rs` and `tbs.rs`; (b) a knob
of `SoftTpm` for an owner's hierarchy with a password (`TPM2_CreatePrimary` under `0x40000001` gives
`TPM_RC_BAD_AUTH`), and, as podnet and podvm meet Windows too, the fallback to the storage key kept at `0x81000001` as a
flow of the crate; (c) the trial `pod-tpm.run`'s list of `crates/podssh-ssh/src/tpm` no longer holds at podssh's
`main` (it has `agent.rs`, `host.rs`, `windows.rs`, `tbs.rs` and their tests).

2026-11-25, the take of podcrates `v0.85.0` (`1d1c9fc`, its release notes "How a consumer takes it", podssh): each pin
and `issue-sync.yml` at the tag; `Failure::io` takes a step in the two tests that call it
(`crates/podssh-relay/tests/quick_edge_warp.rs`, `crates/podssh-ws/tests/vless_coalesce.rs`); and as the `Display` of a
failure of `Failure::io` is now its step alone, the six places that showed a failure of `pod_quic::endpoint` with
`to_string()` show `chain()` (`crates/podssh-relay/src/serve/quic.rs`, `crates/podssh-relay/src/quick/quic.rs` twice,
`crates/podssh-ws/src/tuic/mod.rs`, `crates/podssh-ws/src/hysteria/quic.rs` twice). Found by a read-only audit of each
display of a failure of `pod-gsr`, `pod-ws`, `pod-unit`, `pod-quic`, `pod-warp`, `pod-proxy`, `pod-cloudflare` and
`pod-natprobe`: podssh's glue over `pod-gsr` and `pod-warp` showed `chain()` already, and podssh reaches no
`Failure::io` of `pod-ws`, `pod-proxy` or `pod-unit`. No test asserted the old words. The asks of podcrates (COORD-150):
`pod-quic`'s `connect::handshake` and `pod-relay`'s `quic_road::dial` join their failures with `to_string()`, so a
failed UDP socket now loses its cause there; and `pod-warp`'s `each_door_failed` keeps the first door's stage, so a
refusal at a proxy of the second door alone is no longer seen by `podssh_warp::at_proxy`.

2026-11-27, the take of podcrates `v0.86.0` (`22d1a75`, `PodUtils/podcrates#272`): each `Cargo.toml` pin, all 39
`PodUtils/podcrates` entries in `Cargo.lock` (resolved with Rust 1.99.0), and `.github/workflows/issue-sync.yml`
(`@22d1a7557c982b8eb5bef5b8c0e030f5ac54f6ef`) at `v0.86.0`. Breaking-change updates: `e2e::Error::Target(_)` and
`ends::BEARER_REFUSED` in `channel::judged` (PodUtils/podcrates@T-1403, PodUtils/podcrates@T-1408); `Redemption::bearer`/`Redemption::grant` in `grants::door`
and `tests/reverse_exit_caller.rs`, with `bearer::refused_line_of` reading `BEARER_REFUSED` (PodUtils/podcrates@T-1408);
`PairError::Forbidden { detail, once }` and `PairError::NotMade { detail }` across `pairs.rs`, `relay_cmd.rs`,
`relay_halt.rs`, `relay_renew.rs`, `node_expiry.rs`, `node_rotate.rs`, `relay_conform_reverse.rs` and
`tests/node_months.rs` (PodUtils/podcrates@T-1407); `tests/update.rs` updated for PodUtils/podcrates@T-1411 (`Unverified::Bundle` no longer prints the
Sigstore roots hint). Wired fixes and glue removed: `ConnectError::Ended` (T-905, PodUtils/podcrates@T-1396), `pod-manual` failed-pager
fallback (T-975, PodUtils/podcrates@T-1412), `pod-identity` allowlist and `KEY_FORMS` (PodUtils/podcrates@T-1406, `allow_said.rs` test updated for
singular/plural `bad_lines_said`), `pod-tls` `CERTIFICATE_WORDS`/`plain_certificate` (PodUtils/podcrates@T-1409; `man/facts/trust.rs`,
`tests/faults.rs`, `scripts/interop-faults.sh` and `scripts/ts-headscale.sh` updated for plain certificate words;
`llms.txt`/`llms-full.txt` regenerated), `pod-session` `client::Unheard` in `ping/node.rs` (PodUtils/podcrates@T-1410), and `pod-core`
`text::{plain, io_words}` in `podssh-ws/src/text.rs` (PodUtils/podcrates@T-1421). Verified (Antigravity Linux x86_64, Rust 1.99.0):
`podssh-ws --lib` 16, `podssh-relay` `identity::allow` 3 / `identity` 12 / `reverse_carrier` 7 / `reverse_exit_caller`
4, `podssh-cli --lib` 120, `io_error_lines` 6, `serve_bearer` 3, `node_months` 1, `node_routes` 2, `update` 18,
`carrier_dns`, `faults` (including both ignored cert tests); `podssh-todo`, `podssh-warp`, `podssh-gsr` check clean;
clippy (`-D warnings -A clippy::collapsible_if`) and rustfmt clean across all four core crates.


2026-12-02, the take of podcrates `v0.87.0` (`59a87c9`, `PodUtils/podcrates#286`): each `Cargo.toml` pin and
`issue-sync.yml` (`@59a87c93e40e61e7764b585f416639f4a27ff490`). `adoption/podssh/` held no patch, so the take was by
hand. Three changes of the build, of which the tag's notes named one: `pod_relay::grant::openssh_public` removed
(`grants.rs` calls `openssh()`); `pod_egress::wisp::Connect` gained `login` (`podssh-ws/src/wisp.rs` gives `None`);
`pod_proxy::ProxyKind::Https` (doctor names it, and `podssh_ws::dial::dialer` gives each dialer the TLS of an
`https://` proxy: T-1097). The catalog's last proxy node is gone (podcrates' entry 1661), so the forwarder's catalog
test reads the lists alone when no node is named. COORD-148 (#358) is answered (podcrates' entry 1390): `podssh tx`'s
far end gives the codec the pane's size (`Transfer::set_size`, again on a resize) and writes each frame at once, the
40 ms pacing gone (`docs/terminal.md`). Verified (Linux x86_64, Rust 1.99.0): clippy of the gate's packages with
`-D warnings`: no warning; `cargo fmt --check`: clean; `cargo test --locked --no-fail-fast`: 4,563 passed, the
failures the two above (repaired) and `job_far`'s three of this shell's `rm` stand-in; `cargo test -p podssh-cli
--lib`: 1,426 passed after the repairs.

2026-12-03, the take of podcrates `v0.88.0` (`ccfca29`): each `Cargo.toml` pin, the 39 `PodUtils/podcrates` entries of
`Cargo.lock` (resolved with Rust 1.99.0) and `issue-sync.yml` (`@ccfca29070521af2dfc9c9be78b740c8642e022d`).
`adoption/podssh/` held no patch, so the take was by hand. iroh 1.6.0 (PodUtils/podcrates@T-1103): podssh-cli's
`iroh` takes `>=1.6.0, <1.7`, podssh-relay's `iroh-relay`, `iroh-base` and `iroh-dns` take 1.6.0 and its `noq` 1.6,
and the root's `[patch.crates-io]` keeps `iroh-relay` on `PodUtils/podcrates:vendor/iroh-relay` 1.6.0 at the tag. The relay role's
`/relay` offers `iroh-relay-v2` and `-v1` alone (`serve/meet_iroh.rs`, `OFFERED`): iroh 1.6's client offers v3
first, whose challenge binds the URL that the client dialed, and the role runs the handshake with no URLs, so with
v3 three of the four tests of `tests/relay_meet.rs` failed (measured with the filter taken out); the handshake of
v2 is allowed past its deprecation. The breaking changes: `answer_wait: AnswerWait::Bound` in each
`vless`/`trojan`/`vmess::Dial` (the wait as before; PodUtils/podcrates@T-1528); `dial_target`, `Routes::open` and
`TcpHandler::Stream` are `Prefixed<pod_proxy::Stream>` (PodUtils/podcrates@T-1434, PodUtils/podcrates@T-1930): `reverse::tcp::dial_target`,
`node_unix_open::open` (a Unix route as `Stream::Tcp` with no byte given back), the exit's `ExitDial`
(`node_exit::dial`, `Stream::Tcp`), the keeper of `--no-e2e` (`node_upgrade::tcp_keeper`) and a `Movable` of
`Prefixed<Stream>` through `pod_relay::reverse::tcp::socket` (`session/handover.rs`, feature `pair`); `e2e::hold::holds()`
gives the holds that taker once (PodUtils/podcrates@T-1955), as podssh's own `Routed` serves `Routes::open_with`;
`derp::servers::answers` gives `pod_derp`'s `Unanswered`, so a search of the DERP servers stops at a failure of the
proxy (PodUtils/podcrates@T-1681); a pair's name is lower case alone (PodUtils/podcrates@T-1682):
`podssh_ws::names::check_node_name` is `pod_core::names::check_node_name`, since a node reads no route word with an
upper-case letter, the refusals of a route, a share and a service name say "lower-case letters", the manual's
`pair-LABEL.json` and `operator-NAME.json` come from a lower-case label, and `tests/serve_install.rs` pins `B`;
the table of `sysexits` in `exitmap_tests.rs` has 74 as `Class::IoErr` (PodUtils/podcrates@T-1413). `pod-tls` offers
secp384r1 (PodUtils/podcrates@T-1862), which closes T-1089. No script or workflow greps a changed line of the tag's
"Error texts". `pod-tpm`'s `Tbs::open(limits)` is not taken: podssh's `tpm/windows.rs` keeps its own context of TBS, so
nothing of podssh calls the changed function; the Windows build is not checked here (no `x86_64-pc-windows-gnu`
target or MinGW). Verified (cloud container, Linux x86_64, Rust 1.99.0): clippy of the gate's packages, of the
features `podssh-cli/iroh-test`, `serve,plain-ws,quick,quic` and `warp` with `-D warnings`: no warning; `cargo fmt
--check` of the four core crates: clean; `cargo test --no-fail-fast -p podssh-relay -p podssh-ws -p podssh-ssh`:
1,161 passed; `-p podssh-cli -p podssh-ws`: 3,082 passed, the failures the three above (repaired: `--lib` 1,521 and
`serve_install` 9 then passed) and `job_far`'s three of this shell's `rm` stand-in; `-p podssh-relay --features
serve,derp,iroh-serve --lib -- serve::meet serve::derp` 19 and `--features serve,iroh-serve --test relay_meet` 4;
`-p podssh-cli --features podssh-cli/iroh-test` `--lib` 1,529 and the iroh tests (`iroh_road`, `iroh_cli`,
`chat_iroh`, `pipe_iroh`, `pipe_iroh_record`, `relay_serve_iroh_net`) 17; `--features podssh-cli/ts` `--lib` 1,523
and `ts_probe` 9; `podssh-todo`, `podssh-core`, `podssh-probe` and `podssh-gsr`: each passed;
`python3 scripts/check-repo.py` and `cargo todo check`: ok.

2026-12-03, the push of the take (`846f7f3`, run 47137812574): `deny` failed: `pod-release` `v0.88.0` reads bzip2
through `libbz2-rs-sys` 0.2.7, whose license is bzip2's own (SPDX `bzip2-1.0.6`, permissive, the notice kept).
`deny.toml` allows it for that crate alone, and `about.toml` accepts it for that crate, so the notices of a release
carry its text. `cargo deny --locked check licenses bans sources` (0.22.3): bans ok, licenses ok, sources ok.

2026-12-10, the take of `v0.92.0` (`7af2aed`, PodUtils/podcrates#328): each pin of the 66 moved, the lock updated. Two
changes of podssh: `podssh-relay`'s wrappers of the cleartext road give `pod-relay`'s new types (the attempts of the road
with its session; `OpenError` for one attempt), and `context::settings` gives `pod-relay` the shape of HTTP/2 that podssh
chose (`h2_shape`, T-1173). Measured on Linux x86_64: the workspace builds with its tests; `cargo test` of `podssh-relay`,
`podssh-ws` and `podssh-ssh` passed whole; of `podssh-cli`, each target but `job_far` (3) and `output_full_far` (1), which
meet the hosted session's own `rm` guard as on `origin/main` (T-1226). The steps that the notes ask of podssh and that the
record lacked are T-1241 to T-1247; the blocked entries that the tag does not unblock stay so (T-1155, T-1174, T-1179,
T-1188, T-1228; T-1165 has the crate's half, `pod_session::shell`).

2026-12-10, the take of `v0.93.0` (PodUtils/podcrates#335, COORD-185 of podcrates): each pin of the 66 moved, the lock
updated, and `ed25519-dalek` 3 with `alloc` in the workspace (pod-cover's version; 3 has no `std`). The changes of
podssh: the rank of the relay hosts on pod-relay's rank of each target (`by_target`, the legs of `rank::Figures`,
`rank::order`; `relay_rank_cached.rs`; a background rank stays the rank of `github.com:22`, once a day as Q89 says,
and runs none of pod-relay's rounds of the legs, which dial the target); the note of a rank of another target said at
`-v` of `ssh` alone; `Exit::NoReverseRoad` mapped to 69 in `node`, `serve`'s cycle and its forwards (T-1179); and
`doctor --dns-zone` reads `Answer::others()`, as `answer.records` now holds the records that pod-dns does not decode
(T-1267). Measured on Linux x86_64: the workspace builds with its tests; `cargo test --workspace --no-fail-fast`,
5,222 passed and 5 failed: the four of T-1226 and `doctor_dns`'s stand-in of a portal, which T-1267 repaired. The
steps of the notes that are not done in the take are T-1263 to T-1267 (the DERP bound, the pager, the cover, the ECH
store, the DNS zone); T-1228 is unblocked (`pod_e2e::ends::opening`). The relay role's copies that the tag now has
(`serve/meet_iroh.rs`'s `admits` and `Door`, `serve/reverse/carrier.rs`) stay: the role is podcrates' to port
(T-1135, COORD-169).

# T-685: The checks of the retired rules: the gate's `CC=/nonexistent` and its steps at a minimum Rust, edition 2021

**Source:** the operator, 2026-11-05: "we use whatever is necessary, including c, zig, modern rust,
no backwards compat ... the only rule is: everything must be statically compiled", and for podssh:
"change it and avoid self sabotage" (`docs/decisions.md`, 2026-11-05).
**Category:** chore
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The rules of no C in the library crates and of Rust 1.89 are retired, but the gate still enforces
them: a crate of podcrates that links C, or that declares edition 2024 and the newest stable Rust,
fails podssh's gate the day podssh takes it (T-684). The one rule that remains, a statically
compiled binary, has no check of its own beside the release's.

## Premise

- Read: `scripts/gate.sh:21` lists the steps `msrv`, `msrv_ssh`, `msrv_ts`, `msrv_iroh`,
  `msrv_warp` and `msrv_tor`, each a check of crates at a declared minimum Rust
  (`scripts/gate.sh:315` and after); CI's matrix is `sh scripts/gate.sh --list`
  (`.github/workflows/build.yml:93`), so a step removed from the list leaves CI.
- Read: `scripts/gate.sh` runs 17 commands under `env CC=/nonexistent CXX=/nonexistent`, which
  refuse a crate that builds C (`scripts/gate.sh:128` tells why).
- Read: `Cargo.toml:55` declares `rust-version = "1.89"` and `Cargo.toml:49` edition 2021; each crate
  declares its own minimum (1.89, 1.91 or 1.92).

## Approach

1. `scripts/gate.sh`: the steps `msrv*` leave the list; each `env CC=/nonexistent CXX=/nonexistent`
   prefix goes; the comments that state the old rules say the new one.
2. A check of the one rule: the release's binaries are static (Linux: `file` and `readelf -d` show
   no interpreter and no `NEEDED`; Windows: no MSVC runtime DLL in the imports; macOS links only
   the system's libraries, the static form the platform allows), in the gate's step `release` and in
   `release.yml`, with a plant that links a binary dynamically.
3. Edition 2024 and the build image's stable Rust as `rust-version`, crate by crate, with `cargo fix
   --edition` and the tests of each crate; the Cargo.toml comments and `docs/development.md`,
   `docs/architecture.md`, `docs/design.md` (section 3) that state the old rules.

## Prove

```sh
export CARGO_BUILD_JOBS=4
sh scripts/gate.sh --list
sh scripts/dev.sh check
python scripts/check-repo.py
```

The list holds no `msrv` step; the gate passes on edition 2024; the check of a static binary passes
on the release's binaries and fails on its plant.

## Correction

2026-11-05. Approach 3 names "the build image's stable Rust" (1.99.1) as `rust-version`. The crates
of PodUtils/podcrates declare 1.97, and the owner's ruling is that the consumers match podcrates'
toolchain (`docs/decisions.md`, "The crates of PodUtils/podcrates"): podssh's crates declare 1.97,
raised with podcrates'. The gate still builds on the build image's 1.99.1.

## Done

2026-11-05.

- Approach 1 and 2 (`6514238`): `scripts/gate.sh` has no step `msrv*` and no `CC=/nonexistent`;
  the tests of the step `msrv_tor` are the new step `tor`; `sh scripts/gate.sh --list` prints `lint
  libs record ssh ts iroh tor m6 release`. `scripts/check-static.sh` checks a Linux ELF (no
  `INTERP`, no `NEEDED`) in the step `release` and in the three Linux jobs of `release.yml`; the Mac
  and Windows jobs keep their own checks (`otool -L`, `dumpbin`). `scripts/plant.sh` (`sh
  scripts/dev.sh plant`, CI's job `plant`) proves that the check refuses a program linked
  dynamically by the build image's cc (its `NEEDED` `libc.musl-x86_64.so.1` named) and passes it
  linked with `-static`: passed in the build image.
- Approach 3: edition 2024 and `rust-version = "1.97"` for each crate, from the workspace (the
  crates' own minimums 1.89, 1.91 and 1.92 are gone). `cargo fix --edition --workspace
  --all-targets --all-features` changed 11 files: `unsafe` around each write of the environment
  (a comment says why), `use<..>` on three `impl Trait` returns; its rewrites of `if let ... else`
  into `match` (the new scope of an `if let`'s temporaries changes nothing there) and of `expr`
  into `expr_2021` were taken back. `rustfmt.toml` keeps `style_edition = "2021"`, so that no file
  changes its order of `use`. Clippy of the edition asks for a chain of `let` in 137 places
  (`collapsible_if`), some in the files that wait for podcrates: the gate allows that lint alone
  (`LINTS_ALLOWED`); one `let_and_return` is repaired. The six clippy commands of the step `lint`,
  warnings denied: no warning. `cargo test --locked --no-fail-fast` (the default members): 4,107
  passed, 0 failed, 48 ignored (live tests and the long checks), on this host's Rust 1.99.1.
- Waits: the gate in the build image runs in CI on the push (Q88: the session does not wait on it);
  armv7's build takes Alpine's rust, and `scripts/check-rustc.sh` stops it with both versions named
  if that rust is older than 1.97 (a release is not in this work's scope).

# T-686: The publish of the crates to crates.io: `.github/workflows/publish.yml`, apart from the release

**Source:** the owner, 2026-11-05, by the podcrates session's briefing ("publish.yml everywhere";
`docs/decisions.md`, "The crates of PodUtils/podcrates").
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

crates.io trusts one workflow of PodUtils/podssh, `.github/workflows/publish.yml`, in the
environment `crates-io`; the file does not exist, so no crate of podssh can be published from CI,
and no token may be stored to do it another way.

## Premise

- Read: `.github/workflows/` holds `release.yml` and no `publish.yml`.
- Read: `Cargo.toml` sets `publish = false` for the workspace, and each crate inherits it.
- Read: `.github/workflows/release.yml`'s job `tag` pushes the tag with `GITHUB_TOKEN` and then
  dispatches `release.yml` on it, as a tag pushed that way starts no workflow.

## Approach

1. `publish.yml`: on `push: tags: ['v*']` and `workflow_dispatch`; `permissions: {}` at the top.
   A job `dry-run` reads the switch `[workspace.metadata.podssh] crates-io` and, on a tag, checks
   that it names the workspace version; it packs each crate that the workspace lets out with
   `cargo publish --workspace --dry-run` (none while each says `publish = false`). A job `publish`,
   in the environment `crates-io` with `id-token: write` and `contents: read`, runs only when the
   switch is true at the tag and `build.yml` is green at its commit: `rust-lang/crates-io-auth-action`
   pinned to its commit (v1.0.6), then `cargo publish --workspace --no-verify` with its token.
2. `Cargo.toml`: the switch, false.
3. `release.yml`'s job `tag` dispatches `publish.yml` on the tag after `release.yml`.

## Decision

The model is PodUtils/podcrates' own `publish.yml`, with the gate's `build.yml` in the place of its
`ci.yml`. The dry run passes when no crate is let out, with a line that says so: a run on each tag
that failed for want of a crate to pack would be red on each release until T-687, where the owner's
names decide. Lost: `cargo publish --workspace --dry-run` alone, which fails with nothing to publish.

## Prove

```sh
python scripts/check-repo.py
python -I -c "import tomllib; print(tomllib.load(open('Cargo.toml', 'rb'))['workspace']['metadata']['podssh'])"
```

The workflow's actions are pinned by commit (check 8 of `check-repo.py`); the switch reads false.
The first run of `publish.yml` is at the next tag.

## Done

2026-11-05. `.github/workflows/publish.yml` as the Approach says; `Cargo.toml`'s switch
`[workspace.metadata.podssh] crates-io = false`; `release.yml`'s job `tag` dispatches `publish.yml`
on its tag (three tries) after `release.yml`. `python scripts/check-repo.py`: each check passed, 96
uses of an action read, each pinned by its commit. The switch reads `{'crates-io': False}`; the
dry run's list of the crates let out, from `cargo metadata --no-deps`, is empty, so it packs none
and says so. Waits: the first run, at the next tag (no release is in this work's scope).

# T-687: The first crates of podssh on crates.io: which crates, under which names, and with what in the place of the vendored patches and the git sources

**Source:** the owner, 2026-11-05 (`docs/decisions.md`, "The crates of PodUtils/podcrates"): the
publish switch stays false until the owner rules that podssh publishes; a new name is reserved by
the owner before its first publish.
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

`publish.yml` (T-686) can publish only what the workspace lets out, and today no crate of podssh
can go to crates.io as it is.

## Premise

- Read: crates.io holds `podssh` for PodUtils (0.0.0); `podssh-ssh`, `podssh-irc` and
  `podssh-probe` wait in the owner's queue; the binary's package is `podssh-cli`, and
  `podssh-ws`, `podssh-relay`, `podssh-core`, `podssh-iroh`, `podssh-warp`, `podssh-tor`,
  `podssh-ts` and `podssh-todo` have no reserved name.
- Read: `Cargo.toml`'s `[patch.crates-io]` puts `vendor/russh` and `vendor/ssh-key` in the place of
  their releases; a published crate cannot carry a patch, so a `podssh-ssh` from crates.io would
  build without them.
- Read: `podssh-todo` and `podssh-relay` take crates of PodUtils/podcrates by a git tag (Q1); a crate
  with a git dependency cannot be published.

## Approach

When the owner rules: the crates to publish, each name reserved; the binary's package named
`podssh` (or published under that name); russh's and ssh-key's patches upstream or published as
crates of their own; the crates of podcrates from crates.io where a published crate needs them.
Each such crate loses `publish = false`, each internal dependency has `path` and `version`, the
version is above 0.0.0, and the switch turns true.

## Prove

```sh
cargo publish --workspace --locked --dry-run
```

It packs and builds each crate that is let out; then the first tag publishes them from
`publish.yml`.

## Blocker

The owner (ruling of 2026-11-06, `docs/decisions.md`): podssh stays a beta until the owner calls it
stable, and only then does a session ask the owner again whether podssh may publish to crates.io,
which crates and under which names. Until then the switch stays false.

# T-688: Three tests failed once on CI's macOS runner at `67c0768`: the pipe's end of input on a Unix socket, and two of `doh_wire` timed out resolving

**Source:** the session of 2026-11-05, CI's job `macos` of run 42035545363 (`67c0768`, T-683).
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A test that fails at random hides a real failure. On macOS, at `67c0768`, whose change was only
the repository's name: `unix_connect_passes_the_end_of_input_on_and_the_answer_comes_back` (`-p
podssh-cli --test pipe`) saw no end within 10 s although the server had read each byte, answered
and podssh had shut the write half down; `a_wrong_cached_address_fails_tls_on_the_name` and
`the_dialer_hands_a_cached_address_that_does_not_connect_to_the_next_source` (`-p podssh-ws --test
doh_wire`) timed out after 20 s "resolving" a name of `.invalid`. The next run (`6514238`) passed
the same job.

## Premise

- Read: `crates/podssh-cli/tests/pipe_seen/mod.rs:163` fails with "no end within 10 s".
- Read: `PodUtils/podssh:crates/podssh-ws/tests/doh_wire.rs:160` and `PodUtils/podssh:crates/podssh-ws/tests/doh_wire.rs:199`
  expect a connect or a TLS refusal, and got a timeout of the resolver.

## Approach

Find why each waits on macOS (the resolver of `.invalid` that the test meant to avoid, and the end
of a Unix socket's read half after the write half shut down), repair the cause, and run each test
50 times on the macOS runner.

## Prove

```sh
cargo test -p podssh-cli --test pipe
```

Each passes 50 runs in a row on CI's macOS runner.

## Correction

2026-11-05. Two parts, two homes. `crates/podssh-cli/tests/pipe_seen` stays podssh's. `doh_wire`
tests the resolver, which goes to `pod-dns` of PodUtils/podcrates (Q101, wave 1, with `pod-proxy`'s
dial). Until podcrates imports the module, the repair is a fix in podssh; then podcrates ports it
and the test moves with the code (Rule Q3, `docs/decisions.md`).

2026-11-06, the log of the job (127272614830) read again: podssh wrote each of the 1,000,000 bytes,
`shutdown` of the Unix socket's write half returned Ok ("the other side's write half shut down"),
and the server had read every byte by 50 ms; yet its blocking `read` returned the end only at
10,076 ms, when the test killed podssh (10,074 ms). So the half-close was made and not seen: the
wait is in the delivery of the end on macOS, not in podssh's pump. The next step needs the macOS
runner (Actions are off for this account on 2026-11-06: a push starts no workflow): the test run
50 times there, with a second read of the server under a short timeout, to tell a lost wakeup of
the reader from an end never queued.
The pipe's part is T-465's failure again; its words and their probe are written there.

2026-11-13 (main session). The Prove named `cargo test -p podssh-ws --test doh_wire`, which moved with the
resolver to PodUtils/podcrates (`PodUtils/podcrates:crates/pod-dns/tests/doh_wire.rs`, Rule Q3), where its runs are podcrates'; the
Prove here keeps the pipe's test alone.

## Done

2026-11-13: `suite-repeat.yml` on `macos-15` (run 43341687378, at `d5403f7`), package podssh-cli, test `pipe`,
filter `unix_connect`, 50 runs in a row: 0 of 50 failed. The failure of 2026-11-05 did not come back in 50 runs;
the delivery of the end of a Unix socket's read half on macOS, which the log of that day showed late, is watched
by T-465, which keeps the words of its probe and waits for the next failure on the gate's macOS job. The resolver's
two tests are pod-dns's.

# T-689: `cargo test -p podssh-relay --test pair_code` overflows its stack on Rust 1.97 in a debug build

**Source:** the podcrates session, 2026-11-05: its trial of `pod-tls` at `d4e186d`, with no patch
of podcrates.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The crates declare Rust 1.97 since T-685, and on 1.97 a debug build of the pairing's test by a
short code overflows its stack; the gate builds on the build image's 1.99.1, where it passed.

## Premise

- Read: the podcrates session's report: `cargo test -p podssh-relay --test pair_code` overflows on
  Rust 1.97, debug, at `d4e186d`.
- Read: `scripts/gate.sh` runs the test with the features `pair,code,serve` in the step `libs`.

## Approach

Run it on Rust 1.97 with those features, find the frame that grows (a large future held on the
stack is the likely one), and box it or run the test's work on a thread with a stack of its own.

## Prove

```sh
cargo +1.97 test -p podssh-relay --features pair,code,serve --test pair_code
```

It passes on 1.97 and on the build image's Rust.

## Correction

2026-11-05. The pairing by a short code goes to `pod-wormhole` (`code/`) and `pod-relay` (the
exchange) of PodUtils/podcrates (Q101, waves 3 and 2). Until podcrates imports it, the repair is a
fix in podssh (the stack of the test, a thread with a stack of its own, is podssh's), and podcrates
ports it (Rule Q3, `docs/decisions.md`).

## Done

2026-11-06. Closed as moot by the owner's ruling (`docs/decisions.md`, 2026-11-06): the workspace
builds on Rust 1.99, the gate's, where `pair_code` passes; 1.97 is no target.

# T-690: Two regressions of the adoption of `pod-proxy`: an upload through a relay that cuts lost each answer, and `podssh ts` got `socks5://` for its SOCKS5 proxy

**Source:** CI at `a791553` (T-684, `pod-proxy` v0.3.0): the gate's steps `release` and `ts`.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

After `a791553`, `podssh cp` up through a relay that ends each session after 1,500,000 bytes failed at
write 0 on each of its five tries (exit 70; the interop check `resume.cut.up.sftp`), where it went on
at each acknowledged offset before. And `podssh-ts`'s test of a SOCKS5 proxy failed: the fork got
`socks5://` where it gets `socks5h://`.

## Premise

- Measured here, with the same stand-in relay (`scripts/fake-relay.py`, mode `closeall:1500000:1011`)
  and a local sshd: the binary of `d3745ab` read the server's answers of five writes (1,233 bytes) at
  0.53 s and finished; the binary of `a791553` sent the same 1.5 MB and read nothing after 0.12 s
  until the cut, so no write was acknowledged. Both set the same socket options (`TCP_NODELAY`,
  `TCP_NOTSENT_LOWAT` 16 KiB).
- Read: the TLS roads dial through `pod_proxy::Dialer` as `pod_core::Dial`, which gives rustls the
  connection inside `pod_proxy::Stream`; that type passes no vectored write on (its `WriteLimit` does).
  With the bare `TcpStream`, as `d3745ab` gave it, the upload goes on at each offset again.
- Read: `pod-proxy` writes a SOCKS5 proxy that the user named `socks5://` so; the Tailscale fork reads
  a SOCKS5 proxy by its scheme `socks5h://` and always sends the name.

## Approach

1. `PodUtils/podssh:crates/podssh-ws/src/dial/bare.rs`: a `Dial` over podssh's dialer that gives a TCP connection as
   the bare stream; `ech::open` dials through it. The cause goes to PodUtils/podcrates (a `Stream`
   that passes vectored writes on), and this way stays until podssh takes that fix.
2. `podssh-ts`'s `TsProxy::url` writes `socks5h://` for a SOCKS5 proxy: the fork sends the name.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --features plain-ws
cargo test -p podssh-ts --test config
sh scripts/dev.sh run -- 'sh /work/scripts/gate.sh release'
```

The upload through the stand-in that cuts goes on at each offset and its copy is equal; the test of
the SOCKS5 proxy of `podssh ts` passes.

## Done

2026-11-06. Measured here: with the fix, `podssh cp` up through the stand-in in mode
`closeall:1500000:1011` went on at 1,305,600, 2,611,200 and 3,916,800 and copied 4.8 MiB, equal, twice
in a row; without it, exit 70 at write 0 on each try. `cargo test -p podssh-ws --features plain-ws`:
342 passed; `cargo test -p podssh-ts --test config`: 8 passed; clippy with `ts`, rustfmt. The gate's
step `release` in the build image runs in CI on the push (Q88).


# T-691: Dependabot's updates of 2026-11-06: taiki-e/install-action 2.90.0 and aes 0.9.4

**Source:** PodUtils/podssh#149 (`taiki-e/install-action` v2.88.1 to v2.89.1, the actions group)
and #150 (aes 0.9.3 to 0.9.4, the minor and patch group), Dependabot, 2026-11-06; the operator's
ruling of 2026-10-30 (`docs/decisions.md`): a session repairs what an update breaks, and commits
the update with the repair.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Two updates wait as pull requests, and the daily `record-issues` is red until their numbers are in
the record.

## Premise

- Read: `.github/workflows/deny.yml:32`, `fuzz.yml:32` and `release.yml:441` pin
  `taiki-e/install-action` at `68a389c` (v2.88.1); the pull request moves deny's and fuzz's only.
- Read: `Cargo.lock` holds aes 0.9.3, which `aes-gcm` 0.11.1 and `pkcs5` 0.8.1 take (the keys
  that russh and ssh-key read, and pod-tls's certificates).
- Inferred: Dependabot closes each pull request once `main` holds its version, as T-597's were.

## Approach

1. The three pins of `install-action` move together to `682ce6c` (v2.89.1), release's too, so
   that no workflow keeps the old one.
2. `cargo update -p aes@0.9.3 --precise 0.9.4`, then the tests of the crates that read keys and
   certificates.
3. `cargo todo remap Cargo.lock`; `docs/STATUS.md` records the versions.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -p podssh-relay
cargo deny --locked check
```

Each passes on aes 0.9.4; deny's and fuzz's jobs pass in CI on the push.

## Done

2026-11-06: the three pins of `taiki-e/install-action` are `682ce6c` (v2.89.1), release's too;
the lock holds aes 0.9.4. `cargo test -p podssh-ssh -p podssh-relay`: each target passed (exit 0).
`cargo todo remap Cargo.lock` found four citations of the lock that were stale before this change
(noq, ssh-key, rustls-native-certs, rustls), moved by hand to their packages' lines. cargo-deny is
not on this host: deny's job runs it in CI on the push.

Later the same day: Dependabot moved #149 to v2.90.0 (`b80e2bb`) and closed #150 once `main` held
aes 0.9.4. The gate (run 42174686787) and deny (run 42174686830) passed on #149's branch, whose base
is `75a0596` (this entry's aes 0.9.4 and its pins) with v2.90.0; the three pins move to it.

# T-728: Windows (x86_64, aarch64) and macOS smoke tests of each operator command, and `ProxyCommand` with Windows OpenSSH

**Source:** PodUtils/podcrates#35, cfb's ask A-X-12 (COORD-014, PodUtils/podcrates#38; the owner, 2026-11-09: podssh serves each operator command on Windows and macOS)
**Category:** measurement
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

Podssh builds for Windows and macOS (T-218), and the jobs `windows` and `macos` run the default tests. No
test runs each operator command there (`ssh`, `each`, `run`, `job`, `session`, `containers`, `proxy`,
`pipe`, `cp`, `mv`, `scp`, `sftp`, `edit`, `doctor`, `keygen`, `status`, `ping`, `health`, `node`, `operator`,
`mcp`, `net`, `update`) against a server, and none runs on Windows aarch64. OpenSSH for Windows with
`ProxyCommand podssh proxy %h %p` is not tested.

## Premise

- `.github/workflows/build.yml:307` (`windows`, `windows-2025`) and `:413` (`macos`, `macos-15`): tests, the
  system stores, repository checks, the console checks against MSYS2's sshd. No step per command.
- `scripts/release-short.sh`: the check of a release's binary; it runs on Linux.
- T-383 (done): `--detach` measured on Windows and macOS. T-678 (open): a node on Windows ends its sessions
  at its upgrade. T-214, T-218, T-282, T-288, T-294 are the Windows work already done.
- `docs/STATUS.md:275`: only the console and the MSYS2 sshd are measured on Windows.

## Approach

1. Write the new file scripts/smoke-operator.py: one table of commands, each with a short run against a local OpenSSH
   (Windows: MSYS2's sshd as `interop-conpty-msys2.py` has it; macOS: the system's), with a limit on each
   wait and the exit code read directly. The commands that need a relay run against `podssh relay serve`
   on the same host (a stand-in; no live service).
2. Add the step to `windows` and `macos`. Add a job on `windows-11-arm` for aarch64; if the runner is not
   available to this repository, build with the cross target and say so in STATUS.
3. A step with Windows' own OpenSSH client (`C:\Windows\System32\OpenSSH\ssh.exe`) and
   `-o ProxyCommand="podssh.exe proxy %h %p"` to the local sshd.
4. Each failure found is a defect entry (rule 8 of AGENTS.md section 5), or a repair in this session.
5. The Access TCP client waits for podcrates T-117: see T-729.

## Decision

2026-11-17 (main session).

- **The plant is a wrapper on the ProxyCommand line** (`smoke_servers.plant_wrapper`) that writes one byte, then runs
  `podssh proxy`. It is what a `podssh proxy` that wrote the byte would put on OpenSSH's stdin. No hook goes into the
  binary for a test. Lost: a variable that podssh reads to write the byte (code of a test in each released binary).
- **The relay's certificate comes from openssl's command line**, which each runner has (Git for Windows' or MSYS2's
  on Windows, LibreSSL on macOS). Lost: a binary of the test's to make one (more to build on each runner).
- **A row allows the documented refusal of a host that lacks a tool**: `job list` with no tmux (69) and
  `containers` with no docker, podman or kubectl (69). `net ls` with no net held is 78. The row checks that the
  command runs and ends as the manual says on that host.
- **`windows-arm` (the runner `windows-11-arm`) stays outside `all`** until a run proves the runner, MSYS2 and the
  toolchain there; its first result is read in `docs/STATUS.md`.

## Prove

```sh
python scripts/smoke-operator.py --list
python scripts/smoke-operator.py target/debug/podssh
python scripts/check-repo.py
```

Plant: make `podssh proxy` write one extra byte at its start on Windows; the OpenSSH client's banner check
fails and the table names the command.

## Done

2026-11-17. Written: `scripts/smoke-operator.py` (the table of 22 rows, `--list`, `--only`, `--install`,
`--plant`) and `scripts/smoke_servers.py` (the sshd, the relay role with a throwaway CA, the environment of a run
in `.work/`). Steps in `build.yml`: `windows` and `macos` run the rows and the plant; the new job `windows-arm`
runs the rows. Windows' own `ssh.exe` with `ProxyCommand podssh proxy` is the row `proxy` on Windows.

Measured here (Linux, 2026-11-17): `python scripts/smoke-operator.py target/debug/podssh`, 22 passed, each row
under 2 s. `--plant`: the row `proxy` alone fails ("banner exchange: ... invalid format"), as it must.

The runs, 2026-11-17: the gate's `windows-arm` (`windows-11-arm`, the image's Rust, MSYS2's sshd and openssl by
pacman) at `6cda86b`: 22 passed; `windows` (`windows-2025`, Windows' own `ssh.exe` with `ProxyCommand podssh proxy`)
at `6cda86b`: 22 passed and the plant failed the row `proxy` alone; `macos` (`macos-15`, the system's sshd as a non-root user,
LibreSSL) at `b95cda5`: 22 passed and the plant failed the row `proxy` alone. No row found a
defect of podssh on these hosts. `windows-arm` joins `all` (two runs passed).

2026-11-17: the gate's `windows-arm` at `6001f8a` (run 44124212972) failed the `ssh` row once: exit 255 in 0.9 s, "the
connection to 127.0.0.1:PORT was lost before the session ended: the connection closed unexpectedly"; each other row
passed, and the row passed at `5d6efd0` and before. The sshd's log of that row was out of the tail at the end (15 lines,
the later rows'). A failed row now prints the sshd's last 12 lines at once, for the cause at its next failure.

2026-11-18: the second failure, the gate's `windows-arm` at `9b1a911` (run 44212013082), printed them: the sshd
accepted the key, then logged `mm_request_receive: read: Connection reset by peer`: its own privilege-separated
session child died under its monitor, a fault of MSYS2's sshd on that runner, not of the client. A row whose
sshd log says that since the row began now runs once more, with a `note` line (`scripts/smoke-operator.py`,
`sshd_child_died`); a second failure stands, and a failure with no such line never runs again. Measured here
(Linux, 2026-11-18): `python scripts/smoke-operator.py target/debug/podssh`, 22 passed; `sshd_child_died` holds on a
planted log (the line after the row's start: yes; before it, or no file: no). The next `windows-arm` gates are its proof.

# T-754: Dependabot's updates of 2026-11-12: trufflehog, two actions, four crates of the minor and patch group, Arti's tor-rtcompat and tor-error 0.48, and num-bigint 0.5

**Source:** PodUtils/podssh#197 (trufflehog 3.99.8 in `images/trufflehog`), #198 (the actions group:
`taiki-e/install-action` 2.90.3 and `sigstore/cosign-installer`), #199 (the minor and patch group:
toml, crypto-bigint, cc and smallvec), #200 and #201 (tor-rtcompat and tor-error 0.47 to 0.48) and
#202 (num-bigint 0.4.8 to 0.5.1), Dependabot, 2026-11-12; the operator's ruling of 2026-10-30
(`docs/decisions.md`): a session repairs what an update breaks, and commits the update with the
repair.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Six updates wait as pull requests. Arti's crates move together, so 0.48 of two of them alone may
not build beside the rest at 0.47; num-bigint 0.5 is a major version.

## Premise

- Inferred: Dependabot closes each pull request once `main` holds its version, as T-597's and
  T-691's were.
- Inferred: Arti's crates of one release are taken together (T-353's feature `tor`).

## Approach

1. Each pin of `taiki-e/install-action` and `sigstore/cosign-installer` moves together, release's
   too; trufflehog's image moves to its new digest.
2. `cargo update` of the minor and patch group; Arti's crates of 0.48 together, with the feature
   `tor`'s tests; num-bigint 0.5 where the crate that takes it allows it, else the pull request
   is closed with a comment that names what holds it back.
3. `cargo todo remap Cargo.lock`; `docs/STATUS.md` records the versions.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -p podssh-relay
cargo test -p podssh-tor
cargo deny --locked check
```

Each passes on the new versions; deny's job and the gate pass in CI on the push.

## Correction

2026-11-17. The package podssh-tor is `pod-tor` of PodUtils/podcrates since podssh took `v0.65.0` (T-684): the Prove's tests of `podssh-tor` are podcrates' now (`cargo test -p pod-tor` there); podssh's part of it is the CLI's glue and its tests with `--features tor`.

## Done

2026-11-12: the pins of `taiki-e/install-action` are `cfdb7ed` (v2.90.3) in deny, fuzz and release, and of
`sigstore/cosign-installer` `756fe2d` (v4.1.3) in release and release-proofs; trufflehog's image is 3.99.8 at its
digest. The lock holds cc 1.11.1, crypto-bigint 0.7.11, smallvec 1.16.5 and toml 1.2.1 (with their parts), each
crate of Arti at 0.48 (podssh-tor's ranges `>=0.48, <0.49` together, as one release of Arti builds), and
num-bigint 0.5.1 for croc's road. `cargo test -p podssh-tor`: each target passed; `cargo check -p podssh-cli
--features tor`: no error; `cargo test -p podssh-relay --features croc --lib croc`: 19 passed (the curve SIEC and
the PAKE on num-bigint 0.5); `cargo test -p podssh-ssh`: each target passed. cargo-deny is not on this host:
deny's job runs it in CI on the push.

# T-771: 38 of the 307 planted defects no longer apply to the tree

**Source:** the main session, 2026-11-13, at the merge of T-321's CLI test: `git apply --check` of each
`scripts/plants/*.patch` on `main`.
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A plant whose patch no longer applies proves nothing: `scripts/plant-each.sh` reports it STALE, and its check
goes untested. 38 plants are stale: `t173-kept-offer-ignored`, `t173-ssh-contract-road`, `t255-joins-during-stop`, `t319-seq-ignored`, `t321-connection-unshared`, `t321-protocol-unoffered`, `t321-refusal-fallen-back`, `t326-reset-unnamed`, `t326-tls-failure-unread`, `t360-record-row`, `t433-share-unlocked`, `t435-carrier-off-asked`, `t449-derp-registered-late`, `t454-edge-visitor-dropped`, `t511-quick-derp`, `t533-taken-over-unsaid`, `t551-copy-race-skipped`, `t560-probe-skipped`, `t561-peers-ignored`, `t562-one-route`, `t595-proxy-carrier-dropped`, `t595-ssh-carrier-skipped`, `t599-fin-before-the-bytes`, `t599-unread-left`, `t608-two-probes-at-once`, `t614-ssh-exit-carrier-refused`, `t617-relay-written-always`, `t629-drop-after-runtime`, `t643-no-header`, `t644-sshd-unread`, `t645-version-before-key`, `t647-halt-after-the-token`, `t647-halt-not-final`, `t661-no-drain`, `t667-token-unchecked`, `t670-packet-unasked`, `t679-derp-own-keeper`, `t740-bare-connect-binary`.

## Premise

- Many plant code that moved to PodUtils/podcrates (T-684): `t321-connection-unshared` patches
  the pool of `podssh-ws`'s road of HTTP/2 (a file of its own then), which is `pod-ws`'s now; others patch lines that later work changed.
- `plants.yml` and the planted runs wait for the release check (T-251, Q88), so nothing ran them since.

## Approach

For each stale plant: where its code is podssh's, make the patch again against the tree; where its code moved to
podcrates, plant the same defect in podssh's glue where one exists (as `t321-road-never-offered` does for the
HTTP/2 road), else remove the plant and name the podcrates test that holds the property in its entry.

## Prove

```sh
for p in scripts/plants/*.patch; do git apply --check "$p" || echo "STALE $p"; done
```

No line STALE; each plant made again is caught by `sh scripts/plant-each.sh --here NAME`.

## Done

Partial, 2026-11-13 (a draft; nothing built or run): each of the 38 read against the tree and against
PodUtils/podcrates at `v0.39.0` (the tag that podssh pins), and each patch made again with `diff -u` against a copy
of the file. `git apply --check` of each patch of `scripts/plants/` at the draft's base: none fails. 24 remade where
the code is still podssh's, 5 planted again in podssh's glue where the glue decides the property, 9 removed where
the property is a crate's of podcrates alone and podssh's glue decides nothing of it.

| Plant | What was done |
| --- | --- |
| `t173-kept-offer-ignored`, `t173-ssh-contract-road`, `t255-joins-during-stop`, `t360-record-row`, `t433-share-unlocked`, `t435-carrier-off-asked`, `t533-taken-over-unsaid`, `t551-copy-race-skipped`, `t595-proxy-carrier-dropped`, `t595-ssh-carrier-skipped`, `t614-ssh-exit-carrier-refused`, `t617-relay-written-always`, `t647-halt-after-the-token`, `t647-halt-not-final`, `t661-no-drain`, `t670-packet-unasked`, `t679-derp-own-keeper`, `t740-bare-connect-binary` | Remade: the same lines, moved by later work; the same defect, EXPECT and RUN. `t740-bare-connect-binary` has no `.plant`: `.github/workflows/bare-interop.yml` applies it. |
| `t449-derp-registered-late` | Remade: the stand-in now counts the login before its answer, so the late registration goes after the answer's failure path, before the writer. |
| `t454-edge-visitor-dropped` | Remade: `connect` of `crates/podssh-relay/src/serve/behind.rs` now wraps the role in its probe; the visitor dropped there. |
| `t511-quick-derp` | Remade: the section of DERP leaves the list of a whole run and goes after it, so `--quick` runs it. |
| `t608-two-probes-at-once` | Remade: the second probe spawned before the leg, as before. |
| `t629-drop-after-runtime` | Remade: the bind's closure binds QUIC's socket too and keeps it; only the drop moves after the runtime. |
| `t644-sshd-unread` | Remade: `Door` has the field `published` now. |
| `t319-seq-ignored` | Planted in glue: the window is `pod-relay`'s (`window::Up`); `crates/podssh-relay/src/serve/http_road/sessions.rs` gives it the window's next number in place of the batch's, and acknowledges the batch's. EXPECT and RUN kept (the filter matches the renamed test `each_byte_comes_once_where_a_proxy_loses_answers_of_batches_and_cuts_answers_down`). |
| `t321-connection-unshared` | Planted in glue: the pool is `pod-ws`'s, held by `pod-relay`'s context; `crates/podssh-relay/src/context.rs` makes a new context at each call in place of a clone of the process's base. GROUP `cli-tests`, RUN the CLI's `h2_each_cli`, EXPECT "one connection was opened for the sessions at most". |
| `t326-reset-unnamed` | Planted in glue: the probe is `pod-ws`'s; `crates/podssh-ws/src/cleartext/mod.rs` reads its cut as a silence. GROUP `cli-tests`, RUN `doctor_cleartext`'s `a_path_that_resets_cleartext`, EXPECT "the line names the reset", SETUP Python and openssl, LIMIT 2400 (as `t326-doctor-reset-unnamed`, which plants at doctor's words). |
| `t560-probe-skipped` | Planted in glue: the check of the data path is `pod-warp`'s; `crates/podssh-warp/src/lib.rs` (`settings`) drops it whatever `PODSSH_WARP_PROBE` says. RUN and EXPECT: the lib test `tests::the_settings_follow_the_run`. |
| `t562-one-route` | Planted in glue: the routes in turn are `pod-warp`'s; `crates/podssh-warp/src/lib.rs` (`api`) gives the API its first base alone. RUN and EXPECT: the lib test `tests::the_bases_of_a_run_go_first`. |
| `t321-protocol-unoffered` | Removed: the SETTINGS are read in `pod-ws` alone. Held by `a_server_that_offers_no_extended_connect_gets_the_upgrade_on_a_new_connection` (PodUtils/podcrates, crates/pod-ws/tests/h2_road.rs). |
| `t321-refusal-fallen-back` | Removed: a refusal on HTTP/2 is read in `pod-ws` (and `pod-relay` for podssh's sessions); podssh's `h2_road::connect` serves tests only, so a plant there proves nothing of a session. Held by `a_403_on_the_connect_ends_the_session_with_the_relay_s_refusal` (crates/pod-ws/tests/h2_road.rs); podssh's `a_wrong_token_gets_the_role_s_refusal_on_the_road` runs the same code against the role. |
| `t326-tls-failure-unread` | Removed: `tls_failed` is `pod-ws`'s, and `pod-relay`'s `may_help` reads it. Held by `the_tls_road_fails_at_the_proxy_and_the_cleartext_road_carries_the_session` (crates/pod-ws/tests/cleartext_road.rs); end to end by podssh's `podssh_ssh_opens_its_session_in_cleartext_after_its_tls_failed`. |
| `t561-peers-ignored` | Removed: the doors in turn are `pod-warp`'s. Held by `the_doors_of_the_record_go_in_order` (crates/pod-warp/tests/net.rs) and `the_order_of_the_front_door_addresses` and `the_door_file` (crates/pod-warp/src/door.rs). |
| `t599-fin-before-the-bytes`, `t599-unread-left` | Removed: the stack inside WARP's tunnel is `pod-netstack`'s now, not smoltcp driven by podssh. Nearest: `a_closed_stream_sends_each_queued_byte_then_the_end` and `a_dropped_stream_sends_each_queued_byte_then_the_end` (crates/pod-netstack/src/stack/tests/close.rs), `a_full_tunnel_queue_holds_the_stack` and `queue_wakes_a_waiter` (crates/pod-netstack/src/device/tests.rs); neither case of T-599 (a far end that closed first; packets left while the queue out was full) has a test of its own there. |
| `t643-no-header` | Removed: the request is `pod-ws`'s. Held by `a_reverse_socket_states_its_dialect_and_a_forward_one_none` (crates/pod-ws/src/handshake.rs). |
| `t645-version-before-key` | Removed: the server's side is `pod-ws`'s. Held by `a_request_with_no_key_opens_raw_bytes_where_its_caller_asks` (crates/pod-ws/src/server.rs). |
| `t667-token-unchecked` | Removed: the key of the tokens is `pod-quic`'s (`TokenKey`). Held by `a_token_opens_only_as_it_was_sealed` (crates/pod-quic/src/keys.rs). |

Each removal is named in its entry's `## Done` too (T-321, T-326, T-561, T-599, T-643, T-645, T-667).

Merged by the main session the same day:

- `git apply --check` of each of the 302 patches: none stale. `cargo todo check` and `python scripts/check-repo.py`:
  pass.
- `sh scripts/plant-each.sh --here` the 28 with a `.plant`: 27 caught at first, `t435-carrier-off-asked` MISSED, as
  its remade patch named `transit::DEFAULT_URL`, which is the function `transit::default_url()` now; mended, it is
  caught. `t319-seq-ignored` was caught on the digests, `t321-connection-unshared` caught, `t629-drop-after-runtime`
  caught here as root. `t740-bare-connect-binary` runs in `bare-interop.yml`.
- The two cases of T-599 as tests of `pod-netstack`: asked as COORD-054 (#231), and in podcrates `v0.40.0`
  (taken 2026-11-13): `a_stream_whose_peer_closed_first_sends_each_queued_byte_then_the_end` and
  `the_packets_held_at_a_full_link_each_go_when_it_drains`, with the plants `netstack-close-wait-closes-at-once`
  and `netstack-link-drops-at-a-full-queue` there (T-599's record names them).

# T-778: The box has a profile that refuses `unshare`, `mount` and `ptrace`, as the real sandboxes do

**Source:** T-248's study (2026-11-13): the box's seccomp profiles let `unshare`, `mount` and `ptrace` pass.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The routes to a tty of T-775 to T-777 are chosen by what the host refuses. The box lets `unshare`, `mount`
and `ptrace` pass (`scripts/box/seccomp.json`), where the real sandboxes refuse the first two, so a run in
the box would take T-775's route that the sandboxes never give.

## Premise

- `scripts/box/seccomp.json` and `scripts/box/seccomp-sandbox-a.json` allow by default
  (`SCMP_ACT_ALLOW`) and refuse only `bind` and UDP, so `unshare`, `mount`, `ptrace` and `seccomp` pass;
  `docs/target-environment.md` names the refusals of `unshare`, `mount` and `chroot`.

## Approach

A third value of `BOX_PROFILE` for `scripts/test_in_box.sh` (or the two profiles changed, where nothing
needs those calls), refusing `unshare`, `mount`, `setns` and a `clone` of a new namespace with EPERM (as the study's cage
does with `-n`), with a variant that also refuses `ptrace` (the cage's `-p`); `probe.sh` reads each refusal as a
property, and the gate's box job runs it.

## Prove

```sh
BOX_PROFILE=sandbox-a sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

The properties of the refusals read as `match`. Planted defect: `unshare` allowed in the profile; the
property fails.

## Done

Done 2026-11-13. Each profile of the box (`scripts/box/seccomp.json`, `seccomp-sandbox-a.json`,
`seccomp-nolisten.json`) refuses `unshare`, `setns` and the mount calls (`mount`, `umount2`, `pivot_root`,
`open_tree`, `move_mount`, `fsopen`, `fsmount`, `fsconfig`, `mount_setattr`) with EPERM, a `clone` with any
`CLONE_NEW*` flag with EPERM (one rule for each flag, as seccomp's masked test is of equality), and `clone3`
with ENOSYS, as Docker's default does, so libc falls back on `clone`. `BOX_PTRACE=refused` writes the profile
again with `ptrace` refused (EPERM) in the run's work directory. `scripts/box/bindjail.c` has `sys
unshare|clone|mount|ptrace`, each call in a child, the mount on an empty directory of its own and undone at
once (a mount on `/tmp` by root on a host, in the first try, hid that host's `/tmp` until it was unmounted).
`probe.sh` reads `unshare`, `clone` and `mount` as required properties, and `ptrace` as a note, or a property
with `BOX_PTRACE=refused`; the gate's box job requires 22 properties (`.github/workflows/build.yml`);
`docs/development.md` names the refusals. The plant `t778-unshare-allowed`.

- `sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh` (the binary of
  `scripts/box/build-podssh.sh`): exit 0, 22 `match` lines (`unshare`, `clone` and `mount` refused:
  Operation not permitted; `ptrace` allowed, a note), sandbox-check 14 ok, 0 FAIL.
- `BOX_PTRACE=refused`: exit 0, 23 `match` lines, `ptrace` refused; `BOX_PROFILE=strict`: exit 0, 22.
- The plant `t778-unshare-allowed` applied: exit 1, `DIFFERS unshare box: allowed; sandbox: refused with
  EPERM`.
- On the host as root, outside any filter: `bindjail sys` says `allowed` for each of the four, and leaves no
  mount and no directory.

# T-790: The help and the manual from `pod-manual`, mechanically free of drift

**Source:** the owner's ruling "Discipline", relayed in COORD-108 (PodUtils/podcrates#181), `docs/decisions.md` (2026-11-15).
**Category:** chore
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Each command line of PodUtils takes its help and its manual from one shared crate, `pod-manual` (podcrates T-700), so
that no help text is written by hand in a second place and a test fails on any drift. podssh's manual
(`crates/podssh-cli/src/man/mod.rs`, its writers and about 60 topics) is its own today.

## Premise

- `crates/podssh-cli/src/man/mod.rs:1` says "`podssh man`: the manual of this binary, generated from its own tables."
- What podssh needs of the crate is COORD-080 (#267): a model that the program fills, other names, a section by name,
  tables of the program's own, text, roff for groff and mandoc, JSON, the pager by a probe, and a test of each row.

## Approach

1. Take `pod-manual` on its tag (after `pod-lab` part 1): podssh fills the crate's model from `flags.rs` and its
   facts, and its writers become the crate's.
2. The checks of the ruling: the variables and the exit codes as one typed table; a test that fails when the man page
   or `llms.txt` differs from the model, or when the code reads a variable or gives an exit code with no fact.

## Decision

2026-11-17, the move of the text, `--help` and the JSON (step seven). The owner's ruling "Discipline" asks one model
and no second text, so the JSON takes the crate's shape, not podssh's own: `name` and `version` in the place of
`podssh`, commands with `path` and `args`, a flag's `kind` as an object, the facts under `facts`, the `-o` keywords as
the topic `keywords` of `ssh`, and `--json` of a prose section exits 0. Lost: podssh's own shape beside the crate's,
which would be the second text that the ruling forbids. Its readers (`docs/cli.md`, `podssh mcp`'s `man`, GitHub #10's)
read the crate's shape, and the release's notes name the change. The help fills 79 columns, not 100.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib man::
sh scripts/interop-man.sh target/debug/podssh
```

The planted drift (a variable read with no fact) fails the new test.

## Correction

2026-11-15. `pod-manual` part 1 is in podcrates `v0.54.0`, which podssh took: the entry is open.

## Done

Partial, 2026-11-15. The measure: each string of `podssh man --json` (4,559) against `pod_manual::rules::faults` of
podcrates `v0.54.0`, by a program of the session's own: 263 sentences over 25 words and 125 work ids, no fault of a
character. Step one, the work ids: each entry id (`T-NNN`) and each ruling id (`QNN`) leaves the strings that a user
reads, in the manual (`crates/podssh-cli/src/man/`), the help of the flags (`crates/podssh-cli/src/flags/`) and the
lines of the roads (for example `the last fallback of the operator's ruling Q78` is `the last fallback`), never in a
comment, by a scanner of the string literals of Rust; the tests that looked for an id in a line look for the line's
other words. After it: 0 work ids, 259 long sentences. `cargo test -p podssh-cli --lib` 1168 passed, and the roads'
tests that changed (`pinggy_road`, `ssh_tunnel_http`, `funnel_opentunnel`, `ssh_j_road`, `opentunnel_road`,
`serveo_road`) passed; clippy and rustfmt clean. Next: the long sentences, then the model on `pod-manual` and its
checks in the tests (`check::texts`, `check::variables`, `check::exit_codes`, `check::flags`, `check::generated`).

Step two, 2026-11-15, the long sentences (a draft of the session's own, `draft-t790`, merged): each sentence of the
help of the flags and of the manual's notes and facts that ran past 25 words is split where its clauses part, at a
`;`, in 30 files of `crates/podssh-cli/src/flags/` and `crates/podssh-cli/src/man/`; a piece that began "so that"
reads "this way". The same measure on podcrates `v0.56.0`: 4,559 strings, 0 long sentences, 0 work ids, 0 faults of a
character. `cargo clippy -p podssh-cli --all-targets` clean, rustfmt clean, `cargo test -p podssh-cli` 2320 passed and
0 failed, and `sh scripts/interop-man.sh target/debug/podssh` (groff and mandoc of this host) 7 checks ok. Next: the
model on `pod-manual` and its checks, as above.

Step three, 2026-11-16, the lines of the run: a node's line under the release's features still said "a last fallback
of Q78" (ZeroTier's road), so each string literal of each crate's code, the test modules aside, was read for an id
(`T-NNN`, `QNN`, `COORD-NNN`): 37 more, in the lines of the third parties' roads (`podssh-relay`'s bore, hostc,
localtunnel, pinggy, serveo, ssh_http and filehost), of the last fallbacks (`road_link.rs`, onion, strelay, tox,
yggdrasil, zerotier, hyperdht), of doctor, of a net's member and of the manual's mailboxes. Each phrase of an id is
rewritten so that the sentence stays whole ("the last fallback of Q78" is "the last fallback"; "(the operator's
ruling Q78)" goes); the tests that looked for an id look for the line's other words. After it: none. `cargo clippy -p
podssh-cli -p podssh-relay --all-targets` with the release's features clean; `cargo test -p podssh-relay -p
podssh-cli` 2826 passed with 6 failed (the tests of the old wording), then those and the roads' tests 114 passed.

Step four, 2026-11-16 (a draft, `draft-t790-model`), the model on `pod-manual` of podcrates `v0.63.0` and its
checks in the tests: `pod-manual` is a dependency of podssh-cli, and `crates/podssh-cli/src/man/pod_model.rs` builds a
`pod_manual::Manual` from the tables that podssh's own model reads (the verbs and the flag rows of `flags.rs`, the
positionals of the parser, the groups, the options before a command, the notes, the variables, the exit codes, the
files, the examples, SEE ALSO), with the prose sections as topics. What the crate's model has no place for is named in
the module's head: the `-o` keywords and the retired variables are topics of their own (`keywords`,
`retired-variables`); the heading "Conventions" goes; a file row of several names is one path; the row `N` is the
payload row, signals within it; an exit code has no short name; an accepted flag's reason stays in its help, so its
`why` is empty; the subcommands parsed as a positional word stay in the usage and the notes. Its tests
(`man::pod_model::tests`): `check::model`, `check::texts`, `check::variables` over the non-test source of the crates of
the build (the manual aside, a road's crate with its feature) and `check::exit_codes` against 0 and each constant
`EXIT_*` and `EX_*` of podssh-cli and podssh-ssh, each with `check::assert_none` and no exemption; a control that the
sources and the codes are read; the planted drifts (a variable read with no fact, a fact that nothing reads, a code
with no fact, a fact of a code that nothing gives, a long note) each found; and a test that each part of the manual is
in the model. `podssh man`'s writers still walk podssh's own model. Merged the same day: each check passed but
`check::texts`, which found 852 sentences over 25 words (863 with every road's feature; 860 apart) and one work id
(`GitHub #56` in doctor's notes, now gone): its rule counts a sentence that runs on past a `;` or a `:` up to its end,
which step two's measure did not. So the text check is a ratchet: `long_sentences.txt` beside the tests lists the 860,
any long sentence not on it fails, and so does each other finding; planted, one sentence taken off the list fails it.
`cargo test -p podssh-cli --lib` 1178 passed; `man::` 70 passed with every road's feature, and `man::pod` with `tor`
alone; clippy (the gate's lints, with the release's features) and rustfmt clean. Next: the 860 sentences rewritten (the
list shrinks to none, then `assert_none`), the writers (text, roff, JSON, the help) on the crate's, `check::generated`
for the man page and `llms.txt`, and `check::flags` against the parser.

Step five, 2026-11-16, the 860 long sentences (five drafts of the session's own, one for each area: ssh 213, node 175,
relay 149, doctor with serve, net, proxy and pipe 141, the rest 182, merged in that order): each is split where its
clauses part, each fact kept, in about 60 files of `crates/podssh-cli/src/man/`; ssh's last two notes moved to
`notes_ssh_more.rs` (500 lines); the ignored keywords are listed ten to a sentence; two tests that looked for a split
phrase look for the new one (`notes_public.rs`, `tests/man_page.rs`). The list ran out, so the ratchet went:
`each_string_keeps_the_text_rules` is `assert_none(check::texts(..))` again. `cargo test -p podssh-cli --lib man::` 69
passed, and with every road's feature; `--test man_page --test man_json --test man_flag_parity` 21 passed; `sh
scripts/interop-man.sh target/debug/podssh` (groff and mandoc of this host) 7 checks ok, its planted page failed;
`cargo test -p podssh-cli` 2329 passed, 0 failed; clippy (the gate's lints) and rustfmt clean. Next: the writers (text,
roff, JSON, the help) on the crate's, `check::generated` for the man page and `llms.txt`, and `check::flags` against the
parser.

Step six, 2026-11-16 (a draft, `draft-t790-writers`), the first writer on the crate's, and `check::flags`. `podssh man
--roff` and `--roff SECTION` are `pod_manual::roff` over `pod_model::manual()` (`crates/podssh-cli/src/man/roff.rs`,
podssh's roff writer gone): a section is found by podssh's own names, so each form takes and refuses the same names, and
the page of `ssh` carries the topic `keywords`, that of `environment` the topic `retired-variables`, as the text does.
The flag of the model is the sentence that `--help` prints (`help::help_text`, its kind in its words) and the crate's
kind `Wired`: the crate's words for a kind ("Accepted and ignored: WHY", "Refused. Use X") would be a second sentence
that `--help` does not print, and an empty WHY left "Accepted and ignored:". Measured by a program of the draft's own
with the rule of `pod_manual::rules`: the 27 rows of another kind than supported, with their suffix, have no sentence
over 25 words. `check::flags` runs against the parser: the root's options as `tree::parse` answers them and its verbs as
`flags::verb_for` selects them, each verb's flags from `tree::verb_command` (a verb that does not work here: `--help`
alone, as its help and the manual show), with a control that plants a flag in the model, takes one out and drops a
value, each found. No man page and no `llms.txt` is kept in the repository, so `check::generated` has no file to check.
Kept on podssh's writers, each with the reason in `man/mod.rs`: the text (the crate's layout, headings `podssh ssh`
under COMMANDS, notes before the usage, the options before a command as items of SYNOPSIS and examples with `$ `, is
not the one that the parity gate `tests/man_flag_parity.rs` and `scripts/interop-man.sh` read, and the crate adds a stop
to each flag's sentence, so the text and `--help` move together, as one step); the JSON (the crate's form is the model,
also `schema` 1, with no availability of a command, no kind of a flag but wired, ignored and refused, the keywords as
blocks of a topic and a prose topic served with exit 0, where `docs/cli.md`, the tool `man` of `podssh mcp` and GitHub
#10 read podssh's shape); and `--help` (`OPTIONS:` and `SUBCOMMANDS:` blocks, read by `scripts/interop-man.sh` and the
parity gate). Asks of podcrates: an empty WHY or INSTEAD adds only "Accepted and ignored." or "Refused."; a kind "not
in this release"; the availability of a command; and a way
to keep a topic inside a command's section (the keywords of `ssh`). Docs: `docs/cli.md` ("Roff second") names the
crate's writer; the citations of `man/roff.rs` and `man/mod.rs` in `TODO/cli.md` and `TODO/machine.md` moved by hand.
Merged the same day: the crate's page escapes the hyphen of its title (`.TH PODSSH\-PROXY`, as man(7) asks), so the two
tests that pinned podssh's own `.TH PODSSH-PROXY` take the crate's form; clippy's two auto-derefs mended. `cargo test -p
podssh-cli --lib` 1180 passed (`man::` 73, `each_command_and_flag_is_the_parser_s` and
`a_planted_drift_of_a_flag_is_found` among them); `--test man_page --test man_json --test man_flag_parity` 21 passed;
`sh scripts/interop-man.sh target/debug/podssh` 7 checks ok (groff `-ww`, mandoc's lint, the planted page failed);
clippy (the gate's lints) and rustfmt clean. Next: the text and `--help` on the crate's together, with the parity gate's
readers; the JSON keeps podssh's shape, which `docs/cli.md`, `podssh mcp`'s `man` and GitHub #10 read, until the crate's
model carries a command's availability and the kinds of flag (the asks above: COORD-096, #288).

2026-11-17: podcrates `v0.65.0` (its entry 807, COORD-125) gives the four forms (an empty reason's short sentence,
`FlagKind::NotInRelease`, `Command::availability`, `Command::topics`), taken. Next: the text, `--help` and the JSON
on the crate's writers.

Step seven, 2026-11-17 (a draft, `draft-t790b`), the text, `--help` and the JSON on the crate's writers. The model
(`crates/podssh-cli/src/man/pod_model.rs`) no longer reads podssh's own manual: it is built from the tables
themselves. Each flag is the row's help and its kind (supported is `Wired`, accepted `Ignored` with an empty `why`,
refused `Refused` with its `instead`, "no flag" giving an empty one, and not in the first release `NotInRelease` with
64); `help::help_text` is `pod_manual::sections::flag_text` of that flag, so each writer prints "HELP. Accepted and
ignored." where podssh printed "HELP (accepted and ignored)". `ts` has `Availability::Feature` (`ts`, why, 70) in each
build (`flags::needed_feature`), and in a build without it no option but `--help`, no argument and no note. ssh's
`topics` is `keywords`, so the roff writer's `INSIDE` workaround is gone: `man keywords` selects ssh, in each form. The
retired variables stay a topic of their own (`man retired-variables`, heading RETIRED VARIABLES): ENVIRONMENT no
longer shows them, as the crate's model has no place for a rule beside a group of variables that nothing reads. The
notes of `--help` (`help/notes.rs`) are notes of the model now, one paragraph each (a line break keeps a command line
whole), so the manual shows them too; the root has one note that `--help` alone shows. Forms: `podssh man`,
`--no-pager` and `man SECTION` are `pod_manual::body` (text), paged by podssh's own pager, whose probe and variables are
facts of this manual; `--roff` and `--roff SECTION` the crate's roff; `--json` and `--json SECTION` the crate's JSON;
`podssh --help` and `podssh COMMAND --help` are `pod_manual::help::render`. Gone: `man/text.rs`, `man/json.rs`, the
own model's `Manual`, sections and tests (`man/model.rs` keeps the blocks that the facts, notes and examples are written
in, the description and the keywords), the roff writer's `section`, the help's columns (`flag_column`, `flag_line`,
`wrap`, `availability_sentence`), and `refuse::unknown_man_section` (the crate's refusal lists the sections).

What a reader sees change, said for the readers outside podssh (GitHub #10, the testers): the text's headings are
SYNOPSIS (the commands by purpose and the options before a command), DESCRIPTION, COMMANDS with a section `podssh
COMMAND` each (was COMMAND REFERENCE and `SSH`), the topics, then ENVIRONMENT, FILES, EXIT STATUS, EXAMPLES (each
command line after `$ `) and SEE ALSO; a command's name selects its section in its own case only (`man SSH` is
refused). `--help` is the command's section: about, notes, usage, arguments, `Options:` with each term on a line of its
own and its sentence below, then the keywords for ssh and the examples, filled to 79 columns (was 100, `USAGE:`,
`OPTIONS:` and `SUBCOMMANDS:` blocks); the root lists the commands by purpose with no alias beside them (each
command's help says "Other names"). The JSON keeps its meaning in the crate's shape, `schema` 1: `name` and `version`
(was `podssh`); `commands` with `path` (was `name`), `aliases`, `usage` without the program's name, `args` (was
`arguments`, each with `required` and `values`), `flags` (`short` a character, `long` without dashes, `value`, `help`,
`kind` an object `{"kind": "wired" | "ignored" | "refused" | "not-in-release", ...}` with `instead` or `code`; was a
word and a separate `instead`), and `availability` only for a command behind a feature (was a word on each); the root
command's `flags` are the options before a command (was `options`); the keywords are the topic `keywords` (was
`ssh_keywords` with `honoured`, `noted`, `ignored`, `refused`; a keyword's default is in its help, no field of its own);
`facts.variables[].vars[].names` (was `variables[].names`), `facts.files[].path` (the names joined), `facts.exits[]`
with `code` `{"form": "value", "value": N}` or `{"form": "payload"}` (was `exit_codes` with `N`). `--json SECTION` of a
prose topic gives its blocks with exit 0 (was 64). `pod_manual::json::read` reads it back as the model.

Readers changed: `tests/man_extract/mod.rs` reads the crate's `Options:` list (`options`, `flag_map`, `descriptions`,
`man_regions` by SYNOPSIS and `podssh COMMAND`, `sentences`); `tests/man_flag_parity.rs` the same checks on it, the
column test replaced by one that the options are the rows in order then `--help`, each term a line of its own;
`tests/man_json.rs` reads the binary's JSON with the crate's reader and checks each flag's kind against its row, the
keywords' topic, the variables and the exit codes, and each kind of section; `tests/man_page.rs` the new headings;
`scripts/interop-man.sh` the verbs from the root's tables and the flags from each `Options:` list; `podssh mcp`'s
`man` tool says the model's shape; `docs/cli.md` ("The manual") the one model, `--help` as the section and the JSON's
shape; the tests of `help.rs`, `help/notes.rs`, `man/mod.rs`, `man/roff.rs`, and new ones in
`man/pod_model/tests.rs` (each kind, the availability, each name selects its section, the argument SECTION names each
topic, the text fits 79 columns in ASCII). Merged the same day: `cargo test -p podssh-cli` 2384 passed, 0 failed
(`--lib` with `man::` 66, `man_page`, `man_json`, `man_flag_parity`, `chat_cli`, `job`, `edit_args`,
`binary_streams` among them); `sh scripts/interop-man.sh target/debug/podssh` 7 checks ok, 334 flag spellings, its
planted page failed; clippy (the gate's lints) and rustfmt clean; the citations moved by `cargo todo remap`. One test
of the draft's own failed: the text's 79 columns met command lines that a wrap would break (an example of a
command's lead, a topic's example, a line that the model keeps as it is); the test exempted the manual's own examples
alone, and now exempts each such command line, which is what it meant.

Done, 2026-11-17. The help and the manual come from `pod-manual`, one model, each writer the crate's (text, roff,
JSON, the help), and the checks of the ruling in the tests: `check::model`, `check::texts`, `check::variables`,
`check::exit_codes` and `check::flags` against the parser, each with a planted drift that fails it. `check::generated`
has no file to hold: podssh keeps no man page and no `llms.txt` in the repository (`podssh man --roff` and the JSON
are made at the run); a kept one takes it then.

# T-791: Each release run first in `pod-lab`'s profiles of podssh's host classes

**Source:** the owner's ruling "Discipline", relayed in COORD-107 (PodUtils/podcrates#180), `docs/decisions.md` (2026-11-15).
**Category:** chore
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

No release of a project of PodUtils may go out before it ran in the lab's profiles of its users' hosts. podssh's
check of a host today is its Podman box (`scripts/test_in_box.sh`, `scripts/sandbox-check.sh`) and the release
check of T-251, not `pod-lab`.

## Premise

- podssh named its host classes and its lane in COORD-081 (#268), from `docs/target-environment.md:16` and the
  testers' reports.

## Approach

1. Once `pod-lab` part 1 is tagged: `podlab check` and `podlab run PROFILE -- CMD` for each profile of COORD-081,
   with the commands of podssh's lane; the box's checks become profiles where `pod-lab` holds them.
2. The release steps of `AGENTS.md` and `docs/development.md` name the run, and `v1.1.0-beta.4` goes out only after it.

## Prove

```sh
podlab run proxy-only -- sh scripts/release-short.sh BINARY --net
```

Each profile of COORD-081 that `pod-lab` holds runs the lane and passes; a profile that does not hold on the host says
so.

## Done

Partial, 2026-11-16. `pod-lab` of podcrates `v0.56.0` holds podssh's classes (COORD-115): `podlab` was built with
`cargo install --git https://github.com/PodUtils/podcrates --tag v0.56.0 pod-lab --features cli`, and run as root in
this cloud container, whose only way out is an HTTP CONNECT proxy on the loopback, with `target/debug/podssh` of
`8a8e72c`. Commands 1 and 2 of podssh's lane, in each profile that `LANES.md` marks as held here:
`podlab run PROFILE -- podssh doctor` exited 0 with 63 or 64 ok and 0 FAIL in `listen-denied`, `udp-denied`,
`no-ptmx`, `no-passwd-entry`, `noexec-home`, `no-proc`, `seccomp-nonewprivs`, `ro-etc-ssl` and `no-tun`; and
`podlab run PROFILE -- podssh ssh -o BatchMode=yes -T git@github.com` reached GitHub through the live relay in each
of them ("Permission denied (publickey)", as no key was offered). In `bind-denied` doctor exited 1 with 19 FAIL, each
a refused connect to the proxy, and `ssh` reached nothing: the profile refuses each TCP connect (Landlock with no TCP
port), so podssh has no way out there. podcrates is asked to give podssh's row of it command 1 alone, or a lab a port
for a connect to the host's proxy (COORD-086, #278); podcrates gave `podlab run --allow-connect PORT` (its T-737), in
its next tag. The Prove, the same day, with a release build of `cd55ede` (`cargo build --release -p podssh-cli
--features iroh,warp,zerotier`): `podlab run PROFILE -- sh scripts/release-short.sh target/release/podssh --net`
exited 0 in the nine profiles above, each ending at GitHub's SSH banner through the live relay; in `bind-denied` it
exited 1 at that step, for the same refused connect. Commands 2 and 3 through a node: outside the lab a throwaway
OpenSSH server on the loopback, a pair on the live relay (`podssh relay pair`) and `podssh node NAME 127.0.0.1:PORT`;
inside it `podssh ssh -i KEY node://root@NAME echo`, then `podssh cp --timeout 600s` of 200 MiB of random bytes up and
back, each compared by SHA-256. In each of the nine profiles: the echo came back, and both copies were whole, up in 37
to 42 s and down in 44 to 50 s (about 4.5 MiB/s, the same as outside a lab). With `podlab` of `v0.58.0` (its release asset, checked against its
`SHA256SUMS`), `podlab run --allow-connect PORT bind-denied`, PORT the proxy's: doctor exited 0 (70 ok, 0 FAIL),
`release-short.sh --net` exited 0, and the lane's ssh and both copies passed (up 42 s, down 45 s): the target sandbox
in a lab with no root. Commands 3 and 4 by `scripts/m5-in-sandbox.sh` (both ends in the lab: `podssh serve` as the
node, `podssh ssh -tt` with a tty, Ctrl-C, vi, less and `exit 9`, then 200 MiB each way): after T-795's repair, exit 0
in each of the ten profiles, `bind-denied` with `--allow-connect`. Next: commands 5 and 6 (`pipe`, a session after a kill of its relay link) in the same
profiles, and a script of the lane in `scripts/`, then the release
steps that name the run. The network classes (`proxy-only` and the others of COORD-081) wait for podnet's data in
`pod-lab` (podcrates T-716).

2026-11-16, the network labs of `pod-lab` `v0.60.0` (podcrates T-716, COORD-119; `podlab` from its release asset,
checked against its `SHA256SUMS`), with `target/debug/podssh` of `cbef76d`: `podlab run PROFILE -- podssh doctor
--quick`, its exit code read in the lab. In `proxy-only`, `proxy-tls-reterminate`, `proxy-per-name` and
`ws-upgrade-refused` doctor exited 1 with 37 ok and 4 FAIL: it named the lab's proxy (with its credential, not shown,
in `proxy-only`), asked it to CONNECT by name, trusted the lab's CA alone (2 anchors where the proxy re-terminates
TLS), and each relay host's `/health` "did not answer with JSON". In `sni-allowlist` and `no-proxy-no-dns` it exited 1
with 33 ok and 5 FAIL: no proxy, each name unresolved by the system and by DNS over HTTPS. `ipv6-only` does not hold on
this kernel (podlab 125). Each FAIL is the class's own: the stand-in behind the proxy answers each CONNECT, for each
host and port (a CONNECT to a listener of the command's own on the lab's loopback got 200, and the listener no byte),
and it is not a relay. So the steps that tell these classes apart for podssh (the WebSocket upgrade, a re-terminated
certificate on the relay's name, the filter of SNI) are never reached, and commands 2 to 6 of the lane cannot run in
them: podssh asks podcrates (COORD-090, #282) for a lab's proxy that reaches a server that the command runs, so that podssh's
own relay role (`podssh relay serve --listen 127.0.0.1:PORT`) and an sshd stand behind the class (podcrates T-751).

2026-11-16, live through `podlab run --way-out` of `pod-lab` `v0.61.0` (COORD-121; its release asset, checked against
its `SHA256SUMS`), with a debug build of `f014ef8` with the release features (`cargo build -p podssh-cli --features
iroh,warp,zerotier`): in each lab, the lab's CA and this cloud host's own CA (its proxy re-signs TLS on the way out)
in `SSL_CERT_FILE`, then `podssh doctor --quick` and `sh scripts/release-short.sh PODSSH --net`, each exit code read in
the lab. `proxy-only`, `proxy-tls-reterminate` and `proxy-per-name`: doctor exit 0 (46 ok, 0 FAIL), and the short check
exit 0, ending at GitHub's SSH banner through the live relay. `ws-upgrade-refused`: doctor exit 1 (45 ok, 1 FAIL,
`forward`) and the short check exit 1, as the class asks: the relay's upgrade was refused (403), then the HTTP road got
the live relay's 400 (the default deployment serves the reverse road's paths alone; podssh's own relay role serves the
HTTP road, T-319), then each public forwarder's upgrade was refused (403); each step said in its words. So a host of
that class reaches nothing through the default relay, only through a relay role of its user's own (T-319).
`sni-allowlist` and `no-proxy-no-dns` have no stand-in proxy, so `--way-out` refuses them (podlab exit 2), and
`ipv6-only` does not hold on this kernel. With the lab's CA alone, `proxy-only` and `proxy-per-name` failed the relay's
TLS with `UnknownIssuer`, which doctor named with the way (a CA in `--ca-file`): this host's proxy, not the class.
Next: commands 3 to 6 of the lane (ssh and cp through a node, serve, pipe, a session after a kill of its link) in the
three classes that pass, and the classes with no proxy once a lab gives them a way out.

2026-11-16, behind each network class with no packet out: `pod-lab` `v0.62.0`'s `podlab run --serve 8443 --serve-ca
PKI/ca.pem PROFILE` (podcrates T-759, podssh's ask of COORD-090), with `scripts/pod-lab-serve-lane.sh` (new): in the
lab, podssh's own relay role (`podssh relay serve --listen 127.0.0.1:8443`, a throwaway CA's P-256 certificate of
`listed.test`, `--mint anyone --allow-private`) and a throwaway OpenSSH server on the loopback; the client reaches the
role as `listed.test:8443` through the class's own proxy, then `podssh ssh ... echo` and `podssh cp` of 20 MiB of
random bytes, compared by SHA-256. With a debug build of `9151ebc`: `proxy-only` (the proxy's credential, its ports),
`proxy-tls-reterminate` (its own CA on `listed.test`), `proxy-per-name`, `ws-upgrade-refused` and `sni-allowlist`
(`RELAY=listed.test:443 ADDR=--relay-addr=listed.test=192.0.2.1`): podlab exit 0 in each of the five, the ssh's
echo back and the copy whole in 4 to 5 s. In `ws-upgrade-refused` the client's `-v` lines said that the way refused
the upgrade (403), that podssh tried its HTTP road there, and that "the HTTP road at listed.test carries the session,
in its one form" (T-319); and that the resumable layer's first link was refused too, so the session there went on with
no resume: a session of that class does not outlive a lost link (command 6 of the lane). Planted: the client sent to
`relay.test`, a name the lab does not serve, so its stand-in answered in the role's place: the lane failed (exit 1,
"minting a relay token failed: HTTP 200: the response was not the expected JSON"). `no-proxy-no-dns` gets no served
port in this tag, and `ipv6-only` does not hold here. Next: commands 5 and 6 (pipe, a session after a kill of its
link) in the lane script, and the resume over the HTTP road of `ws-upgrade-refused`.

2026-11-16, commands 5 and 6 in `scripts/pod-lab-serve-lane.sh`, with `podlab` of `v0.63.0` (its release asset, checked
against its `SHA256SUMS`) and a debug build of `0370b0b` with the release features: command 5, `podssh pipe --relay-host
RELAY stdio relay:127.0.0.1:2222`, reads sshd's banner through the class; command 6 runs a session that prints a line
each second, destroys the client's TCP connections into the class after 4 s (`ss -K`, to the proxy's port, else the
relay's), and wants each of the 12 lines once and in order with "the session resumed" on stderr. `proxy-only`,
`proxy-tls-reterminate`, `proxy-per-name` and `sni-allowlist`: podlab exit 0, each step ok, "the session resumed after
0.1 s". `ws-upgrade-refused`: command 5 found a defect: `relay:` of `podssh pipe` stopped at the refused upgrade ("the
relay refused the session: HTTP 403"), where `proxy` and `ssh` take the HTTP road. Repaired: `http_road::after_relay_end`
gives the road as an end of a pipe, which `proxy` and `pipe`'s `relay:` take; a test,
`podssh_pipe_carries_20_mib_each_way_over_the_split_form` of `tests/http_road_cli.rs`, passes (9 of 9 there) and fails
on the code before it ("the relay refused the session: HTTP 403"). Then podlab exit 0 there too, command 6 saying that
the class refuses the resumable layer, so the cut ended the session (255). Planted: `PODSSH_RELAY_LAYER=no` in
`proxy-only` made command 6 fail (exit 1, 4 lines of 12, "the connection between podssh and the relay broke").
`cargo test -p podssh-cli --lib` 1168 passed; clippy (the gate's lints) and rustfmt clean. Next: the classes with no proxy once a lab gives them a way out, and the release steps that name the run. The resume
over the HTTP road of `ws-upgrade-refused` is T-798 (COORD-095, #287).

Step 2 of the Approach, the same day: `docs/development.md` ("Release builds") names the run before each tag (each host
profile with `release-short.sh --net`, each network class with `pod-lab-serve-lane.sh`), and `AGENTS.md` ("Releases")
asks for it beside `release-short.sh`. What stays: the run on `v1.1.0-beta.4`'s candidate, and the classes with no proxy
(`no-proxy-no-dns`, and `ipv6-only` on a kernel that holds it).

# T-792: The state of each GitHub issue written from the record by podcrates' workflow

**Source:** the owner's ruling "Issues", relayed in COORD-110 (PodUtils/podcrates#183), `docs/decisions.md` (2026-11-15).
**Category:** chore
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh's issues are closed and commented on by hand (`TODO/RULES.md:97`), so an issue's state can drift from the
record and mislead its readers. The ruling: an issue is open exactly while one of its entries is not done, and a
tool writes its state as one block of its body.

## Premise

- The map is `TODO/issues.md` with `TODO/github.txt`, held by `cargo todo check` and `record-issues.yml`; podssh
  described it in COORD-082 (#269).

## Approach

1. Take podcrates' reusable workflow at its tag, with `issues: write`, beside `record-issues.yml`.
2. `TODO/RULES.md` says that no session edits the block; COORD and `[gh action]` issues keep their protocol, as
   the workflow allows.

## Prove

The workflow's first run on `main`: each open issue's block agrees with its entries, and a planted drift (an open
issue whose entries are all done) fails the check.

## Done

2026-11-16. Its blocker, podcrates' T-703 (the reusable workflow and `pod-todo`'s link of issues to entries, COORD-110),
ended with podcrates `v0.56.0`. `.github/workflows/issue-sync.yml` calls podcrates' reusable workflow at its tag (since `v0.56.0`; `v0.60.0`
with this commit), with `issues: write`, on each push to `main`, each day and by hand. Its dry run at `bde7f17` (run
43804356638) planned 127 changes, 125 status blocks and two issues opened again (#166, #168, each with an entry not
done), 0 faults; its first real run, on the push of `71ebc9d` (run 43814811553), made 128 changes with 0 faults. The
planted drift: #112, a report whose entry is done, set open in `TODO/github.txt` and its row; `cargo todo check` failed
with "issue #112 (report) is open, and each of its entries is done", and agreed again with the plant taken out.
`TODO/RULES.md` ("Defects and issues") says that no session edits the block or the state by hand.

# T-793: One POSIX installer for podssh, hermetic, idempotent and fast, on podcrates' shared core

**Source:** the owner's ruling "Installer", relayed in COORD-109 (PodUtils/podcrates#182), `docs/decisions.md` (2026-11-15).
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** partial

## Problem

podssh has no installer: `README.md` gives three commands (the binary, `SHA256SUMS`, the check). The ruling asks
each project for one POSIX `sh` installer that runs on each host class of `pod-lab`, needs no root, no package
manager and no compiler, changes nothing on a second run, leaves no half install, and is ready in seconds.

## Premise

- `README.md:88` gives the commands of a download by hand; COORD-082 (#269) gave podcrates podssh's targets and
  setup (none after the binary).

## Approach

1. On podcrates' core (its T-702): podssh's name, its targets (the musl triples, the Mac's two, the Windows `.exe`)
   and no setup step; the prefix one that can run programs.
2. Publish it with each release; `README.md` gives its one command first and the commands by hand after it.
3. Its runs in `pod-lab`'s profiles (T-791) and the gate's limit of its time.

## Prove

The core's test of the installer: `dash`, `busybox sh` and `bash --posix`, `shellcheck --shell=sh`, a first run, a
second that changes nothing, a cut run, each within its time, in each profile of COORD-081 that `pod-lab` holds.

## Done

Partial, 2026-11-16. podcrates `v0.58.0` holds the core (COORD-116). `scripts/install/podssh.sh` is podssh's installer
on it: its name, `PODSSH_INSTALL_*` for the knobs, the releases of PodUtils/podssh, the version line `podssh X.Y.Z
(COMMIT)`, and a self-check with no network (`podssh man --json`); the default hook of the files fits the names of
podssh's assets (`podssh-TARGET`, `.exe` on Windows), and the core maps each of podssh's targets.
`scripts/install/get-core.sh` gets `core.sh` and `pins.py` at their pinned commit, each checked by its SHA-256, beside
it (git ignores both). The release workflow stamps `podssh-install.sh` with the pins of each binary, makes
`podssh-VERSION.tar.gz`, installs from it twice (the second changes nothing), and `SHA256SUMS` names both; `README.md`
gives the one command first, and the commands by hand after it.

Measured here, with a stand-in binary of `sh` (its `--version` and `man --json`), stamped by `pins.py`: under `dash`,
`bash --posix` and `sh`, against a mirror on the loopback, a first run, a second that downloads nothing ("already
installed"), a dry run that writes nothing, a changed file replaced, a corrupt file refused with no file left, and the
offline bundle; a temporary file of a run that a KILL cut removed by the next run; in `pod-lab`'s `small-tmp`,
`noexec-tmp`, `noexec-home`, `inherited-fds`, `no-proc`, `no-passwd-entry` and `ro-etc-ssl` (podlab `v0.58.0`) a
first and a second run, and under `noexec-home` the default prefix refused with its reason; `shellcheck -x
--shell=sh` clean on the tree's files and on the stamped one; `pins.py check` passes; the release step itself on a
copy of `dist` with two stand-ins. Not here: `busybox sh` (no busybox on this host). The release's run of
the step, 2026-11-16, `release.yml` by hand at `71ebc9d` (run 43815141894, each job green): `get-core.sh` checked
`core.sh` and `pins.py` at their pin, `SHA256SUMS` of 8 files, the installer stamped with the pins of `1.1.0-beta.3`,
the bundle of 9 files, then `sh dist/podssh-install.sh --prefix PREFIX --offline` installed the x86_64 binary by its
SHA-256 and its self-check (`podssh man --json`) passed. On 2026-11-16 `scripts/install/get-core.sh` pins
the core of podcrates `v0.61.0` (`cbbd0168`), then of `v0.63.0` (`d21fd638`), whose stamped installer passes
`shellcheck --shell=sh` with no note: `core.sh`, `core-net.sh` (new: the core's network half, which
`podssh.sh` includes too, and git ignores) and `pins.py`, each by its SHA-256; the core checks the keyless cosign
signature of `SHA256SUMS` where `cosign` is on the host and the run is not offline. The release's step, run here on
`target/debug/podssh` as the x86_64 asset: stamped, bundled, then under `dash`, `bash --posix` and `sh` a first
`--offline` install (exit 0, the self-check ok) and a second that said "already installed" (exit 0). UNVERIFIED: the
installer of a published release, with its signature checked, which the next beta gives.


# T-802: Dependabot's updates of 2026-11-17: the minor and patch group, and rsa 0.10

**Source:** Dependabot's PodUtils/podssh#292 (rustls-pki-types 1.16.0, webpki-roots, cc) and #293 (rsa 0.9.10 to
0.10.0), 2026-11-17; `docs/decisions.md`, "Dependabot's updates reach `main` through a session".
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Two updates wait. rustls-pki-types 1.16.0 changes behaviour: a `DnsName` whose last label is a hex number
(`0x7f000001`) is refused, and a trailing dot is taken off; podssh names relay hosts and targets through it. rsa 0.10
renames its types (`RsaPrivateKey` is `PrivateKey`) and is the version that russh 0.65.2 already takes, so podssh's own
use of 0.9 keeps a second copy in the tree.

## Premise

- #292 changes `Cargo.lock` alone; #293 changes the root `Cargo.toml`'s `rsa = { version = "0.9", ... }` and the lock.
- podssh's own use of the crate `rsa` is in `podssh-ws` (`crates/podssh-ssh/tests/no_rsa_private_op.rs` names
  `podssh-ws/src/crypto/rsa_sig.rs` for it).

## Approach

1. Each update applied on `main` (`cargo update` of the three crates; the root's `rsa` to 0.10 and its code moved to
   the new names), with the tests of each crate that reads a name or an RSA key.
2. A name with a trailing dot, and one whose last label is hex, each through podssh's own path to a relay host: the
   result as podssh means it (the dot taken; the hex refused with podssh's words), with a test where it changes.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws -p podssh-ssh -p podssh-relay -p podssh-cli
```

`cargo tree -i rsa` names one version.

## Correction

2026-11-17. #292's own gate (run 43996427213) failed `gate (libs)` and `macos` on
`roots_version::the_recorded_roots_are_the_ones_built`, as it should: a new webpki-roots needs
`podssh_ws::tls::ROOTS_VERSION` and `ROOTS_PUBLISHED` (the day crates.io published it) moved with it. Its `windows` job
failed T-709's seven tests of the system unit, which `5ad75b7` made Unix's alone (the branch is older).

## Done

Partial, 2026-11-17. Taken on `main`: rustls-pki-types 1.16.0 and cc 1.11.2 (`cargo update -p`), the root's `rsa`
line at 0.10 (no crate of the workspace takes it), and the images of #290 and #291 (Tailscale v1.104.7, TruffleHog
3.99.9, each by its digest). `cargo test -p podssh-ws -p podssh-ssh -p podssh-relay -p podssh-cli` 3566 passed, 0
failed. A name with a trailing dot reaches the live relay (`podssh relay conform --relay-host
tcp.ssh.relay.ajam.dev.`: 9 passed, 0 failed); a name whose last label is hex is refused before any connection,
with its words (`"relay.0x1f" is not a valid server name: invalid dns name`). Held: webpki-roots 1.0.12, whose
version `pod_tls::trust::ROOTS_VERSION` records in podcrates, and the one rsa 0.9 of the tree, which `pod-tls` takes:
both asked of podcrates (COORD-101, #297). Then each Dependabot pull request closes once its update is on `main`.

2026-11-17, podcrates `v0.68.0` (COORD-129, answering COORD-101): `pod-tls` takes webpki-roots 1.0.12 and rsa 0.10.
`cargo update -p webpki-roots` (1.0.11 to 1.0.12); `--test roots_version` 1 passed; the default tree builds rsa 0.10.0
alone (`cargo tree -i rsa@0.10.0`), and rsa 0.9.10 comes only with the feature `tor`, through arti's
`ssh-key-fork-arti` and `tor-key-forge` (`pod-tor`). `cargo test -p podssh-ws -p podssh-ssh -p podssh-relay -p podssh-cli` 3619 passed, 0 failed. Done; each Dependabot pull request of these closes as its
update is on `main`.


# T-805: podssh's private files written by `pod_core::files::replace_private`

**Source:** podcrates' COORD-128 (PodUtils/podcrates#218), its entry 192: one durable replace of a file.
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh has two writes of a private file of its own (a temporary file beside the path, then a rename) and its record
of spent grants syncs its directory by hand. podcrates' `pod_core::files::replace_private(path, body, mode,
in_place_fallback)` does each step (the write and its sync, the rename, the directory's sync), says which one did not
hold (`Commit::Durable`, `InstalledUnconfirmed`, `InPlace`), and changes nothing on an error.

## Premise

- To be read: podssh's two copies of the replace and the `sync_dir` of the spent-grant record, as podcrates names them
  (`crates/podssh-cli/src/grants.rs` and the files that write a private file through a temporary one).
- Read at `b09b803` (2026-11-17), with `PodUtils/podcrates:crates/pod-core/src/files/replace.rs` of podcrates at `v0.67.0`:
  `replace_private(path: &Path, body: &[u8], mode: u32, in_place_fallback: bool) -> io::Result<Commit>`, re-exported
  as `pod_core::files::{replace_private, Commit}`; its temporary file is `.NAME.PID.COUNT.tmp` beside the path, made
  with `O_NOFOLLOW` and `create_new` and given `mode` whatever the umask; `Err` leaves the path as it was and no
  temporary file. pod-core's own cache write calls it with `0o600, false` and takes any `Ok` as written.
- podssh's writes of a whole private file through a temporary one and a rename (five, not two):
  - `crates/podssh-cli/src/net/store.rs:115` `fn replace` (the file of `PODSSH_NET`): `let tmp =
    path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));` ... `std::fs::rename(&tmp, path)` (line 121).
  - `crates/podssh-cli/src/share/file.rs:309` `fn replace` (a node's share file): the same body, the rename at line
    315.
  - `crates/podssh-relay/src/cache.rs:234` `fn write_private` (each file of the cache: the pool, `store_file`, the net's
    document in the cache): `let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));` ...
    `std::fs::rename(&tmp, &final_path)` (line 240).
  - `crates/podssh-relay/src/serve/reverse/pairs.rs:462` `pub(crate) fn write_private` (the relay role's file of pairs,
    and through `crates/podssh-relay/src/serve/usage.rs:305` its file of counts): the rename at line 466.
  - `crates/podssh-cli/src/detach/lock.rs:331` `fn write_record` (`detached/NAME.json`, mode 0600): `if
    written.is_err() || std::fs::rename(&part, path).is_err()` (line 333), with no sync at all.
  None of the five syncs the directory after the rename.
- The others that write through a new file, or sync a directory, are not such a replace (see `## Decision`):
  `crates/podssh-cli/src/keygen_cert.rs:153`, `crates/podssh-cli/src/keygen_change.rs:143`,
  `crates/podssh-cli/src/node_install/system_install.rs:147` (`write_unit` moved to `pod-unit` in T-820), update/replace.rs:116 (in `pod-release` of podcrates since `v0.77.0`)
  with update/keep.rs:149 (in `pod-release` of podcrates since `v0.77.0`) (`pub fn sync_dir`), `crates/podssh-cli/src/chat/files.rs:81`,
  `crates/podssh-cli/src/cp/clobber.rs:328`, `crates/podssh-ssh/src/known_hosts/edit.rs:254`,
  `PodUtils/podssh:crates/podssh-relay/src/cache/own.rs` line 97 at `d434da877` (`create_private`, a hard link), `crates/podssh-cli/src/relay_code.rs:151`
  (an append), `crates/podssh-cli/src/pinggy_cert.rs:56` (`create_new_private`, never a replace).

## Approach

Each copy calls `replace_private`; a `Commit::InstalledUnconfirmed` says one warning, as podcrates asks; the tests of
each file stay.

## Decision

Moved to `replace_private`, each with mode `0o600` and `in_place_fallback` false:

- `net/store.rs` `replace`: the owner's signed document at `PODSSH_NET`, private, written whole. No write in place: a
  node reads it for each session and half a document is none; a bind-mounted one is changed on its host. The warning
  goes up as `Taken::Kept { note }` and as the second value of `keep_own`, and each caller says it on its own path:
  `podssh net take`, `join`, `init`/`add`/`rm`/`renew`, `invite` on their `err` ("podssh net: warning: ..."), a node's
  gossip by its `say` line.
- `share/file.rs` `replace`: the share file, private, written whole under its lock. No write in place, for the reason
  of the net's document. `file::edit` takes the caller's `err` (the API forced the share tests to pass a sink).
- `podssh-relay` `cache::write_private`: each file of the cache. As pod-core's own cache: any `Ok` is written, and no
  warning, since a file of the cache is made again; never bind-mounted.
- `pairs::write_private` (the role's pairs and its counts): returns the warning. `Usage::save` says it once through its
  `say` (a write comes each 2 s); `Pairs::save` has no line path and takes it as written, as the rename was before.
  Alternatives that lost: a `say` in `Pairs` (pairs.rs is at 489 lines of 500, and `relay serve` and the quick
  relay's node each open it), a warning on each save (a line each pair).
- `detach/lock.rs` `write_record`: a failure is already no failure of the run, so an unconfirmed commit says nothing
  either; it now syncs the record, which it did not.

`cache::commit_note(path, &Commit)` words the one warning line for each caller (none for `Durable`).

Left alone, each for its reason:

- `keygen_cert.rs` `replace`: a `-cert.pub`, a public file whose mode follows the umask as `ssh-keygen`'s does.
- `keygen_change.rs` `replace`: the new key file is read back and opened with the passphrase before the rename;
  `replace_private` has no step between the write and the rename.
- `node_install/system_install.rs` `write_env`: run as root, the file is `fchown`ed to the service account before it is
  written; `write_unit`: a unit of mode 0644 as root, not private.
- `update/replace.rs` and `update/keep.rs` (`sync_dir`): the binary's own replace, with its file kept aside and an
  undo; its directory sync belongs to those renames.
- `chat/files.rs` `finish`, `cp/clobber.rs`, `cp/byexec/files.rs`, `cp/delta.rs`, `podssh-ssh` `zmodem/files.rs`: the
  destination of a copy, never over a file that came meanwhile (a hard link) or by the copy's own clobber rules.
- `podssh-ssh` `known_hosts/edit.rs` `rewrite`: OpenSSH's file, whose symbolic link is followed, with a `.old` copy and
  the caller's `create` (its mode or access list), under the lock of the old file.
- `cache/own.rs` `create_private`: a new file by a hard link, never over one that is there; not a replace.
- `relay_code.rs` `add_line` (an append) and `pinggy_cert.rs` (a new file): no replace.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib grants
cargo test -p podssh-cli --lib net::store
cargo test -p podssh-cli --lib share
cargo test -p podssh-cli --lib detach::lock
cargo test -p podssh-relay --lib serve::usage
cargo test -p podssh-relay --lib serve::reverse
cargo test -p podssh-relay --test cache
```

The same tests pass, and no copy of the replace is left (a search for the temporary file's rename).

## Correction

- The spent-grant record is not podssh's: `crates/podssh-cli/src/grants.rs:186` `spent_of` only names its place,
  and `Spent::at` is `pod-relay`'s (`PodUtils/podcrates:crates/pod-relay/src/grant/spent.rs:110`, its `sync_dir`),
  which makes a new file for each grant (`create_new`) and fails when its directory's sync fails: not a replace, and
  not podssh's to change (Rule Q3). `cargo test -p podssh-cli --lib grants` stays in the Prove, untouched.
- podssh had five copies of the replace, not two (`## Premise`); each moved. The Prove adds the tests of each.

## Done

Done, 2026-11-17 (drafted, then merged, built and run):

- The five writes call `pod_core::files::replace_private` (re-exported as `podssh_relay::cache::replace_private`);
  `cache::commit_note` words the warning.
- Tests: new `a_file_stored_again_is_replaced_whole_and_no_temporary_file_stays` (`crates/podssh-relay/tests/cache.rs`)
  and `a_named_file_is_replaced_whole_and_no_temporary_file_stays` (`net/store.rs`); the share edit test checks that no
  temporary file stays; `a_write_that_fails_leaves_the_file_of_before_whole` (`serve/usage_tests.rs`) blocks the write
  by moving the directory away, since pod-core's temporary name has a count that a test cannot predict.
- Merged and run 2026-11-17: `cargo test -p podssh-ws -p podssh-ssh -p podssh-relay -p podssh-cli` 3587 passed, 0
  failed (`podssh-relay --test cache` 9, the role's `--lib` 219, the CLI's `--lib` 1215); clippy (the gate's lints)
  and rustfmt clean. Planted: `commit_note` silent on a directory that did not sync fails
  `a_file_stored_again_is_replaced_whole_and_no_temporary_file_stays`.
- `rg 'rename\(&(tmp|part)' crates` finds one, in the test helper `crates/podssh-cli/tests/serve_certs/mod.rs:123`,
  a test's own certificate: none in podssh's code.


# T-808: podssh-ssh's dates without chrono, which RUSTSEC-2026-0543 calls unmaintained

**Source:** the `deny` workflow at `60e997f`, 2026-11-17: RUSTSEC-2026-0543, chrono is unmaintained.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

chrono is unmaintained (RUSTSEC-2026-0543, no fixed version). `deny.toml` ignores it with its reason, as russh-sftp and
the Tailscale fork bring it whatever podssh does. podssh-ssh's own two uses can go.

## Premise

- `crates/podssh-ssh/src/sshsig.rs:16`: a signature's validity dates, read and written in the local time zone.
- `crates/podssh-ssh/src/sftp/long.rs:10`: the long listing of sftp, a file's time in the local time zone.
- `crates/podssh-ssh/Cargo.toml:77`: the dependency.

## Approach

Move both to `jiff` (its local time zone reads the system's database, with no unsound call), or to `time` with an
offset that podssh reads itself. Keep the words and the output byte for byte; drop `chrono` from podssh-ssh. Its ignore
in `deny.toml` stays while russh-sftp or the Tailscale fork bring it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib sshsig sftp::long
cargo tree -p podssh-ssh -e normal --depth 1 | grep -c chrono
```

The tests of each date form pass with no change of their expected text; the second command prints 0.

## Done

2026-11-17. podssh-ssh takes jiff 0.2.37 (already in the lock) in the place of chrono: `sshsig::parse_time` reads
`YYYYMMDD[HHMM[SS]][Z]` with `jiff::civil::DateTime` in the system's zone (`parse_time_in` with a zone, for the tests),
refuses a local time that a change of the clock skips and takes the earlier of one that it repeats, as chrono's
`earliest()` did; `format_time` and sftp's long listing (`long_line_in` takes a `jiff::tz::TimeZone`) format with
`strftime`, byte for byte as before. `deny.toml` keeps RUSTSEC-2026-0543 ignored, as russh-sftp and the Tailscale fork
still bring chrono; its reason says so.

Prove, 2026-11-17: `cargo test -p podssh-ssh --lib -- sshsig sftp::long` passed, also with `TZ=America/New_York`; the new
`a_local_time_reads_its_zone_and_its_changes` reads a POSIX zone with a skipped and a repeated hour; `cargo tree -p
podssh-ssh -e normal --depth 1 | grep -c chrono` prints 0. `cargo test -p podssh-ssh` 563 passed; `-p podssh-cli --test
keygen_sign --test serve_sftp_openssh --test sftp_near_cap` 14 passed; clippy (the gate's lints) and rustfmt clean.
Planted: the local zone read as UTC fails the new test.


# T-809: What the release gate proves, and the gaps that podnet's QA round found: examples, error paths, a black-box pass

**Source:** PodUtils/podnet#649 (COORD-102 of podnet, 2026-11-17, to all): external testers opened 40 issues on
podnet's `v0.4.0-beta.15` in an hour, where its gate measured reach, not correctness; it asks each project to check its
own release gate for the same gap.
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

podssh's gate holds the help, the manual and the flag table to one another, and it runs many error paths. But no check
parses the manual's EXAMPLES, the lane of `pod-lab` (T-791) runs success paths alone, and no reader runs a black-box
pass with the documents alone before a beta. podnet's testers found their defects in those three places.

## Premise

- `crates/podssh-cli/tests/man_flag_parity.rs:1`: `--help`, the manual and the flag table show the same flags; it
  checks no example.
- `crates/podssh-cli/tests/man_page.rs:42`: EXAMPLES is checked as a heading, not as commands.
- `scripts/pod-lab-serve-lane.sh`: the lane's commands are each a success path (T-791).
- What the gate already proves on error paths: `crates/podssh-cli/tests/faults.rs` (a cut, a stall, a refusal of the
  stand-in relay, each with its exit code), the `doctor_*` tests, `exit.rs` and `ssh_exit_status.rs`.

## Approach

1. A test that reads each example of the manual (`podssh man --json`'s model) and parses it with podssh's own parser:
   each verb, flag and value named exists and is accepted; an example that only a live host could run is parsed, not run.
2. Error-path rows in the lane of T-791, beside its success rows: a dead relay, a refused connect, a node that is not
   online, an unreachable target, a name with no answer. Each ends within a limit, with its documented exit code and
   one line of its cause.
3. A black-box pass before each beta (T-446): an agent with the documents alone (README, `podssh man`, the testers'
   guide), no source, runs each command's documented forms and files what differs. Its findings are entries.
4. At each take of podcrates, the workflows and scripts are searched for each line of a moved crate that they read
   (podnet's lesson 4), as a step of "A take of podcrates" in `docs/HANDOFF.md`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test man_examples
```

Planted: an example that names a flag that the parser refuses fails the test. The lane's error rows pass in `pod-lab`;
the black-box pass's report is in the beta's issue.

## Start condition

Items 1 and 4 start now; item 2 with T-791's lane; item 3 before the next beta (T-446).

## Correction

2026-11-17. Item 1 is in place already: the manual's EXAMPLES and its first steps all come from
`crates/podssh-cli/src/man/examples.rs`, and its tests parse each podssh command line of an example with the
binary's parser (`crate::tree::parse`), the variables of an example against ENVIRONMENT and a ProxyCommand's inner
command too. The Premise's "no check parses the manual's EXAMPLES" is wrong. The Prove's test is that module's:
`cargo test -p podssh-cli --lib man::examples`.

## Done

Partial, 2026-11-17. Item 1 was there (Correction). Item 4: `docs/HANDOFF.md`, "A take of podcrates", says to search
the workflows and scripts for each moved line after a take. Waits: item 2 with T-791's lane, item 3 before the next
beta.

2026-11-17, item 2: the error rows of the lane (`scripts/pod-lab-serve-lane.sh`, `row`): a dead relay (255, "could not
mint"), a refused connect and an unreachable target (255, "could not reach"), a name with no answer (255, the role's
words of its policy, GitHub #126), and a pair whose node is not online (`operator`, 69, "node unavailable"); each
within its limit, with its code, and one line of its cause (a line of a new key or a host key added is information).
Measured first on this host's loopback with the role and an sshd, before the rows were written. Found and repaired:
- `podssh ssh` on the layer's road said a refused target twice: the layer's cause, then the SSH client's "the
  connection closed unexpectedly". `crates/podssh-cli/src/layer_told.rs`: a road that said why its session ended
  marks it (`why_ended` moved there from `layered.rs`), and once the layer's last line is said (`transport::settle`),
  the client's echo of a closed connection is no second line. `cargo test -p podssh-cli --test error_lines`: one
  line and 255 through podssh's own relay role; planted, the echo kept: caught. `--lib layer_told` 1 passed.
- The lane's EXIT trap killed nothing (`$(jobs -p)` runs in a subshell), so a lane that failed left its relay and
  sshd running; it kills them by their pids now (nothing left after a failed run, checked).
Found, and asked of podcrates: `pod_relay::open::OpenError::lines` says a refusal of the policy (403) and a 502 twice
(COORD-112, #309). The row of a name with no answer fails until that tag is taken; the lane runs whole here
otherwise (the four success rows, then the dead relay, the refused connect and the unreachable target).

2026-11-17, the gate at `5d6efd0` (run 44103950557): on macOS the SSH client's echo of the closed connection is "broken
pipe", not "the connection closed unexpectedly", so `error_lines` saw two lines there; `layer_told` takes each system's
words of a closed connection now (an end of the stream, a broken pipe, a reset), with a unit test of macOS's line. And
`the_socket_of_a_unix_route_under_a_home_is_let_through_read_only` (T-714) ran on Windows, where a unit's home path
holds `\`: it is Unix's alone now, as the other tests of a system unit are. `checks` failed on citations of
`layered.rs` that a later edit of the same commit moved by one line (repaired with `cargo todo remap --base HEAD~1`).

2026-11-17, item 3, a first black-box pass (an agent with the debug binary of `5d6efd0`, `--help` and `podssh man`, no
source; this host's loopback with `podssh relay serve` and an OpenSSH sshd; about 5 minutes of its own work). Seven
defects and some smaller findings, each filed: T-810 (`PODSSH_OFFLINE` and `update`), T-811 (`each` on the layer's road),
T-812 (a named relay's offer never read), T-813 (`health --preflight`'s road), T-814 (the idle hint's limit), T-815
(`config import ansible`'s port), T-816 (`relay serve`'s lines), T-817 (more causes said twice) and T-818 (the small
ones). It also found that a full `doctor` and a first `node` reach public services by default, as documented; the pass
then turned them off. Its coverage (what matched the documents) is in its report; the next pass runs on the candidate
of the beta, after these are done.

2026-11-17, the lane with its error rows behind `pod-lab`'s network classes (`podlab` of podcrates `v0.69.0`, checked
against its `SHA256SUMS`; a debug build of `1ed2c2a`): `proxy-only` passed each of its nine rows. Behind
`ws-upgrade-refused`, `proxy-tls-reterminate` and `proxy-per-name` the success rows passed; the error rows found more:
a proxy that answers in the relay's place gives the mint's "HTTP 200: the response was not the expected JSON"
(pod-relay's words, added to COORD-116); a road's notice of a refused upgrade is information, as the row now counts it;
and a target that the relay host's proxy took and kept silent ends with two lines after 31 s (T-821). The lane passes
in a class only when each row does; it stands between podssh and its next beta.

2026-11-17, a second black-box pass (the same form, a debug binary of `37abf31`, each public road switched off before its
first command): seven defects and more lines, filed as T-822 to T-828 (a copy's `relay` in `--result-file`, a resumed
copy's count, a second wrong line of a refused target in `each`, `scp`, `sftp` and `health`, two codes that EXIT STATUS
does not name, a low byte cap's Close lost as a reset, a key file that others may read, and the smaller ones). Two reads
left the loopback, each documented: DNS over HTTPS where `--relay-addr` was left out by mistake, and the relay's dial
of `ping`'s default target, github.com:22.

2026-11-24, item 3, a third black-box pass (an agent with the debug binary of `8f5a6ce2`, `--help`, `podssh man` and
README.md alone, no source; this host's loopback with an OpenSSH sshd, `podssh relay serve` and `serve --stdio` as a
ProxyCommand; the default relay for `status`, `ping` and `doctor --quick` only; about 20 minutes). 17 findings, filed as
T-864 to T-869: the picker's several hosts with no form to give their command (T-864), `ping`'s exit at a refused
connect (T-865), `--result-file` at Ctrl-C under `-N` (T-866), `--list-hosts`' checks of `-F` (T-867), lines that are
not true or not clear (T-868) and `serve`'s lines (T-869). What it checked worked as documented: `--list-hosts` and the
picker otherwise, each form of `--policy` (ssh, health, doctor, serve), `serve --stdio` against OpenSSH (key options,
host key rules, `--revoke-ends-sessions`, `--share` with its names and `share@podssh`), ZMODEM both ways, the forward
state words, `keygen`'s forms, and each verb's 64 for an unknown flag, the help and `man --json` agreeing for 36 commands.

2026-12-03, item 3, an eleventh black-box pass (an agent with the debug binary of `main` at `df6c729`, README, `podssh
man` and the manual's text, no source), on the features of 2026-12-02: verify-access, the secret files, the join
token, serve's certificates and revoked keys, privsep, serve NAME's flags and service, `--routes auto`, an `https://`
proxy and vsock. No panic, hang or secret shown (a password planted in each secret file was never printed, also at
`-vvv`); the main paths and most refusals matched the manual. Its fourteen findings are T-1107 (an input refused after
a side effect, one an outside connection), T-1108 (lines and codes) and T-1109 (a certificate offered once in
thirteen runs not at all).

2026-12-03, a second outside pass of the session's own features (the binary at `db2f1e4` and the documents alone, an
agent that read no source): `podssh mux`, the refusal lines of forwards, serve's roads and reload, `net add
--tunnel-host`. Eleven findings, each reproduced twice, filed as T-1114 to T-1117 and each done at `4d51332` with a
planted defect caught by its test. What it proves: these features' documented error paths, on this host. What it does
not: a run on Windows (the mux's pipe), and the next beta's candidate as a whole, which waits for T-684.

2026-12-04, a third outside pass (an agent with the debug binary of `main` at `86294a7`, README, `docs/` and `podssh
man`, no source), on the day's features: node and member names, `ping --load-apart` and `--iroh-ticket`, serve's pty
against OpenSSH and podssh, `relay serve` with a node and an operator, and error lines of DNS, closed ports and proxies.
No panic, hang or secret shown; serve's pty, exit codes and the role's roads matched the manual. Sixteen findings, each
reproduced twice, filed as T-1123 to T-1127 and each done at `9ddf1ef`; four asks of podcrates are COORD-166 (#389).
Learned: the pass's first runs raced the default last-resort roads and Least Authority's transit relay, hosts outside
the test targets of `AGENTS.md`; a brief sets `PODSSH_LAST_RESORT=no`, `PODSSH_TRANSIT=no` and
`PODSSH_FORWARDER_FALLBACK=no` from the start.

2026-12-09, item 3, a fourth outside pass (two agents with the debug binary of `main` at `7930635`, README, `docs/` and
`podssh man`, no source; this host's loopback with `podssh relay serve`, the default relay, and OpenTunnel for `funnel`;
`PODSSH_LAST_RESORT=no`, `PODSSH_TRANSIT=no` and `PODSSH_FORWARDER_FALLBACK=no`; about 25 minutes each), on the
commands that no pass had taken: `funnel`, `share`, `proxy`, `pipe`, `chat`, `update`, `keygen` and `agent`. No panic,
no secret shown, no wrong exit code but those filed; `keygen`'s key types and forms matched OpenSSH's `ssh-keygen`, and
`agent` matched `ssh-add`. Findings, filed as T-1194 to T-1199: a FIFO hangs `keygen` and `agent add` (T-1194),
`proxy`'s last line blames TLS for a refused target (T-1195), `update --check` at the newest checks no signature
(T-1196), `agent remove` keeps a certificate (T-1197), the signals of `proxy` and `funnel` (T-1198), and eight smaller
lines and documents (T-1199). What it proves: these commands' documented forms and error paths on this host. What it does
not: `share` on a live node, the quick tunnel's road (port 7844 is closed here), IRC, the iroh road, and Windows.

2026-12-09, item 3, a fifth outside pass (two agents with the debug binary of `main` at `f065795`, README, `docs/` and
`podssh man`, no source; this host's loopback, OpenSSH 9.6p1's `ssh-agent`, `ssh-add` and `ssh-keygen`, the default
relay, `test.rebex.net` and `github.com:22`; the same three variables at `no`; 10 and 22 minutes), on `agent` and
`keygen` in depth, and on `relay rank`, `doctor`, ECH, the HTTP/2 shape, `ping` and `ssh` to a public server. Findings:
`agent lock` with an empty password locked nothing (T-1209, P1), `keygen -R` and `-H` hung on a FIFO (T-1210), a key
that others can read taken with no word (T-1211), `keygen -l` refused a certificate (T-1212), an answer of askpass that is
neither yes nor no asked the question of a host key for ever, 700 times a second (T-1214, P1), the rank's legs passed the
open (T-1215), its order was not transitive (T-1216), a failed rank replaced a good one (T-1217), a host that lost the
race was called failed (T-1218, asked of podcrates), and the smaller lines (T-1213, T-1219). Each but T-1218 and T-1219 is
done the same day. What it proves: these commands' documented forms, error paths and the interop of `agent` and
`keygen` with OpenSSH's own tools on this host. What it does not: Windows and macOS (their gate jobs are red at
`056a79c` from other work, COORD-183), a terminal (the testers had none), and ECH sealed end to end (the relay's path
reset each sealed hello).

2026-12-09, item 3, a sixth outside pass (two agents with the debug binary of `main` at `5ba2419`, README, `docs/` and
`podssh man`, no source; OpenSSH's `sshd` on the loopback, `--direct`; the same three variables at `no`; 7 and 5
minutes), on `cp`, `mv`, `scp`, `sftp`, `edit`, `run`, `each`, `job`, `session`, `mux`, `ssh -f`, `--detach` and
`detached`. No panic, no hang, no "(os error N)", no exit code outside EXIT STATUS; bytes matched after each copy (50 MiB,
sparse, trees, interrupts and resumes), and exit codes, streams and signals passed through `run`, `each`, `job` and
`mux`. Findings: `mv` of one local file named twice (T-1221), an `sftp` glob over a name that is not UTF-8 (T-1222),
`sftp` with no new connection after a break (T-1223), and the smaller lines, documents and leftovers (T-1224, T-1225).
What it does not prove: a relay road for these commands, a terminal's own behaviour, and Windows.

2026-12-09, item 3, a seventh outside pass (two agents with the debug binary of `main` at `146d055`, the documents alone;
OpenSSH's `ssh`, `sftp` and `scp` against `podssh serve` on the loopback, root and `nobody`; the default relay briefly), on
`serve`, `net`, `up`, `config`, `mcp`, `play`, `status`, `health`, `verify-access`, `ping`, `containers`, `man` and each
`--help`. No panic, no hang, no "(os error N)"; each `--help` is byte for byte its page of the manual. Findings: `serve --pty
no` gives a pty (T-1231, P1), `--login-timeout` does not close a client silent after its version line (T-1232, P1), `serve
NAME` and `up` say what the manual does not (T-1233), and twelve smaller lines (T-1234). What it does not prove: `up` and
`net invite`/`join` online, `serve --install`, and a host with no container runtime.

2026-12-09, item 3, an eighth outside pass (two agents with the debug binary of `main` at `0365748`, the documents alone;
OpenSSH 9.6's `ssh` and `sshd`, `podssh relay serve`, `node` and `serve` on the loopback; the same three variables at
`no`; 7 minutes each), on `ssh` in depth (options, `-F`, `Match`, `Include`, forwards, `-J`, `known_hosts`, failures of
authentication, escapes) and on `relay serve`, `relay pair`, the reverse road, `node`, `forward open`, `net` and
`operator` offline, `detached`, `status` and `doctor`. No panic, no "(os error N)"; remote exit codes, signals (128+N),
forwards, jumps, `known_hosts` and the reverse road matched the manual. Findings: `net take /dev/zero` exhausts memory and
three flags hang on a FIFO (T-1235, P1), a bare `@cert-authority` line on a port other than 22 (T-1236), the lines after
wrong passphrases and passwords and `NumberOfPasswordPrompts=0` (T-1237), and nine smaller lines (T-1238). What it does
not prove: `net invite`/`join` by code, a node's expiry notices, `--exit` and `--routes` of a relay role, IPv6, and
ControlMaster with the relay road.

2026-12-10, item 3, a ninth outside pass (two agents with the debug binary of `main` at `faf8250`, after the take of
podcrates `v0.92.0`; the documents alone; `relay serve`, `node`, `serve` and OpenSSH's `sshd` on the loopback, the default
relay briefly to GitHub's SSH endpoint; 6 and 30 minutes), on the relay roads (HTTP/2 and its shapes, the cleartext road,
`pipe` and `proxy` with 4 MiB each way, `doctor`, `ping`) and on the reverse road, `serve` with a net, kept sessions and
their deadlines, and names. No panic, no hang, no secret shown; bytes matched each way, the cleartext road's first line
named the TLS failure, the 409 window, the relay's restart and the deadlines of kept sessions matched the manual.
Findings: `proxy` exits 0 after an abnormal close (T-1250, P2), the rules and words of a name differ between `net add`
and the pair's commands (T-1251), and five smaller lines (T-1252). What it does not prove: `serve --gateway`, `net
invite`/`join`, ECH on a real name, the QUIC and HTTP roads, and a run of hours.

2026-12-10, item 3, a tenth outside pass (two agents with the debug binary of `main` at `0d01591`; the documents alone;
`relay serve` with `--quic yes`, `serve --gateway`, OpenSSH's `sshd` and a refusing HTTP proxy of their own on the
loopback; 8 and 25 minutes), on `serve --gateway`, `net invite` and `join` by a code (under `script`), `mux`, `cp` and
`edit` over the relay road, the HTTP road in its forms, QUIC, ECH's modes, `share` and `doctor` behind the proxy. No
panic, no hang, no secret shown (no code in argv or a log); bytes matched each way on each road. Findings: `strict`
ECH not held on the QUIC road (T-1259, P1), a proxy's 403 said as the relay's policy (T-1258), a bad
`PODSSH_HTTP_ROAD` that `ssh` meets late (T-1260), and nine smaller lines (T-1261). What it does not prove: `funnel`
(its roads are public), the invite's 10 minutes, `--gateway net:` and `approve:`, a proxy that streams bodies.

2026-12-10, item 3, an eleventh outside pass (two agents with the debug binary of `main` at `23d31a7`, after the take of
podcrates `v0.93.0`; the documents alone; `relay serve` with `--quic yes` and `--relay-roads derp`, `serve`, `node`,
OpenSSH's `sshd`, proxies of their own and a stand-in relay with no reverse road, on the loopback; the default relay
briefly; 14 and 15 minutes), on the rank of each target, ECH's modes and its store, a proxy's refusals, the road
variables, the TLS groups' file, the net's policy and its logins by a rule `ssh`, a host with no reverse road, the
pager, the DNS road's zone and the DERP road. No panic, no hang, no secret shown. Findings: under strict, `relay rank`
and `ping` send a plain hello with a token cached (T-1272, P1); the ECH store of T-1266 is never used (T-1273, P1); a
proxy's CONNECT page echoed, and `rank` and `ping` blame the relay for it (T-1274); a failed read of the record said
as the relay's TLS (T-1275); a node's end at a host with no reverse road said twice (T-1276); the DNS road's checks and
codes (T-1277); ConnectTimeout on the DERP road and the carrier (T-1278); a member refused by the rule `ssh` told
nothing (T-1279); the node's key under the working directory (T-1280); and smaller lines (T-1281). What it does not
prove: a sealed hello that succeeds (this host's proxy ends TLS), real Hysteria and TUIC servers, `net invite` and
`join`, the DNS carrier against a node, Windows.

2026-12-10, item 3, a twelfth outside pass (two agents with the debug binary of `main` at `d33169ed`, after the fixes of
the eleventh; the documents alone; the loopback, proxies of their own, the default relay briefly; 20 and 9 minutes):
the fixes of the eleventh pass held where it looked (each relay opener under strict, the ECH file's second run, a
proxy's page on the relay's road, a node at a host with no reverse road, ConnectTimeout, `status` with a bad word),
and files and sessions (`cp`, `mv`, `scp`, `sftp`, `edit`, `session`, `--detach`, `job`, `run`, `each`, `mux`,
`play`) matched the manual with no byte lost. No panic, no hang, no secret shown. Findings: the smee.io road and
doctor's TLS reference and Piping lines send a plain hello under strict (T-1285, P1); a proxy's page where the CONNECT
names the target (T-1286); a run that ends on a line not its failure (T-1287); a failed sealed hello paid again each
run (T-1288); the DERP road's 6 s against the manual's 15 (T-1289); smaller lines (T-1290, T-1291). What it does not
prove: the pairing fallbacks under strict (third parties), QUIC under strict, a 407, Windows.

# T-820: podssh's copies of shared code, as podcrates named them (COORD-131)

**Source:** PodUtils/podcrates#221 (COORD-131, 2026-11-17, to all): the owner's ruling "Shared code" and podcrates'
survey of each project's copies of what podcrates holds.
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

podssh keeps copies of capabilities that podcrates holds or will hold; each copy drifts from the crate, as
`podssh-ws`'s clock did (its hint said 0 of a clock before the epoch, where `pod_core::clock` says what it reads).

## Premise

- `crates/podssh-ws/src/clock.rs`: the functions of `pod_core::clock`.
- `crates/podssh-cli/src/pager.rs`: `pod_manual::pager` was taken from it; podssh's callers still use its own.
- `crates/podssh-ws/src/turn/`: a TURN client beside `pod-turn` (RFC 6062 comes with podcrates' entry 501).
- `crates/podssh-cli/src/exitmap.rs`, `crates/podssh-cli/src/exit_codes.rs`: each code against
  `pod_core::failure::Class::exit_code()`.
- `crates/podssh-cli/src/detach/` (podcrates' entry 879, `pod-detach`), `crates/podssh-cli/src/update/`
  (its entry 880, `pod-release`), `crates/podssh-ssh/src/known_hosts/lock.rs` and `crates/podssh-cli/src/detach/lock.rs`
  (its entry 877, `pod_core::lock`), and the checks of `doctor/host.rs` and `doctor/unix.rs` that are rows of `pod-hostprobe`.

## Approach

Remove each copy that needs no change of podcrates now: the clock, the pager. Take each other crate at the tag that
carries it (T-684), and write each in the COORD issue of the take. Name each other copy that this session finds to
podcrates by a COORD issue, never a new one.

## Decision

2026-11-23, `node_install/` and `pod-unit` (`v0.82.0`). Taken now: the parts whose output is podssh's byte for
byte. `node_install/text.rs` quotes with `pod_unit::quote` (`systemd_word`, `sh_word`, `windows_word`, `xml`; its own
copies and `plain` are gone) and takes `pod_unit::cron::WATCHDOG`; `node_install/windows.rs` encodes the task with
`pod_unit::windows::utf16`; `node_install/system_text.rs` takes each value of its hardening from
`pod_unit::hardening::LINES` by key (its table keeps the keys and serve's reasons), leaves out `AmbientCapabilities`
and `RemoveIPC` with their reasons (`LEFT_OUT`), and a test makes each line that the table gains a choice here.
Kept in podssh for now: the renderers of each form (`unit`, `cron_lines`, `cron_table`, `task_xml`, `plist`, the system
unit), the steps of each way, and the system install, so `pod_unit::install::install_system` is not taken yet. Why:

1. **A refusal of podssh's words** (the reason that decides). Each renderer of pod-unit runs `Unit::check`, whose
   `secret::check` refuses "a long random word". A fingerprint `SHA256:...` and an OpenSSH public key are such words:
   a port of the rule to Python refused 198 of 200 random fingerprints and 200 of 200 `ssh-ed25519` keys (2026-11-23,
   a model of `secret.rs` at `v0.82.0`, not a run of the crate). So `podssh node NAME --install --net-url URL
   --net-owner KEY` (T-715) and `podssh serve NAME --print-unit --authorized-key 'ssh-ed25519 ...'` would be refused,
   where today they work. A public key is public by design; the unit needs it in its words.
2. **The mark.** `Unit::check` refuses a mark with `--` (a comment of XML holds none), and each form's first line is
   `Written by MARK.`: podssh's first line names its removal (`podssh node lab --uninstall removes it`), and pod-unit's
   install and removal refuse a file, a task or crontab lines of another mark (`not_ours`, class `Config`, 78). A unit,
   a task or crontab lines that podssh wrote before would make `--install` and `--uninstall` fail after an upgrade,
   unless podssh keeps a removal of its old marks beside the crate's.
3. **The texts differ**, each defensibly, but no test of podssh would hold: `Type=exec`, `Wants=` and
   `After=network-online.target`, `TimeoutStopSec=90`, no `StartLimitInterval=0` for a systemd older than 230, the
   lines of seccomp in a user unit (whose `RestrictAddressFamilies` lacks `AF_NETLINK` for `--exit`, `--routes` and
   `--iroh` unless podssh adds the family), `Environment="K=V"` quoted, `RemoveIPC=yes` on a person's account (it
   removes that person's IPC objects at each stop), `-` before the bind of the cache, another wording of a relaxed
   line, another mark of the crontab and of the task, `Umask` and `ExitTimeOut` in the plist, and a name of 64 at most
   (`podssh-node-` and a label of 52, where podssh's labels go to 128).

Lost: the whole move now, with podssh's test texts changed to pod-unit's (refuses a node of a net and serve's keys:
item 1); the whole move with podssh's own render where a word trips the scan (two renderers again, the copy that the
ruling ends). The asks of podcrates, for a COORD issue `(to podcrates)`: (a) `secret::check` passes a public key and a
fingerprint (`ssh-*`, `ecdsa-sha2-*`, `sk-*` key lines, `SHA256:`), or takes a caller's list of public flags; (b) a
form's removal also finds a caller's older marks (`Unit::legacy_marks`), or a mark may hold `--` where the form is not
XML; (c) `RemoveIPC` off for `Scope::System { run_as: Some(_) }`; (d) `StartLimitInterval=0` beside
`StartLimitIntervalSec=0`. With (a) and (b) at a tag, podssh moves its renderers, steps and `install_system`, and
changes its tests to the crate's texts.

2026-11-23, `pod_core::files::replace`. `keygen_cert.rs` takes `Mode::Keep` for a certificate that is there and
`Mode::Exact(0o644)` for a new one, as `ssh-keygen -s` makes it (pod-core's `Keep` gives a new file 0600; the write
before gave the umask's mode). `known_hosts/edit.rs` takes `Mode::Keep`, as podcrates named it: the rewrite keeps the
mode that the file's owner set, where the write before made each rewrite private (`create`, 0600); `FILE.old` stays
private. Lost: `Mode::Private` for `known_hosts` (the old behaviour; it changes a mode that the owner chose of a file
of public keys). The link: podssh resolves it first (`canonicalize`), so pod-core's default (a link replaced, not
followed) acts on the target, as before; a certificate's link is replaced, as the rename before replaced it. On
Windows pod-core's rename has POSIX semantics with a bounded retry, past an open handle of a reader.

2026-11-24, podcrates `v0.82.1` (COORD-152), which answered asks (a) to (e) of COORD-135 (#342): podcrates' entry 1105
(a public key of OpenSSH and a `SHA256:` or `MD5:` fingerprint pass the scan of secrets, and `Unit::public(WORD)`),
entry 1106 (`Unit::older_mark`), entry 1107 (`RemoveIPC=yes` relaxed for `User=NAME` unless `service_account()`), entry 1108
(`StartLimitInterval=0` in `[Service]`) and entry 1109 (`Replace::write_checked`). Taken now: (1) `keygen_change.rs`'s
`replace` is `Replace::new(Mode::Private).write_checked(path, text, |tmp| same_key(..))`, as the notes name it; its
own temporary file (`beside`, a pid and a nonce) and its rename are gone. The lines stay podssh's: a failed check is
`PATH is unchanged: CAUSE` (the cause of `Step::Check`), a failed rename `PATH is unchanged: the new file could not take
its place: CAUSE`, another step `PATH is unchanged: STEP: CAUSE` with pod-core's words of the step (was `PATH is
unchanged: NEW could not be made: CAUSE` for the create, which named the temporary file). pod-core's temporary name
is `.NAME.PID.N.tmp`, made with `create_new`: a pid of another PID namespace with the same name makes the create fail,
and never takes or overwrites that file; the directory is synced after the rename (a commit that could not be
confirmed still put the key in place, and is no failure). Lost: podssh's own write beside the file (the copy that the
ruling ends). (2) A test pins what the asks answered for podssh's words (`node_install::pod_unit_tests`): 50 random
keys, each as a fingerprint and as a key line of `--net-owner` and of serve's `--authorized-key`, pass
`pod_unit::Unit::check` with each of podssh's older marks (`UNIT_MARK`, `PLIST_MARK`, `cron_mark`, `old_cron_mark`);
a GitHub token in the words is still refused by its rule, and an older mark of 6 characters is refused. Its unit's
mark is `podssh VERB NAME`: pod-unit's mark holds no `--`, so the first line of a unit that pod-unit renders cannot
name `--install` as podssh's does; the older marks find what podssh wrote before.

Still held (the renderers, the steps of each way, `install_system`): the asks that decided are answered, but the move
changes the output of each form beyond what a mark explains, and two of the changes are not text alone. (i) A name of
64 at most (`name_ok` of `Unit::check`, `podssh-node-` and a label of 52), where podssh takes longer names today: a
longer node would be refused at `--install` after an upgrade. (ii) The user unit gains the lines of seccomp
(`SystemCallFilter`, `RestrictAddressFamilies` and the rest of `hardening::LINES` with `Need::Seccomp`), whose
families lack `AF_NETLINK` for `--exit`, `--routes` and `--iroh` unless podssh adds it with `Hardening::family`; no
run of a real systemd user manager here measures what a node then still does. (iii) Each line of item 3 above
(`Type=exec`, `Wants=`/`After=network-online.target`, `TimeoutStopSec`, `Environment="K=V"`, the relaxed wording,
another mark of the crontab and of the task, `Umask` and `ExitTimeOut` in the plist) changes podssh's texts and needs
its own decision. podcrates' entry 1107 changes nothing of podssh's today: podssh's system unit leaves `RemoveIPC` out with its reason
(`LEFT_OUT` of `system_text.rs`); on pod-unit's renderer, `--run-as USER` gets it as a relaxed comment with no call of
`service_account()`, as the notes say, and the test of the hardening's table keeps that a choice. Next ask of
podcrates, for the main session's COORD issue: a name of a unit up to the length that podssh takes, or a caller's
limit (i). Then the move, with podssh's tests changed to the crate's texts, each changed line decided here.

2026-11-27, `node_install/` moved onto `pod-unit` (`v0.85.0`; identical `src/` in `v0.86.0`), resolving items (i) to
(iii) above:
- (i) `pod_unit::Unit::NAME_MAX` is 200 now (`podssh-serve-` + 128 bytes = 141, `dev.podssh.serve.` + 128 bytes = 145),
  covering podssh's 128-byte pair label across every user form and `serve` system unit. One minor edge remains in
  `pod-unit`: `Unit::state_dir` still uses `NAME_SHORT = 64` (limiting system-unit `node` labels to 52 bytes until
  podcrates widens `state_dir` to `NAME_MAX`); an overlong system-unit `node` name returns exit 64 cleanly.
- (ii) User units now receive `pod-unit`'s `Need::Seccomp` hardening lines, with podssh applying `apply_hardening` on
  both user and system units so `--exit`, `--routes`, and `--iroh` add `AF_NETLINK` and `serve` relaxes its session
  seccomp lines on user units too.
- (iii) Accepted `pod-unit`'s rendered texts and updated podssh's tests to match: `Type=exec`,
  `Wants=`/`After=network-online.target`, `TimeoutStopSec=90`, quoted `Environment="K=V"`, `AmbientCapabilities=`
  (relaxed for `serve`), `RemoveIPC=yes` auto-relaxed for named accounts, `-` before all bind/write paths, `Umask` 63
  and `ExitTimeOut` 90 in plists, and `pod-unit`'s mark (`podssh VERB`, holding no `--` even when a pair name holds
  `--`). All older podssh marks (`UNIT_MARK`, `PLIST_MARK`, `cron_mark`, `old_cron_mark`, `old_task_mark`) are passed
  via `Unit::older_mark` so upgrading or uninstalling units written by older podssh works cleanly, while foreign files
  are refused and left untouched.
- Minimal podssh-specific glue kept: `ways.rs` (`Places` with `XDG_CONFIG_HOME`, private 0600 LaunchAgent log creation,
  cleanup of earlier installs from other user forms, and podssh's linger/start-now/task notes), `system.rs` (`/etc/passwd`
  `Account` for home/shell/uid/gid and cache ownership checks, now reusing `pod_unit::install::SYSTEMD_BOOTED`),
  `system_text.rs` (`SERVE_RELAXED` / `Needs` / flag & Unix-socket bind-path collection feeding `pod_unit::Hardening`),
  and `system_install.rs`'s `write_env` (root `lchown`/`fchown`ing `/var/lib/podssh-node-NAME` and `node-NAME.env` to the
  service account) plus `state_dir` removal on `--uninstall --system`. Lost: keeping podssh's own duplicate unit/cron/
  plist/task renderers and systemctl/launchctl/crontab/schtasks runners beside `pod-unit`.

2026-11-24, `exitmap.rs` and `exit_codes.rs` against `pod_core::failure::Class::exit_code()` (`v0.82.1`). Each `Fault`
of `crates/podssh-cli/src/exitmap.rs` names pod-core's class by its meaning (`Fault::origin`, `Fault::class`), never by
its number, and takes `Class::exit_code()` where that is the code of the manual's EXIT STATUS: `Usage` (64),
`RelayUnreachable` as `Unavailable` (69), `Auth` and `PairExpired` as `Refused` (77: the relay refuses a pair past its
time, and a new pair works), `NoInput` as `NotFound` (66), `TimedOut` as `Timeout` (75) and `Config` (78). Where the
class gives another code, podssh's documented code wins (a change of a code is the operator's, and a script reads the
numbers), kept with its nearest class and a comment: `Revoked` 69 (pod-core's `Revoked` is 78), `Capability` 78
(`Unsupported` is 80), `SessionFault` and `ChannelClosed` 70 (`Protocol` is 76; no class is 70), `CantCreate` 73 (no
class), and `Remote(N)` the remote's status. `exit_codes.rs`: `EXIT_USAGE` is `Class::Usage`'s 64, held by a test, as
`exit_code` is no `const fn` and the value stays a `const`; `EXIT_NOT_IMPLEMENTED` keeps 70 (`Unsupported` is 80). No
exit code changes. Lost: (1) a class chosen by its number (`Capability` as `Config`, `Revoked` as `Unavailable`), which
takes pod-core's code everywhere and hides each difference that a supervisor of both tools would meet; (2) podssh's
codes changed to pod-core's (`Revoked` 78, `Capability` 80, a session fault 76), which changes the manual's table and
each script that reads it; (3) `sysexits` as calls of `Class::exit_code()`, which patterns and other constants cannot
read (no `const fn`): a test holds each value that a class has to the class instead. The asks of podcrates, for the
main session's COORD issue `(to podcrates)`: (a) a class for an output that cannot be created (73, `EX_CANTCREAT`) and
one for a fault inside the tool or a session cut short (70, `EX_SOFTWARE`), which podssh documents and pod-core has
no class for; (b) pod-core's README names the codes that a consumer keeps where its class says another (podssh:
`Revoked` 69, `Unsupported` 78 for a host that lacks what a mode needs and 70 for what a build lacks, `Protocol` 70), or
`Class::exit_code` takes a caller's table, so that the one table of a supervisor says where podssh differs.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib
cargo test -p podssh-cli --lib
cargo test -p podssh-ssh --lib known_hosts
cargo test -p podssh-cli --test keygen_cert --test keygen_known_hosts --test serve_install --test node_install
```

## Done

Partial, 2026-11-17. `crates/podssh-ws/src/clock.rs` is `pub use pod_core::clock::*` now (the crate's functions are a
superset; its hint gives a clock before the epoch as it reads); `podssh-ws --lib` 60 passed, and the cli builds.
2026-11-17, later: `crates/podssh-cli/src/pager.rs` is `pod_manual::pager` now (59 lines from 383): the crate's items
re-exported, `show` over its `show_with`, and `Interrupts` kept, which `podssh edit` takes and the crate keeps private
(asked of podcrates in COORD-115, #312). The checks of the manual's variables read the crate's source
(`pod_manual::pager::SOURCE`) beside podssh's. `--lib` passed, and `--test man_page --test tree --test error_program`.
Waits: the crates of podcrates' entries 501, 877, 879 and 880 at their tags. 2026-11-20: `Interrupts` is the crate's
(`pod_manual::pager::Interrupts`, public since `v0.78.1`); podssh's copy is gone, and `podssh edit` takes the crate's.

2026-11-18 (draft): the locks of podcrates' entry 877 on `pod_core::lock` (v0.71.0). `podssh-ssh`'s
`known_hosts/lock.rs` lost its `flock` and `LockFileEx` code: `hold(path, wait)` is `FileLock::lock_within` plus glue (a
timeout as `TimedOut`, a file system with no locks as `None`, the link resolved by `canonicalize` since pod-core opens
no link, and on Windows a lock on `FILE.podssh-lock` beside the file, as pod-core locks the whole file and would refuse
OpenSSH's reads); `same_file` stays (not a lock). `podssh-cli`'s `node_install/lock.rs` `try_hold` (which `detach/lock.rs`,
`session/daemon.rs` and `--env-file` use) is `FileLock::try_lock` plus the pid written in the file, and `detach/lock.rs`'s
`holder` is `FileLock::try_lock_existing(.., Shared)`; `Tried::Held` and the statics carry a `FileLock`. `podssh-ssh` takes
`pod-core`. Merged and run here (2026-11-18, Linux): `cargo test -p podssh-ssh --lib known_hosts` 9 passed; `-p podssh-cli --lib
detach` 24, `node_install` 31, `session` 58; clippy clean. The gate at `59bdb39` (run 44318276974) failed on Windows: the sidecar
`known_hosts.podssh-lock` stayed beside the user's file (`known_hosts::edit::tests::a_rewrite_keeps_the_old_text`,
`tests/cp_inplace.rs`). So `known_hosts/lock.rs` is podssh's own again (its lock of a byte far past the end, which leaves
OpenSSH's reads alone), until pod-core has that mode (asked in COORD-121, #319); the CLI's locks stay on pod-core. Asks of podcrates: a mode of the lock for a byte far past the end of the file (Windows), so that a lock of a
file that others read needs no file beside it.

2026-11-20: the ask is podcrates' entry 941 (`pod-core`: a lock of a file that other programs read, which on Windows
refuses no reader; open, P2, in its record at `v0.78.1`), though COORD-121 (#319) closed with the record of the take.
`pod_core::lock` at `v0.78.1` has no such mode yet, so `crates/podssh-ssh/src/known_hosts/lock.rs` stays podssh's.

2026-11-20: podcrates `v0.80.0` (COORD-150) brings `pod-unit`, hardened service units whose base is podssh's own
`crates/podssh-cli/src/node_install/` (the texts, the quoting, a system unit's hardening, the steps of an install), with
podnet's and podrunner's parts. Next copy to end: `node_install/` on `pod-unit`, the command line (`--print-unit`,
`--install`, `--uninstall`) staying podssh's, its tests (`--lib node_install`, the units' texts) held to the same output.

2026-11-21: podcrates `v0.81.0` (COORD-151) brings `pod_core::files::replace(path, body, Mode::Keep)`, one atomic replace
of a file that keeps its mode, for `crates/podssh-cli/src/keygen_cert.rs` and `crates/podssh-ssh/src/known_hosts/edit.rs`
(their own writes of a temporary file and a rename), and `pod_unit::install::install_system` for `--install --system
--run-as USER` of `node_install/`. Both are copies to end here, with the move of `node_install/` above.

Draft, 2026-11-23 (branch `draft-t820`). (1) `crates/podssh-cli/src/keygen_cert.rs` and
`crates/podssh-ssh/src/known_hosts/edit.rs` write through `pod_core::files::replace` (`## Decision`); their own temporary
file, nonce and rename are gone, and `podssh-ssh` takes `pod-core` at `v0.82.0` again. Tests added: `keygen_cert::tests`
(a new certificate 0644, a kept mode for 0600, 0640 and 0644, a link replaced and its target kept, a missing directory
one error that names the path) and `known_hosts::edit::tests::a_rewrite_keeps_the_mode_of_the_file`; the tests that were
there hold (`a_rewrite_keeps_the_old_text` counts no file left beside). The manual (`man/notes_keygen.rs`) and
`docs/cli.md` say the modes. Merged 2026-11-23 and run here (Linux, Rust 1.100): `cargo test -p podssh-ssh --lib
known_hosts` 10 passed, `cargo test -p podssh-cli --lib keygen_cert` 3 passed, `--test keygen_cert --test
keygen_known_hosts` 5 and 4 passed; Windows's `tests/cp_inplace.rs` waits for the gate. (2)
`node_install/` takes `pod-unit` (declared in `crates/podssh-cli/Cargo.toml` at `v0.82.0`; `Cargo.lock` is not
resolved with cargo 1.99, the gate's, at the merge) where its output is podssh's: the quoting, the watchdog, the task's
UTF-16 and the values of the hardening; the renderers, the steps and `install_system` wait for asks (a) and (b) of the
`## Decision`. Test added: `system_tests::each_line_of_pod_unit_s_hardening_is_taken_or_left_out_with_a_reason`; the
quoting test and each unit text test stay as they were. Run here: `cargo test -p podssh-cli --lib node_install` 32
passed (31 before, and the new one), `--test serve_install` 9 passed; clippy of podssh-ssh and podssh-cli, all targets,
`-D warnings`: clean. (3) `pod_core::lock` at `v0.82.0` has `Mode::Exclusive` and `Mode::Shared`
alone, through `std::fs::File::lock` (the whole file on Windows): no mode that leaves readers alone, so
`crates/podssh-ssh/src/known_hosts/lock.rs` stays podssh's until podcrates' entry 941. Another copy found:
`crates/podssh-cli/src/keygen_change.rs` (`replace`, `beside`) writes a private key beside the file and reads it back
before the rename, which `pod_core::files::replace` has no step for; an ask of podcrates (a check of the temporary file
before the rename), named in the COORD issue of the take. Still waiting for podcrates: entry 941 (the lock of
`known_hosts` on Windows), asks (a) and (b) above (`node_install/`'s renderers, steps and `install_system`), entry 501
(RFC 6062 of `pod-turn`, for `crates/podssh-ws/src/turn/`), entry 879 (`pod-detach`, for `detach/`), and the rows of
`pod-hostprobe` for `doctor/host.rs` and `doctor/unix.rs`; `exitmap.rs` and `exit_codes.rs` against
`pod_core::failure::Class::exit_code()` are podssh's own work, still open here. Not every copy that podcrates holds
today is ended.

2026-11-24, the take of podcrates `v0.82.1` (`## Decision`, its last paragraph): `crates/podssh-cli/src/keygen_change.rs`
writes through `pod_core::files::Replace::write_checked` (podcrates' entry 1109), its own temporary file and rename gone; its test
`only_the_same_key_replaces_the_file` holds (another key and a wrong passphrase leave the file and nothing beside it)
and checks the first words of the line and the mode 0600 of the new key. New test file
`crates/podssh-cli/src/node_install/pod_unit_tests.rs` (2 tests): podssh's words and older marks pass pod-unit's check
at `v0.82.1`, and a token is still refused. Run here (2026-11-24, Linux, Rust 1.100): podssh-cli's
`--lib` 1266 passed (`keygen_change` 1, `node_install` 34, the 2 new among them), `--test keygen` 11, `keygen_cert` 5,
`keygen_known_hosts` 4 and `serve_install` 9 passed; `-p podssh-ssh --lib known_hosts` passed in the workspace run. Still waiting: the renderers, the steps and
`install_system` of `node_install/` (items (i) to (iii) of the Decision; the next ask is a longer name of a unit),
podcrates' entry 941 (the lock of `known_hosts` on Windows), entry 501 (`pod-turn`'s RFC 6062), entry 879
(`pod-detach`), the rows of `pod-hostprobe` for `doctor/`, and podssh's own `exitmap.rs` and `exit_codes.rs`.
Draft, 2026-11-24 (branch `d-t820`): podssh's own `exitmap.rs` and `exit_codes.rs` (the `## Decision`, its last
paragraph). `crates/podssh-cli/src/exitmap.rs` gains `Origin`, `Fault::origin` and `Fault::class`, and `Fault::code`
reads `Class::exit_code()` for each fault whose class agrees; its tests moved, unchanged, to
`crates/podssh-cli/src/exitmap_tests.rs` (the file stays under 500 lines), with two new ones:
`each_fault_takes_pod_core_s_code_where_they_agree_and_the_manual_s_always` (each row of `TABLE` is a code of the
manual's EXIT STATUS, `man::data::exit_codes`; a fault on its class has that class's code; a kept fault's class gives
another code, and a fault with no class has no class of its number) and
`each_sysexits_value_is_pod_core_s_where_a_class_has_it`. `exit_codes::tests::the_codes_against_pod_core_s_classes`
holds `EXIT_USAGE` to `Class::Usage` and keeps 70 apart from `Unsupported`. The citation of T-629 moved by hand to
the new line (`TODO/relay.md`). No code that a user sees changes. Merged by the main session and run
(2026-11-24, Rust 1.99.1): `cargo test -p podssh-cli --lib` 1283 passed (`exitmap` and `exit_codes` among them, the three
new tests too), `--test man_page` 11 and `--test man_json` 4 passed; rustfmt and clippy of podssh-cli, all targets,
`-D warnings`: clean; `cargo todo check` agrees. Still waiting: as the paragraph above says, and the asks (a) and (b) of
the Decision, filed as COORD-142 (#352).

2026-11-27: with podcrates `v0.86.0`, six duplicate glue layers in podssh are replaced by their crate counterparts:
`crates/podssh-relay/src/identity/allow.rs` (`openssh`, `FORMS`, `normalised`, `reaches_target`, `bad_lines_said` ->
`pod-identity`, PodUtils/podcrates@T-1406); `crates/podssh-ws/src/tls_words.rs` (`WORDS`, `plain` ->
`pod_tls::{CERTIFICATE_WORDS, plain_certificate}`, PodUtils/podcrates@T-1409); `crates/podssh-ws/src/text.rs` (`plain` ->
`pod_core::text::{plain, io_words}`, PodUtils/podcrates@T-1421); `crates/podssh-cli/src/pairs.rs` (`label_words`, `TOKEN_ENDED`,
`made_refusal` -> `pod-relay` `PairError`, PodUtils/podcrates@T-1407); `crates/podssh-cli/src/bearer.rs` (bearer refusal text ->
`pod_e2e::ends::BEARER_REFUSED`, PodUtils/podcrates@T-1408); and `crates/podssh-cli/src/ping/node.rs` (`true_why` ->
`pod_session::client::Unheard`, PodUtils/podcrates@T-1410). Verified with `podssh-ws`, `podssh-relay`, `podssh-cli` tests, clippy and
rustfmt clean.

2026-11-27 (merged and verified, Antigravity Linux x86_64, Rust 1.99.0): moved `crates/podssh-cli/src/node_install/`
onto `pod-unit` (`v0.86.0`). Removed `node_install/{unix,launchd,windows}.rs` (406 lines) and duplicate
renderers/hardening/unit-writer/process-runner code from `mod.rs`, `text.rs`, `system_text.rs`, and
`system_install.rs`. Added `node_install/ways.rs` delegating user-service probing, install, and removal to
`pod_unit::install::{probe, install, remove}`; `text.rs` and `system_text.rs` now build `pod_unit::Unit` and render via
`pod_unit::{systemd, launchd, cron, windows}` (passing all older podssh marks via `Unit::older_mark` and `podssh VERB`
as mark so pair names with `--` pass); `system_install.rs` delegates unit writing, `systemctl` steps, rollback, and
removal to `pod_unit::install::{install_system, remove_system}` (keeping only root `fchown` `write_env` and `state_dir`
cleanup); `system.rs` reuses `pod_unit::install::SYSTEMD_BOOTED`. Updated `node_install/{tests,system_tests,
pod_unit_tests,pipe_tests}.rs`, `tests/serve_install.rs`, and `tests/node_install.rs` (adding regression tests for
128-char and `--` names, user-unit `AF_NETLINK` / `serve` seccomp relaxation, `pod_unit::systemd::audit`, and
mock-`Host` upgrade/removal of pre-`pod-unit` units and foreign-file refusal; scoped `tests.rs:79` `77` check to
`RestartPreventExitStatus=` so `UMask=0077` hardening passes). Verified: `node_install` lib 36 passed, `serve_install`
9, `tests/node_install` 6, `io_error_lines` 6, `output_full` 1, clippy (`-D warnings -A clippy::collapsible_if`) and
rustfmt clean. Still waiting for podcrates: entry 941 (the lock of `known_hosts` on Windows), entry 501 (`pod-turn`'s
RFC 6062), entry 879 (`pod-detach`), the remaining rows of `pod-hostprobe` for `doctor/`, COORD-142 (#352) exit-code
notes, and widening `pod_unit::Unit::state_dir` from `NAME_SHORT` (64) to `Unit::NAME_MAX` (200).

Draft, 2026-12-03 (branch `w-t820`), with podcrates `v0.88.0`, which answers COORD-147 (#357) and COORD-156 (#369 ask
2). Drafted with no build; merged, built and run by the main session the same day (Linux x86_64, Rust 1.99.0).
- Removed: podssh's TBS of Windows. `crates/podssh-ssh/src/tpm/windows.rs` opens `pod_tpm::transport::tbs::Tbs` with
  `Limits { command: COMMAND_LIMIT }` and probes with `Tbs::probe`; podssh's own load of tbs.dll, its context, its
  bound on a thread, its cancel and its broken state are gone (podcrates' entry 1380 has each: tbs.dll from System32 at the
  first probe or open, `Tbsi_GetDeviceInfo` for a TPM 2.0, each command bounded, then `Tbsip_Cancel_Commands`, 5 s
  more, and `Unavailable` for each next command). Kept, as podssh's own: the refusal of a device named on Windows, and
  the words of "no TPM: " (`crates/podssh-ssh/src/tpm/tbs.rs`, now `usable` of a `Probe` and `no_tpm` of the crate's
  words, built on each system). `crates/podssh-ssh/Cargo.toml`: `pod-tpm` takes the feature `tbs` (dependencies and
  dev-dependencies). Tests: `tbs::tests` (each answer of `probe_of`, each code of TBS: a TPM 2.0 or one line of "no
  TPM: "; the crate's `Bounded` over a stalled context: `Timeout`, the cancel, then `Unavailable` with nothing sent).
  The Windows build: `cargo check --locked --tests --target x86_64-pc-windows-gnu -p podssh-ssh -p podssh-relay` and
  clippy `-D warnings` of the same on that target, clean (mingw-w64; not run on Windows).
- Removed: podssh's fallback to the storage key kept at `0x81000001`. `create_signing` of `tpm/mod.rs` is
  `flow::create_signing_kept` (podcrates' entry 1381), and `PERSISTENT_SRK` is `flow::KEPT_STORAGE_KEY`. The line with no
  kept key is the crate's ("the hierarchy 0x40000001 has a password, and the crate gives the empty one; and no storage
  key kept at 0x81000001 takes the key: ..."). `tpm/tests.rs` takes `SoftTpm::set_owner_password` in the place of a
  stand-in that answered `TPM2_CreatePrimary` with `TPM_RC_BAD_AUTH`. `cargo test -p podssh-ssh --lib tpm`: 16 passed;
  with swtpm 0.7.3: `--test tpm_key -- --ignored`, 4 passed; `-p podssh-cli --test keygen_tpm -- --ignored`, 2 passed
  (5 more without `--ignored`).
- Removed: the second signer of serve's gateway. `crates/podssh-ssh/src/server/gateway/upstream.rs` signs a login's
  certificate by `Mint::sign_by` (podcrates' entry 1383, COORD-147 ask 4) with a `grant::Detached` issuer for each CA:
  Ed25519 and ECDSA through ssh-key, RSA with SHA-512 through aws-lc-rs (`rsa_key::ca_signature`, as `cert::certify`
  signs by default). The path of `cert::certify` for an RSA or an ECDSA CA is gone from the gateway (`podssh keygen -s`
  keeps it). No feature of `pod-relay` is needed: `Detached` and `sign_by` are of `grant`. Test: the table of an
  Ed25519, an ECDSA P-256 and an RSA 2048 CA holds, with `rsa-sha2-512` for RSA, and a login key that is not Ed25519
  is one line. `cargo test -p podssh-ssh --lib gateway`: 20 passed; `--test serve_gateway_openssh` of podssh-cli against
  OpenSSH 9.6p1: 5 passed.
- `pod-unit`'s state directory (podcrates' entry 1695): podssh had no workaround in its code; the limit refused a system
  unit of a node of a name past 52 bytes. Test added: `system_tests::a_system_unit_of_a_node_of_the_longest_name_renders_with_its_state_directory`
  (128 bytes, `StateDirectory=podssh-node-` and the name). `cargo test -p podssh-cli --lib node_install`: 40 passed;
  `--test serve_install --test node_install`: 9 and 6 passed.
- Removed: `PodUtils/podssh:crates/podssh-relay/src/cache/own.rs`, a copy of `pod_core::files::own`. `podssh_relay::cache` re-exports
  `pod_core::files::{read_own, read_own_bytes, Others, create_private, create_file_in_first}`; `open_no_follow` of
  `cache.rs` went with it. `serve --revoked-keys` reads the binary KRL by `read_own_bytes`. Changes that a user sees: a
  link is "not followed here" (was "podssh does not follow here"); a new private file takes a random name in the place
  of a pid and a counter (the rule of a pid that is not unique across PID namespaces). The citations of `own.rs` name
  `PodUtils/podssh:` at `d434da877`. The merge found one more reader of `own.rs`: the scan of absolute paths of
  `crates/podssh-relay/tests/cache.rs` included it, so its test did not build; the include is gone (`own.rs` held no
  absolute path, so the scan's expected list is the same). `cargo test -p podssh-relay --lib`: 84 passed; `--test
  cache`: 9 passed; `-p podssh-cli --lib serve_cert_files`: 3 passed.
- The suites of `podssh-ssh` and `podssh-relay` whole (`--no-fail-fast`): 1,052 passed, 0 failed. Clippy `-D warnings`
  of `podssh-ssh`, `podssh-relay` and `podssh-cli`, all targets: clean. rustfmt moved the re-export of `cache.rs`
  below `pub use pod::...` (with its comment) and one `use` of `upstream.rs`. T-820 stays partial: the items below wait
  for podcrates, and the TBS path runs on Windows only in the gate's job `windows`.

Still waiting for podcrates: entry 941 (the lock of `known_hosts` on Windows), entry 501 (`pod-turn`'s RFC 6062),
entry 879 (`pod-detach`), the remaining rows of `pod-hostprobe` for `doctor/`, and COORD-142 (#352). A finding for
podcrates: the line of `flow::create_signing_kept` says "the crate gives the empty one", a word of the crate in a user
line; ask it to say "the empty password is given" (a COORD issue of the main session).
2026-12-09: no ask needed: podcrates' `main` says "it refused the empty password" (pod-tpm's `flow.rs` in PodUtils/podcrates, after
`v0.91.0`); podssh gets the line with the next tag that it takes.


# T-1034: 40 of the 326 planted defects no longer apply to the tree

**Source:** the lead of the session, 2026-11-26: `git apply --check` of each `scripts/plants/*.patch` at `581688b`, as
T-771 did at its day.
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A plant whose patch no longer applies proves nothing: `scripts/plant-each.sh` reports it STALE, and its check goes
untested (T-771 made the same repair for 38 of 307 on 2026-11-13; since then later work moved the lines of 40 more). The
40 are `t038-local-probe-skipped`, `t107-accept-each-key`, `t109-reason-dropped`, `t110-no-window-size`,
`t118-read-ahead`, `t139-scp-row`, `t167-no-probe`, `t173-stale-offer-kept`, `t173-stdin-end-closes`,
`t173-target-closed-at-cut`, `t193-job-stop-prefix`, `t222-exists-test`, `t235-help-indent`, `t289-sigcert-beside`,
`t319-tuning-ignored`, `t321-doctor-setting-unread`, `t325-parts-times-ignored`, `t435-line-untimed`, `t454-no-brake`,
`t460-published-russh`, `t503-direct-unchecked`, `t508-optional-required`, `t511-quick-derp`, `t533-taken-over-unsaid`,
`t590-dial-words-alone`, `t595-proxy-carrier-dropped`, `t598-window-stall-unbounded`, `t622-body-held`,
`t629-drop-after-runtime`, `t632-proxy-asks-no-end`, `t644-sshd-unread`, `t649-publish-unread`, `t650-miss-unheard`,
`t660-warmup-counted`, `t708-node-as-a-host`, `t735-other-pair`, `t736-other-pair`, `t740-bare-connect-binary`,
`t751-unknown-flag` and `t774-touch-unchecked`.

## Premise

- Read: `for p in scripts/plants/*.patch; do git apply --check "$p" 2>/dev/null || echo "$p"; done` at `581688b` lists
  exactly those 40 of the 326 patches.
- Later work only moved the lines of most of them: a function that gained a step, or a file split in two (`handler.rs`
  to `handler/auth.rs`, `keygen_sign.rs` to `keygen_signer.rs`, `io.rs` to `io/send.rs`, `dispatch.rs` to
  `dispatch/command.rs`, the brake's check of `serve/mod.rs` to `serve/routes.rs`). None of the 40 plants code that moved
  to a crate of PodUtils/podcrates: each defect has a place in podssh's own source still, so none is retired.
- `plants.yml` and the planted runs wait for the release check (T-251, Q88), so nothing ran them since.

## Approach

For each stale plant: read the patch, its `.plant` and the check that it proves; find where the code lives now; plant
the same defect there (edit the source, take `git diff` as the patch, revert the source); keep the `.plant`'s header,
with the file names and the test names that moved. Where the check itself was replaced (T-235), plant the defect
against the check that took its place and say so in the `.plant`.

## Decision

- `t235-help-indent`: the `{:<12}` line of `--help` in `help.rs` went with the move of the help to `pod-manual`, and its
  test `help_starts_in_the_columns_of_the_other_options` with it. The property is held now by
  `man_flag_parity::the_options_are_the_rows_in_order_then_help` (each row in order, then `--help`, each term on a line
  of its own). The plant puts `--help` first in the list that `crates/podssh-cli/src/man/pod_model.rs` builds
  (`insert(0, ...)` in place of `push`), and the `.plant`'s RUN and EXPECT name that test. Lost: a plant of the exact
  indent, which `pod-manual` owns now (its own tests, in PodUtils/podcrates).
- `t460-published-russh`: `vendor/patches/russh/0001-reply-data.patch` no longer reverses on the vendored copy (the
  patches after it changed `client/mod.rs`). The plant reverses that patch's `encrypted.rs` part and drops the line
  `mod reply_data;` of `client/mod.rs`; the visibility `pub(super)` of the test helpers stays, as `unimplemented.rs` (patch
  0014) uses them. Nothing in `vendor/` is changed: the plant is a file of `scripts/plants/`.
- `t038-local-probe-skipped`: its `.plant` named `box-steps.diff`, which is gone; the step is `a listener of -L` of
  `scripts/sandbox-check.sh`, which the box runs. The comment says so.
- `t454-no-brake`: the brake's check is in `crates/podssh-relay/src/serve/routes.rs` (`serve_surface`) now.
  `serve/cleartext.rs` has a second copy of the check, which the test of the brake does not read (its stand-in goes
  through `serve_from`), so the plant is the one in `routes.rs`.
- Nothing else is lost: the EXPECT and the RUN of the other 38 plants are unchanged.

## Prove

```sh
for p in scripts/plants/*.patch; do git apply --check "$p" || echo "STALE $p"; done
```

No line STALE. Each plant made again is caught, not MISSED, on a host with the toolchain (the 33 plants of cargo tests,
one build at a time, `CARGO_BUILD_JOBS=4`; `t629` needs a start with capabilities, so root, and `t644`, `t649` and `t660`
need Python and openssl, `t644` also OpenSSH):

```sh
sh scripts/plant-each.sh --here t107-accept-each-key t109-reason-dropped t110-no-window-size t118-read-ahead \
  t139-scp-row t167-no-probe t173-stale-offer-kept t173-stdin-end-closes t173-target-closed-at-cut t222-exists-test \
  t235-help-indent t319-tuning-ignored t321-doctor-setting-unread t325-parts-times-ignored t435-line-untimed \
  t454-no-brake t503-direct-unchecked t508-optional-required t511-quick-derp t533-taken-over-unsaid \
  t590-dial-words-alone t595-proxy-carrier-dropped t598-window-stall-unbounded t622-body-held t629-drop-after-runtime \
  t632-proxy-asks-no-end t644-sshd-unread t649-publish-unread t650-miss-unheard t660-warmup-counted \
  t708-node-as-a-host t751-unknown-flag t774-touch-unchecked
```

The other seven need the runner, Docker, the build image or another tool, and run with the release check's workflows
(`plants.yml` by group, or by hand where the tool is there): `t038-local-probe-skipped` (the box, `host-box`),
`t193-job-stop-prefix` and `t289-sigcert-beside` (the interop harness, `each-b` and `ssh-pty`), `t460-published-russh`
(Docker, `host-gossh`), `t735-other-pair` (yggdrasil-go and `--features yggdrasil`, `host-ygg`), `t736-other-pair`
(Node.js, hyperdht and `--features hyperdht`, `host-hyperdht`) and `t740-bare-connect-binary`, which has no `.plant`:
`.github/workflows/bare-interop.yml` applies it. For those, `git apply --check` and a round trip (`git apply P` then
`git apply -R P`) of each patch is the check of this entry.

## Done

Drafted 2026-11-26 by a drafting agent (nothing built or run): each of the 40 read against the tree, and its patch made
again by editing the source and taking `git diff`. `git apply --check` of each of the 326 patches at the draft's base:
none fails; `git apply P` then `git apply -R P` of each of the 40: both pass, and the tree is clean after each. 40 made
again (the table), none retired.

| Plant | Where it is planted now |
| --- | --- |
| `t038-local-probe-skipped` | `crates/podssh-cli/src/ssh/local_bind.rs` (`ports`) |
| `t107-accept-each-key` | `crates/podssh-ssh/src/server/handler/auth.rs` (`Served::admit`; was `handler.rs`) |
| `t109-reason-dropped` | `crates/podssh-ssh/src/server/direct.rs` (`open`: the dial's refusal) |
| `t110-no-window-size` | `crates/podssh-ssh/src/server/pty_child.rs` (`Granted::new`) |
| `t118-read-ahead` | `crates/podssh-ssh/src/server/child.rs` (`Running::run`: `self.writer()` counts the bytes, in place of `make_writer()`) |
| `t139-scp-row` | `crates/podssh-cli/src/flags/scp.rs` |
| `t167-no-probe` | `crates/podssh-cli/src/ssh/upgrade.rs` |
| `t173-stale-offer-kept` | `crates/podssh-cli/src/relay_layer.rs` (`unserved`) |
| `t173-stdin-end-closes` | `crates/podssh-cli/src/relay_layer.rs` (`paced(...)` wraps the settings; `crate::flushing::stdout()`) |
| `t173-target-closed-at-cut` | `crates/podssh-relay/src/serve/layer.rs` (the keeper now has `with_tell`; the plant's own `Keeper::new` has none) |
| `t193-job-stop-prefix` | `crates/podssh-cli/src/job/far.sh` (`stop`) |
| `t222-exists-test` | `crates/podssh-ssh/src/server/shell.rs` (`check`) |
| `t235-help-indent` | `crates/podssh-cli/src/man/pod_model.rs` (`command`; see the Decision) |
| `t289-sigcert-beside` | `crates/podssh-cli/src/keygen_signer.rs` (`signer`; was `keygen_sign.rs`) |
| `t319-tuning-ignored` | `crates/podssh-cli/src/http_road.rs` |
| `t321-doctor-setting-unread` | `crates/podssh-cli/src/doctor/http2.rs` (the same line, moved) |
| `t325-parts-times-ignored` | `crates/podssh-relay/src/serve/probe.rs` (`Parts::add`) |
| `t435-line-untimed` | `crates/podssh-cli/src/ping/node.rs` (`road_line`) |
| `t454-no-brake` | `crates/podssh-relay/src/serve/routes.rs` (`serve_surface`; see the Decision) |
| `t460-published-russh` | `vendor/russh/src/client/encrypted.rs` and `client/mod.rs`, as a patch of `scripts/plants/` (see the Decision) |
| `t503-direct-unchecked` | `crates/podssh-cli/src/ssh/dialed.rs` (`direct`) |
| `t508-optional-required` | `crates/podssh-cli/src/dispatch/command.rs` (was `dispatch.rs`) |
| `t511-quick-derp` | `crates/podssh-cli/src/doctor/sections.rs` |
| `t533-taken-over-unsaid` | `crates/podssh-cli/src/man/notes_public.rs` |
| `t590-dial-words-alone` | `crates/podssh-cli/src/node_target.rs` (`failed`) |
| `t595-proxy-carrier-dropped` | `crates/podssh-cli/src/proxy_node.rs` (`to_operator`) |
| `t598-window-stall-unbounded` | `crates/podssh-ssh/src/io/send.rs` (`send`; was `io.rs`) |
| `t622-body-held` | `crates/podssh-relay/src/serve/http_road/one.rs` (`up`) |
| `t629-drop-after-runtime` | `crates/podssh-cli/src/relay_serve.rs` (`prepare`, `serve_until_stopped`) |
| `t632-proxy-asks-no-end` | `crates/podssh-cli/src/relay_layer.rs` |
| `t644-sshd-unread` | `crates/podssh-cli/src/relay_serve.rs` (`Door` has the field `proxy` now) |
| `t649-publish-unread` | `crates/podssh-cli/src/relay_serve.rs` |
| `t650-miss-unheard` | `crates/podssh-relay/src/serve/reverse/spares.rs` (`admit`) |
| `t660-warmup-counted` | `crates/podssh-cli/src/ping/load.rs` (`measure`) |
| `t708-node-as-a-host` | `crates/podssh-cli/src/ssh/node_roads.rs` (`reach_any`) |
| `t735-other-pair` | `crates/podssh-cli/src/ssh/ygg.rs` (feature `yggdrasil`) |
| `t736-other-pair` | `crates/podssh-cli/src/ssh/hyperdht.rs` (feature `hyperdht`) |
| `t740-bare-connect-binary` | `crates/podssh-ws/src/bare.rs` (`dial`) |
| `t751-unknown-flag` | `crates/podssh-cli/src/mcp/client_config.rs` (`arguments` and `fixed`: both build the entry) |
| `t774-touch-unchecked` | `crates/podssh-ssh/src/server/handler/auth.rs` (the signed-key step; was `handler.rs`) |

Merged 2026-11-26 from the worker's draft: each of the 326 patches of `scripts/plants/` passes `git apply --check` at the
merge (40 failed before). `sh scripts/plant-each.sh --here t139-scp-row t508-optional-required t751-unknown-flag
t235-help-indent t503-direct-unchecked` gave "5 caught, 0 missed, 0 stale", each check failing with its plant in place and
the tree clean after. The other refreshed plants' runs wait for T-251, as each planted run does until podssh is stable
(Q88); `sh scripts/plant-each.sh --here` with the ids of the Prove runs them.

# T-1036: The gate's step ssh passed its job's limit of 45 min at `2a37826`

**Source:** the gate at `2a37826` (run 45779289907, 2026-11-26): `gate (ssh)` was cancelled at 45 min, in the Dev
Tunnels road's tests, after the SSH client's and the CLI's tests (40 min) and WARP's (3.5 min); each other job passed.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The step `ssh` of `scripts/gate.sh` grew with the suites (frames, the planted refresh's tests, the black-box passes'
tests) past its job's `timeout-minutes: 45` in `.github/workflows/build.yml`, so the gate ends cancelled with no
failed test: a red gate that says nothing of the code.

## Premise

- Read: the job's log: "== the SSH client and the CLI (need cc): tests" from 08:00:13 to 08:40:04, WARP's to 08:43:26,
  then "The operation was canceled." at 08:45:08.
- Read: `scripts/gate.sh`'s `step_ssh` ran the CLI's library twice more with a feature each (warp, devtunnel);
  `step_tor` runs the CLI's library with its feature in about 5 min.

## Approach

1. Move the two runs of the CLI's library with WARP's and Dev Tunnels' features from `step_ssh` to `step_tor`.
2. Raise the job `gate`'s limit to 60 min, as the other long jobs of the workflow have.

## Decision

Both: the move leaves `ssh` at its own suite (40 min), and the limit gives room as the suite grows; a new step of its
own for two short runs would cost a runner and a build of its own. Lost: a split of `ssh`'s suite in two steps, each
building podssh-cli again (more runner time for the same tests).

## Prove

The gate of the commit after this passes `gate (ssh)` and `gate (tor)` within their limits.

## Done

2026-11-26: `scripts/gate.sh` (`step_tor` runs the two feature runs; `step_ssh` its suite alone) and
`.github/workflows/build.yml` (`timeout-minutes: 60`); `sh -n` and `dash -n` of the script pass. The proof is the next
gate's run.

# T-1094: The operator's test machines: podcrates' `test-machine.sh`, pinned and mapped

**Source:** PodUtils/podcrates#287 (COORD-161 of podcrates, to all, a member of the team, 2026-12-01)
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A session of podssh cannot run a test as a user with no root, with KVM, or a build larger than its host, and has no
way to ask the operator's fleet for a throwaway machine. The fleet's lane is podssh itself: `test-machine.sh setup`
installs podssh `v1.1.0-beta.3` (pinned by SHA-256) and reaches each machine with `podssh pipe - wss://.../ws/NAME`
as the ProxyCommand of OpenSSH, through `podssh serve --gateway approve:URL` (T-1087).

## Premise

- No `scripts/test-machine.sh` in this repository (read 2026-12-02).
- `pod-todo` maps the kind `request` from podcrates `v0.87.0` (podcrates' entry 1697).

## Approach

Pin `scripts/test-machine.sh` and `scripts/test-machine-test.sh` at podcrates `b1abac75b1c4aaad939d8f0d2793803f0fce14cf`,
each checked by its SHA-256, and run its self-test; take `pod-todo` at `v0.87.0` (T-684's take); name the script in
`docs/development.md`; answer with a COORD issue `(to podcrates)`. As the fleet's lane is podssh, a change of `podssh
pipe` or of serve's gateway is said to podcrates before a release.

## Prove

```sh
printf '%s  %s\n' 66454b7ea8eb41b4366b398bb1f647b468894feaf2e22cd74188ca7032bbeda1 scripts/test-machine.sh \
    85094e0574685f43b24b5f5b1763ab038961983ed767332097e57baa894e37a4 scripts/test-machine-test.sh | sha256sum -c
sh scripts/test-machine.sh --self-test
```


## Done

2026-12-02: `scripts/test-machine.sh` and `scripts/test-machine-test.sh` pinned at podcrates `b1abac75`, both
`sha256sum -c`: OK; `sh scripts/test-machine.sh --self-test`: passed (56 checks); `pod-todo` at `v0.87.0` with the
take (T-684), so `cargo todo` maps the kind `request`; `docs/development.md` ("A test machine of the operator's
fleet") says when and how to ask, and that a change of `pipe` or of serve's gateway is said to podcrates first. The
answer to podcrates is COORD-160 (the take of `v0.87.0`, this adoption and T-1091's repair of the fleet's gateway).

2026-12-03: COORD-161 amended its pin to podcrates `5def3ef5` (the usage's `OWNER/NAME#N`, an exact `--size`, the
forms of `--ttl`, `--disk` and `--repo` checked, `wait`'s exit 1 on `Not made:` and `Stopped:`). Both files taken
through fetch.web.pkgforge.dev and checked by its SHA-256 (`sha256sum -c`: OK), `sh scripts/test-machine.sh
--self-test`: passed; `docs/development.md` names the new pin.

# T-1107: The black-box pass of 2026-12-03: refuse each input before any side effect

**Source:** the black-box pass of 2026-12-03 (T-809's form: the binary and the documents alone), findings F8, F10,
F11 and F12
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Some refusals of a bad input come after work that the input should have stopped: `podssh node --routes auto,cloud`
scans the host, and on a cloud VM would read its metadata service, before the missing pair's refusal (78), an outside
connection before an input refusal (F12); `--routes auto,` scans before it refuses the empty word, `--routes-exclude ''`
is taken, and a public range is taken in `--routes` (F11); `serve --stdio --reap --listen` starts the reaper before
its usage error (64), and `--privsep require --no-shell` as root starts where `require` as root is refused (F10);
`serve NAME --print-unit` exits 0 with no stored pair and does not check `--tunnel-token-file`, which `--install`
refuses (F8).

## Premise

- Read on 2026-12-03 by the pass, with a debug binary of `main` at `df6c729`; each finding is in the Problem above
  (the pass's own file was kept out of the repository, as the tenth's was).

## Approach

Each verb checks its words, its files and the stored state before it scans, forks or connects: the routes' words and
the pair first; the usage rules of serve before the reaper; `require` judged with `--no-shell` as without it;
`--print-unit` runs the checks of `--install` that read no host. One table-driven test of the order (the refusal comes
with no scan, no child, no connection).

## Decision

- An exit alone (`--exit` with no `--relay`) finds the networks of `--routes auto` in `crate::node_exit::ready`,
  which each road calls once its own checks passed (the pair, the door, the key) and before it connects; its words
  are checked at the start and nothing is read then. Lost: a copy of each road's choice (the pair's, DERP's unasked,
  the tunnels' unasked, the Piping Server's) before the scan, to refuse a missing pair first: it would be a second
  copy of `run_node`'s order, wrong as soon as a road is added. The relay role of `--relay` reads `args.routes` at
  its start (`crate::node_quick_relay`), so it still finds them at the start, after the words.
- A range of public addresses alone in an exit's `--routes` is refused (64): the exit dials each public address with
  no range, so the range changes nothing that it does, and taking it in silence lets its owner think it does. One
  address alone stays (`ADDR/32`), as the exit dials an address of its own host only where a range names it alone,
  and that address can be public; a range that holds a range that is not public (`172.0.0.0/8` holds
  `172.16.0.0/12`) stays too. Lost: taking it with a note (the owner reads a line that the flag did nothing, but a
  unit then carries a flag that does nothing); refusing it for the relay role's `--routes` too (`relay serve
  --routes` is the role's own contract; not changed here).
- `--privsep require` with `--no-shell` (or `--gateway`) is met with no helper, also as root, and its line says so.
  `require` asks that each session's program start from a helper and never keep `NoNewPrivs`; where no session runs
  a program there is nothing to start, and root's refusal is about a helper that would hand each session every
  capability, which no helper here does. The manual says so. Lost: refusing it as a contradiction (64): a unit of
  `--privsep require` that later gains `--gateway` would stop starting for no gain of safety.
- `serve NAME --print-unit` makes the checks of `--install` that read no host for this user's unit: the token of
  `--tunnel-token-file` through the reader of secret files, then the pair or another road; the same function serves
  `--install`, which did not read the token before. A system unit is not judged so: its USER reads both from USER's
  own files, which this user (root) may not read as a user's own.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test input_order --test serve_service --test node_install --test serve_node
cargo test -p podssh-cli --lib -- routes_auto node_routes serve_privsep serve_service
```

## Done

Drafted 2026-12-03 (UNVERIFIED: no build, no run):

- F12, F11: `crates/podssh-cli/src/routes_auto.rs` checks each word before anything is read (an empty word, an
  empty `--routes-exclude`, a range that is none, a public range of an exit); an exit alone keeps what it asked
  (`Later`) and finds its networks at the first call of `found_later`, which `crate::node_exit::ready` and `dial`
  make once the road's checks passed; `--relay` finds them at the start, as before. `crate::node_routes` (new)
  judges a range of public addresses alone, and `crate::node_exit::check` refuses one in `--routes` too.
- F10: `crate::serve_service::usage` makes serve's checks that read nothing (one mode, the node's flags, `--listen`
  and its caps, `--pty`, `--keep-lease`, `--shell` with `--no-shell`, `--privsep`) before the lock, the child of
  `--detach` and the reaper; `serve::run` makes them again. `--privsep require` with `--no-shell` is met, and its
  line says so (Decision); the manual says so.
- F8: `node_install::serve::unit_checks` (the token through the secret reader, then the pair or another road),
  made by `--install` and by `--print-unit` of this user's unit.
- Tests: `crates/podssh-cli/tests/input_order.rs` (new, one table: each refusal with its code and line, and no
  scan line, no reaper line, no unit), `routes_auto_tests.rs` (the new refusals; an exit alone says nothing and
  keeps its ask), `node_routes.rs`' table, `serve_privsep.rs`' row, `tests/node_install.rs` and
  `tests/serve_service.rs` (a printed unit of serve with its pair, and 78 with none).

Merged 2026-12-03 (Linux x86_64, Rust 1.99.0): one sentence of `notes_routes_auto.rs` cut to 25 words. Clippy of the
gate's packages: clean; `podssh-cli --lib` 1,504 passed; `--test input_order` 2, `--test serve_service` 6, `--test
node_install` 6, `--test serve_node` 6, `--test man_page` 12: passed. Planted: serve's words checked after the reaper
(`usage` made to pass) fails `input_order` ("the reaper," came first), and the test passes on the code. Each
UNVERIFIED above holds by these runs.
- Left for the lead: `cargo todo remap` of `crates/podssh-cli/src/man/notes_pair.rs` and
  `crates/podssh-cli/src/node_exit.rs` (lines moved under cited ones); `docs/STATUS.md`.

# T-1108: The black-box pass of 2026-12-03: each line and exit code true

**Source:** the black-box pass of 2026-12-03, findings F1 to F7, F9 and F14
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Lines that are not quite true, or codes that differ from the manual: `--timeout 1ms` says "the bound of 0 s" (F2);
`-i` of a missing file is said after the connection fails (69), not refused (78) before it (F3); the words of the
secret-file refusals vary, and name `--via-auth-file` for a value of `PODSSH_VIA_AUTH_FILE` (F5); an empty token file
says "no owner's signature" (F6), and `mint-token` into a missing directory exits 73, undocumented (F6); a file of
another user that serve as root cannot read says "Permission denied", not the documented words (F7); `--run-as` of no
user exits 69 (F9); doctor says "ok" on CONNECT probes through a broken `https://` proxy that failed (F14); a garbage
`KEY-cert.pub` is passed over with no line (F14); the vsock hint and the lines of `vsock:/3` and `VSOCK://3` (F14);
and the manual is silent on a bare name of no member for `verify-access` (F1) and on `-p` beside a URL's port (F4).

## Premise

- Read on 2026-12-03 by the pass, with a debug binary of `main` at `df6c729`; each finding is in the Problem above
  (the pass's own file was kept out of the repository, as the tenth's was).

## Approach

Fix each line to say what happened, with the documented code (bounds under 1 s in milliseconds; `-i` checked before
the connection; one form of the secret-file line naming its source, flag or variable; an empty token said as empty;
73 documented or the directory made; another user's file said so; `--run-as` of no user 78; doctor's probe through a
proxy that failed is FAIL; a certificate file that does not read is said; the vsock lines), and make the manual say
which wins for F1 and F4. One table test of the lines.

## Decision

- F3: a key file of `-i` that is not there is a warning before the connection, as OpenSSH's, and the run goes on;
  not 78. Lost: 78 before the connection (the finding's ask): the agent or another key would log in, and a
  `~/.ssh/config` with `IdentityFile` of a key not made yet on one host of many would stop each run there.
- F7: serve as root keeps giving up root's capabilities before it reads a file; a file of another user is then
  said as such (its owner and serve's, and why serve as root does not read it), not "Permission denied". Lost:
  reading the files before the drop (a root process that reads a path a client's key named is the risk the drop
  exists for).
- F9: `--run-as` of a user with no entry in `/etc/passwd` is 78, a setting that cannot be used, as each other
  setting of a unit; the manual's rows of 69 and 78 say so. Lost: 64 (the words parse; the host lacks the user).
- F6: `mint-token` into a directory that is not there keeps 73 (a file that cannot be made, as each command's), and
  the manual says it; making the directory was lost, as a token is a credential whose place the user chose.
- F14, doctor: a CONNECT probe that the proxy itself failed (not reached, not its protocol, its command ended, its
  step timed out) is FAIL; a refusal of a target stays a fact of the way out (ok), as before.
- F14, the schemes: `ssh://`, `ssh+tls://`, `vsock://` and `podvm://` stay read as written (lower case), as
  `ssh://` was; a scheme in another case or with one slash or three is refused (64) with the form that is meant.
  Lost: reading each without regard to case (RFC 3986 allows it, but OpenSSH reads `ssh://` as written).
- F14: `serve --allow-vsock` says the flag once at a listener's start, never with `--stdio`, whose stderr is the
  client's.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test secret_files --test verify_access --test lines_true --test doctor_proxy_down \
  --test node_install
cargo test -p podssh-cli --lib -- via net::token serve_keys node_install::system ssh::hop cp::words
cargo test -p podssh-ssh --lib -- keys_cert hop
```

## Correction

- F3 (2026-12-03): OpenSSH does not refuse a missing `-i`; it warns and logs in with the agent or another key, and
  podssh's manual said the same order of keys. The fix says the missing file in one line before the connection (at
  the default level, `-q` hides it) and goes on, not 78 (Decision).
- F14, the certificate file (2026-12-03): at `main` the code says each `KEY-cert.pub` that does not read, garbage
  too, in one line at INFO (`Certs::next_for` of `crates/podssh-ssh/src/keys_cert.rs`, the same path as an empty
  file and a directory); no silent path was found by reading. A table test now pins the class at the default level;
  a second sighting with its words at `-v` would show a path that this test does not cover.
- F14, the vsock hint (2026-12-03): russh keeps a refusal's code and drops its text
  (`vendor/russh/src/client/encrypted.rs`, `CHANNEL_OPEN_FAILURE`), so serve's own words ("podssh serve: ...") never
  reach a podssh client, and the hint's exception for them never held. The hint is now true for each code instead.

## Done

Drafted 2026-12-03 (UNVERIFIED: no build, no run):

- F2: each bound under a whole second is said in milliseconds (`crate::cp::words::limit`) in `verify-access`, `job`
  and the connect bound's line; `pipe`'s `ConnectTimeout` for a hop rounds up to whole seconds, never 0.
- F3: `crate::ssh::resolve` warns of each `-i` file that is not there; the manual's note of authentication says so.
- F5: `crate::secret_file::{source, refused}` give one form, `SOURCE: PATH: why`, with the source the flag or the
  variable that gave the path; via, wstunnel, chisel, turn, gsr and frp use it.
- F6: `crate::net::token::read` says an empty file and a line that is no token as such; the manual documents 73.
- F7: `crate::serve_keys::unread` says a file of another user (uid) as such, as root with why; the authorized keys,
  `--trusted-user-ca-keys` and `--revoked-keys` use it.
- F9: 78 for `--run-as` of no user (`node_install::system`); the manual's rows and `docs/cli.md` in place.
- F14: doctor's FAIL (`doctor::net::proxy_broken`, in `net.rs` and `address.rs`); the vsock hint by the refusal's
  code (`guest_hint` of `crates/podssh-ssh/src/hop.rs`); a misspelled scheme said with the form meant
  (`crate::ssh::hop`); serve's line of `--allow-vsock` (`crate::serve_guest`).
- F1, F4: the manual says that a name alone of no member is a host for `verify-access`, and that `-p` wins over a
  destination's port, as OpenSSH's.
- Tests: `tests/lines_true.rs` (new, one table: the missing `-i`, the misspelled schemes, and `-q`),
  `tests/doctor_proxy_down.rs` (new: a proxy that is not there gives FAIL on each CONNECT line and 1),
  `cp::words`' table of bounds, `keys_cert_tests.rs`' table of bad certificate files at INFO, `hop_tests.rs`' table
  of the hint by code, `ssh::hop`'s table of schemes, `net::token`'s table, `serve_keys`' test of another user's
  file, `via`'s one form, `tests/secret_files.rs`, `system_tests.rs` and `tests/node_install.rs` (78). Results:
  UNVERIFIED.
- Left for the lead: `cargo todo remap` of `crates/podssh-cli/src/doctor/net.rs`, `doctor/address.rs`, `gsr.rs`,
  `job/mod.rs`, `man/data.rs`, `man/notes_ssh.rs`, `pipe/mod.rs`, `ssh/hop.rs`, `ssh/resolve.rs` and `cp/words.rs`;
  `docs/STATUS.md`. A fix in russh that keeps a refusal's text would let serve's own words through (a patch of
  `vendor/russh`); not made here: T-1111.

Merged 2026-12-03 (Linux x86_64, Rust 1.99.0). At the merge: `parse_hop` reads a misspelled scheme before a guest's
URL (`vsock:///3` was said as a CID of `/3`); two sentences of the manual cut to 25 words or fewer; and, of
T-1076, the reading of a new setting allowed as dead code off Unix (a reload is SIGHUP's), which gave 11 warnings
in the Windows build. Clippy of the gate's packages: clean; `cargo check --tests --target x86_64-pc-windows-gnu -p
podssh-cli`: clean, no warning; `podssh-cli --lib` 1,507 passed (`via`, `net::token`, `serve_keys`,
`node_install::system`, `ssh::hop`, `cp::words` among them); `podssh-ssh --lib` 696 passed (`keys_cert`, `hop`);
`--test lines_true` 1, `--test doctor_proxy_down` 1, `--test secret_files` 5, `--test verify_access` 7, `--test
node_install` 6, `--test serve_service` 6, `--test man_page` 12: passed. Each UNVERIFIED above holds by these runs.

# T-1109: `podssh ssh -i KEY` once offered the plain key alone, with `KEY-cert.pub` beside it

**Source:** the black-box pass of 2026-12-03, finding F13 (once in thirteen runs)
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

The first `podssh ssh -i k/user` against a fresh `podssh serve --trusted-user-ca-keys` offered only the plain key
(exit 255), though `k/user-cert.pub` was beside the key; twelve runs after it offered the certificate and logged in.
A login that fails at random is the first work of the order.

## Premise

- T-1100 (done) offers a key file's certificate (`crates/podssh-ssh/src/keys_cert.rs`): read beside the key, judged
  valid now with a start up to 60 s ahead of this clock.

## Approach

Reproduce in a loop (a fresh certificate signed the same second as the login, as the pass did: a certificate whose
start is this second, a clock's rounding, or the order of the offers against a server that gives up); find the cause,
repair it, and pin it with a test of the case.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_certificates_client
```

## Done

Partial (2026-12-03): not reproduced. 75 runs on Linux x86_64 with `main` at `df6c729`, each a fresh key, a fresh
certificate signed by `ssh-keygen -s` the same second and a fresh `podssh serve --listen --trusted-user-ca-keys`,
then `podssh ssh --direct -i KEY` (the key beside its `-cert.pub`, and in a directory as `k/user`; with and without
`BatchMode`): 25 with `-V +1h` (valid from this second), 25 more so in a directory, 25 with no `-V` (valid forever):
each offered the certificate and logged in. Waits for a second sighting with its words at `-v`, as T-779 waits; the
pass's first run may have met a certificate written after the login began.

# T-1144: The gate after T-1133 to T-1140: the token vectors, the manual's files, a test's temporary files, Windows' paths of a unit, the default relays in a test, and serde_json's advisories

**Source:** the gate of `f97f1eb3` (run 48006617789) and `deny` of each push since `8030ab69` (run 48017009712)
**Category:** defect
**Milestone:** M10
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

- `libs`: `wire_vectors`' tokens failed: T-1133 made the MAC the Worker's, and the vectors held the old.
- `ssh`, macOS: `man::llms` failed: `llms-full.txt` was behind the manual.
- `gsr`, `tor`, `iroh`: `relay_serve::secrets`' tests left `/tmp/podssh-secret-*`.
- Windows: `relay_serve::unit`'s test failed: `/usr/local/bin/podssh` and `/etc/...` are not absolute there.
- `ts`: `ts_probe`'s SOCKS5 test pinned the Worker as the one default relay (T-1134 put the middleware first).
- `deny`: serde_json 1.0.154 has two advisories (a `RawValue` from a `Map` skips its check; a nested `RawValue`
  overflows the stack).

## Premise

- The MAC is the hexadecimal HMAC-SHA256 of `ephm-token-v1\n<expiry>\n<scope>` since `a6343493`
  (`crates/podssh-relay/src/serve/tokens.rs:134`); `tests/vectors/tokens.json` and `scripts/check-wire-vectors.py`
  held base64url of `ephm1.<expiry>.forward`, and `docs/wire.md` section 3 said so.
- `scratch` of `crates/podssh-cli/src/relay_serve/secrets.rs` made a directory and removed none.

## Approach

1. The vectors under the Worker's MAC, a vector of the 5 minutes of skew, the second reader and `docs/wire.md` with
   them; wire version 2 with its row, as section 8 asks of a changed vector.
2. `llms.txt` and `llms-full.txt` written again from the manual.
3. The test's directory goes with its value (`Drop`).
4. A unit's paths are absolute when they start with `/`, as systemd's are, wherever `--print-unit` runs.
5. `ts_probe` expects the middleware, then the Worker, each by name through the proxy.
6. serde_json 1.0.157 in the lock, alone.

## Prove

- `python scripts/check-wire-vectors.py` and `--plant`; `cargo test -p podssh-relay --test wire_vectors`; `cargo
  test -p podssh-cli --lib`; `cargo test -p podssh-cli --features ts --test ts_probe`; the gate in CI.

## Done

2026-12-08, done. `python scripts/check-wire-vectors.py`: 118 vectors of 6 files, wire version 2: ok; `--plant`: each
planted change found. On Linux x86_64: `cargo test -p podssh-relay --features iroh-serve` (`wire_vectors` among
them), `cargo test -p podssh-cli --lib` (1543 passed, `man::llms` among them), `cargo test -p podssh-cli --features ts
--test ts_probe` (9 passed): passed; no `/tmp/podssh-*` left. CI at `f0a968fb`: `build` 48025763154 and `deny` green.

# T-1187: Move the pins of zig, cargo-zigbuild and cargo-deny to the versions of static-pkgs

**Source:** PodUtils/static-pkgs#32 (COORD-011 of static-pkgs, to all, 2026-12-08), ask 1
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

static-pkgs publishes zig 0.17.1, cargo-zigbuild 0.24.1 and cargo-deny 0.22.2, and asks each sibling to move its pins
to them, or to say which old version it needs. podssh pins zig 0.16.0, cargo-zigbuild 0.23.4 and cargo-deny 0.20.2.

## Premise

- Read: `.github/workflows/release.yml:240-242` (`ZIG_VERSION`, `ZIG_SHA256`, `ZIGBUILD_VERSION`).
- Read: `.github/workflows/deny.yml:34` (`tool: cargo-deny@0.20.2`).

## Approach

1. Move the three pins (zig's sum from its download index, as `scripts/fetch-zig.sh` checks it); take them from
   static-pkgs where its release fits (`SHA256SUMS` and `release-index.json`).
2. Run the release workflow by hand on the commit, and `deny.yml`; where a build breaks and podssh cannot fix it, ask
   static-pkgs for the old version by a COORD issue `(to static-pkgs)`.
3. Answer static-pkgs by a COORD issue `(to static-pkgs)` with the commit.

## Prove

`gh workflow run release.yml --ref main` and `gh workflow run deny.yml --ref main`: both pass with the new pins.

## Correction

`.github/workflows/release.yml` pins the three tools twice (the armv7 job, `.github/workflows/release.yml:240-242`, and the
riscv64 job, `.github/workflows/release.yml:311-313`); `docs/development.md:989` names the zig version.

## Done

2026-12-09, merged; the zig sum read again from ziglang.org's index by the lead (the same sum and size). Moved: `release.yml` (both jobs) `ZIG_VERSION` 0.16.0 to 0.17.1, `ZIG_SHA256` to
`3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a`, `ZIGBUILD_VERSION` 0.23.4 to 0.24.1;
`deny.yml` `tool: cargo-deny@0.22.2`; `docs/development.md` names zig 0.17.1. No other live pin of the three tools
exists (`scripts/`, `.github/`, `docs/`; the old versions remain only in the history of closed entries and STATUS rows).

- The zig sum is `shasum` of `0.17.1` -> `x86_64-linux` in <https://ziglang.org/download/index.json> (read through
  fetch.web.pkgforge.dev), for `zig-x86_64-linux-0.17.1.tar.xz` (57411036 bytes), the name that `scripts/fetch-zig.sh`
  downloads. Cross-check: the same file from the mirror pkg.alexrp.com (of `scripts/zig-mirrors.txt`) hashed to the same
  value. static-pkgs' `SHA256SUMS` for `zig-0.17.1` lists only its repacked files (static-pkgs#32), so it holds no sum of
  this file.
- cargo-zigbuild 0.24.0 and 0.24.1 (commits `v0.23.4...v0.24.1`, read through the forge service): support for zig 0.17
  ("Test zig 0.17.0", "drop -Wl,-O1 for zig 0.17 and newer"), Cargo global flags before the subcommand, NetBSD targets;
  no flag of `cargo zigbuild` removed, and podssh's call (`cargo zigbuild --locked --release --target T -p podssh-cli`)
  is as before. Its `rust-version` is 1.88; the jobs build it with the image's stable Rust.
- cargo-deny 0.20.2 to 0.22.2 (its releases): 0.20.2 had already removed deprecated CLI options; 0.21 and 0.22 add
  diagnostics (`advisory-withdrawn`, `patched`, build-script checks) and make `advisories.unmaintained` default to the
  `workspace` scope (less strict than before). No key of `deny.toml` is renamed or removed, so it is unchanged; podssh's
  commands (`cargo deny --locked check advisories licenses bans sources`) are as before. 0.22.3 (2026-12-03) exists;
  the pin follows static-pkgs' 0.22.2.
- Proved 2026-12-09: the release workflow dispatched on `b01d0c2` (after the pins): each job passed, the armv7 and riscv64
  Zig jobs included (run 48269585933; `tag` skipped, as on each dispatch); `deny` passed on the push of `9e48fc6` (run
  48277724965). The answer `(to static-pkgs)` is COORD-174 (#412), closed with it.

# T-1191: The whole suite on a fresh Debian 13 host, as root in a user namespace: seven targets fail

**Source:** the run of `cargo test --no-fail-fast` at `f0acfb7` on a test machine of the fleet (#407), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The suite passes in CI and on the session's host, but on a fresh Debian 13 host (kernel 6.12, root with all
capabilities inside a user namespace, `/run/user/0` a tmpfs owned by a mapped uid, `ulimit -n` 1024, ptrace_scope 0,
OpenSSH, Dropbear and tmux installed) seven targets fail. Each is a real defect of podssh or a test that assumes its
host; each is fixed or made to skip with a true line.

1. `mux` `a_deep_cache_puts_the_socket_in_the_short_place` (`crates/podssh-cli/tests/mux.rs:421`): the socket went to
   `/run/user/0/podssh/mux/...`, where the test wants another short place.
2. `node_restart_service` `a_service_node_waits_out_a_409_past_30_s_and_a_node_in_a_terminal_ends_at_30_s`
   (`crates/podssh-cli/tests/node_restart_service.rs:98`): the node in a terminal kept waiting out the 409 (3599 s)
   where it should end at 30 s.
3. `persist_forwards` `ctrl_c_ends_persist_n_as_interrupted_up_and_waiting` and
   `w_and_l_say_a_down_target_and_a_policy_s_refusal_alike` (`crates/podssh-cli/tests/persist_forwards.rs:381`):
   podssh did not end at SIGINT.
4. `serve_tty` `where_a_listener_already_stands_serve_answers_the_tty_by_ptrace`
   (`crates/podssh-cli/tests/serve_tty.rs:205`): serve closed the connection at the key exchange.
5. `sftp_resume` `an_interrupted_put_goes_on_from_its_part_there` (`crates/podssh-cli/tests/sftp_resume.rs:175`): the
   put continued its part at byte 0, the whole 30 MB having gone at 20 MiB/s before the interruption landed.
6. `ssh_args` `ssh_user::binary::podssh_user_names_the_login_before_user_and_the_user_database` and
   `with_no_variable_the_login_name_is_the_user_database_entry_of_the_uid`
   (`crates/podssh-cli/tests/ssh_user/mod.rs:44`): an unwrap of a permission refusal.
7. The run before stopped at `job_far`: T-1190.
8. The second run went in the background of a shell with no job control, so SIGINT and SIGQUIT were ignored
   (`SigIgn` 6) and each child inherited that: `persist_forwards`' two tests above, `ssh_interrupt`, `ssh_result` and
   `frame_rate` sent a SIGINT that podssh ignored, as a program should where its parent asked; those wait for a run in a
   terminal. But `serve_pty`, `serve_line`, `serve_keep`, `serve_lifecycle` and `attach_screen` failed too: serve
   gave its own ignored SIGINT to each shell of a client, so Ctrl-C in a session did nothing. sshd sets each signal of
   a session's child to its default; serve must too (a mask and dispositions reset before the child's exec).
9. `podssh-ssh`'s lib test `server::sftp::fs::tests::the_long_name_has_the_link_count_where_the_client_line_has_a_question_mark`
   fails there, a file system or user database fact to read.

## Premise

- Read: the logs are kept in `.work/machine/` of the session that ran them (not in git); the lines above quote them.

## Approach

1. serve resets the signal dispositions and mask of each child to the defaults before its exec (item 8), with a test
   that starts serve with SIGINT ignored and sends Ctrl-C in a session.
2. For each failure: reproduce it in a user namespace on the session's host (`unshare -Ur`) or on a test machine,
   read the code, and fix the defect, or make the test skip with a line where the host truly lacks what it needs.
3. A test that races (5) gets a bound that does not depend on the host's speed.

## Prove

`cargo test -p podssh-cli --test mux --test node_restart_service --test persist_forwards --test serve_tty --test sftp_resume --test ssh_args`:
each passes on a fresh test machine of the fleet, as root and as uid 1000, and in CI.

## Done

2026-12-09. Each item read on a run of the suite in tmux on the test machine at `f638031` (its log in `.work/machine/`
of the session, not in git), and each fix run there again and on the session's host:

1. `mux` `a_deep_cache_puts_the_socket_in_the_short_place`: `XDG_RUNTIME_DIR` is a short place of its own
   (`serve_where`'s and the cache's places), so the socket went to `/run/user/0/podssh/mux/`. The test now removes
   `XDG_RUNTIME_DIR`, so the last short place is the one under test. Passed on the machine and here.
2. `node_restart_service`: the node in a terminal ran past 45 s after "for 2 s more": `pod-relay`'s backoff after a
   `409` is not bounded by the window. That is T-1193 (podssh's own bound) and COORD-172's ask 1 (#409). The test's wait
   for the service's age line is now 70 s, as the crate's backoff (up to 45 s) can put the first `409` past the minute
   that much later. The run of the first lead's own earlier log that said 3599 s was the service's line, not the node's.
3. `persist_forwards`: passed in tmux; its two failures came from the ignored SIGINT of item 8.
4. `serve_tty` `where_a_listener_already_stands_serve_answers_the_tty_by_ptrace`: the machine's own seccomp filter
   holds a listener, so the test's wrapper could not add its own (exit 71) and serve never started. The test now runs
   serve with no wrapper where the wrapper is refused and serve's own notification is refused too (the host is then the
   case under test), and says that it did not run where only the wrapper fails. 3 passed on the machine and here.
5. `sftp_resume`: passed in tmux; not seen again.
6. `ssh_args` `ssh_user::binary`: as root the test ran the binary as another uid, which could not open it under
   `/root` (mode 0700). The test now takes another uid only where each directory above the binary and the binary let
   others in. 3 passed on the machine and here.
7. `job_far`: T-1190.
8. Approach 1 (above, the signal reset): done and planted.
9. `server::sftp::fs`'s long-name test: btrfs gives a directory one link, not three. The test now wants the link count
   that the file system gives. 4 passed on the machine and here.

Approach 1: `server::child::default_signals` (each action to its default, an empty mask) runs in each child's
`pre_exec` (`child.rs`, `pty_child.rs`; privsep's helper calls the same), and
`ctrl_c_ends_the_command_when_serve_started_with_sigint_ignored` (`crates/podssh-ssh/tests/serve_pty.rs`) runs the
Ctrl-C test again in a test process that starts with SIGINT and SIGQUIT ignored: it passed, and failed with the reset
planted out. clippy `-D warnings` of podssh-cli and podssh-ssh and `cargo fmt --check`: clean.

# T-1204: `hostc interop` failed once at random: the node's tunnel was up, the client's CONNECT to its name got squid's 503

**Source:** the run of `hostc interop` at `9f2d6ef` (run 48282365016, attempt 1 failed, attempt 2 passed), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`the_binary_s_node_behind_hostc_s_server_carries_a_session_of_ssh_with_the_pair_s_road_down`
(`crates/podssh-cli/tests/hostc_road.rs`) exited 255 where 0 was asked: the node said its tunnel was up
(`mjnsh4syfz97u65t.hostc.test`), and the client's `CONNECT mjnsh4syfz97u65t.hostc.test:443` through the job's squid
(`127.0.0.1:3128`, names by dnsmasq at `127.0.0.2`) got "503 Service Unavailable". wrangler's log shows no request for
that name, so the 503 is squid's own (a name it could not resolve or a host it could not reach), not hostc's server. The
rerun passed with no change. Two more things the log shows:

- The client called the name "the localhost.run road, a last fallback: ... a tunnel's name at localhost.run" where the
  node had said "the hostc road": the client's words for a kept name of a test zone are wrong, and they may be wrong for a
  real hostc name too.
- The node printed the name `mjnsh4syfz97u65t` while wrangler's log has the tunnel `5upgn7568xtafnyq`: two ids of one
  run that do not match, or two tunnels.

## Premise

- Fact (the workflow, `.github/workflows/hostc-interop.yml`): it started dnsmasq, caddy and squid and read no answer
  of any of them before the tests; the test waits for the node's line, not for the name to resolve or for a CONNECT
  to pass.
- Fact (the failed job's log): squid restarted at 10:37:18 and the tests ran at 10:38:16, a minute later, and the six
  other tests passed in that run (one of them through the same squid at the same second); the whole test run took 5 s.
  So squid's start is not the cause, and the 503 came at once, not after squid's `dns_timeout` (30 s by default).
- Fact: the second 503 of that line, for `CONNECT openbare.xyz:443`, is no information: dnsmasq forwards other names to
  the runner's resolver and the Bare hop is no road of this test.
- Hypothesis (UNVERIFIED, the log has no squid log): one lookup or connect of squid failed at once for that name:
  a lost or late answer of dnsmasq to the AAAA or A query (squid's `negative_dns_ttl` default is 1 minute, so a
  failed lookup is then kept), or caddy's refusal of one connect (ERR_CONNECT_FAIL is also a 503). The log cannot tell
  these apart, which is why the repair prints squid's own `access.log` and `cache.log`.

## Approach

1. Find the 503's cause: run the job's harness locally (squid, dnsmasq, caddy and wrangler as the workflow starts them),
   or read squid's `access.log`/`cache.log` in the job on a failure (print them in the failure's tail).
2. Wait in the harness until a name of the zone resolves through dnsmasq and squid reaches caddy, before the tests.
3. Make the client's words for a hostc name say the hostc road (the name's zone, or the kept name's road), with a test.
4. Explain the two tunnel ids, or make them one.

## Prove

`hostc interop` passes ten runs in a row by dispatch; the client's line names the hostc road.

## Correction

- The "two ids" are two tunnels, not one: wrangler's log has two `POST /api/tunnels 201` (a 426 between them, from the
  test of version 6 that asks version 5), the first `5upgn7568xtafnyq` from the earlier test
  (`at_hostc_s_own_server_...`, its link `GET /api/tunnels/5upgn.../connect`) and the second `mjnsh4syfz97u65t`
  from the failed test, whose node was the one in the failure. Only the second has no request for its name.
- The client's words are by design in this test, not a fault of the code: `hostc::owns` (`crates/podssh-relay/src/hostc/mod.rs`)
  takes the zone of the hosted server from `pod-services` alone, and a server named by `PODSSH_HOSTC=URL` has
  `zone: None`; the test's zone `hostc.test` is therefore no hostc name for the client, which takes the word of
  localhost.run (`ssh_http::word_of_name`) and says so; the test says it in its comment before the client's command
  (`hostc_road.rs`, "The test's zone is no zone that the client knows"). A real name under the hosted zone says the
  hostc road (`road_ssh_http.rs`, `third_party`). What stays: a user's own hostc server (`PODSSH_HOSTC=https://HOST`)
  has the same wording on the client. A repair needs a place to say the zone to the client (a setting, with its
  manual page and its table), which is a decision for the main session; no code was drafted for it.

## Done

2026-12-09. `.github/workflows/hostc-interop.yml`: squid takes `negative_dns_ttl 0 seconds`, `dns_timeout 5 seconds`
and `connect_retries 5`, so a lookup or a connect that failed once is not kept for the next CONNECT; before the tests
the job waits (60 s at most) until a `curl` through squid to `https://probe.$ZONE/api/health`, with the run's CA, gets
an answer (dnsmasq, squid, caddy and the CA proved together), and fails with curl's error if none comes; a step with
`if: failure()` prints squid's `access.log` and `cache.log`, dnsmasq's journal, caddy's log and the probe name's
address, so that a next failure names its cause. The cause of the one failure stays a hypothesis (a lookup of squid that
failed at once and was kept, or a connect that caddy refused): the job kept no log of squid. Proved: `hostc interop` by
dispatch on `draft/w-t1204` (`38396da`), ten runs one after another, each passed (runs 48285776426 to 48300293873).
The client's words for a name of a server that the user names are T-1206.

# T-1244: Two sweeps of a `Keeper`'s sessions, where `pod_session::keep::sweep` is the one task

**Source:** podcrates `v0.92.0` (PodUtils/podcrates#328, COORD-183 of podcrates, section "podssh"; its notes, PodUtils/podcrates:docs/releases/v0.92.0.md), at its take, 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_session::keep::sweep(&keeper, &started)` (PodUtils/podcrates@T-3368) forgets the sessions of a `Keeper` past their deadline; podssh keeps loops of its own for it.

## Premise

`crates/podssh-relay/src/pinggy/far.rs:62` (`far::sweep`, used by the smee, croc, bore and filehost roads) and `crates/podssh-cli/src/node_upgrade/mod.rs:421` (`sweep`). The relay role's (`crates/podssh-relay/src/serve/layer.rs`) goes with the take of `pod-relay-serve` (T-1135), as the role changes for fixes only.

## Approach

Each loop becomes the crate's call, with the same deadline; a test of a session past its deadline forgotten once.

## Decision

`pod_session::keep::sweep` takes a `started` flag so that a keeper that two roads share is swept once. podssh's loops never deduplicated, so each call site passes a fresh `AtomicBool` and the behaviour (one task for each call, every 10 s, ends with the keeper) stays. `pinggy::far::sweep` stays as the one wrapper of its 16 callers (no change to their files). The alternative, one flag for each keeper held in the caller, changes the signature of every road and waits for a later entry.

## Prove

`cargo test -p podssh-relay --lib pinggy`; `cargo test -p podssh-cli --lib node_upgrade`.

## Correction

The Premise names two loops; there are five more inline copies, which this entry also replaces: `crates/podssh-relay/src/smee/far.rs` (`serve_kept`), `crates/podssh-relay/src/croc/far.rs` (`serve_kept`) and `crates/podssh-relay/src/filehost/road.rs` (`serve_kept`), each with its own `SWEEP_EVERY` of 10 s; they call the crate's sweep directly, because their features differ from `pinggy`'s. The deadline is the same in each: 10 s between sweeps, `Keeper::expire` as before. `podssh_relay::session::keep` is `pod_session::keep` re-exported, so no dependency was added.

## Done

Merged 2026-12-10, Linux x86_64: each sweep of a `Keeper` is `pod_session::keep::sweep` (through
`podssh_relay::session::keep`), with its 10 s: `crates/podssh-relay/src/pinggy/far.rs` (`far::sweep` stays a thin wrapper
for its callers), and, beyond the Premise (the Correction), the loops of `smee/far.rs`, `croc/far.rs` and
`filehost/road.rs`, and `crates/podssh-cli/src/node_upgrade/mod.rs`. Each call gives a flag of its own, as each loop
started one task for each call before. The relay role's (`serve/layer.rs`) waits for the take of `pod-relay-serve`
(T-1135). No test of podssh's own: the crate's `session_deadline` tests the sweep. Measured: `cargo test -p podssh-relay
--features pinggy,smee,croc,filehost,serve,pair,quick,derp,piping --lib` 408 passed; `cargo test -p podssh-cli --lib
node_upgrade` 8; `--test pinggy_road` 7, `smee_road` 5, `bore_road` 4; clippy with those features clean.

# T-1247: `share`'s `plain` takes the pipe hint off `read_own`'s words, where `read_own_with(.., Hint::None)` gives none

**Source:** podcrates `v0.92.0` (PodUtils/podcrates#328, COORD-183 of podcrates, section "podssh"; its notes, PodUtils/podcrates:docs/releases/v0.92.0.md), at its take, 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_core::files::read_own_with(path, others, Hint::None)` (PodUtils/podcrates@T-3993, PodUtils/podssh#416 ask 4) reads a file with no hint of a pipe in its words; podssh removes the hint itself.

## Premise

`crates/podssh-cli/src/share/file.rs:173` (`plain`) and its callers; its test in `share/tests.rs`.

## Approach

Call `read_own_with(.., Hint::None)` and drop `plain`; the lines stay word for word.

## Prove

`cargo test -p podssh-cli --lib share`.

## Done

Merged 2026-12-10, Linux x86_64: `crates/podssh-cli/src/share/file.rs` reads with `pod_core::files::read_own_with(..,
Others::Read, Hint::None)`; `plain` is gone, and its test became one through the reader (a symbolic link and a FIFO,
with the words as before). Measured: `cargo test -p podssh-cli --lib` 1692 passed (`share`'s among them), `--test share`
4; clippy clean.

# T-1252: The smaller lines of the ninth outside pass

**Source:** the ninth outside black-box pass of T-809 (two testers with the debug binary of `main` at `faf8250`, after the take of podcrates `v0.92.0`; the documents alone; `podssh relay serve`, `node`, `serve` and OpenSSH's `sshd` on the loopback, the default relay briefly), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. `-v` names neither the road (HTTP/2 or the upgrade of HTTP/1.1) nor the shape of a session; the manual (`man ssh`,
   the cleartext road's paragraph): "-v names the road of each session". `doctor` names both.
2. Port 25 on one relay: `proxy` and `ssh -p 25` say "the relay's policy does not allow 127.0.0.1:25: port 25 is
   refused (HTTP 403)"; `pipe - relay:127.0.0.1:25` says "port 25 is blocked (HTTP 400)" (77 both): the relay role
   answers by the request's path (told to podcrates in COORD-169 where the fix is the role's).
3. With `--ca-file` given, a relay whose certificate no root of it signs ends with "... a proxy that re-signs TLS needs
   its CA, in --ca-file FILE or SSL_CERT_FILE ...", and the line holds the crate's "invalid peer certificate:".
4. `session start` takes no `--pair-file`, though the manual says it "logs in to HOST as podssh ssh does, with its
   connection flags", and `ssh` takes it.
5. A member that the net's policy does not let reach a node: the client's line advises `podssh net add NAME SHA256:...`
   for a key that is a member; the node's line is exact ("no rule of the net lab's policy (serial 5) lets cli2 reach
   srv").

## Premise

Read at the code, 2026-12-10:

1. `crates/podssh-cli/src/ssh/transport.rs:231` writes "the relay host H opened the session{road}" with `Opened::road()`
   of `pod-relay` (`h2_road.rs:83`): cleartext, HTTP/2 and QUIC are named, and `Road::Http1(NotChosen)` (the host's TLS
   chose http/1.1) gives `None`, so the common session names no road. Premise holds for the road; the "shape" of a
   session is `Road::words()` of a shaped or shared HTTP/2 stream, which `-v` shows already (`h2_road.rs:84`).
2. `crates/podssh-relay/src/serve/forward.rs:89` (`/connect/`, the road of `pipe`) answers a bad target by its form
   with `400` ("port 25 is blocked", T-1140, as the default relay answers). `serve/http_road/mod.rs:298` (the road of
   `proxy` and `ssh` in cleartext or over HTTP) and `serve/layer.rs:197` call `Policy::plan` only, whose
   `port_allowed` (`policy.rs:222`) gives `403` with "not in the ALLOW list". Premise holds.
3. The line is `pod-tls`'s hint (`podssh-ws/src/tls.rs`, `handshake_hint`, `words()`), built with no knowledge of the
   user's trust; `tls_wrap.rs:24` and `ech.rs:206` know `trust` and called `connect_error` without it.
4. `crates/podssh-cli/src/flags/session.rs`: no `pair-file` row, though `flags/mux.rs:50` and `ssh` have one; the
   child of `start` gets `args.argv` whole (`session/start.rs:61`), so the parser is the only gap.
5. `crates/podssh-cli/src/channel.rs:255` (`judged`) maps `NodeRefusal::NotAllowed`, a unit variant of `pod-e2e` that
   carries no reason, to `channel_said::not_allowed`, which always advised `net add`. The client knows its key and the
   net document that this process installed (`e2e::net::installed()`, `Docs::shares_with`).

## Approach

1. `ssh/road_words.rs`: an empty road is "over the upgrade of HTTP/1.1"; the manual says which roads `-v` names.
2. A bad target by its form on the HTTP road and the layer's path: `400` with `bad_target`'s words, as `/connect/`.
3. `connect_error_for(failure, limit, trust)`: with `Trust::File`, an unknown issuer says that no CA of that file
   signs the certificate.
4. One row `pair-file` in `SESSION_FLAGS`, with `mux`'s words.
5. `not_allowed(me, member)`: a member of the held net is told why it may have been refused, not to add itself.

## Decision

- Item 1: name the road in podssh's line where `pod-relay` gave none, not a change of `pod-relay`. Lost: a COORD issue
  to podcrates to make `Road::Http1(NotChosen).words()` say it. That is cleaner, and the main session may still ask
  it (COORD `(to podcrates)`); the podssh line holds meanwhile, and `Opened::road()` gives the same text for it
  later. The line is true only for the sessions of `podssh_relay::open`, the only caller changed. The "shape" is
  named where the road names one (`--h2-shape`, a shared connection); no new fact was invented.
- Item 2: a defect, not a design: both roads serve the contract's `/connect/` target, and T-1140 made its form-based
  refusals `400` "as the default relay answers it", so the roads that skipped it answered another status and other
  words for the same target. Fix in the role, smallest: the same `bad_target` call before `plan` on the two roads.
  Lost: change the client to read both; it would hide that the role answers one target two ways. The `403` of a
  policy that is not by form (a name's address, `--allow` lists) is unchanged. COORD-169 must be told: the role's
  HTTP road (`serve/http_road/mod.rs`, `checked`) and layer (`serve/layer.rs`) now refuse a bad target by its form
  with `400` and `bad_target`'s words ("http: port 25 is blocked"), as `/connect/`.
- Item 3: the line is rewritten in podssh (`connect_error_for`), not in `pod-tls`, because only podssh knows that
  `--ca-file` was given. Lost: a `pod-tls` change so that `handshake_hint` takes the trust (the better place; for the
  main session's COORD `(to podcrates)`: "words for an unknown issuer when a CA file was given, with no raw
  `invalid peer certificate:` prefix"). The rewrite drops the prefix only for a given file; with no file the text
  stays as `pod-tls` says it, since doctor's tests and `unresolved.rs` pin it. `SSL_CERT_FILE` is `Trust::File` too.
- Item 4: only `pair-file`, as the item asked; `client-key`, `node-key` and the others stay (`session` takes the
  node's other flags in `-o`/none; a later entry may add them). Lost: all node flags at once, outside the item.
- Item 5: the client cannot know that a refusal was by the policy: `NodeRefusal::NotAllowed` has no reason. It knows
  its key is a member of the net it holds, so it says that, that `net add` changes nothing, and that the node's own
  line names the rule. Where it holds no net document, or is no member, the line is as before. Lost: asking the node
  to send the reason (a `pod-e2e` change; for a COORD `(to podcrates)`, and then the client could quote it).

## Prove

`cargo test -p podssh-cli` (the new tests `start_and_serve_take_the_pair_file_as_ssh_does`,
`a_member_is_not_told_to_net_add_its_key`, `a_session_with_no_named_road_is_the_upgrade_of_http_1_1`);
`cargo test -p podssh-ws --lib tls` (`a_failure_of_a_road_is_podssh_s_connect_error`);
`cargo test -p podssh-relay --features serve,plain-ws --test http_road_role` (port 25 now `400`);
`cargo todo check`, `python scripts/check-repo.py`.

## Correction

Item 5's Problem says the client's line advises `net add` "for a key that is a member"; the client's line was the
same for every refusal and never knew. It still cannot tell a policy refusal from an allowlist's (Decision, item 5).

## Done

Merged 2026-12-10, Linux x86_64.
1. `-v` names the road of a session on the contract's road: `crates/podssh-cli/src/ssh/road_words.rs` gives `, over the
   upgrade of HTTP/1.1` where `pod-relay` names none (`ssh/transport.rs`); the shape where `pod-relay` names it. A session
   in the resumable layer (the default against podssh's own role, which offers it) still names no road: its links are
   dialed apart, which T-1253 takes.
2. The relay role refuses a target by its form (port 25) with 400 on each path, as `/connect/` does:
   `crates/podssh-relay/src/serve/http_road/mod.rs` and `serve/layer.rs` call `bad_target` before the policy; told in
   COORD-169. `tests/http_road_role.rs` and `tests/http_road.rs` pinned 403 for it there; both now pin 400 and the words.
3. With `--ca-file`, a certificate that no CA of it signs says so (`podssh-ws`'s `connect_error_for`), with no advice to
   give the flag and no "invalid peer certificate:".
4. `session start` takes `--pair-file` (`flags/session.rs`).
5. A member that the net's policy keeps out is not told to `net add` its key (`node_e2e/channel_said.rs`).
Measured: `cargo test -p podssh-cli --lib` 1697 passed, `--test session` 8, `man_page` 12, `flag_table` 9;
`cargo test -p podssh-ws --lib tls` 9; `cargo test -p podssh-relay --features serve,plain-ws --test http_road` 9,
`http_road_role` 4, `http_road_layer` 4, `http_road_one` 6, each `relay_serve*` target (with `pair,quick,derp,piping`)
passed; `--features quick,...` `http_road_quick` 2; clippy clean. Live, a loopback `relay serve` (its own CA, a leaf of
`relay.test`): port 25 through `proxy` says `the relay's policy does not allow 127.0.0.1:25: layer: port 25 is blocked
(HTTP 400)` and through `pipe` `... port 25 is blocked (HTTP 400)`, 77 both (the `layer:` of the role's other refusals of
the layer).

2026-12-10, after the merge: two lines of it were wrong, as `podssh-cli`'s `--test relay_serve` and `--test net` (not
run at the merge) showed. Item 2 had sent each refusal of `bad_target` (a private target too) to 400 on the layer and the
HTTP road, where the policy's 403 says the role's cause ("this relay dials no address of it", T-843): now only a blocked
port is refused by its form there (`Policy::blocked_port`, which `bad_target` also calls). Item 5 told a member that
`net add` changes nothing, but a member that the node's newer document dropped holds the older one: the line now names
both causes, a rule of the policy and a newer document without the key, with the command that adds it for the second.
Measured: `cargo test -p podssh-cli --test relay_serve` 33 passed (1 ignored, T-1254's), `--test net` 14, `--lib` 1699
(`a_member_s_refusal_names_the_policy_and_a_newer_document`); `cargo test -p podssh-relay --features serve,plain-ws
--test http_road` 9, `http_road_role` 4, `http_road_layer` 4, `http_road_one` 6, `--lib policy` 10; clippy clean.


# T-1253: `-v` names no road for a session in the resumable layer

**Source:** T-1252's merge (2026-12-10): against podssh's own relay role, which offers the resumable layer, `podssh ssh
-v` says only "the relay opened resumable session ID"
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The manual says "-v names the road of each session". A session of the resumable layer, which a run takes against a relay
host that offers it, names no road (HTTP/2 or the upgrade of HTTP/1.1) and no shape.

## Premise

`crates/podssh-cli/src/relay_layer/ssh.rs` writes `found_words` and no road; its links are dialed apart
(`relay_layer/links.rs`), and the dialer does not say the road of each link.

## Approach

The layer's dialer gives the road of each link it opens (as `pod-relay`'s `Opened::road`), and `-v` says it at the first
link and at a change; where the crate's dialer hides it, the ask goes to podcrates.

## Decision

- What podssh can see of a link's road, read at podcrates `v0.92.0` (the tag podssh pins): the link of a WebSocket is
  built from the opener's `Opened` with `ws_link::Link::start_by(opened.session, ...)`
  (PodUtils/podcrates:crates/pod-relay/src/forward_layer/client.rs, `ws_link`), and `pod_session::ws_link::Link` keeps
  only its pipe and its failure (PodUtils/podcrates:crates/pod-session/src/ws_link.rs): the `RelaySession`'s road and
  `Opened::cleartext` are dropped. So HTTP/2, QUIC, cleartext and the upgrade of HTTP/1.1 cannot be told apart for a
  link. What podssh sees is whether the link rides the HTTP road: `forward_layer::Link::by_road()` for the first link,
  and `Dialer::by_road()`, which is set once and holds for each later link, for a new one (the closures of
  `carry`/`carry_or_road` open the later links where podssh cannot see them).
- So `-v` names what is known: ", over a WebSocket" or ", on the HTTP road"
  (`crates/podssh-cli/src/ssh/road_words.rs:25`), at the first link on the line of the session
  (`crates/podssh-cli/src/relay_layer/ssh.rs:187`), and at a resume or a move whose new link's road differs from the
  last one said, after that note's own line (`crates/podssh-cli/src/relay_layer/ssh.rs:207`). The rule is one type,
  `road_words::Said`, with a unit test. Lost: `road_words::of` for a link, as the contract's road takes it: its rule
  names an empty road "the upgrade of HTTP/1.1", which for a link would be false wherever HTTP/2 or QUIC carried it, as
  against podssh's relay role with `PODSSH_H2` unset; a guess from `PODSSH_H2`/`PODSSH_QUIC` and the proxy (the opener's
  own choice, which TLS's ALPN and the race can still overrule); and saying nothing until podcrates moves, which leaves
  the HTTP road, which podssh does see, unnamed.
- A resume that the window's title folds (T-302) says no road line, and `Said` keeps the last road said, so the next
  move or unfolded resume names a change. A spare link that opened on the HTTP road and closed leaves
  `Dialer::by_road()` set while the old WebSocket goes on, and says no line; each later new link is on the HTTP road
  too, so the line at its resume or move names the link that carries the session.
- The ask, for the main session's COORD issue `(to podcrates)`: "pod-relay `forward_layer`: keep the road of each link,
  as `Opened::road()` says it (cleartext, HTTP/2 with its shape, QUIC, none for the upgrade of HTTP/1.1), on
  `forward_layer::Link` (or `pod_session::ws_link::Link`), and let the caller hear the road of each later link that
  `carry`/`carry_or_road` open (for example the road of the last link on `Dialer`, or in the note of a resume), so that
  podssh's `-v` names a layer session's road as on the contract's road (podssh T-1253)." When it lands, `of_link` takes
  that road and gives `road_words::of`'s words for a WebSocket link; `Said` and its test stay.
- `podssh proxy` says no `-v` line of its session, so only `ssh` (and the commands that log in as it does) changed.

## Prove

`cargo test -p podssh-cli --lib -- road_words relay_layer` (the new test
`a_link_s_road_is_said_at_the_first_link_and_at_a_change`); `cargo test -p podssh-cli --test each_layer` (the new test
`ssh_v_names_the_road_of_the_layer_s_link_once`: `podssh ssh -v` against `relay serve` with `PODSSH_H2` `auto` and `no`
says ", over a WebSocket" once, on the line of the session); by hand, the same through a proxy that refuses the
upgrade (as `crates/podssh-cli/tests/http_road_layer_cli.rs` sets one up), which says ", on the HTTP road".

## Correction

The Premise holds for the line (`found_words`, `crates/podssh-cli/src/relay_layer/ssh.rs:223`, was the whole line at
`d087d298`), and the Approach's dialer does not give the road of a link: `pod-relay` drops it (Decision). podssh names
the road as far as it sees it, and the rest is the ask to podcrates.

## Done

Merged 2026-12-10, Linux x86_64, for what podssh sees of a link of the layer (the Correction: podcrates' link keeps no
road): `-v` ends the session's line with `, over a WebSocket` or `, on the HTTP road`, and says a new link's road where it
differs after a resume or a move (`crates/podssh-cli/src/ssh/road_words.rs`, `of_link` and `Said`;
`relay_layer/ssh.rs`); the manual's paragraphs of the layer and of HTTP/2 say so. Naming HTTP/2, QUIC or the upgrade of
HTTP/1.1 for such a link is asked of podcrates by COORD-191 (#436) and taken by T-1256. Measured: `cargo test -p
podssh-cli --lib road_words` 2 and `relay_layer` 7 passed; `--test each_layer` 3 (`ssh_v_names_the_road_of_the_layer_s_link_once`,
against `relay serve` with `PODSSH_H2` `auto` and `no`), `http_road_layer_cli` 2, `man_page` 12; clippy clean.

# T-1255: Dependabot's updates of 2026-12-10: the minor and patch group, windows-sys 0.101, alpine 3.25, the tailscale image, the actions group

**Source:** Dependabot's pull requests #429 to #434 of PodUtils/podssh, 2026-12-10
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Six updates wait: #429 (the minor and patch group, six crates), #430 (windows-sys 0.61.2 to 0.101.0, a major version),
#431 and #432 (alpine 3.24 to 3.25 for `images/armv7` and `images/box`), #433 (the tailscale image v1.104.7 to
v1.106.4) and #434 (the actions group, three updates).

## Premise

As T-802 took the updates before them: `main` takes each on its own lock, each action's SHA checked against its upstream
tag, each image's digest read on its registry, and Dependabot closes its pull request once `main` holds it.

## Approach

Take #429, #431 to #434 on `main` as T-802 did; #430 is a major version of the Windows bindings that podssh and its
crates call: take it only where each crate of podcrates that podssh takes builds with it on Windows (else it waits for
podcrates' own bump, and the pull request is closed with that reason).

## Decision

- #430 (windows-sys 0.101) waits: each manifest names 0.61 as the version that tokio pulls in, so that no crate is added
  (`crates/podssh-ssh/Cargo.toml`); 0.101 would add a fifth copy of the bindings for no gain. It is taken when tokio's
  moves. Lost: taking it now, a second copy of the Windows bindings in each Windows build.
- #434's bump of `issue-sync.yml` (podcrates' reusable workflow, `v0.88.0` to `v0.90.0`) waits: `docs/HANDOFF.md` keeps
  it at `ccfca29` on purpose. Its two actions are taken.

## Prove

The gate on `draft/gate-*` with the updates: `windows`, `windows-arm`, `box` and the gate's jobs green.

## Done

2026-12-10, on `main`: #429's six crates on `main`'s own lock (cc 1.13.0, http 1.6.0, jiff 1.1.1, rcgen 0.14.12, rustls
0.23.48, sha2 0.11.3), newer than the pull request's where the lock allowed; #431 and #432 (alpine 3.25 for
`images/armv7` and `images/box`) and #433 (the tailscale image v1.106.4), each digest read on Docker Hub's registry
(`sha256:69447917...` and `sha256:f35eb2bb...`); #434's taiki-e/install-action v2.90.16 (`ba5e746c`) and
actions/setup-node v7.2.0 (`8fccf151`), each SHA read from its upstream tag. #430 and #434's `issue-sync.yml` wait (the
Decision); their pull requests are closed with the reason. Measured, Linux x86_64: the four crates build with their
tests; `cargo test --lib` of `podssh-ws` 85, `podssh-relay` 89, `podssh-ssh` 728, `podssh-cli` 1699 passed;
`cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_h2` 10 and `h2_fallback` 4. The images and
the actions run in the gate's `box` job and the workflows on the push.

# T-1256: `-v` names HTTP/2, QUIC or HTTP/1.1's upgrade for a link of the resumable layer

**Source:** T-1253 (2026-12-10): podcrates' link of the layer keeps no road
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** blocked

## Problem

A session of the resumable layer says `, over a WebSocket` at `-v`, not which road carries its link, where the manual
says that `-v` names the road of each session.

## Premise

T-1253's Correction: `pod_session::ws_link::Link` keeps only its pipe and its failure at podcrates `v0.92.0`.

## Approach

At the take of a tag with COORD-191's answer, `road_words::of_link` gives `road_words::of`'s words for a WebSocket link.

## Prove

`cargo test -p podssh-cli --lib road_words`; `--test each_layer` with `PODSSH_H2` `auto` (HTTP/2) and `no` (the upgrade).

## Blocker

podcrates: COORD-191 (#436), the road of each link kept and given.

# T-1261: The smaller lines of the tenth outside pass

**Source:** the tenth outside black-box pass of T-809 (two testers with the debug binary of `main` at `0d01591`; the documents alone; `relay serve` (with `--quic yes`), `serve --gateway`, OpenSSH's `sshd`, a refusing HTTP proxy of the testers' own, all on the loopback), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. `net invite --pair-mailbox no`, `PODSSH_PAIR_MAILBOX=no ... net invite` and `net join --pair-mailbox no` exit 64; the
   manual of `net`: "no turns the code off (78), and add and take are the way left" (`docs/cli.md` gives the variable 78,
   the flag 64).
2. Through `serve --gateway`, a client whose upstream connection dies gets no line (255); a plain sshd gives "the
   connection to HOST was lost before the session ended: ...".
3. `serve --gateway FILE` with a flag of serve's own sessions (`--shell`, `--pty`, `--motd`, `--authorized-key`) says
   its usage error (64) after the bind and the drop of capabilities; a route with no `key` line refuses the start (78)
   with a cause that the manual's list of 78 does not name.
4. A copy whose channel broke says its path twice: "podssh: /tmp/x/big: /tmp/x/big: the command's channel broke: ...".
5. `net join --key FILE` refused by the owner (77, "this host keeps nothing of the net") leaves the key file that it made.
6. `cp` and `edit` take `-o ControlPath=SOCK` and do not use the mux; the manual says nothing of a mux for them.
7. With UDP refused, `-v` says nothing of the QUIC road that it passed over.
8. With the layer, `-v`'s "on the HTTP road" does not name the road's form (split, serial, one) as the contract's line
   does.
9. `doctor --stream` through a proxy that refuses the upgrade ran past 90 s with no output: a documented hold or a hang.

## Premise

As the testers saw them; each item is read at its code by the work.

## Approach

Each item: the true line or behaviour, or the manual's sentence; a table test where items share a rule.

## Decision

1. **Mailbox `no` (item 1): the code is right, the manual was loose.** `docs/cli.md:4588` and `docs/cli.md:6273` give the
   variable 78 and the flag 64; `ends_of` (`crates/podssh-cli/src/relay_code.rs:249`) makes a flag's refusal a usage
   error and a variable's a configuration error, as `pins::apply` does for every flag and variable. The test of `join`
   already pins both (`crates/podssh-cli/tests/net_invite.rs`, the table of the device). `invite` calls the same
   `invitation::ends` before it asks for a terminal (`net/invite.rs:51`), so the code gives 78 for its variable; the
   tester's 64 on the variable I could not reproduce by reading (a usage error before the mailbox, `--roles` or a name,
   would give it): UNVERIFIED, the first run of the new test settles it. The manual now says "78 from the variable, 64
   from the flag". Lost: making the flag 78 too (a flag's bad word is the user's typing, 64 everywhere else) and making
   the variable 64.
2. **Gateway loss (item 2):** the pump (`crates/podssh-ssh/src/server/gateway/pump.rs`) closed the client's channel with
   no word when the upstream's channel ended with no exit status. Now a session channel whose upstream went with no
   status, and that the client did not end, gets one stderr line ("podssh: the gateway's connection to the upstream was
   lost before the session ended") before the close. The shared flag `over` tells the client's own end from a loss.
   Lost: an exit status of 255 sent to the client (a status the upstream never gave is a lie that a script reads), and
   the host's name in the line (the pump knows none; the handler's line on serve's own stderr already names it).
3. **Gateway usage before the bind (item 3):** a new `serve_gateway::usage` holds the usage checks that read no file;
   `serve` asks it with `one_mode` and `node::check`, before the helper, the bind and the drop; `sources` asks it
   again, so the callers and the tests of `sources` keep their rule. Lost: moving `sources` itself before the bind (it
   opens the route file and the CA keys, which need the capabilities that the drop takes in some set-ups). The manual of
   `--gateway` now names the 78 of a route with no `upstream`, `host-key`, `principal`, `ca-key` or `key` line
   (`crates/podssh-ssh/src/server/gateway/routes.rs:262`) and of a file that cannot be read.
4. **Path twice (item 4):** the second prefix was not found by reading (`step_failed` in `cp/byexec.rs:65` gives one
   "path: " and no caller that I read gives another); the run that made the line is the main session's to repeat. The
   fix holds at the one door that every failure passes, `Outcome::fail` (`cp/outcome.rs:84`): `words::named_once`
   drops a leading name that the line says twice. Lost: a fix at a site that I could not name; the door is the whole
   class (a name said twice by two layers), and the test is one table.
5. **Key of a refused join (item 5):** `net join` loaded `--key FILE` (and `node-NAME.key` in the cache) before the
   owner's answer, so the load made the file. `device_key` now says whether this run made it
   (`file::existing` before `file::load`), and a join that does not end in a signed document takes that file away.
   A key that was there is never touched; a key made for a join whose document `keep` then refuses stays, as the owner
   has signed it already. Lost: changing the line to "keeps nothing but a key" (the key is a secret that nothing
   needs), and making the key in memory until the answer (`pod-identity`'s `load` has no such form: a podcrates ask
   if the removal proves too weak).
6. **Mux for `cp` and `edit` (item 6): a sentence.** `control::start` runs in `ssh/mod.rs:379` only; `cp` and `edit`
   open their own `Connection` (`cp/link.rs`), and the mux protocol answers a command or a forward, not a connection
   that SFTP and the temporary files need. The manual of `cp` and `edit` says that ControlPath has no effect. Lost:
   making them use it (a new client of the mux's protocol: a separate entry if wanted).
7. **QUIC passed over (item 7): not done here.** Which roads the race tries, and what it learned of a host's UDP, is
   `pod_relay::quic_road` (`crates/podssh-relay/src/quic_road.rs` re-exports it), which is not podssh's to change
   (Rule Q3), and the QUIC road is T-1259's. The ask for the main session's COORD issue `(to podcrates)`: `-v` says in
   one line, once for each host, that QUIC was passed over and why (UDP refused, learned a Failed, `PODSSH_QUIC=no`).
8. **Form of the HTTP road in the layer (item 8):** `road_words::of_link` names the form ("on the HTTP road, in its
   split form") where `PODSSH_HTTP_ROAD` chose one. `pod-relay`'s `Link` gives `by_road()` and no form
   (`pod-relay/src/forward_layer/link.rs:27`), so under `auto` the line names the road alone. The ask to podcrates for
   the same COORD issue: `Link::form()` and `Dialer::form()`. Lost: guessing the form from the host's limits (it
   would say a form that the first request may not have used).
9. **`doctor --stream` (item 9): a documented hold, not a hang.** Each probe has a bound (`CONNECT_WAIT` 10 s, a
   probe's time plus `MARGIN` 10 s, `doctor/stream/mod.rs:44`), and a path that lets the probes through takes the quiet
   stream's 130 s (`HOLD`, `crates/podssh-cli/src/doctor/stream/mod.rs:33`) after the other three. Lines flush as each ends (`doctor/report.rs:77`) but the
   section's title does not, so a run read through a pipe shows nothing for the first probe. The manual says how long
   (about 3 minutes, `--stream-idle` shortens it). Lost: a progress line before the hold (it would break `--json` and
   the one-line-for-each-check shape); the 90 s run of the tester is below the 130 s hold, so it was no hang.

## Prove

`cargo test -p podssh-cli` (the tests that the items add); `cargo todo check`, `python scripts/check-repo.py`.

## Done

Merged 2026-12-10, Linux x86_64. 1: the code was right (the variable 78, the flag 64, as `docs/cli.md` says; checked live:
`PODSSH_PAIR_MAILBOX=no ... net invite` 78, `--pair-mailbox no` 64): the manual of `net` now says both, and
`tests/net_invite.rs` has their table. 2: `server/gateway/pump.rs` says a line when the upstream's channel ends with no
exit status, for a session the client did not end. 3: `serve_gateway::usage` runs before the bind, and the manual names
the 78 of a route with a line missing. 4: `words::named_once` drops a name said twice. 5: a refused `net join --key` takes
away only a key file that it made. 6: the manual says `cp` and `edit` take no mux. 7: the line for a QUIC road passed over
is pod-relay's to give (`quic_road`): under `PODSSH_ECH=strict` T-1259 says it; the rest is asked of podcrates with
T-1259's ask. 8: `road_words::of_link` names the HTTP road's form where `PODSSH_HTTP_ROAD` chose one; under `auto` the
form is pod-relay's to give (the same ask). 9: `doctor --stream` holds by design; the manual says about 3 minutes and
`--stream-idle`. Measured: `cargo test -p podssh-cli --lib` 1703 passed (`serve_gateway`, `cp::outcome`, `road_words`
tables), `--test net_invite` 6, `man_page` 12; `cargo test -p podssh-ssh --lib` 729 (the gateway's `lost_tests`); clippy
clean. Not run live: a gateway with a killed upstream, a download that loses its channel.

# T-1269: The gate's macos job ran out of its 60 minutes while its tests still moved

**Source:** the gate at `65f58f7` (run 48511188488 on `draft/gate-65f58f7`), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Each job of the gate at `65f58f7` passed but `macos`, which GitHub cancelled at its limit of 60 minutes in the step "the
default tests", with `all` red for it. The job's last green run (48483015051, `2ce6778`) took 56 minutes: the build and
the suite on a `macos-15` runner have grown to the edge of the limit.

## Premise

`.github/workflows/build.yml:418` was `timeout-minutes: 60`. The cancelled job's log (job of run 48511188488) has no test
that hung: its lines move until the cut, and its longest pauses are the build's warnings (311 s, 154 s, 143 s) and tests
of a minute (`a_stopped_node_is_restarted_by_its_heartbeat`, the 409 window).

## Approach

Give the job 90 minutes, with why in the workflow. A split of the suite into two jobs is the next step if it grows past
that.

## Prove

The next gate's `macos` job passes within the limit.

## Done

2026-12-10. `macos` has 90 minutes (`.github/workflows/build.yml:420`). The next gates' `macos` passed: run 48511170432
(the push of `65f58f7`, under the old limit) and run 48534873301 (`8d1429b`, the first under the new one, 58 minutes,
each job green). The 58 minutes say the old limit had no room left; a split of the suite is the step after 90.

# T-1270: The Yggdrasil feature did not build after the take of podcrates `v0.93.0`

**Source:** the gate at `6fb9f6c` (run 48523965756, `gate (lint)`), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The take of `v0.93.0` moved the workspace's `ed25519-dalek` to 3, as pod-cover takes it. Ironwood, the router of the
Yggdrasil road, takes a key of `ed25519-dalek` 2: the gate's clippy with the feature `yggdrasil` failed with "expected
`ed25519_dalek::signing::SigningKey`, found `ed25519_dalek::SigningKey`" at `ygg/router.rs`. The native checks of the
take did not build that feature.

## Premise

`crates/podssh-relay/src/ygg/router.rs:38` gave Ironwood the workspace's key; Ironwood's `Cargo.toml` (`rev c3a3aa6`)
names `ed25519-dalek = "2"`.

## Approach

podssh-relay takes `ed25519-dalek` 2 under the name `ironwood-ed25519` with the feature `yggdrasil`, and gives Ironwood
its own key type from the same 32 bytes. Ironwood pulls that version already: no new crate in the lock.

## Prove

The gate's line `cargo clippy --locked --all-targets -p podssh-cli -p podssh-relay --features podssh-cli/yggdrasil`,
and `cargo test -p podssh-relay --features yggdrasil --lib ygg`.

## Done

2026-12-10, Linux x86_64. The gate's line of the Yggdrasil feature with `--locked` and `-D warnings`: clean; `cargo test
-p podssh-relay --features yggdrasil --lib ygg` (4 passed). A take of podcrates now runs the gate's clippy of each
feature before its push (`scripts/gate.sh`, step `lint`), not the default features alone.

# T-1281: The smaller lines of the eleventh outside pass

**Source:** the eleventh outside black-box pass of T-809 (two testers with the debug binary of `main` at `23d31a7`; the documents alone; `relay serve` (with `--quic yes`, `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own and a stand-in relay with no reverse road, all on the loopback), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. With a named list (`PODSSH_RELAY`), `status` says `relay_order: "samples"` and `relay info` says `named`; with the
   cache holding only a rank of named hosts, `status` says the rank holds while `doctor` says none holds, and both say
   the "timed" order with no timings.
2. `relay rank` says `by the client leg` (`"basis": "client leg"`) where no host has legs (a target that does not speak
   first, the background rank); the manual says the median time to open decides then.
3. `relay rank --forget --target X` forgets every target (the line says so); `--forget --json` prints nothing;
   `--forget --count 3` is taken silently; the help names `--target` for probes and conform alone.
4. `status` exits 78 with no JSON for a bad `PODSSH_HTTP_ROAD`, `PODSSH_RELAY_LAYER` or `PODSSH_ECH`; the manual says it
   writes one line and exits 0; `doctor` exits 78 for those, but reports a bad `PODSSH_H2` as a FAIL line.
5. FILES lists neither `relay-rank.json`, `relay-failures.json`, `relay-offer-HOST-PORT.json`, `kex-first.txt` nor
   `relay-rates.json`; the settings file's keywords omit `RelayRank`.
6. After a refused CONNECT, `ssh` and `proxy` say "the session goes on with no resume", then the refusal again, then
   fail; with `ECH strict` in the settings file, the lines name `PODSSH_ECH=strict`; the error of a bad
   `PODSSH_HTTP_ROAD` lists its words without `yes`.
7. `net policy test` with `{"expect":[]}` prints nothing; one unknown member stops the run with no line for each case;
   "1 cases are false"; `policy set` takes `"ssh": []`, a repeated word, `Root` and an unknown `from` with no warning;
   `policy check alice root@` says "the net mynet has no member ;"; `PAGER` with quotes is split on spaces only.

## Premise

Each as the tester gave it; read the code of each before the change.

## Approach

Each line made true, or the manual moved to the code where the code is right; one table where a family shares a rule.

## Decision

Item by item; the alternative that lost follows each.

1. **`status` says `named`** for a list that the user named (`relay_order`), as `relay info` does. A rank of named
   hosts keeps `holds` as it was (a test pins it) and gains `orders_runs` (holds and not named), which is the word that
   `doctor` calls "none holds". Lost: *`holds` false for a named rank*, which changes a pinned key. Not done: the
   `samples` word where no timings exist is pod-relay's `order_now`; it goes to podcrates by a COORD issue.
2. **The manual is right** (the median time to open decides where no host has both legs); the code moves:
   `relay_rank_legs::basis_word` says `median time to open` unless each host that opened has both legs, in `--json` and
   in `--cached`. Lost: *a change of pod-relay's `basis()`* (a taken crate: Rule Q3), which belongs in a COORD issue too.
3. **`--forget` refuses `--target`, `--rounds` and `--count` (64)** and prints `{"forgotten": true|false}` with
   `--json`; the manual says so. Lost: *`--forget --target X` forgets one target*, which the manual and the help
   ("removes each target") do not promise and which a rank file of 8 targets does not need.
4. **`status` exits 0** with a bad `PODSSH_HTTP_ROAD`, `PODSSH_RELAY_LAYER` or `PODSSH_ECH`: `pins::apply_for_status`
   gives each fault as a line in `faults` of the JSON (the default stays in force). **`doctor` keeps 78** for the same
   three, as T-1260 ruled for each command that connects, and keeps its FAIL line for `PODSSH_H2` (read for each host
   in its section, and the manual says FAIL for it). Lost: *doctor reports those three as FAIL lines too*: it would
   make a run that `ssh` refuses look half healthy.
5. **The manual moves to the code**: FILES lists `relay-rank.json`, `relay-failures.json`, `relay-rates.json`,
   `relay-offer-HOST-PORT.json` and `kex-first.txt`; the settings keywords' list in FILES gains `RelayRank` and `Direct`
   (the table `settings::KEYWORDS` had both). The meaning of `relay-failures.json` and `relay-rates.json` is read from
   `status`'s words (`relay_failures`, `relay_opened`): UNVERIFIED, check their producers in pod-relay.
6. (a) `dead_alone` counts a refused CONNECT of a proxy as a host that cannot be reached, so with one named host the run
   ends with the refusal at once and says no "goes on with no resume" before it; a list of several hosts keeps the
   line, as the next host may be allowed. (c) `PODSSH_HTTP_ROAD`'s error lists `yes`. **(b) not done here**: the
   `PODSSH_ECH=strict` words come from the constant `ech::STRICT` (podssh-ws `ech.rs`, `tls.rs`, podssh-relay
   `quic_road.rs`, `quick/quic.rs`, doctor `ech.rs`); the fix is a function of where the choice came from (`PODSSH_ECH`
   or `ECH` of the settings file), in `ech.rs`, which another worker holds. The entry stays `partial` for it.
7. `net policy test`: an empty `expect` is refused (65, "holds no case"); an unknown member is a `FAIL` line with the
   cases after it still run (65), not a stop (it was 64); "1 case is false". `policy set` says a repeated `ssh` word and
   `Root`. `policy check alice root@` says "no node is named". `PAGER`: the manual moves (the split at blanks is
   pod-manual's, and no quote is read); a quoted PAGER would be a change in podcrates. Lost: *a refusal of `Root`*,
   since an account of that name may exist.

## Prove

`cargo test -p podssh-cli --lib` and the CLI tests of each item (`--test relay_rank`, `--test status`, `--test net`).

## Correction

Item 7's `policy set` with an unknown `from` already warns (`rule 1 is from printer, but the net home has no member
printer`, pinned in `net/policy_tests.rs`); a `from` that no tag or name reads is a refusal. And `"ssh": []` is the
rule of reach alone, by design (`policy_ssh::checked`), so it takes no warning. Item 2's word is pod-relay's
(`Entry::basis()`), not podssh's.

## Done

2026-12-10, Linux x86_64. Items 1 to 5, 6(a), 6(c) and 7 as the Decision gives them, item by item: `status` says
`named` and `orders_runs`; `basis` says the median time to open where a host lacks a leg; `--forget` refuses the flags
of a run and says `{"forgotten": ...}` with `--json`; `status` writes its JSON with a road variable's fault in `faults`;
FILES and the settings file's keywords name each file and `RelayRank`; one refused CONNECT of one named host ends the
run with no line of a resume; the HTTP road's error lists `yes`; `net policy test`, `set` and `check` say what the
tester missed. Item 6(b), the strict line where the settings file chose strict, moved to T-1282 (the files of ECH).
Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1276, T-1277, T-1279, T-1280 and T-1281: 5,251 passed; of the 6 that failed, four are T-1226's and two were repaired before the push (a sentence of the manual, a line of `io_error_lines`' table), then `cargo test -p podssh-cli --lib` (1,722) and `--test io_error_lines` (6) passed; clippy of the workspace with `-D warnings` clean; among them `--test status`, `--test relay_rank`, `--test relay`, `--test net_policy_test`,
`--test net_policy`. Asked of podcrates in this batch's COORD issue: the word `samples` of pod-relay's `order_now`
with no timings (item 1).

# T-1291: The smaller lines of the twelfth outside pass on files and sessions

**Source:** the twelfth outside black-box pass of T-809 (two testers with the debug binary of `main` at `d33169ed`; the documents alone; `relay serve` (with `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own (a chain that reads each ClientHello, refusals of CONNECT, a TLS-ending page) and a stand-in with no reverse road, on the loopback; the default relay briefly), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

1. `podssh each` with a closed stdout (EPIPE, `| head -c0`, `>&-`) exits 0 and says nothing; its help says one line and
74 (`> /dev/full` gives them).
2. `job log --follow --jsonl --timeout 4s` on a running job prints `{"event":"end","state":null,"status":null}` before
75, though the job has not ended.
3. A copy that fails after its first byte keeps no temporary file and names none when the source changed while read
(66) or the disk filled (73); the manual says it keeps it and names it with its record (SIGINT and SIGKILL do).
4. `cp -r --delete` deletes a stale `NAME~` without `-b`; `-b`'s text says "--delete never deletes such a name".
5. `cp a 'host:~/x'` says "~/x: no such directory: ~/" (73); OpenSSH expands `~`; the manual says nothing of it.
6. The progress line of one file said "1 of 2 files" during a restart from byte 0.
7. `podssh run` with a file of a name that is not UTF-8 in the project ends 255 before the command, where `--dry-run`
says `skip ... not UTF-8` and 0.
8. `podssh ssh -P 2222` says "-P 2222 is a Tag ... For a port use -p." and goes on to port 22.
9. A file's name with control bytes reaches the terminal raw in `cp`'s lines and `sftp ls` (OpenSSH's sftp escapes it).
10. `podssh play --speed 1e-12` waits with no word (1e-30 gives 64).
11. `mux check` right after the server was killed said `running` once for a mux that was ending.

## Premise

Each as the tester gave it; read the code of each before the change.

## Approach

Each line made true, or the manual moved to the code where the code is right; item 9 escapes control bytes in names as `ssh` escapes a server's text; item 8 refuses `-P` where a port is meant (64), or says the port it takes.

## Prove

`cargo test -p podssh-cli --lib` and the CLI tests of each item (`--test each`, `--test job`, `--test cp`, `--test sftp`, `--test run`).

## Decision

2026-12-10, a draft (no build): each item read at its code, then made true; where the code was right, the manual moved.

1. **Code and manual.** A reader that went away (EPIPE, `| head -c0`) is no failure for any command (`output.rs`:
   `failed`), so `each` keeps 0 and the manual says so (`man/notes_each.rs`); the help never promised 74 for it. A
   closed stdout (`>&-`) was the real defect: the runtime puts `/dev/null` there, so the write succeeded. `each::out::writer`
   and `--json`'s record now ask `output::stdout_closed()` and say "the output could not be written: stdout is closed",
   74 where the hosts gave 0. Lost: *`each` exits 74 at EPIPE too*, which breaks `each ... | head` in every script and
   the rule of `output.rs`.
2. **Code.** At `--timeout` the last object is `{"event":"timeout","state":...,"status":null}` (`Sink::stopped`), never
   `end`, which means that the job ended; exit 75 is unchanged. The manual says it. Lost: *`end` with `"state":"running"`*
   (the state is unknown before the first read of `state`, so a word invented there would be false), and *a `timeout`
   key on the `end` object* (a reader that stops at `end` would still take it for the job's).
3. **Manual.** The code removes the temporary file on each failure that no new connection can mend (source changed 66,
   full disk 73, unequal digests) and keeps it on a cut (a broken link, a spent session, SIGINT, SIGTERM): a part of a
   source that changed is stale, and a full disk is not helped by keeping it. `man/notes.rs` and the comment of
   `cp/transfer.rs` now say which; each case's line (names the part on a cut, none otherwise) stays true. Lost: *keep
   the part on every failure*: it would pile stale files on a full disk.
4. **Manual.** The code spares the suffix only under `-b` (`clobber::protect` returns at once with no suffix); the text
   of `-b` and the manual now say "with --delete, `-b` spares each name with the suffix; without `-b` it is deleted like
   any other". Lost: *protect `NAME~` without `-b`*: a mirror would then keep any stale `~` file.
5. **Code and manual.** `operand::home_relative`: a path that starts with `~` or `~/` is the login directory (`host:~`
   is empty, `host:~/x` is `x`), for `host:path`, `node://` and `scp://host/~/x`; `~user` stays (no server is asked to
   look a user up). OpenSSH's scp expands it by `expand-path@openssh.com`; the relative path reaches the same file on
   the SFTP and the exec road. The manual says it.
6. **Code.** The gauge counted a file done when its bytes all went (`finish`), before its digest was checked, so a copy
   that restarted from byte 0 after unequal digests showed "1 of 2 files". `Run::open` and `Run::close` now count a
   source once and take the count back when the same source begins again.
7. **Code (the dry run), manual.** The real run is right: a name that is not UTF-8 is not copied (66 for `cp -r`), and
   a command must not run on a project that lacks a file, so `run` ends 255 before it. The dry run was the lie: it
   said `skip` and exited 0. Both dry branches (`tree_copy.rs`, `tree_down.rs`) now keep the `skip` line of the plan and
   fail as the run does; `run --dry-run` therefore gives no plan and 255 with the file's line (its own line is now "the
   dry run failed as said above"). Lost: *the run skips the name with a note and goes on* (consistent with the dry run,
   but it runs a command on an incomplete project, and `cp -r`'s documented 66 would then differ).
8. **Code (the words) and manual.** `-P 2222` stays a Tag, as OpenSSH takes it (`ssh -G -P 2222` prints `tag 2222`),
   so a script that works there works here; a refusal (64) would break it for a note's sake. The note now says the
   port stays what `-p` or the configuration gives, 22 with neither. Lost: *refuse an all-digit tag with 64*.
9. **Code.** One function, `podssh_ws::text::escaped` (and `escaped_lines`, which keeps LF, tab and CR LF): each control
   character (C0, DEL, C1) and each direction override is an escape, `\033` for ASCII as OpenSSH's sftp writes it (octal),
   `\u{9b}` for the rest; a backslash is not doubled (Windows paths). Used by `cp::gauge::shown` (it wrote `?`), the
   plan lines of `Planned::line`, `sftp ls` (short form, long form and the server's own line) and `Log::write` for
   podssh's own lines (`prefix` true), which covers each failure and note of `cp`, `mv`, `scp` and `run`; a banner (no
   prefix) was made safe by its caller. Lost: *`text::one_line`* (it drops the bytes and folds spaces, so two names
   would read alike), and *escaping in each `format!` of `cp`* (91 places).
10. **Manual.** `--speed` below about 5e-20 (where `Duration` fails) stays the refusal (64); a larger one plays and
    waits as long as it says (1e-12 is a wait of 30,000 years, which the user asked for, and Ctrl-C ends it). Lost: *a
    ceiling of a day or a year for a wait*, which would refuse a slow playback that is legal.
11. **Code.** The master answered `AliveCheck` while its connection was closed and its loop had not left: it now
    answers `Failure` ("the master's connection is closed, and it is ending") when `handle.is_closed()`, so `mux check`
    says no answer. The window is short, so no test pins it (a test would fail at random); UNVERIFIED by a run.

## Correction

Item 1's premise: EPIPE and `| head -c0` give 0 by the rule of `output.rs`, not by a fault; the closed stdout (`>&-`)
alone was one. Item 3's premise: "a failure after the first byte keeps the part" was the manual's wrong sentence; the
code keeps it for a cut only.

## Done

2026-12-10, Draft, UNVERIFIED: nothing was built or run. Commit "DRAFT T-1291" on branch `w-t1291`.

Files: `crates/podssh-ws/src/text.rs` (`escaped`, `escaped_lines`, a table test), `crates/podssh-ssh/src/log.rs`
(`write` escapes podssh's own lines), `crates/podssh-ssh/src/mux/master.rs`, `crates/podssh-cli/src/`:
`each/out.rs`, `each/mod.rs`, `job/follow.rs` (`stopped`, a test), `job/mod.rs`, `cp/operand.rs` (`home_relative`, a
table test), `cp/gauge.rs` (`Run::open/close`, a test), `cp/dry.rs`, `cp/transfer.rs`, `cp/tree_copy.rs`,
`cp/tree_down.rs`, `run_cmd/dry.rs`, `sftp/listing.rs` (a test), `refuse.rs`, `flags/copy.rs`, `man/notes.rs`,
`man/notes_each.rs`, `man/notes_job.rs`, `man/notes_play.rs`, `man/notes_run.rs`, `man/notes_ssh_more.rs`;
`crates/podssh-cli/tests/job_far.rs`, `tests/output_full_far.rs` (`each` with `>&-`).

The main session runs, then fills in each UNVERIFIED and closes the entry (`cargo todo set T-1291 done`):

1. `cargo test -p podssh-ws --lib text`; `cargo test -p podssh-ssh --lib`; `cargo test -p podssh-cli --lib` (gauge,
   operand, job::follow, sftp::listing, man tests: sentence length, flag parity of `-b`'s row, `check-repo`'s help
   checks).
2. `cargo test -p podssh-cli --test job_far --test output_full_far --test cp_tree --test cp_tree_failures
   --test cp_tree_dry --test cp_exec --test binary_streams --test sftp --test run --test mux`; a dry-run test that
   expected exit 0 with a `skip` of a name that is not UTF-8 or of a directory that was "not listed" now sees 66 (255
   for `run`): that is the Decision's item 7, not a defect.
3. By hand: `podssh each ... >&-` gives 74; `cp a 'host:~/x'` makes `x` in the login directory; a name with ESC in
   `sftp ls` and in a `cp` failure line shows `\033`; `-P 2222` on `ssh` says the port stays.
4. `podssh man --llms index` and `podssh man --llms full` (the manual changed: `llms.txt`, `llms-full.txt`), then
   `python scripts/check-repo.py` and `cargo todo check`.
5. Risks to compile: `Run`'s new field in `cp/gauge.rs` (`Default::default()` for the `HashSet`); `use podssh_ws::text`
   in `sftp/listing.rs` beside local variables named `text`; `tests/output_full_far.rs`'s `for (extra, code) in
   [(vec![], 74), (vec!["--json"], 74)]` (type of the first `vec![]`); `Message::Failure` in `mux/master.rs` as a match
   arm with a guard before the arm without one; `Log::write` now allocates for each own line. Item 11 has no test.
