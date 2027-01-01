File copy: the SFTP client in the process, `podssh cp` and `podssh mv`, the
command lines of `scp` and `sftp`, and the copy features of the backlog.
T-133 to T-139 are milestone M5; T-140 to T-150 wait until the operator
schedules them. Each entry keeps one invariant: each SFTP request, each exec
step and each open of a session has a time limit.

# T-133: An SFTP client in the process, the base of `cp`

**Source:** ROADMAP M5 ("SFTP in the process"), `docs/design.md:668-672`;
GitHub #20 (Nemo-010, 2026-10-08: "Bound every SFTP/PTY wait", after tty7's
issue 1126).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh has no SFTP client. `podssh ssh -s host sftp` passes bytes, but no
podssh code speaks the protocol, so `cp`, `mv`, `scp` and `sftp` have no
base. A client that waits for a reply with no limit can stop a script for
ever (tty7's issue 1126, read in GitHub #20; GitHub #15 was this class).

## Premise

- Read, at `61eceeb`: no line of `Cargo.lock` contains `sftp`; `podssh-ssh`
  has `russh` 0.64.1 only (`crates/podssh-ssh/Cargo.toml` line 18,
  `russh` 0.64.1 in `Cargo.lock`).
- Read, at `61eceeb`: the subsystem request exists
  (`crates/podssh-ssh/src/session.rs` lines 68-71); `wait_reply` counts 30 s
  of silence as a refusal (`crates/podssh-ssh/src/session.rs` lines
  111-123). The handshake has a limit (`crates/podssh-ssh/src/run.rs` lines
  144-150); the authentication after it has none
  (`crates/podssh-ssh/src/run.rs` line 166).
- Measured on 2026-10-08, offline: the `sftp-server` of OpenSSH 10.3p1 (Git
  for Windows), driven over its stdin and stdout, answers version 3 with the
  `@openssh.com` extensions posix-rename, statvfs, fstatvfs, hardlink,
  fsync, lsetstat, limits, expand-path and users-groups-by-id, and with
  `copy-data` and `home-directory`. Its limits: packets of 262144 bytes,
  reads and writes of 261120 bytes, 3195 handles. No extension gives a
  digest.
- Read: that server exits at the end of its input without its last reply
  (`scripts/interop.sh:366-368`).

## Approach

1. Read `russh-sftp` before it enters `Cargo.lock`: version, license,
   minimum Rust (1.89 at most, `crates/podssh-ssh/Cargo.toml:8`), no C, and
   a limit for one request. Record the result in `docs/STATUS.md`.
2. A new module crates/podssh-ssh/src/sftp/ (files of 500 lines or fewer):
   a session channel, `subsystem sftp` through `wait_reply` (made
   `pub(crate)`), then SFTP on the channel's stream. A refused subsystem is
   the typed error `NoSftp`, the only error that T-135 falls back on.
3. Move the hop chain of `crates/podssh-ssh/src/run.rs` lines 78-91 at
   `61eceeb` into one function that returns the handles, for `session::run` and
   for SFTP.
4. Invariant: no request and no step of the open waits without a limit.
   Three named constants, shown by the manual: 30 s for a metadata reply (as
   `REPLY_WAIT`), 60 s with no data acknowledged (`docs/design.md:764`),
   and the `--timeout` deadline over all, authentication included. Wrap a
   call in `tokio::time::timeout` where the crate has no limit.
5. Size the requests from `limits@openssh.com`, else 32 KiB. Keep the
   extension list for T-134.
6. Each `SSH_FX_*` status gives a sentence with the path; the server's text
   goes through `podssh_ws::text::one_line`
   (`crates/podssh-ssh/src/io/msg.rs:69`).
7. No EOF before the last reply. Fail at once on a reply id that no request
   has, and on a `READ` reply longer than its request.

## Decision

Recommendation: `russh-sftp`, as ROADMAP M5 names it, with a limit on each
call. A client of SFTP version 3 written in `podssh-ssh` replaces it only
when step 1 finds a blocker: a request that cannot be limited, C code, a
minimum Rust above 1.89, or no requests in flight together (bssh patches
its copy for that, read in GitHub #21). Our own client lost as the first
choice: a second protocol implementation to fuzz (T-198) and to test.

2026-10-09, step 1 read: `russh-sftp` 3.0.1 (Apache-2.0) has no blocker. It
is pure Rust; its new crates are `dashmap`, `serde_bytes`,
`crossbeam-utils`, `parking_lot_core` and a second `hashbrown` (0.14), and
`gloo-timers` and `redox_syscall` only for wasm32 and Redox. It declares no
minimum Rust, and builds on 1.89 in the gate's `msrv_ssh` step. Each request
has a limit (`request_timeout_secs`, whole seconds), and requests are in
flight together (a map of the waiting ones). So `russh-sftp`, as the
recommendation says. Its limit is one for each session, so the module sets
it to the data limit (60 s), and puts the 30 s of a metadata reply around
each such call itself.

## Prove

```sh
cargo test -p podssh-ssh --test sftp_client             # OpenSSH's sftp-server, over pipes
cargo test -p podssh-ssh --test sftp_client -- silent   # a peer that never answers
sh scripts/dev.sh check                                 # the same tests in the gate
```

The new crates/podssh-ssh/tests/sftp_client.rs runs the `sftp-server` that
`PODSSH_TEST_SFTP_SERVER` names; the gate installs `openssh-sftp-server`
before its test step and sets it, and a name with no program fails. Each
request agrees with the files on disk; each `silent` request fails within
its limit plus 1 s. Plant: remove one limit; the test must then fail on its
own outer limit of 10 s.

## Correction

2026-10-09. **Step 7's unknown reply id**: `russh-sftp` drops a reply whose
id no request waits for, since it may answer a request that timed out; the
module cannot see it. The request that waited for the reply fails at its own
limit, not at once. The rest of step 7 holds: the end of input goes to the
server only after each reply (`Sftp::close_session` takes the session), and a
`READ` reply longer than its request fails. **Step 4's manual**: the module
names its limits (`METADATA_WAIT`, `DATA_WAIT`), and a command's deadline is
its own `--timeout`; no command opens SFTP yet, so the manual names them
with `cp` (T-134). **The Prove's `-- silent`** runs the three tests of a peer
that never answers; the tests of a long `READ` reply and of a peer that
leaves run with the others.

## Done

2026-10-09, in the commit "podssh-ssh has an SFTP client, with a limit on
each step".

- `crates/podssh-ssh/src/sftp/`: `Sftp::open` asks a new session channel
  for the `sftp` subsystem through `session::wait_reply` (now `pub(crate)`),
  and a refusal or no answer is `SftpError::NoSftp`; `Sftp::over` runs the
  version exchange on any stream, and reads `limits@openssh.com` (requests
  of the server's size, else 32 KiB, never over 255 KiB). `stat`, `lstat`,
  `realpath`, `open_file`, `close`, `read`, `write`, `fsync`, `remove`,
  `rename` (over the target with `posix-rename@openssh.com`), `mkdir`,
  `rmdir`, `read_dir` and `close_session`, each within its limit.
  `SftpError` gives each status a sentence with the path, and the server's
  text on one line.
- `run.rs`: `connect_hops`, the hop chain in one function, for `ssh` and
  for SFTP. `Cargo.toml` and `Cargo.lock`: `russh-sftp` 3.0.1.
- `scripts/gate.sh`: the `ssh` step installs `openssh-sftp-server` and names
  it in `PODSSH_TEST_SFTP_SERVER`; CI's Windows job names the copy of Git
  for Windows.
- `docs/STATUS.md`, `docs/design.md` (the reliability table) and the map of
  `AGENTS.md`.
- Prove: `cargo test -p podssh-ssh --test sftp_client`: 8 passed, with Git
  for Windows' `sftp-server`; a `PODSSH_TEST_SFTP_SERVER` with no program
  there fails. `cargo test -p podssh-ssh --test sftp_client -- silent`: 3
  passed. Plants, each restored: `stat` with a limit of an hour failed its
  test after 3.0 s, at the library's own limit; no limit at all failed on
  the test's own limit of 10 s; a long `READ` reply accepted failed its
  test. `sh scripts/gate.sh lint msrv_ssh ssh` in the build image: green,
  the `ssh` step with Alpine's `sftp-server` named.

# T-134: `podssh cp` over SFTP: a temporary name, the digest, then a rename

**Source:** ROADMAP M5 (`podssh cp` and `podssh mv`), `docs/design.md:668-672`;
GitHub #21 (Nemo-010, 2026-10-08: agent-ssh-cli verifies, then renames;
syq's integrity checks and atomic replacement; read in the issue).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podssh cp` parses its command line and does nothing (exit 70). A host with
no user database entry cannot run OpenSSH's `scp` either
(`docs/target-environment.md:40-44`). A copy that stops half way must never
leave a short or wrong file under the destination's name.

## Premise

- Measured on `3ee70dc`, offline, with no terminal:
  `podssh cp --timeout 30s a b` exits 70 ("'cp' is not implemented yet;
  nothing was done."); with no `--timeout`, 64 comes first (T-008). With no
  path, `podssh cp --timeout 30s` also exits 70, where 64 is right.
- Read, at `6483366`: `crates/podssh-cli/src/flags.rs` lines 240-259 mark `-P`, `-p`, `-i`,
  `-r`, `-F`, `--jsonl` and `--timeout` as supported; the parser keeps only
  `--timeout` and `--jsonl` (`crates/podssh-cli/src/tree.rs` lines 351-365),
  and dispatch drops the duration (`crates/podssh-cli/src/dispatch.rs`
  lines 213-223).
- Measured (T-133's offline probe): `SSH_FXP_RENAME` onto an existing file
  fails with status 4; `posix-rename@openssh.com` replaces the file.

## Approach

1. `CpArgs` in a new module crates/podssh-cli/src/cp/, read as `SshArgs` is
   (`crates/podssh-cli/src/ssh/args.rs:264-437`). An operand is remote when a
   `:` comes before any `/`; on Windows, `C:\x` is local. Fewer than two
   operands, or none remote, exit 64.
2. Build an `SshArgs` (host, `-P` as the port, `-i`, `-o`) for
   `crate::ssh::resolve::resolve`
   (`crates/podssh-cli/src/ssh/resolve.rs:78-499`), so `-F` follows the rule
   of `ssh`. Add `-o`, `-J`, `-v`, `-q` and the relay rows of `ssh`
   (`--relay-host`, `--relay-addr`, `--ca-file`, `--direct`) to `CP_FLAGS`.
3. Split `crates/podssh-cli/src/ssh/mod.rs` lines 73-151 at `6483366` so that the relay (with
   failover) or `--direct` gives T-133 a stream. The parsed `--timeout` is
   the deadline of the whole copy.
4. Upload: write `.NAME.podssh-RANDOM.part` beside the destination, created
   exclusive with mode 0600; `fsync@openssh.com` when offered; the digest
   check (Decision); the source's permission bits; then
   `posix-rename@openssh.com`. Without it, `SSH_FXP_RENAME`; when the
   destination exists, remove it first and say that the replace was not
   atomic.
5. Download: the same name beside the local destination (`create_new`, mode
   0600), `sync_all`, the digest check, `std::fs::rename`.
6. Remote to remote: `copy-data` on one host; else through a local
   temporary file, one connection at a time (`AGENTS.md` rule 2).
7. Invariant: the destination's name never holds an unverified file. A
   failure removes the temporary file (T-136 keeps it) and exits non-zero.
8. `-r` and `-p` refuse by name until T-143 and T-146 (no option is dropped
   silently, `docs/cli.md:75-81`). `--jsonl` gives one `done` (bytes,
   SHA-256) or `error` object for each file.
9. Exit codes as `proxy`: 64, then the faults of
   `crates/podssh-cli/src/exitmap.rs` lines 103-118 at `6483366`; a digest that differs is 70
   and names both digests.
10. Same commit: the `cp` row of `VERB_OWNER`
    (`crates/podssh-cli/src/flags.rs` line 456 at `6483366`) goes and
    `DISPATCHED` (`crates/podssh-cli/tests/flag_table.rs` lines 92-93 at
    `6483366`) gets `cp`; update `crates/podssh-cli/tests/binary_streams.rs`
    lines 169-180 at `6483366`, the manual,
    `docs/cli.md` and `docs/STATUS.md:185`.

## Decision

Recommendation: compare the SHA-256 of both ends before the rename. The far
digest comes, in this order, from a request of podssh's own (T-150), a
digest command that a probe finds over exec (`sha256sum`, `shasum -a 256`,
`openssl dgst -sha256`), or a second read of the far file, which counts
again against the relay's 64 MiB (T-137). The size and the MAC of SSH alone
lost: they miss a wrong offset, a short write, and a source that changed
while it was read.

2026-10-09, the rest of it. **Exit codes**: the faults of `exitmap.rs`
gain three sysexits rows for `cp`: 66 (`EX_NOINPUT`, a source missing or
unreadable), 73 (`EX_CANTCREAT`, a destination that cannot be written) and
75 (`EX_TEMPFAIL`, the `--timeout` passed); a login or a host key refused is
77 (`Auth`), no connection or no SFTP 69, digests that differ or a broken
session 70. Only the faults that were there lost: a missing file would be
69 or 70, which a script cannot tell from a dead network or a corrupted
copy. **The far digest** comes from one exec of a small `sh` script that
names the first of `sha256sum`, `shasum` and `openssl` and runs it on the
absolute path (`realpath`), quoted for the login shell; a refusal, no tool,
a path with a newline, or an answer that is not 64 hex digits falls back to
a second read. **Within one server** with `copy-data`, the server copies
and both digests are taken there; without it, or on two servers, the copy
goes through a temporary directory here, one connection after the other.
**One positional**: `cp a` reaches `cp`'s own message ("give a source and
a destination") instead of clap's count error; `mv` keeps the count until
T-138.

## Prove

```sh
cargo test -p podssh-cli --test cp_args          # operands, -P, drive letters, refusals
cargo test -p podssh-cli --test binary_streams   # cp no longer exits 70
sh scripts/dev.sh check                          # scripts/interop-cp.sh in the gate
```

The new crates/podssh-cli/tests/cp_args.rs checks each operand form and each
refusal (64, nothing attempted). The new scripts/interop-cp.sh, sourced by
`scripts/interop.sh` like `scripts/interop-faults.sh`, copies 0, 1, 262145
and 5,000,000 bytes both ways against OpenSSH, also over an existing file,
and compares `sha256sum` on both sides. Plant: an sftp subsystem that flips
one data byte; `podssh cp` must exit 70 and leave the destination as it was.

## Correction

2026-10-09. **The parts that this entry needed and did not name**:
`podssh-ssh` says why a hop failed (`run::HopError`: unreachable, the host
key, or the login refused, from `auth::AuthError`), so that `cp` can exit 77
or 69; `podssh_ssh::exec::capture` runs a command for a short answer, with a
limit; `Sftp` gained `setstat`, `has` and `copy_data`. **Step 3 is
`ssh/transport.rs`**: `reach` returns the first hop's stream, and `ssh` runs
on it as before. **`flags.rs` was at 497 lines**: `cp`'s rows moved to
`flags/copy.rs`. **The Prove's
`cargo test -p podssh-cli --test binary_streams`** no longer finds a `cp`
that exits 70: a piped `cp` meets the `--timeout` gate (64), and with one,
offline, it exits 69.

## Done

2026-10-09, in the commit "podssh cp copies files over SFTP, verified by
SHA-256 before they take the destination's name".

- `crates/podssh-cli/src/cp/`: `operand.rs` (scp's rule of the colon,
  brackets for IPv6, a drive letter local on Windows), `plan.rs` (up, down
  or across, and each usage refusal), `transfer.rs` (the temporary name, the
  digests, the permission bits, the rename; `up`, `down` and `within`),
  `digest.rs` (the far digest by a command or by a second read), `mod.rs`
  (the connection, the `--timeout` deadline, `--jsonl`, the exit codes).
- `crates/podssh-cli/src/ssh/transport.rs`, `flags/copy.rs` (with `-o`, `-J`,
  `-v`, `-q`, `--relay-host`, `--relay-addr`, `--ca-file` and `--direct`;
  `-r` and `-p` refused by name), `tree.rs`, `parsed.rs`, `dispatch.rs`,
  `positionals.rs`, `exitmap.rs` (66, 73, 75), the manual (`notes.rs`,
  `data.rs`), `VERB_OWNER` without `cp`.
- `podssh-ssh`: `run::HopError`, `auth::AuthError`, `exec.rs`,
  `Connection`, `run::disconnect_all`, and `Sftp::setstat`, `has` and
  `copy_data`.
- Tests: `tests/cp_args.rs` (each refusal 64 with nothing attempted, each
  operand form that names a server goes on to connect, `-r` and `-p`, `-F`,
  the drive letter, `--jsonl`), 13 unit tests of `cp`, two of `exec`; the
  tests that pinned `cp` as not implemented now pin the gate and the
  connection. `scripts/interop-cp.sh`, sourced by `scripts/interop.sh`.
- `docs/cli.md` (a section of `cp`, its exit codes), `docs/STATUS.md`,
  `README.md` and `AGENTS.md`.
- Prove: `cargo test -p podssh-cli --test cp_args`: 6 passed.
  `cargo test -p podssh-cli --test binary_streams`: 7 passed. In the gate's
  `release` step, `scripts/interop-cp.sh` against OpenSSH's `sftp-server`:
  each of its 22 cases passed (`interop: 125 passed, 0 failed`), the two
  planted defects among them: a byte flipped up and a byte flipped down
  each exited 70 and left the destination as it was. `sh scripts/gate.sh
  lint msrv_ssh ssh release` in the build image: green.

# T-135: `podssh cp` by exec when the server has no SFTP

**Source:** ROADMAP M5 ("an exec transfer as the fallback for minimal
servers"; "Do not assume POSIX tools or an interactive shell"),
`docs/design.md:668-672`; GitHub #18 (zuko's file server, read in the issue).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Some servers have no SFTP subsystem: an sshd with no `Subsystem` line,
Dropbear with no `sftp-server`, an image with a shell and little else.
There T-134 stops with "no SFTP". The far host can also lack the tools that
a script expects, and its login shell may not be a POSIX shell.

## Premise

- Read: an exec with no pty carries bytes unchanged: 262144, 262145 and
  5,000,000 bytes up and back with equal digests on OpenSSH and Dropbear
  (`docs/STATUS.md:267`, `scripts/interop.sh:128-143`), and 300 KB up and
  5 MB down through the relay (`docs/STATUS.md:264`).
- Read: a command goes as one string, never as a shell request
  (`crates/podssh-ssh/src/options.rs:63-64`), with no pty when stdin is not
  a terminal (`crates/podssh-ssh/src/session.rs:93-103`).
- Read: the gate's Dropbear has no SFTP setting (`scripts/interop.sh:83-85`);
  whether it finds an `sftp-server` is not measured.
- Not measured: the login shell runs the command, so a start-up file that
  prints text puts that text before the data.

## Approach

1. Fall back only on T-133's `NoSftp`, and say so once on stderr.
2. Probe in one exec (limit 15 s): `sh -c` prints a random marker, then
   `command -v` for `cat`, `wc`, `tail`, `mv`, `rm`, `chmod`, `base64`,
   `sha256sum`, `shasum` and `openssl`. Each later step is
   `sh -c 'SCRIPT' sh PATHS`, so the login shell only starts `sh`. With no
   `sh` or no `cat`, refuse and name what is missing.
3. Invariant: each step is one channel with no pty and a limit: 15 s for a
   probe, a size or a rename; T-133's progress limit for data; the
   `--timeout` deadline over all.
4. Upload: `umask 077; cat > "$1"` into T-134's temporary name, EOF, then
   the exit status (not 0 fails the copy). Download: the step prints the
   marker, then runs `cat -- "$1"`; podssh drops what comes before the
   marker and checks the length against `wc -c`.
5. Clean bytes: before the first data step, send the 256 byte values
   through `cat` and compare. When they differ, use `base64` on the far
   side, or refuse when there is none.
6. Digest: the first of `sha256sum`, `shasum -a 256` and
   `openssl dgst -sha256` that the probe found, else a second read (T-134).
   Then `mv -f -- "$1" "$2"`.
7. Quote each path for the far shell; refuse a newline or a NUL in a path.
   Test a space, a quote, a leading `-` and a name that is not UTF-8.

A server that refuses exec but has SFTP (`ForceCommand internal-sftp`)
never reaches this road. A far `cat` can still run after a drop (T-136).

## Decision

Recommendation: raw `cat` over a channel with no pty, and `base64` only
when step 5 fails. `docs/design.md:669` names both tools; raw bytes are
measured clean, and `base64` adds a third to the bytes that count against
the relay's 64 MiB and needs a tool that not each host has. `base64` for
each copy lost on both counts.

2026-10-09, the rest of it. **The tools needed** are `cat`, `wc`, `mv` and
`rm`; without one, the copy exits 69 and names it. Only `cat` lost: with no
`mv` there is no rename, and T-134's invariant cannot hold. **A copy down
keeps mode 0600**: no portable command gives a file's mode (`stat -c` is
GNU's and BusyBox's, `stat -f` BSD's), and reading `ls -l` lost as fragile;
T-146 (`-p`) may take it up. **A copy within one server** goes through this
host, as the SFTP road does without `copy-data`; a far `cp` would need a
check of its own. **The check of the bytes** runs once for each session,
through the same `sh -c` and marker as the data; a check before each file
lost: what a channel changes is the server's, not the file's.

## Prove

```sh
cargo test -p podssh-cli --test cp_exec    # the probe's parser, the quoting, the marker
sh scripts/dev.sh check                    # scripts/interop-cp.sh: the exec cases
```

In the gate, an OpenSSH server with no `Subsystem` line, and Dropbear, take
uploads and downloads of 0, 1 and 5,000,000 bytes with equal digests, and
`-v` names the exec road. A server whose `ForceCommand` prints a line before
it runs the command still gives equal digests. Plant: skip the marker; that
case must then fail on its digest.

## Correction

2026-10-09. **The second Premise cites `session.rs`**, which the copy by
exec never reaches: `podssh_ssh::exec` opens its own channels and asks for
no pty, whatever stdin is. **T-134's `exec::capture` keeps the whole
answer in memory**, which a file must not: `crates/podssh-ssh/src/exec.rs`
gained `receive` (stdout to a sink, each piece within the data limit) and
`send` (stdin in pieces, then EOF). **Step 2's refusal** names four tools,
not `cat` alone (Decision); `tail` is probed for T-136 and not used yet.
**Step 4's upload** adds `set -C`, so that the temporary name is created
exclusive, as on the SFTP road. **Step 6's rename** is
`chmod MODE -- TEMP && exec mv -f -- TEMP TARGET` when the server has
`chmod`, for the source's permission bits. **The far digest command** gets
`./NAME` for a relative path, so that a name with a leading `-` is no
option of the tool. **T-134 read the digest command's answer from its
first line**, which a `ForceCommand` banner takes:
`crates/podssh-cli/src/cp/digest.rs` now reads the line that names a tool
and the digest after it. **The Prove's servers with no SFTP** gained a
third: one whose output goes through `tr '\r' '\n'`, so that the check of
the bytes fails and the copy goes through `base64`; nothing else in the
gate reaches that road. **`byexec.rs` passed 500 lines**: the steps that
move a file are in `crates/podssh-cli/src/cp/byexec/files.rs`.

## Done

2026-10-09, in the commit "podssh cp copies by exec when the server has no
SFTP, raw through cat or through base64".

- `crates/podssh-cli/src/cp/byexec.rs`: the probe (a random marker, then
  `command -v` for each tool), each step as `sh -c 'SCRIPT' sh ARGS` with
  each argument one quoted word, `Strip` (what comes before the marker is
  dropped), the check of the 256 byte values and `base64` when it fails,
  the kind and size of a far path, the far digest (a command, else a second
  read), the rename (`chmod`, then `mv -f`, never onto a directory) and the
  removal of a temporary file. `crates/podssh-cli/src/cp/byexec/files.rs`:
  up and down, with T-134's temporary name and digests.
- `crates/podssh-cli/src/cp/mod.rs`: SFTP, or on `NoSftp` the exec road,
  said once; within one server with no SFTP, the copy goes through this
  host. `digest.rs` reads the digest command's answer after a banner.
- `crates/podssh-ssh/src/exec.rs`: `receive` and `send`, each wait bounded;
  `capture` has an overall limit.
- Tests: `tests/cp_exec.rs` (6) and a unit test of `digest.rs`.
  `scripts/interop-cp.sh`: three sshd with no SFTP (plain, a banner, output
  through `tr`) and Dropbear, each size both ways; names with a space, a
  quote and a leading `-`; a copy within one server; a directory at the
  target's name (73) and a far file that cannot be read (66), on both
  roads; a name that is not UTF-8 (64).
- `docs/cli.md`, the manual (`notes.rs`, `data.rs`), `README.md`,
  `docs/STATUS.md` (a section for `cp`, with T-134's results too); a
  Correction in T-148, whose Premise this changes.
- Prove: `cargo test -p podssh-cli --test cp_exec`: 6 passed. In the build
  image, `sh scripts/gate.sh lint msrv_ssh ssh release`: green; interop
  160 passed, 0 failed, each exec case among them; `-v` named raw `cat`
  on the plain and banner servers and `base64` on the one through `tr`;
  Dropbear found Alpine's `sftp-server`, and its cases went over SFTP.
  Planted, each alone on the image's copy of the tree with
  `gate.sh release`: with the bytes before the marker passed on as data,
  each copy down by exec exits 70 before its rename (13 cases fail), and
  no temporary file stays; with the check of the 256 byte values skipped,
  the copy down of 5,000,000 bytes through `tr` exits 70 on its digest,
  and the road checks of that server fail (4 cases).

# T-136: `podssh cp` continues from an offset after a drop

**Source:** ROADMAP M5 ("Continue from an offset after a drop"),
`docs/design.md:670-671`; GitHub #21 (agent-ssh-cli's `.part` and
`.part.meta`, parsync's resume, syq's partial file; read in the issue);
GitHub #17 (talaria0101, 2026-10-08: drops that repeat on one target).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A dropped relay session ends a copy, and a new run sends the whole file
again. On a link that drops every few minutes, a large file never arrives.
GitHub #17 measured one drop (`1011`) in 180 short sessions from one edge
(`docs/STATUS.md:552`), and drops that came back 3 times of 3 on one target.

## Premise

- Read: today a drop ends the session with the relay's reason, and nothing
  continues (`docs/design.md:760-768`).
- Read: SFTP reads and writes name their offset, so a copy can continue at
  any offset. The far file's size is no proof: with requests in flight
  (T-140), a later write can land while an earlier one fails.
- Read: the cache directories keep private files of mode 0600
  (`crates/podssh-relay/src/cache.rs`, lines 62-76 at `4dd52f8`,
  `crates/podssh-relay/src/cache.rs:70-114`).
- Read: after a drop, the relay closes the target's TCP connection within
  15 s (`docs/design.md:770-773`), so a far `cat` can write for a while.

## Approach

1. A side file in the cache directories, named by a hash of user, host,
   port and both paths: the source's size and mtime, the temporary name,
   and the offset below which each write was acknowledged. Never the bytes.
2. Within a run: after a relay close, a lost connection or a failed
   request, open a new session (T-137's path) and continue at the offset.
   Check first that the host key is the one of the first session (pin it in
   memory, `crates/podssh-ssh/src/handler.rs:176-219`), and that the source's
   size and mtime are the same; else start over and say so.
3. Invariant: the attempts are bounded. At most 5 in a row with no new
   acknowledged byte, with `podssh_relay::open::backoff`
   (`PodUtils/podssh:crates/podssh-relay/src/open.rs:427-435`). Stop at once on a refused
   authentication, a changed host key, a policy refusal or the `--timeout`
   deadline.
4. Across runs: the same command continues when the side file matches the
   source, and the temporary file is at least as long as the offset.
5. Exec road (T-135): before an append, wait until the far size is stable
   (two `wc -c` reads 2 s apart, 30 s at most). Then `cat >> "$1"` up, or
   `tail -c +N` down.
6. The digest of T-134 covers the whole file. A mismatch after a continued
   copy starts once more from offset 0, then fails.
7. Remove the side file after success, and when its source no longer
   matches. The manual and `docs/cli.md` say what continues, and where the
   side file is.

## Decision

Recommendation: continue across runs by default when the side file matches;
the final digest catches a wrong continue. A flag for it (as `sftp -a`)
lost for `cp`: a script that runs the same copy again after a drop would
start from zero each time. `podssh sftp -a` keeps OpenSSH's meaning (T-139).

2026-10-09, the rest of it. **A break** is what a new connection can mend:
an SFTP request whose channel closed or that got no reply, an exec channel
that ended with neither its close nor an exit status, or one with no
message within its limit. A status, a protocol error and digests that
differ are answers, and end the copy as before. **A new connection that
fails** for the network (69) counts as an attempt; a refused login or a
host key other than the first one (77) ends the copy. The first connection
is not tried again: the relay opener already fails over between hosts.
**The side file** is written at the start, each 4 MiB and at each break,
each time with an `fsync`; each 1 MiB lost on the cost of so many. It lives
with the relay tokens, private. **By exec**, the offset after a break is
the far file's size once it stands still, never what was sent: a far `cat`
may have taken less. **A copy within one server** by `copy-data` starts
over after a break: one request has no offset to give. **A copy that runs
out of attempts** keeps its temporary file, which the side file names, for
the next run; each other failure removes it, as T-134 says.

## Prove

```sh
cargo test -p podssh-cli --test cp_resume   # side file: match, changed source, stale
sh scripts/dev.sh check                     # interop-cp.sh through scripts/fake-relay.py
```

The stand-in relay's `close:BYTES:CODE` mode
(`scripts/fake-relay.py:399-428`) ends each session after 1,500,000 bytes
from the target with `1011`. A 5,000,000-byte download must finish over 4
sessions or more with equal digests, and `-v` names each offset. A new mode
that counts both directions does the same for an upload. A run stopped with
SIGINT and started again continues at an offset above 0. Plant: continue
one byte late; the digest check must fail the copy.

## Correction

2026-10-09. **"T-137's path"** (step 2) is `link::connect`
(`crates/podssh-cli/src/cp/link.rs`), which T-138 made; T-137 has not run.
**The host key pin** is `podssh_ssh::hostkey::Pin`, through
`Options::host_key_pin`, for the destination only. **Two defects of
podssh-ssh hid a break**, found through the stand-in relay that cuts: a
channel that ended with no exit status was a normal end
(`crates/podssh-ssh/src/exec.rs`), and russh-sftp's "sender dropped" was a
protocol error (`crates/podssh-ssh/src/sftp/error.rs`); both are a lost
connection now. **A defect of T-138**: a message of `mv` held 14 spaces
where a line continuation was lost; repaired here. **The Prove's
`--test cp_resume`** is the unit tests of
`crates/podssh-cli/src/cp/resume.rs`, run by
`cargo test -p podssh-cli --lib resume`: the module is private to `cp`.
**The new mode** of the stand-in
relay is `closeall:BYTES:CODE`. **The SIGINT case** starts podssh through
`python3`, which puts back SIGINT's default: a job that `sh` starts in the
background ignores SIGINT. **`transfer.rs` would pass 500 lines**: the SFTP
road's up and down are in `crates/podssh-cli/src/cp/bysftp.rs`, and the
session in `crates/podssh-cli/src/cp/session.rs`.

## Done

2026-10-09, in the commit "podssh cp goes on after a broken connection, at
the offset of the copy, in this run or the next".

- `crates/podssh-cli/src/cp/resume.rs`: the source's state, the progress
  of a copy and its side file, and the local temporary file of a copy down.
  `crates/podssh-cli/src/cp/session.rs`: the attempts at each file, with a
  new connection after each break. `crates/podssh-cli/src/cp/bysftp.rs`:
  the SFTP road's up and down, which write on at an offset; by exec, the
  far file's size once it stands still, `cat >>` and `tail -c`.
- `podssh-ssh`: `hostkey::Pin` through `Options::host_key_pin`; `exec.rs`
  and `sftp/error.rs` name a connection that was lost.
- `scripts/fake-relay.py` (`closeall:`) and `scripts/interop-resume.sh`.
- `docs/cli.md`, `docs/design.md`, the manual (the notes of `cp`, FILES).
- Prove, native: `cargo test -p podssh-cli --lib resume`: 6 passed (the
  side file of the same source, of a changed one and of another file; its
  writes each 4 MiB; the prefix in the digest; podssh's temporary names);
  the tests of the pin and of the errors of a session that ended;
  `cargo test --no-fail-fast`: 914 passed, 0 failed, 20 ignored. In the
  build image, before the operator's decision of 2026-10-09: a first run of
  `gate.sh lint msrv_ssh ssh release` found the two defects of `podssh-ssh`
  that the Correction names, and the exec road went on through both relays
  that cut, 3 times each way, with equal digests. The second run, after
  the repairs: green, interop 184 passed, 0 failed; each road went on 3
  times each way with equal digests, a copy that SIGINT stopped (exit 130)
  went on at an offset when run again, and no temporary or side file
  stayed.
- Waits for T-251 (the decision of 2026-10-09): the plant of the Prove
  (continue one byte late; the digest must fail it).

# T-137: `podssh cp` opens a new relay session before the relay's limits

**Source:** ROADMAP M5 ("Open a new relay session before the limits of the
relay (64 MiB, 12 h)"), `docs/relay.md:690-698`; the KTM sandbox report of
2026-10-08 (`report-podssh-sandbox-KTM-2026-10-08.txt`, not in the
repository).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The relay ends a session after 64 MiB in both directions together, or after
12 h (`docs/relay.md:695-696`). A larger copy breaks in a request with
`1009 session byte cap`. T-136 continues after it, but each cut costs a
broken SSH connection, a wait and an error line, and on the exec road an
old writer can race the new one.

## Premise

- Read: the pinned contract gives the same caps
  (`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:233-235`).
- Measured in the KTM sandbox (`docs/STATUS.md:551`; the 99 s are in the
  report): `podssh proxy` received 67,107,943 bytes, then the relay closed
  with `1009 session byte cap`, 921 bytes short of 64 MiB on that side.
- Read: `podssh-relay` has a constant for the idle cut only
  (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:19-21`); `podssh-core` has its own for
  IRC, with a budget of 60 MiB and the reason for the margin
  (`crates/podssh-core/src/irc/limits.rs:88-95`).
- Read: the relay stream sees each payload byte both ways
  (`crates/podssh-ssh/src/relay_stream.rs:236`,
  `crates/podssh-ssh/src/relay_stream.rs:265-277`). Each new SSH
  connection asks again for a passphrase or a password
  (`crates/podssh-ssh/src/keys.rs:300-397`,
  `crates/podssh-ssh/src/auth.rs:410-486`).

## Approach

1. The caps (64 MiB, 12 h) and podssh's budgets (60 MiB of payload both
   ways; 11 h 30 min) go in `crates/podssh-relay/src/relay.rs`, beside
   `RELAY_IDLE_SECS`. A variable `PODSSH_SESSION_BUDGET` can lower the byte
   budget (a relay with smaller caps, the tests), never raise it; add it to
   `crates/podssh-cli/src/man/facts.rs:46-292`.
2. Count the payload bytes both ways in the relay stream (an atomic counter
   beside `RelayStatus`), and keep the session's start time.
3. Invariant: no session passes a budget. Before a data request that would
   pass one: end the request in flight, close the SFTP handle (or send EOF
   on the exec road), close the session, open a new one, and continue at
   the offset (T-136). Close, then open: one connection at a time
   (`AGENTS.md` rule 2).
4. Keep the key or the password that worked in memory (`Zeroizing`) for
   this run only, and offer it first on the next session.
5. Only the relay transport counts: `--direct` has no cap. With `-J`, the
   one relay session carries the whole chain.
6. A "Session limits" item in the manual's relay section
   (`crates/podssh-cli/src/man/facts.rs:328-488`), from the constants;
   `docs/relay.md` and `docs/cli.md`. T-155 does the same for the
   resumable layer of M6; this entry needs no M6 work.

## Decision

Recommendation: a budget of 60 MiB counted by podssh, as `podssh-core`
uses for IRC: the relay counts bytes that podssh has not yet received, and
can hold 2 MiB queued (`docs/relay.md:818`). Waiting for `1009` (T-136
alone) lost: each cut breaks a request in flight. Credentials stay in
memory for the run, never on disk; asking again lost: a 200 MiB copy would
ask four times, and with no terminal it could not ask at all.

2026-10-09, the rest of it. **The check** comes before each data request:
an SFTP write or read, a piece of a copy up by exec, or a piece that a far
`cat` sends down; each with 64 KiB of room for the framing of SSH and SFTP.
**A spent session** ends the attempt with its own cause, and the copy goes
on over a new session at once, with no wait and no attempt counted, unless
the attempt moved no byte. **`PODSSH_SESSION_BUDGET`** takes a whole number
of bytes of 1 MiB or more; a smaller or other value is ignored, so a typing
error cannot make each request a new session. **The memory of a login**
keeps the decrypted key and the password, never the passphrase, in podssh's
own process, wiped on drop; it forgets a password that the server no longer
takes.

## Prove

```sh
cargo test -p podssh-relay -- budget       # the caps and the budgets, in order
cargo test -p podssh-ssh -- relay_count    # the counter sees both directions
sh scripts/dev.sh check                    # interop-cp.sh through a small cap
```

A new stand-in relay mode closes with `1009` at 4,000,000 bytes counted in
both directions, as the relay counts (`docs/relay.md:696`). With
`PODSSH_SESSION_BUDGET=3000000`, an upload and a download of 10,000,000
bytes finish with equal digests, no `1009` on stderr, and 4 sessions or
more. Plant: count one direction only; the upload then meets `1009`.

## Correction

2026-10-09. **Step 3's "close the SFTP handle (or send EOF on the exec
road)"**: by exec, the copy stops sending and closes the session; the far
`cat` ends with it, and the next attempt waits until the far file stands
still (T-136). **The Prove's mode** of the stand-in relay is T-136's
`closeall:BYTES:CODE`. **Step 4 also needed a type** in `podssh-ssh`:
`crates/podssh-ssh/src/remember.rs`, through `Options::remembered`.
**Clippy's limit of 7 arguments**: the four functions that copy a file take
the meter as an eighth, and say so with an `allow`, as `podssh-ws` does.

## Done

2026-10-09, in the commit "podssh cp opens a new relay session before the
relay's limits, and logs in as the first session did".

- `crates/podssh-relay/src/relay.rs`: the caps (64 MiB, 12 h), podssh's
  budgets (60 MiB, 11 h 30 min) and `byte_budget`, with
  `PODSSH_SESSION_BUDGET`. `crates/podssh-ssh/src/relay_stream.rs`: the
  status counts the payload bytes both ways, and the session's age.
- `crates/podssh-cli/src/cp/link.rs`: the `Meter` of each link; the four
  functions that copy a file check it before each data request, and
  `crates/podssh-cli/src/cp/session.rs` opens a new session at once when a
  session is spent.
- `crates/podssh-ssh/src/remember.rs`: the key that a passphrase opened and
  the password that the server took, for the run; `keys.rs` and `auth.rs`
  offer them first.
- `scripts/interop-resume.sh`: 10,000,000 bytes up and down with a budget
  of 3,000,000 through a stand-in relay that ends each session at 4,000,000
  bytes with 1009; and an encrypted key over the sessions that a relay cuts,
  with a count of the questions.
- The manual (`PODSSH_SESSION_BUDGET`; "Session limits" in THE RELAY),
  `docs/relay.md` and `docs/cli.md`.
- Prove, native: `cargo test -p podssh-relay -- budget`: 2 passed;
  `cargo test -p podssh-ssh -- relay_count`: 1 passed (1000 bytes out, a
  keepalive and 500 bytes in count 1500); the tests of the meter and of the
  memory of a login; `cargo test --no-fail-fast`: 919 passed, 0 failed, 20 ignored.
- Waits for T-251 (the decision of 2026-10-09): the run in the build image
  of the cases of `scripts/interop-resume.sh` above (CI runs them at each
  push), and the plant of the Prove (count one direction only; the upload
  must then meet 1009).

# T-138: `podssh mv`: copy, verify, delete, and say first that it is not atomic

**Source:** ROADMAP M5 ("Across hosts, `mv` is copy, verify, delete; podssh
says first that it is not atomic"); the description of `mv` in
`crates/podssh-cli/src/flags.rs:453-454`.
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh mv` exits 70 today. A move between two hosts cannot be atomic: if
podssh stops between the copy and the delete, the file is in two places; if
it deletes before the copy is complete and correct, the file is lost. The
user must know this before the move starts.

## Premise

- Measured on `3ee70dc`, offline: `podssh mv --timeout 30s a b` exits 70
  (`'mv' is not implemented yet; nothing was done.`).
- Read: `mv` shares `CP_FLAGS` (`crates/podssh-cli/src/flags.rs:453-454`),
  so the operands and options of T-134 apply.
- Measured (T-133's offline probe): `posix-rename@openssh.com` replaces in
  one step; `SSH_FXP_RENAME` refuses an existing target.
- Read: the attributes of SFTP version 3 carry no inode number, so a `stat`
  cannot show that two paths name one file.

## Approach

1. Same host, port and user: rename with `posix-rename@openssh.com`, which
   is atomic; without it, T-134's rule. No byte moves.
2. Across hosts: before any byte moves, one line on stderr, for example:
   "podssh mv: SRC and DST are on different hosts: this is a copy, a digest
   check, then a delete of SRC; it is not atomic." Then T-134's copy.
3. Invariant: the source goes only after the digests matched, the rename to
   the destination succeeded, and a new `stat` of the source equals the one
   taken before the copy (size and mtime). Else keep it, exit non-zero, and
   say why.
4. Refuse (exit 64, nothing done) when both operands name one file: the
   same host, port and user, and the same `REALPATH` (locally,
   `std::fs::canonicalize`).
5. A delete that fails after a verified copy: exit 70 with "the copy is
   complete and verified; SRC was not removed: REASON". The data is then in
   two places, never in none.
6. Directories wait for T-143 (exit 64); two local paths exit 64 (T-134).
7. Same commit: the `mv` row of `VERB_OWNER`
   (`crates/podssh-cli/src/flags.rs` line 436 at `8848781`), the manual,
   `docs/cli.md` and `docs/STATUS.md:228`.

## Decision

2026-10-09. **Exit codes**: a source that changed during the move is 66,
the code that T-134 gives a file that changed while it was read; a delete
that fails after a verified copy is 70, as step 5 says. **The notice** goes
through the log at its normal level, so `-q` silences it as it silences
each message of podssh; a line that `-q` cannot silence lost, as `-q` says
"no messages from podssh itself". Within one server there is no notice,
unless the server could not rename. **One file named twice** is found as
typed before anything connects, then by the server's own answer
(`realpath`, or `test -ef` by exec); `std::fs::canonicalize` has no use
here, as no move has both operands on this host. **Within one server by
exec**, `mv -f` renames, and moves across two file systems by itself; a
copy through this host lost, as it carries bytes that the server can move
alone. **A rename that SFTP fails with `SSH_FX_FAILURE`** (two file
systems) becomes a copy and a delete, said first; the other statuses (no
such file, permission denied) are the move's answer.

## Prove

```sh
cargo test -p podssh-cli --test cp_args -- mv   # one file named twice, two local paths
sh scripts/dev.sh check                         # scripts/interop-cp.sh: the mv cases
```

In the gate, moves up and down remove the source only after equal digests.
The notice is the first line on stderr, before the `-v` line that opens the
transfer. `mv host:a host:./a` exits 64 and `a` stays as it was. A source
that grows during a 50 MB move through the stand-in relay stays, and the
exit is not zero. Plant: delete before the digest check; with the server of
T-134 that flips a byte, the source is then lost and the test fails.

## Correction

2026-10-09. **Step 3's stat** is more than the size and the time of
change: here the same file (the device and inode; on Windows, when it was
made), by exec the same line of `ls -lnid` (its time has minutes only, so
the inode is in it), and the same bytes where a digest command runs on the
source's side. **Step 6**: a directory exits 66, as for `cp` ("not a
regular file"): a far path is known only after the connection, and 64 says
that podssh did nothing. **A move between two servers** removes the source
in a third connection, after the copy up. **`--jsonl`** adds
`source_removed` to each `done` object, and a rename has no digest. **The
Prove's growing source** needs no stand-in relay: a writer that appends
while the move runs, over `--direct` to the gate's OpenSSH, meets T-134's
check of the size and time after the read. **The Prove's plant** is the
digest comparison that always agrees (`crates/podssh-cli/src/cp/transfer.rs`),
which removes the source with no verified copy, as a delete before the
check would. **`binary_streams.rs`** used `mv a` for clap's count error;
since `mv` takes any count, as `cp` does, no verb has one, and
`crates/podssh-cli/src/refuse.rs` tests that message.

## Done

2026-10-09, in the commit "podssh mv moves files: a rename within one
server, else a verified copy and then the delete".

- `crates/podssh-cli/src/cp/moving.rs`: the notice, one file named twice
  (as typed, then by the server), the state of a source before its copy,
  its removal only while it is still that file, and the rename within one
  server, with the fallback to a copy and a delete.
- `crates/podssh-cli/src/cp/link.rs`: the connection and its road, out of
  the session, so that a rename or a delete opens its own. `mod.rs`:
  `run_cp` for both verbs, `source_removed` in `--jsonl`, and the sessions
  that copy, rename and remove. `transfer.rs`: `Done` has `removed` and a
  digest that a rename has not; `byexec.rs`: `listing`, `same_file` and
  `delete`.
- `mv` takes any count of paths, as `cp` does; `VERB_OWNER` keeps `chat`.
- Tests: `cp_args.rs` (each refusal, one file named twice, the notice as
  the first line, and none with `-q` or within one server), 3 unit tests of
  `moving.rs` and one of `refuse.rs`; `non_interactive.rs`, `flag_table.rs`
  and `binary_streams.rs` as `mv` works. `scripts/interop-mv.sh`, sourced
  by `scripts/interop-cp.sh`.
- `docs/cli.md` (a section of `mv`, its exit codes), the manual (`MV`, the
  exit rows), `README.md`, `AGENTS.md` and `docs/STATUS.md`.
- Prove: `cargo test -p podssh-cli --test cp_args -- mv`: 2 passed. In the
  build image, `sh scripts/gate.sh lint msrv_ssh ssh release`: green;
  interop 178 passed, 0 failed, the 18 cases of `mv` among them: up and
  down on SFTP and by exec, each source gone after equal digests and the
  notice first on stderr; a rename within one server, with no notice; one
  file named twice, 64; through the flipping server, 70 each way and the
  source stays; a source that grows, 66 and it stays; a source that cannot
  be removed, 70 and the data in both places; server to server; `--jsonl`.
  Planted on the image's copy of the tree, the digest comparison that
  always agrees: the move up through the flipping server exits 0 and its
  source is lost, and that case fails; the move down exits 66, because the
  far source's bytes, read again before the delete, differ from the copy's.

# T-139: `podssh scp` and `podssh sftp` with the command lines of OpenSSH

**Source:** `docs/cli.md:69-74` (`-P` is the port for `scp` and `sftp`);
GitHub #23 (cubic's `scp` command) and GitHub #22 (the port forms of copy
tools), read in the issues; the usage of OpenSSH 10.3p1, measured here.
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

`podssh scp` and `podssh sftp` are other names of `cp`, with `cp`'s flags.
`scp -o Port=2222 a host:b` and `sftp -b batch host` get "unknown flag"
(exit 64), and `podssh sftp host` is refused because `cp` wants two paths.
Where podssh must replace them, OpenSSH's own `scp` and `sftp` cannot run
(no user database entry, `docs/target-environment.md:40-44`).

## Premise

- Measured on `3ee70dc`, offline, with no terminal:
  `podssh scp --timeout 30s -o Port=2222 a host:b` exits 64 with
  `unknown flag '-o'`, and so do `-J`, `-q`, `-3` and `sftp -b`.
  `podssh sftp --timeout 30s user@host` exits 64 with "podssh cp: the right
  number of arguments was not given." (it names `cp`).
- Measured on 2026-10-08, offline: the usage of OpenSSH 10.3p1 (Git for
  Windows; both exit 1 on a usage error). `scp` has the switches
  `-346ABCOpqRrsTv` and the values `-c -D -F -i -J -l -o -P -S -X`; `sftp`
  has the switches `-46AaCfNpqrv` and the values
  `-B -b -c -D -F -i -J -l -o -P -R -S -s -X`.
- Read: `-s`, `-R` and `-B` are switches on `scp` and take a value on
  `sftp`; one table cannot hold both, as `-P` showed for `ssh` and `cp`
  (`crates/podssh-cli/src/tree.rs:7-12`). Tests pin the names
  (`crates/podssh-cli/tests/tree.rs` line 48 at `bf42e84`,
  `crates/podssh-cli/tests/plants.rs` lines 209-216 at `bf42e84`,
  `crates/podssh-cli/src/suggest.rs` lines 310-311 at `bf42e84`).

## Approach

1. `scp` and `sftp` become verbs with their own tables (`SCP_FLAGS`,
   `SFTP_FLAGS`, `crates/podssh-cli/src/flags.rs`); `cp` keeps the name `cp`
   only. Each letter above has a row: supported, accepted, or refused by
   name with what to use instead, as T-016 did for `ssh`; reviewed sets as
   `SSH_SHORT_FLAGS` (`crates/podssh-cli/tests/flag_table.rs:13-29`).
2. Supported on T-134's path: `-P`, `-i`, `-o`, `-J`, `-F`, `-4`, `-6`,
   `-C`, `-q`, `-v`; on `scp`, `-B` (`BatchMode=yes`); on `sftp`, `-b`
   (step 5), `-f` (`fsync@openssh.com`), `-s NAME` (the subsystem) and
   `-N`. Refused until their entries: `-r` (T-143), `-p` (T-146), `-l`
   (T-145), `-a` (T-136), `-X`, and `-B` and `-R` on `sftp` (T-140).
3. Refused by name: `-S`, `-D`, `-O` (podssh uses SFTP or T-135), `-A`
   (T-036), `-c` (as on `ssh`), and `-R` on `scp` (it needs `scp` and a key
   on the first host). Accepted with no effect: `-T`, `-s` on `scp`, and
   `-3` (podssh copies between two hosts through itself).
4. Operands as OpenSSH reads them: `[user@]host:[path]`, the `scp://` and
   `sftp://` forms with a port, `[v6]:path` (T-007); a `:` after a `/` is
   local.
5. `sftp -b FILE` (or `-b -`): `get`, `put`, `reget`, `reput`, `rename`,
   `rm`, `mkdir`, `rmdir`, `ls`, `cd`, `lcd`, `pwd`, `lpwd`, `chmod`, `df`,
   `bye`; a leading `-` goes on after an error. The same commands at a
   prompt on a terminal; with no terminal and no `-b`, exit 64.
6. Same commit: `PodUtils/podssh:crates/podssh-cli/src/help.rs:234-275`, the manual and its
   examples, `docs/cli.md`.

## Decision

Recommendation: `scp` and `sftp` get no `--timeout` row, as in OpenSSH, so
the gate of `crates/podssh-cli/src/dispatch.rs:406-433` skips them; T-133's
limits keep each wait finite. Usage errors stay 64 (`docs/cli.md:8249-8252`)
where OpenSSH gives 1; a script that tests for "not zero" works with both.
`--timeout` required with no terminal, as for `cp`, lost: each script that
runs `scp` in a pipe would exit 64 under `podssh scp`.

## Prove

```sh
cargo test -p podssh-cli --test flag_table   # the reviewed letters of scp and sftp
cargo test -p podssh-cli --test scp_args     # operands, URIs, -P, refusals by name
sh scripts/dev.sh check                      # interop-cp.sh: podssh scp and sftp -b
```

No letter of the two usage lines gives "unknown flag". In the gate,
`podssh scp -P 2201` copies with equal digests, and an `sftp -b` batch
leaves the same files as OpenSSH's own `sftp` with the same batch (the
image has the client since T-238, `openssh-client-default` at
`scripts/interop.sh:24-25`). Plant: remove one row; the
reviewed-set test must fail.

## Correction

2026-10-09. **`-a` on `sftp`** (step 2) is accepted, not refused: since
T-136 a copy goes on by itself from its own side file, which is what `-a`
asks. **`-f` and `-N`** are accepted too: podssh flushes each file where
the server can, and its batch is not quiet. **`scp -B`** is `BatchMode=yes`
through the options of `ssh`. **Step 4's URIs** are read as OpenSSH's
`parse_uri` reads them (read in its `misc.c`): the path after the first
`/` is under the login directory and `//` makes it absolute; the user and
the path are percent-decoded; the port is the operand's own, so two ports
are two servers. `cp` and `mv` take URIs too. **Step 5** adds `help`,
`version`, `exit` and `quit`, patterns in the last name of `rm` and `get`,
and `df` through `statvfs@openssh.com`
(`crates/podssh-ssh/src/sftp/mod.rs`); `reget` and `reput` are `get` and
`put`, which go on by themselves. The local commands and `ln`, `chown`,
`chgrp` are refused by name. **`sftp -s`** names a subsystem; a path to a
server program is not run. **The help of a refusal** listed each verb on a
line, so its test's limit of 18 lines now follows the count of the verbs.

## Done

2026-10-09, in the commit "podssh scp and podssh sftp take the command
lines of OpenSSH's".

- `crates/podssh-cli/src/flags/scp.rs`: `SCP_FLAGS` and `SFTP_FLAGS`, a row
  for each letter of OpenSSH 10.3p1's usage; `scp` and `sftp` are verbs of
  their own, and `cp` has no alias.
- `crates/podssh-cli/src/cp/operand.rs`: `scp://` and `sftp://` operands
  with a port; `run_cp` names the verb that the user typed.
- `crates/podssh-cli/src/sftp/`: the destination, the batch and the prompt
  (`mod.rs`), the lines and their commands (`commands.rs`), and each
  command against the session (`run.rs`); `get` and `put` copy through
  `crates/podssh-cli/src/cp/bysftp.rs`. `crates/podssh-cli/src/cp/link.rs`
  opens a session for SFTP only, on a named subsystem.
- `podssh-ssh`: `Sftp::open_named` and `Sftp::statvfs`.
- Tests: `tests/scp_args.rs` (each refused letter of both verbs, by name;
  the supported and accepted letters, URIs and `--direct` go on to connect
  with no `--timeout`; `sftp` with no destination, with no terminal and no
  `-b`, and with a batch that cannot be read); the reviewed letter sets in
  `tests/flag_table.rs`; unit tests of the URIs, the lines, the quoting,
  the patterns and the long listing. The tests that pinned `scp` and `sftp`
  as names of `cp` now pin the verbs. `scripts/interop-sftp.sh`, sourced by
  `scripts/interop-cp.sh`: `scp -B` up, `scp` from a URI down, an `sftp -b`
  batch of each command with `-` and `@`, a batch that a failed command
  ends, and a destination that names a file.
- The manual (the notes of `scp` and `sftp`), `docs/cli.md`, `README.md`,
  `AGENTS.md` and `docs/STATUS.md`.
- Prove, native: `cargo test -p podssh-cli --test flag_table`: 7 passed;
  `cargo test -p podssh-cli --test scp_args`: 5 passed;
  `cargo test --no-fail-fast`: 932 passed, 0 failed, 20 ignored.
- Waits for T-251 (the decision of 2026-10-09): `scripts/interop-sftp.sh`
  in the build image (CI runs it at each push), its comparison with
  OpenSSH's own `sftp` on the same batch, and the plant (remove one row;
  the reviewed-set test must fail).

# T-140: Pipelined SFTP

**Source:** GitHub #21 and GitHub #18 (lablup/bssh: 255 KiB chunks, up to
64 requests in flight,
`lablup/bssh:crates/bssh-russh-sftp/patches/pipelined-file-io.patch`, read
in the issues).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A client that waits for each reply before it sends the next request moves
one request per round trip. Through a CONNECT proxy and the relay a round
trip is long, so such a copy uses a small part of what the path carries.

## Premise

- Measured (T-133's offline probe): OpenSSH's `sftp-server` takes reads and
  writes of 261120 bytes, the 255 KiB that bssh uses.
- Read: podssh gives the server an SSH window of 512 KiB
  (`crates/podssh-ssh/src/run.rs:34`), so a download has 512 KiB in flight
  at most, whatever the number of requests: two reads of 255 KiB fill it.
- Read: the comment on the window quoted a row of the reverse close codes
  (1 MiB queued, `1011`, a dropped frame;
  `crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:185`). T-024
  corrected it to the forward path's rule
  (`crates/podssh-ssh/src/run.rs:30-33`): `docs/relay.md:829-841` gives
  2 MiB, `1013` and no drop. The window can grow only after that is
  settled; T-062 measures the `1013`.
- Measured in two sandboxes (`docs/STATUS.md:550`): 20 MiB through the
  relay with `podssh proxy` (no SSH window in the path) at 0.5 to 0.7 MB/s
  through a CONNECT proxy, and 1.8 to 6.9 MiB/s with no proxy. SFTP through
  the relay is not measured.

## Approach

1. Measure first, with T-157's committed method: a get and a put of 20 MiB
   through the relay with 1, 2, 4 and 16 requests in flight, of 32 KiB and
   of 255 KiB. Record the figures in `docs/STATUS.md`.
2. Keep up to N requests in flight, N from that measurement. Invariant: the
   bytes in flight never pass our window (download) or the server's window
   (upload).
3. Replies can come in any order. T-136's offset is the end of the
   contiguous acknowledged part, never the far file's size.
4. After a failed request, send no new one; wait for the others within
   T-133's reply limit, then report the first error.
5. `podssh sftp -R` and `-B` (T-139) set N and the size.

## Decision

2026-10-12, the calls made in the work:

- The requests in flight are in `crates/podssh-ssh/src/sftp/pipeline.rs`
  (`Reads`, `Writes`, `Pipeline`), which `cp`, `mv`, `scp`, `sftp` and the
  second read of a far digest use. Each block comes out in the file's
  order (a queue in the order of the requests), so the part that a write
  acknowledged is always contiguous, and the next attempt writes on at its
  end; a short read asks for its rest before the blocks after it.
- The limit of each wait runs from the last reply, not from each request's
  start: a request behind others on a slow link is not failed for their
  bytes. russh-sftp's own limit on each request, from its start, is then a
  backstop of 64 times the limit, which each wait of podssh bounds first.
- The bound is 512 KiB in flight both ways, the window that podssh gives a
  server (`crates/podssh-ssh/src/run.rs:34`). The server's window, which
  an upload's invariant names, is not known through russh; russh never
  sends past it, so a write beyond it waits in podssh, not on the wire.
- The default is OpenSSH's: 64 requests, each of the server's size, as many
  as the window holds: 2 of OpenSSH's 255 KiB, 16 of 32 KiB. The
  measurement through a round trip of 100 ms gives 2.74 / 1.77 MiB/s for 2
  x 255 KiB and 3.39 / 1.84 for 16 x 32 KiB, so the server's size stays.
- The relay's meter (T-137) passes a request only while the session may
  carry its bytes and a window more, which the requests in flight may still
  bring.
- The measurement went through the stand-in relay with 50 ms each way, not
  the live relay: `podssh sftp` reads `node://NAME` as the host `node`, and
  the live relay reaches the test's server only as a node; T-296, new, makes
  `cp`, `scp` and `sftp` name a node, and its Prove runs the cell. The
  test's SSH server gained the subsystem `sftp` (OpenSSH's `sftp-server`).
- The tests are in `crates/podssh-ssh/tests/sftp_pipeline.rs`, not
  `sftp_client.rs`, which would pass 500 lines; their names hold
  `pipelined` and `window`. `sftp -R`, `-B` and `-X`, and `scp -X`, take
  OpenSSH's forms.

## Prove

```sh
cargo test -p podssh-ssh --test sftp_client -- pipelined   # replies out of order, equal digests
cargo test -p podssh-ssh --test sftp_client -- window      # never above 512 KiB in flight
```

The pipelined test reorders the replies of a real `sftp-server` through a
stream double and compares the digests. The window test counts the bytes in
flight. A new row of `docs/STATUS.md` gives the throughput for each N.
Plant: take the offset from the far file's size; a test with one failed
early write then fails its digest.

## Done

2026-10-12. `crates/podssh-ssh/src/sftp/pipeline.rs`, used by
`crates/podssh-cli/src/cp/bysftp.rs` and `crates/podssh-cli/src/cp/digest.rs`;
the flags in `crates/podssh-cli/src/flags/scp.rs`, read by
`crates/podssh-cli/src/cp/pipe.rs`. `cargo test -p podssh-ssh --test
sftp_pipeline`: 5 passed, against Git for Windows' `sftp-server` through a
double that reorders, cuts and fails replies: copies through replies out of
order agree with the disk (more than 10 replies out of order, more than 2
requests in flight); a short read is asked again for its rest; never more
than 512 KiB in flight, and 16 or 4 requests of 32 KiB as asked; one request
at a time when asked; a failed write leaves the acknowledged part at the
end of the write before it while the far file is longer, and a second
attempt from there makes the file whole. `cargo test -p podssh-cli --test
copy_pipeline`: 2 passed (`cp` up and down, and `sftp` put and get with
`-R`, `-B` and `-X`, against the test's server, whose subsystem `sftp` runs
`sftp-server`); `--test scp_args`: 6 passed, with refusals that name the
flag. Planted defects: the acknowledged part taken from the far end after
a failure (the test of the failed write failed: 294912 for 32768); blocks
handed on as their replies came (the test of replies out of order failed).
The measurement: `docs/STATUS.md`, "Throughput, measured": through a round
trip of 100 ms, 0.22 MiB/s with one request of 32 KiB, 2.74 / 1.77 with the
default for OpenSSH. The live relay's figure waits for T-296.

# T-141: Parallel transfer in chunks

**Source:** GitHub #21 (parsync: parallel transfer in chunks with a chosen
concurrency, `AlpinDale/parsync:src/sync.rs`, read in the issue).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

One stream carries one copy at a time, and one relay session carries 60 MiB
at most (T-137). A large file, or many small files, take the time of one
stream.

## Premise

- Read: `AGENTS.md` rule 2 allows one outbound connection. Several channels
  in one SSH connection keep the rule; several relay sessions at once do
  not. The operator accepted more than one outbound connection for the iroh
  road (`docs/design.md:1762-1765`), and on 2026-10-08 for one copy when the
  user asks (`docs/decisions.md`).
- Read: the cap of 64 MiB is for each session (`docs/relay.md:696`).
- Not measured: whether one relay session, or the path itself, limits the
  rate. T-157 measures it.

## Approach

1. Split a file into chunks of 8 MiB at fixed offsets. Each chunk is a task
   with its own SFTP handle, or its own exec channel (T-135), in the one SSH
   connection.
2. At most K tasks (`--parallel K`); K is 1 until a measurement shows a
   gain.
3. Each task writes into T-134's temporary file at its offset. T-136's side
   file keeps a map of the finished chunks.
4. Invariant: the digest of T-134 covers the whole file after the last
   chunk; no rename before it.
5. Many small files: the same K tasks, one file each.
6. T-137's budget counts the whole connection: a new session waits until
   each task ends its chunk.

## Decision

Recommendation: parallel channels in one connection first. Several relay
sessions at once are allowed when the user asks (the operator's ruling of 2026-10-08): a
flag sets the number, and the default is 1. Add that flag after a
measurement (T-157) shows the gain of the channels.

2026-10-12, the calls made in the work:

- The tasks are in `crates/podssh-cli/src/cp/chunks.rs`: each opens an SFTP
  session of its own, so a channel and a window of its own, in the one
  connection, and takes chunks of 8 MiB in turn; a chunk that a task ends
  goes into the side file at once (`Progress::finish_chunk`), whose offset
  moves over the chunks done next to it.
- Through the relay the tasks share 1.5 MiB in flight, three windows,
  below the 2 MiB queued that close a session (`1013`): each task keeps
  1.5 MiB / K. On a direct connection each keeps its own 512 KiB.
- A task takes a chunk only while the relay session may carry it whole,
  with the tasks' room more; then each task ends its chunk, and the next
  session goes on with the chunks left (T-137).
- The digest of a copy up is read from the source after the last chunk, and
  the source must be as it was; a copy down hashes the temporary file.
- The measurement shows a gain (1.55 times down, 1.34 times up through the
  stand-in with 50 ms each way, at K = 4): the flag is there, and the
  default stays 1, as the Decision said; several channels are the user's
  choice.
- The copy by exec goes in one stream and says so: writing at an offset
  needs `dd`, which the probe of T-135 does not ask for.
- Many small files with K tasks (step 5) need the retries of one file
  (`crates/podssh-cli/src/cp/session.rs`, `attempts`) to run for several
  files on one connection at once: T-297, new.

## Prove

```sh
cargo test -p podssh-cli --test cp_parallel   # the chunk plan, the map, chunks out of order
sh scripts/dev.sh check                       # interop-cp.sh: --parallel 4, equal digests
```

A row of `docs/STATUS.md` gives the throughput with K = 1 and K = 4 by
T-157's method. Plant: give two chunks the same offset; the digest check
must fail.

## Done

2026-10-12. `crates/podssh-cli/src/cp/chunks.rs`, from
`crates/podssh-cli/src/cp/bysftp.rs` when `--parallel K` (K > 1) meets a file
of more than one chunk; the map of chunks in `crates/podssh-cli/src/cp/resume.rs`.
`cargo test -p podssh-cli --test cp_parallel`: 2 passed: 25 MiB and a part
go up with 4 tasks and down with 3, and agree with the disk, against the
test's server and its `sftp-server`; a file of one chunk goes in one stream;
`--parallel 0`, `17` and `x` are refused (64). The unit tests: the chunk
plan covers the file once; the tasks share the room of a relay session; the
map of chunks done out of order moves the offset and survives a new run.
In the build image, `scripts/interop.sh` against OpenSSH: `cp.parallel.up`,
`cp.parallel.down` (25000000 bytes, equal digests) and `cp.parallel.flip`
(the subsystem that flips a byte: exit 70, the destination as it was).
Planted defect: two chunks at one offset; the copy up failed, "the digests
differ", and the destination was not changed. The measurement:
`docs/STATUS.md`, "Throughput, measured". Step 5 is T-297.

# T-142: Delta copy: only the blocks that changed

**Source:** GitHub #21 (parsync's signature, matcher and patch,
`AlpinDale/parsync:src/delta/`, read in the issue).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

A copy over an older version of the same file sends each byte again.
Through the relay that costs a new session for each 60 MiB (T-137), at 0.5
to 0.7 MB/s in the KTM sandbox (`docs/STATUS.md:550`).

## Premise

- Measured (T-133's offline probe): OpenSSH's `sftp-server` offers no digest
  of a range, and offers `copy-data`, a copy inside the server.
- Read: a rolling delta (moved and inserted data) needs code on both sides:
  signatures where the old file is, matching where the new one is. Against
  a standard server, podssh controls one side only.
- Read: the exec road runs a digest tool on the far side after a probe
  (T-135).

## Approach

1. Fixed blocks of 1 MiB, with a standard server: get the SHA-256 of each
   block of the old file (exec: `dd if=F bs=1048576 skip=N count=1` into
   the probed digest tool, or T-150's request), compare them with the local
   blocks, and plan the blocks to send.
2. Make the temporary file from the old one inside the server
   (`copy-data`), write only the changed blocks, set the size, then T-134's
   digest check and rename.
3. A rolling delta only between two podssh ends (T-150), where podssh runs
   on both sides.
4. `--delta` turns it on; the full copy stays the default until a
   measurement shows the gain.
5. Invariant: the digest of the whole file decides. A mismatch after a
   delta falls back once to a full copy, and says so.

## Decision

Recommendation: fixed blocks with a standard server, and a rolling delta
only between podssh ends. A probed `rsync` on the far side lost: podssh
would have to speak rsync's large protocol, which changes between versions,
where fixed blocks need only `dd` and a digest tool.

2026-10-12, the calls made in the work: `crates/podssh-cli/src/cp/delta.rs`.
One command reads each far block, a loop of `dd` into the first digest
tool that the server has, after a marker line, so that a banner of the
login is never taken for a digest; a command per block would cost a round
trip each. The far file's digests and the local ones make the plan; for a
copy down the old version is the local file, copied on this disk into the
temporary file. A copy that broke goes on in full where it was (its side
file), not by blocks. The rolling delta between podssh ends (step 3) is
T-150's, which is parked. The measurement shows the gain in bytes (1 MiB of
20 sent), but `--delta` needs exec, `dd` and, up, `copy-data`, and reads
the whole far file: the full copy stays the default, and the flag is the
user's choice.

## Prove

```sh
cargo test -p podssh-cli --test cp_delta   # the plan: equal, changed, grown and shrunk files
sh scripts/dev.sh check                    # interop-cp.sh: 20 MiB with 1 MiB changed
```

In the gate, the second copy of the changed file sends less than 3 MiB of
payload (T-137's counter, shown at `-v`), and the digests are equal. Plant:
compare the blocks by size only; the changed block is then not sent, and
the final digest check must fail the copy.

## Correction

The plant's last words assumed no fallback. With step 5's fallback, the
digest check fails the delta, and a full copy follows and succeeds: the
check of the gate fails on that ("a full copy follows"), not on the copy's
exit.

## Done

2026-10-12. `cargo test -p podssh-cli --test cp_delta`: 5 passed (an equal
file sends no block; a changed block is the only one sent; a grown file
sends its new blocks and its changed last one; a shrunk file keeps its
blocks and its size cuts the rest; the local blocks are the digest of each
MiB); the unit tests read the script's digests after its marker and keep
the script free of a single quote. In the build image, `scripts/interop.sh`
against OpenSSH: `cp.delta.up`, 1048576 bytes sent of 20 MiB, and
`cp.delta.down`, 1048576 bytes fetched, each with equal digests and no full
copy. Planted defect: blocks compared by their presence only; both checks
failed, as no block went and a full copy followed. `-v` says the blocks
sent and their bytes; `docs/cli.md` and `docs/STATUS.md` say the rest.

# T-143: Copy directories: `-r`, `--exclude`, an ignore file, `--dry-run`

**Source:** the `-r` row (`crates/podssh-cli/src/flags/copy.rs:57-58`);
GitHub #21 (syq's `--dry-run`, parsync's `--exclude`, slingshot's copy with
no build output) and GitHub #18 (quic-ssh's `qsh cp -r`), read in the
issues.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

T-134 copies files, not trees. A tree needs a shell loop, which a cage may
not have. `-r` is a row of the table today; T-134 makes it refuse until
this entry, so that it is never a flag that does nothing.

## Premise

- Read, at `6483366`: `-r` is supported in `crates/podssh-cli/src/flags.rs`
  lines 251-252, and nothing reads it (`crates/podssh-cli/src/tree.rs`
  lines 351-365).
- Read: SFTP version 3 has `OPENDIR`, `READDIR`, `MKDIR`, `LSTAT`,
  `READLINK` and `SYMLINK`.
- Not verified here: OpenSSH's `scp` once wrote files that a malicious
  server named (CVE-2019-6111); a client must check each name that it gets.

## Approach

1. Walk the source depth first with `lstat`, 64 levels at most. Locally,
   refuse a directory seen twice (the same device and inode): a loop.
2. Invariant: each name from `READDIR` is one component. Refuse `.`, `..`,
   a `/`, a NUL, and on Windows `\`, `:` and device names. Nothing is
   written outside the target.
3. Copy a symbolic link as a link (Decision). Skip devices, FIFOs and
   sockets with a note; the exit is then not zero.
4. Each file goes through T-134 (temporary name, digest, rename). A
   directory gets its mode after its files.
5. `--exclude PATTERN` (repeatable) and `--exclude-from FILE`: `*` and `?`
   inside one component; a pattern with a `/` matches the path from the
   root of the copy; `*` never matches `/`.
6. `--dry-run`: one line on stdout for each action (`mkdir`, `copy`,
   `skip`, and T-144's `delete`), or `--jsonl` objects. It reads the far
   side and changes nothing.
7. After an error in the tree, go on with the other files, report each
   error, and exit non-zero at the end, as `scp` does.
8. The `-r` row works again; the manual and `docs/cli.md`.

## Decision

Recommendation: copy symbolic links as links in `cp`; `podssh scp -r`
follows them, as OpenSSH's `scp -r` does (its manual says so; not measured
here), with the loop check. Following links in `cp` lost: a link to `/`
copies the whole host. The ignore file is read only when `--exclude-from`
names it. A fixed file name read on each run lost: it changes what is
copied with no word on the command line.

## Prove

```sh
cargo test -p podssh-cli --test cp_tree   # the walk, the names, the patterns, the dry run
sh scripts/dev.sh check                   # interop-cp.sh: a tree up and down
```

The fixture tree has levels, an empty directory, a link, a FIFO and names
with a space; the `sha256sum` lists of both trees are equal. `--dry-run`
leaves both trees as they were. A wrapped `sftp-server` that sends `../x`
in `READDIR` is refused, and nothing is written outside the target. Plant:
drop the name check; that case must then fail.

## Correction

2026-10-09 (T-134): `-r` is refused by name now
(`crates/podssh-cli/src/flags/copy.rs:57-58`), and `podssh cp` copies files
(`crates/podssh-cli/src/cp/`): this entry builds on its temporary name, its
digest check and its rename for each file of a tree.

2026-11-02 (GitHub #105): step 3's "the exit is then not zero", which the
Decision gives "as `scp` does", holds for OpenSSH's `scp -O` alone. Read in
OpenSSH 10.2p1 (`openssh/openssh-portable:sftp-client.c` at the tag
`V_10_2_P1`, `upload_dir_internal` and `download_dir_internal`): `scp -r` in
its SFTP mode, the default since OpenSSH 9.0, and `sftp`'s `put -r` and
`get -r` log a device, a FIFO or a socket as "not a regular file" and go on
with no failure. T-476 makes such a skip no failure.

## Done

2026-10-12. `crates/podssh-cli/src/cp/tree.rs` (the walks, the names, the
patterns) and `crates/podssh-cli/src/cp/tree_copy.rs` (each item, through
the copy of one file with its continuation after a break). The calls made:
a far listing's `.` and `..` are passed over and each other name that is
not one component is refused before any `lstat` (70); a directory comes
before what it holds; into a directory that exists the copy goes under it;
a loop is found by canonical paths here and `realpath` there, also with no
link followed (a junction); a link on the server is made with SFTP's
`symlink` in OpenSSH's order of its two paths, and one here on Windows
needs the right to make it, else it is reported; a tree goes up or down
over SFTP only; `mv -r` removes the source after a tree copied whole; a
directory without `-r` says "a directory; -r copies it". `sftp`'s own `-r`
(its `get -r` and `put -r`) stays refused by name: T-298, new.
`cargo test -p podssh-cli --test cp_tree`: 3 passed (a tree up, into a new
name, and down, under a directory that exists, equal to the source; a dry
run says `mkdir`, `copy` and the paths and changes nothing; `--exclude` of
a name and of a path from the root; `mv -r`; a listing that names
`../escape` refused with nothing written outside the target and the rest
of the tree there; the tree flags need `-r`); the unit tests of the names,
the patterns, an exclude file and a local walk. In the build image against
OpenSSH: `cp.tree.dry_run`, `cp.tree.up` (a link a link, a FIFO skipped and
an exit not zero, the lists of digests equal) and `cp.tree.down`. Planted
defect: no check of the names; the test of `../escape` failed.

# T-144: `podssh cp --delete`: make the target a mirror

**Source:** GitHub #21 (parsync's `--delete`, its PR 12, read in the issue).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

After T-143, a second `cp -r` adds and replaces files, but it keeps the
files that the source no longer has. A mirror needs deletes, and a wrong
delete loses data that no command can bring back.

## Premise

- Read: no podssh command deletes on a far host today; T-138 deletes one
  source, after a verified copy.
- Read: T-143's `--dry-run` shows each action before it runs, and its name
  checks keep each path inside the target.

## Approach

1. `--delete` needs `-r` and a directory as the target; else exit 64.
2. Invariant: deletes run only after each copy of the run succeeded and was
   verified. One failed copy means no delete at all: say that nothing was
   deleted, and exit non-zero.
3. Delete only what the source lacks, inside the walked tree. Never delete
   an excluded name (T-143). Remove a link, never the file it points to.
4. Refuse a target that is the root of a file system or the home directory
   (exit 64).
5. `--dry-run --delete` lists each `delete` line. At the end, stderr gives
   the number of deletes; `-v` and `--jsonl` give each one.
6. The manual and `docs/cli.md`.

## Prove

```sh
cargo test -p podssh-cli --test cp_tree -- delete   # the plan, the refusals, root targets
sh scripts/dev.sh check                              # interop-cp.sh: the --delete cases
```

The fixture target has extra files, an excluded file, and a link to a file
outside it: after `--delete`, only the extra files are gone. When one copy
fails (a source file that cannot be read), nothing is deleted. Plant:
delete before the copies; the failing case must then fail the test.

## Done

2026-10-12. `crates/podssh-cli/src/cp/tree.rs` (`to_delete`) and
`crates/podssh-cli/src/cp/tree_copy.rs` (`finish_deletes`). The calls made:
the deletes of each tree wait for the end of the run, and go only when no
copy of the run failed; the target's walk follows no link, and leaves out
what the patterns name and what it cannot list; the root of a copy is
refused when it is a root of a file system or the home directory, here or
on the server (`realpath`), before anything is copied; a delete that fails
is reported, and the others go on. A tree copied again over itself keeps a
link that names the same, and replaces what else is at a link's name (the
gate's mirror check found that SFTP's `symlink` does not overwrite). `cargo test -p podssh-cli --test cp_tree
-- delete`: 3 passed (a mirror up with a dry run first, and down; nothing
deleted after a failed copy; the login directory refused, and `--delete`
without `-r`); the unit test of the deletes' order. In the build image
against OpenSSH: `cp.delete.mirror` and `cp.delete.failed`. Planted defect:
deletes after a failed copy; that test failed.

# T-145: Progress, cancellation and a bandwidth limit for copies

**Source:** GitHub #21 (MobaRust's progress and cancellation) and GitHub #25
(a bandwidth limit; syq's `greaber/syq:src/bwlimit/` in GitHub #19), read
in the issues; the `-l limit` of OpenSSH's `scp` and `sftp` (T-139).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A copy through the relay can take minutes (0.5 to 0.7 MB/s in the KTM
sandbox, `docs/STATUS.md:550`). podssh would show no progress, a Ctrl-C
would leave a temporary file with no word, and one copy can take the whole
uplink of a shared host.

## Premise

- Read: stdout carries answers only, and messages go to stderr
  (`crates/podssh-cli/src/dispatch.rs:3-7`). `cp` has a `--jsonl` row
  (`crates/podssh-cli/src/flags/copy.rs:71-72`).
- Read: `podssh ssh` handles SIGTERM and SIGHUP only with a raw terminal
  (`crates/podssh-ssh/src/terminal/termination.rs:26-93`); no copy code exists yet.
- Measured (T-139): the `scp` and `sftp` of OpenSSH 10.3p1 take
  `-l limit`. OpenSSH's manual gives the unit as Kbit/s (not read here).

## Approach

1. Progress on stderr only when stderr is a terminal: one line, rewritten
   with a carriage return, 4 times a second at most (name, bytes, percent,
   rate, time left). `-q` turns it off. Nothing in a pipe.
2. `--jsonl`: a `progress` object each second, besides T-134's `done` and
   `error`.
3. Cancellation: the first SIGINT or SIGTERM ends the request in flight,
   closes the handles, keeps the temporary file and the side file (T-136),
   names them, and exits 130. A second signal exits at once. On Windows,
   the same with Ctrl-C.
4. `-l LIMIT` in Kbit/s, as in OpenSSH: a token bucket before each data
   request. For a download it also keeps fewer requests in flight.
5. Invariant: the request size follows the limit, so that each request
   ends well inside T-133's progress limit of 60 s.
6. The manual and `docs/cli.md`.

## Decision

Recommendation: on Ctrl-C, keep the partial file for a continue (T-136),
and print its name so that the user can remove it. Removing it at once
lost: the bytes already sent would be sent again. `-l` on `cp` uses the
unit of OpenSSH (Kbit/s), so one number means the same on `cp` and `scp`.

## Prove

```sh
cargo test -p podssh-cli --test cp_progress   # the line, the rate, the token bucket
sh scripts/dev.sh check                       # interop-cp.sh: -l, SIGINT, a pipe
```

In the gate, `-l 8000` on 5,000,000 bytes takes 4.5 s or more. SIGINT
after 1 s exits 130, the temporary and side files exist, and a second run
continues. A copy in a pipe writes nothing to stdout. Plant: write the
progress to stdout; the pipe case must then fail.

## Correction

2026-10-09 (T-134): the copy code exists now
(`crates/podssh-cli/src/cp/`): with `--jsonl`, each file gives one `done` or
`error` object; the events of progress are this entry's.

2026-10-12. CI at `ebde017` failed the bucket's test in the three gate
jobs: the test made its bucket, then read the clock again, and the time
between the two gave the bucket bytes, so the first wait was a little under
250 ms. The bucket now takes the instant that it starts at
(`Bucket::of_kbits_at`), and the test gives it its own; the interop checks
`cp.limit` (5.1 s) and `cp.interrupt` passed in that run.

## Done

2026-10-12. `crates/podssh-cli/src/cp/gauge.rs` (the line and the
`progress` objects), `crates/podssh-cli/src/cp/rate.rs` (the token bucket
of `-l`, which the run's copies share, with requests of 10 s of bytes at
most and about one second of them in flight), and the interruption in
`crates/podssh-cli/src/cp/mod.rs` (`interrupted`), which names the copy's
temporary file and side file from the record that `Progress::save`
keeps. The calls made: `PODSSH_PROGRESS=line` or `off` sets the line on or
off, so that a test can show that it never reaches stdout; the line counts
the bytes of this run, not those that an earlier attempt brought; `-l`
waits in the copy's loops, before each write and after each read, which
also keeps fewer reads in flight; `sftp -l` and `scp -l` take it too.
`cargo test -p podssh-cli --test cp_progress`: 3 passed here (the line,
the rate and the time left; the bucket and the sizes under a limit; a copy
under `-l 8000` that takes 1.4 s or more, its line on stderr only, its
`progress` objects with `--jsonl`, and `-l 0` refused); the test of SIGINT
runs on Unix (130, the partial copy named, the next run goes on). In the
build image against OpenSSH: `cp.limit` (5,000,000 bytes in 4.5 s or more,
nothing on stdout) and `cp.interrupt`. Planted defect: the line on stdout;
the test of the pipe failed.

# T-146: Keep the metadata of a copy

**Source:** the `-p` row (`crates/podssh-cli/src/flags/copy.rs:22-23`);
GitHub #21 (syq's metadata: hard links, ACLs, extended attributes, sparse
files, ownership, its pull requests 777 and 778; read in the issue).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`scp -p` keeps the mode and the times of a file. `podssh cp -p` parses and
does nothing (T-134 makes it refuse until this entry). Other metadata (the
owner, hard links, the holes of sparse files) is lost with no word.

## Premise

- Read, at `6483366`: `-p` is supported in `crates/podssh-cli/src/flags.rs`
  lines 247-248, and nothing reads it (`crates/podssh-cli/src/tree.rs`
  lines 351-365).
- Read: the attributes of SFTP version 3 carry the size, uid, gid,
  permissions, atime and mtime; no ctime.
- Measured (T-133's offline probe): OpenSSH's server offers
  `hardlink@openssh.com` and `lsetstat@openssh.com`, and no request for
  extended attributes or ACLs.

## Approach

1. `-p`: set the permission bits, the access time and the modification
   time on the temporary file, before the rename. SFTP: `FSETSTAT`;
   locally: `set_permissions` and `File::set_times`; exec road: `chmod`
   and `touch -t`.
2. The owner only with `--owner`, and only when the far user is uid 0; else
   a note says that the owner was not kept.
3. Hard links inside one `-r` upload: two local names with one device and
   inode arrive as one file and a `hardlink@openssh.com` link. A far source
   shows no inode in SFTP version 3.
4. Sparse files: do not write a block of 64 KiB that is all zero, and set
   the size at the end; the far file then has holes where its file system
   allows them.
5. Extended attributes and ACLs are not kept; the manual says so.
6. The manual lists what `-p` keeps and what nothing keeps; the `-p` row
   works again.

## Decision

Recommendation: the mode and the times first (as `scp -p`), then sparse
files and hard links, and the owner only on request. Extended attributes
and ACLs lost for now: no field of SFTP version 3 carries them, and a claim
that podssh keeps them would be false.

## Prove

```sh
cargo test -p podssh-cli --test cp_meta   # the attribute plan for each option
sh scripts/dev.sh check                   # interop-cp.sh: -p, sparse files, hard links
```

In the gate, `stat -c '%a %Y'` is equal on both sides after `-p`. A sparse
file of 100 MiB with 1 MiB of data uses less than 2 MiB on the far side
(`du`). Two hard-linked names arrive as one inode. Plant: drop the mtime;
the `stat` check must then fail.

## Correction

2026-10-09 (T-134): `-p` is refused by name now
(`crates/podssh-cli/src/flags/copy.rs:22-23`); a copy keeps the source's
permission bits already, and this entry adds the times and the rest.

## Done

2026-10-12. `crates/podssh-cli/src/cp/meta.rs` (what a copy keeps: the
plan of the attributes, their setting on each side, the holes, the hard
links), `crates/podssh-cli/src/cp/byexec/keep.rs` (the copy by exec's:
`chown`, `chmod` and `touch -t` in UTC up, `stat` down), and in
`podssh-ssh` `Sftp::hardlink` and `Writes::skip`. `-p` works for `cp`,
`mv`, `scp` and `sftp` (`sftp -p`, `get -p`, `put -p`), on each road, up,
down and within one server, and with `-r` for each directory, set after
its files; `--owner` and `--sparse` are new rows of `cp` and `mv`. The
calls made: (1) `--owner` asks the side that writes to set the owner, and
says so when it refuses, in place of asking first whether the far user is
root: a user who is not root may still give a file its own group, and the
refusal is the same answer. (2) Holes up when the source has them (fewer
blocks than its size, or Windows's sparse attribute), and both ways with
`--sparse`: holes in each block of zeros of a file that has none would
give away the blocks that a program reserved, which GNU `cp`'s
`--sparse=auto` avoids too; none with `--parallel` or `--delta`, which may
write a block again, and none by exec. (3) Measured here: the
`sftp-server` of Git for Windows (Cygwin) sets a file's access time at a
rename, and at a stat, which reads the file's first bytes; so with `-p`
the times are read back after the rename and set again when they differ,
and the access time of a far source on such a server cannot be read as it
was. (4) On Windows a source's hard links are found by the volume's serial
number and the file's index (`GetFileInformationByHandle`), as the
device and the inode on Unix. `cargo test -p podssh-cli --test cp_meta`: 7
passed here (the plan of each option; `-p` up and down, the copy's own
time without it, the mode; each directory of a tree; `scp -p`, `put -p`,
`get -p` and `sftp -p`; `--sparse` each way, with each byte; two
hard-linked names as one file, and again over itself, with no temporary
name left; `--owner`); `cargo test -p podssh-ssh --test sftp_pipeline`: 7
passed (a hole is never written and counts as acknowledged, also with
replies out of order; `hardlink@openssh.com`). In the build image against OpenSSH (`scripts/interop-keep.sh`): `keep.times.up.sftp`, `keep.times.down.sftp`, `keep.times.up.exec`, `keep.times.without`, `keep.times.dirs`, `keep.sparse.up` and `keep.sparse.down` (a sparse file of 100 MiB with 1 MiB of data took 1024 KiB on each side), `keep.hardlink` (one inode) and `keep.owner.up` and `keep.owner.down` passed; `keep.times.down.exec` found the access time moved, as BusyBox's `wc -c` read the file before `stat` did: `stat` comes first now, and that check waits for CI's gate. The Unix branches of `cp_meta` in the build image, as root: 7 passed. Planted
defects: a local file's modification time dropped from its stamp: the
three tests of `-p` failed; dropped from the plan of the attributes only:
its test and the tree's failed, and the copy of a file kept its time
through the check after the rename.

2026-10-30, later: on the arm64 Mac of T-218's trial (run 41074530703) the
test of `--sparse` found each copy fully allocated (4231168 bytes of
4228901), where the Intel Mac and Linux kept the holes; the copies were made
by seeks past the end, by podssh down and by OpenSSH's `sftp-server` up. The
test now makes the sparse source first, and checks the holes only where the
source itself has them, so that a file system that keeps no hole is not
taken for a defect of podssh; each byte is checked everywhere. Linux:
`cp_meta` sparse passed, with the holes checked. The next run on the arm64
Mac (41077717450) passed with the holes checked: the same code, so the count
of blocks moves there. Each file is now synced before its blocks are
counted, as a file system may count the room that it keeps for writes not
flushed yet.

# T-147: `podssh cp --inplace`

**Source:** GitHub #21 (syq's atomic replacement and its explicit
`--inplace`, `greaber/syq:docs/reference.md`, read in the issue).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-134 writes a temporary file and renames it. That needs space for a second
copy, gives the destination a new inode (a hard link, or a process that
holds the file open, keeps the old file), and fails in a directory where
podssh may write the file but not add a name.

## Premise

- Read: T-134's rule writes beside the destination, then renames; a rename
  gives the name a new inode.
- Measured (T-133's offline probe): `posix-rename@openssh.com` replaces in
  one step on OpenSSH's server; `--inplace` does not use it.

## Approach

1. `--inplace` writes into the destination itself: open with no truncate,
   write, then set the size to the source's at the end.
2. Say first, on stderr, that a failure leaves the destination damaged.
3. Invariant: T-134's digest check still runs. A mismatch exits non-zero
   and says that the destination is damaged, never that it is unchanged.
4. Refuse a destination that is a symbolic link (exit 64): the write would
   go through the link.
5. T-136 continues at the verified offset in the destination; with T-142,
   only the changed blocks are written.
6. With `mv` (T-138), the source goes only after the check, as before.
7. The manual and `docs/cli.md`.

## Prove

```sh
cargo test -p podssh-cli --test cp_args -- inplace   # refusals: a link, a directory
sh scripts/dev.sh check                              # interop-cp.sh: the --inplace cases
```

In the gate, `stat -c %i` of the destination is equal before and after,
and the digests are equal. With T-134's server that flips a byte, the exit
is not zero and the message says that the destination is damaged. Plant:
write to a temporary name and rename; the inode check must then fail.

## Done

2026-10-12. `crates/podssh-cli/src/cp/in_place.rs` (the refusals, the
open with no truncation here and on the server, the message of a damaged
destination, and the check before a copy down connects), and `--inplace`
on each road: `bysftp.rs` up and down, in chunks too, `delta.rs` (the
changed blocks go into the destination, and no `copy-data` is needed),
`transfer::within`, and the copy by exec (`byexec/files.rs`: a first
attempt with `cat >`, whose truncation keeps the inode, a later one with
`cat >>`, a link refused by `test -L`, and no `mv` at the end). The calls
made: (1) a temporary file that is the destination is never removed: a
failure, a stale record (`session::drop_temp` now removes only podssh's
temporary names) and a source that changed leave it, and each failure
after the first write says that it is damaged, in place of "the
destination was not changed". (2) The notice is said once a run, before
the first byte, as `mv`'s is. (3) A local destination that is a link or a
directory is refused before anything connects, so a test without a server
shows it. (4) No holes in place: the destination's old bytes would stay in
them. `cargo test -p podssh-cli --test cp_inplace`: 2 passed here (up and
down over a longer old file, a second hard-linked name sees the new bytes,
without `--inplace` it keeps the old ones; `--delta` and `mv`), and the
test of a link refused runs on Unix; `--test cp_args`: 9 passed, with the
refusals of a directory (and, on Unix, a link) before anything connects.
The gate's checks (`scripts/interop-inplace.sh`: the same inode by `stat`
on each road and each way, a flipped byte that exits 70 and names the
destination damaged, a link refused) and the planted defect wait for
T-251.

# T-148: ZMODEM in a terminal session

**Source:** GitHub #21 (meatshell: ZMODEM `sz` and `rz` inside the
terminal, a copy that needs no SFTP; read in the issue).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Some servers give a shell and nothing else: no SFTP, and exec refused (a
jump host or a menu behind `ForceCommand`). There a file can cross only
inside the terminal session. lrzsz's `sz` and `rz` do that with ZMODEM,
which needs support in the terminal client.

## Premise

- Read: `podssh ssh` writes the remote output to stdout as it comes
  (`crates/podssh-ssh/src/io/msg.rs:11-36`) and passes the local keys through
  the escape filter (`crates/podssh-ssh/src/io.rs:279-356`). Nothing looks
  for a ZMODEM header.
- Not verified here: ZMODEM escapes its control bytes, so it crosses a pty;
  whether a ZMODEM crate in pure Rust exists and is maintained.
- Read: T-135's exec road covers each server that allows exec.

## Approach

1. In a session with a pty and a local terminal, watch the output for the
   start of `sz` (`**`, ZDLE, `B00`). Ask on the terminal whether to
   receive, and where. With no terminal, never receive.
2. Receive with T-134's rule: a temporary name, the CRC of each frame and
   the length, then the rename. Never write over a file without asking.
3. Send: when `rz` starts on the far side, ask for a local file; also a new
   escape command in `crates/podssh-ssh/src/escape.rs`.
4. Invariant: each wait for a frame has a limit (10 s), with the retries
   that the protocol defines; then the transfer ends and the session goes
   on.
5. Pure Rust in `podssh-ssh`; the manual and `docs/terminal.md`.

## Decision

Recommendation: do this last among the copy roads, when a server is found
that gives a shell and refuses both SFTP and exec. Until then T-135 covers
each server with exec. Starting it now lost: a ZMODEM implementation is
large, and no measured server needs this road yet.

## Prove

```sh
cargo test -p podssh-ssh --test zmodem   # the header search, frames, CRC, limits
sh scripts/dev.sh check                  # a pty session with lrzsz in the gate
```

The gate adds `lrzsz`. A scripted pty session (as `scripts/interop-pty.py`
drives one) runs `sz FILE`, answers yes, and the file arrives with an equal
digest; `rz` gets a local file the same way; with no terminal, nothing is
written. Plant: receive with no question; the no-terminal case must then
fail.

## Correction

2026-10-09 (T-135). **The third Premise is too broad**: the exec road needs
a POSIX `sh` that the login shell can start, and `cat`, `wc`, `mv` and `rm`
on the server; without them it exits 69 and names what is missing. A
server that runs commands in another shell, or lacks one of those tools,
allows exec and still has neither road: such a server is the one that the
Decision waits for.

2026-10-12. **The second Premise, read.** ZMODEM escapes ZDLE, 020, 0220,
021, 0221, 023 and 0223, and its receiver ignores XON and XOFF (the spec's
section 7.2, "The ZMODEM Inter Application File Transfer Protocol", Chuck
Forsberg, 1988); lrzsz's `sz` and `rz` set their pty raw, so each other
byte crosses as it is. A ZMODEM crate in pure Rust exists and is
maintained: `zmodem2` (MIT OR Apache-2.0, sans-IO, 0.7.3 on 2026-10-10,
read on crates.io and docs.rs); the Done says why podssh has its own.

2026-10-12. **The Prove's "The gate adds `lrzsz`" does not hold.**
pkgs.alpinelinux.org lists no package `lrzsz`, and no file `sz`, `rz`, `lsz`
or `lrz`, in edge (main, community and testing) or in v3.18 (read on
2026-10-12; not measured in the build image). `scripts/interop.sh` therefore
tries `apk add lrzsz` apart from its other packages, and the ZMODEM checks
of `scripts/interop-pty.py` print `env` without it; the baseline allows
that. Until the build image has `sz` and `rz` (built from lrzsz's source,
or another package), those checks do not run.

## Done

2026-10-12. ZMODEM in `crates/podssh-ssh/src/zmodem/`: `wire.rs` (the
CRCs, the escapes, hex and binary headers, subpackets), `read.rs` (the
reader of headers and subpackets, a byte at a time), `detect.rs` (the start
of `sz` and `rz` in the output, with its CRC), `receive.rs` and `send.rs`
(the two sides, sans-IO), `files.rs` (the check of a name, T-134's
temporary name and rename, the file to send), `ask.rs` (the line of a
question), and `session.rs` with `session/acts.rs` (`Zmodem`, which joins
them to a session). The pump (`crates/podssh-ssh/src/io.rs`) gives it the
output, the keys and the time, and sends what it has; the session
(`crates/podssh-ssh/src/session.rs`) makes one only with a raw terminal and
a terminal on stdout. The window's size and the signals moved from `io.rs`
to `crates/podssh-ssh/src/terminal/watch.rs`, so that `io.rs` stays under
500 lines. The escape `~Z` (`crates/podssh-ssh/src/escape.rs`); the
variable `PODSSH_ZMODEM` (`off`); the manual's notes of `ssh` and its
ENVIRONMENT; `docs/terminal.md` ("ZMODEM in a session").

The calls made where the Approach left a choice:

- podssh's own code, not `zmodem2`: its minor versions 0.2 to 0.7 came
  from 2025-09 to 2026-06, each free to change its API, and it would bring
  `hex` and `thiserror` 1 into the library; the part that one file each way
  needs is about 2,300 lines here with their comments, and its tests check
  it against vectors from the spec.
- The question reads its keys from the session's input task, not from the
  terminal a second time: that task holds a read of stdin, and a second
  reader would take keys from it. While a question is open the far side
  waits (`sz` sends ZRQINIT again, `rz` ZRINIT), and what it sends meanwhile
  is dropped.
- Receive asks for a directory: Enter takes the last one (the current
  directory at first), a path changes it, Ctrl-C refuses. A name that is
  taken asks again, `[y/N]`; the answer `y` replaces it. A name counts by
  its last component, checked as T-143 checks a far listing. The file gets
  the server's time, and its mode without the write bits of the group and
  others.
- Send: the key `~Z`, which no escape of OpenSSH uses (`~C` is T-291's,
  `~d` T-158's). It asks for the file, then types `rz` and Enter, as the
  spec lets a sender do (8.1). ZFILE has no option of management, so that
  the far `rz` keeps its own rule for a name that exists.
- ZRINIT's flags are those of lrzsz's `rz` (0x23: full duplex, I/O during
  the disk's work, CRC-32); subpackets of 1024 bytes; a stream with ZCRCG,
  and ZCRCW where the receiver gives a buffer.
- Each wait 10 s, 4 waits ("40 seconds total", 8.1), then the cancel
  sequence; the same ZRPOS 4 times also ends it. Ctrl-C during a transfer
  cancels it, and each other key is dropped. A file of 4 GiB or more is
  refused, and a command from the server (ZCOMMAND) never runs.
- A start counts only with its 14 hex digits and their CRC; the bytes of a
  start that a message cut wait 100 ms at most.
- Through a control master, `~Z` says that ZMODEM works in a session of its
  own.

`cargo test -p podssh-ssh --test zmodem`: 20 passed here and in the build image (the CRCs'
check values; hex headers equal to what lrzsz prints, `B0100000023be50`
and `B00000000000000`; binary headers, escapes and subpackets equal to
vectors computed apart from this code from the spec's rules; each byte
value with each frame end and each CRC; a changed byte fails the CRC; five
CAN cancel and four do not; the detector with text around a start, a bad
CRC, a cut start and the hold; ZFILE's data; the names; 70,001 bytes
between the two sides; each wait and its tries, 40 s in all; ZRPOS for a
wrong position and for a bad CRC, and a ZEOF at another position ignored;
no watcher with no terminal; the session asks, then receives into the
directory given with no temporary file left; a name that is taken replaced
only after `y`; a refusal; a command refused; Ctrl-C keeps nothing; the
session sends the file named to `rz`). `cargo test -p podssh-ssh --lib
escape` and `cargo test -p podssh-cli --lib man`: passed. The gate's
check (`scripts/interop-pty.py`, `pty.zmodem.*`: `sz`, a refusal, `rz`,
`~Z`, and no terminal) and the planted defect (receive with no question;
`pty.zmodem.no_terminal` must then fail) wait for T-251, and for `sz` and
`rz` in the build image (Correction).

# T-149: `podssh edit HOST:PATH`

**Source:** GitHub #21 (MobaRust: work on remote files, with a check for
remote changes before the save; read in the issue).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

To change one file on a far host from a cage, a user copies it down, edits
it, and copies it back. Meanwhile someone can change the file on the far
host, and the copy back then destroys that change with no word.

## Premise

- Read: podssh starts another program only when the user names it or a
  probe found it (`AGENTS.md` rule 3). `podssh man` finds `less` with a
  probe (`PodUtils/podcrates:crates/pod-manual/src/pager.rs`, `find_program`) and runs it with
  `run_program` (`PodUtils/podcrates:crates/pod-manual/src/pager.rs`).
- Read: `VISUAL` and `EDITOR` are not in the manual's variables
  (`crates/podssh-cli/src/man/facts.rs:46-292`).
- Read: the relay cuts a session after 180 s with no payload
  (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:19-21`); an editor stays open longer.

## Approach

1. A new verb `edit` in `VERBS` (`crates/podssh-cli/src/flags.rs:416-495`),
   with the connection flags that T-134 gives `cp`. It needs a terminal on
   stdin and stdout; else exit 64.
2. Download with T-134 into a new directory of mode 0700 in the cache
   directories (`crates/podssh-relay/src/cache/dirs.rs:136-241`), as a file of
   mode 0600 that keeps the far name's extension. Record the far size,
   mtime and SHA-256.
3. Close the session while the editor runs (Decision).
4. The editor: `VISUAL`, then `EDITOR`, then `vi` when a probe finds it on
   `PATH`; else exit 78 and name `EDITOR`. No time limit: a person decides.
5. The same digest after the editor: nothing to send. Else connect again,
   stat and hash the far file. When it changed since step 2, keep the local
   copy, name it, and exit non-zero. Else upload with T-134, and keep the
   far mode.
6. Remove the local copy after success; keep it and name it after a
   failure.
7. Add `VISUAL` and `EDITOR` to `VARIABLES`; the manual and `docs/cli.md`.

## Decision

Recommendation: no session stays open while a person edits: no idle cut,
no 12 h cap, no connection held. T-137 keeps the credential in memory, so
the second open asks nothing. A session kept open with keepalives lost: it
holds a relay session for nothing, and it still fails when the link drops.

## Prove

```sh
cargo test -p podssh-cli --test edit_args   # the terminal and editor rules, refusals
sh scripts/dev.sh check                     # interop-cp.sh: the podssh edit cases
```

With `EDITOR` set to a script that adds a line, the far file gets the line
and the digests are equal. When the script first changes the far file
through `podssh ssh`, podssh refuses, keeps the local copy and exits
non-zero. Plant: skip the check of step 5; that case must then fail.

## Done

2026-10-12. `crates/podssh-cli/src/edit/` (`mod.rs`: the steps and their
exit codes; `editor.rs`: the choice of the editor and its run; `local.rs`:
the private directory and the copy; `far.rs`: the fetch, the check and the
send, each through the copy of one file of `cp`, `session::attempts`), the
rows of `crates/podssh-cli/src/flags/edit.rs`, and `Shape::mode`
(`crates/podssh-cli/src/cp/pipe.rs`), which gives a copy up the far file's
mode on its temporary file, before the rename, on both roads. The calls
made: the copy keeps the far file's whole name, not only its extension, as
an editor reads a name such as `.bashrc` too, and a name that this system
cannot hold becomes `file` with the extension; the editor is chosen before
the terminal is checked, so that a test of the binary with no terminal
reaches both refusals; a value of `VISUAL` or `EDITOR` is split at blanks
with no shell, as `PAGER` is, unless it names a file, as a Windows path
with a blank does; an editor that ends with a status other than 0 sends
nothing, and podssh exits with that status (128 + N for a signal), as
`vim`'s `:cq` asks; after a failure the copy here stays, named, only when
it holds a change; `PODSSH_CACHE_DIR=none` refuses with 78, as it keeps no
file; a far file that changed is 73, as the destination of the send may
not be written; the mode of a far file by exec is read from its line of
`ls -lnid`; a symbolic link is resolved over SFTP (`lstat`, then
`realpath`) and the file that it names is edited, as T-134's rename would
put a file in the link's place, and by exec a link is refused (66), as no
portable command names its file; while the editor runs, SIGINT and SIGQUIT
are ignored with `sigaction`, so that tokio's handler comes back whole
(`crates/podssh-cli/src/pager.rs`, whose `Interrupts` the pager shares),
and on Windows a listener holds Ctrl-C; the first SIGINT or SIGTERM while
a file moves ends the run with 130. `cargo test -p podssh-cli --test
edit_args`: 5 passed here (a bad operand, no editor, 78 naming `EDITOR`, no
terminal, 64, the help with the connection flags and no `--timeout`, and
the choice of the editor); the unit tests of `edit::` (the operand, the
choice and the words of an editor, the name of the copy, the mode in a
line of `ls -lnid`, the hints of a copy): 6 passed; their Unix branches
(`sigaction`, the mode of the directory) passed clippy and the tests in the
build image. The gate's cases
(`scripts/interop-edit.sh`, sourced by `scripts/interop-cp.sh`: an
`EDITOR` script that adds a line, over SFTP and by exec, with the far mode
kept; no change; a far change made first through `podssh ssh`, refused
with 73 and the copy named; an editor that fails; a link) and the planted
defect wait for T-251.

# T-150: A copy protocol between two podssh ends

**Source:** GitHub #18 (zuko's `files` server, `adonm/zuko:src/files.rs`)
and GitHub #21 (parsync's internal helper,
`AlpinDale/parsync:src/remote_helper.rs`), read in the issues;
`docs/design.md:1767-1773`.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

SFTP version 3 gives no digest of a file or of a range, and no list of
blocks. With a standard server, T-134 pays for that with a second read or a
probe of the far tools. When both ends run podssh (`podssh serve` with its
SFTP server, T-112; `podssh node`, T-083), podssh controls both sides and
can do better.

## Premise

- Measured (T-133's offline probe): OpenSSH's server offers no digest
  request; it names its own requests `NAME@openssh.com`.
- Read: `podssh serve` will have an SFTP server in the process (T-112).
- Read: both roads between podssh ends carry the same `cp`
  (`docs/design.md:1767-1773`).

## Approach

1. Add requests to T-112's SFTP server, under a domain that the operator
   chooses: the SHA-256 of a byte range, and the digests of the blocks of a
   range (for T-142).
2. T-133's client uses them only when the server's version reply lists
   them; else T-134's rules. Standard clients see a normal SFTP server.
3. Invariant: each request has T-133's reply limit, which grows with the
   size of the range (the server reads at the speed of its disk).
4. Write the wire format in `docs/design.md`, and add the requests to the
   fuzz targets (T-198).
5. Test both ways: podssh's client against `podssh serve`, and OpenSSH's
   `sftp` against `podssh serve`.

**The donor study (2026-11-18, PodUtils/podssh#317), report 18.** (libfuse/sshfs at its pinned commit). The client already waits for each write to be acknowledged before the digest (`crates/podssh-ssh/src/sftp/pipeline.rs:274` for the acked offset, `crates/podssh-ssh/src/sftp/pipeline.rs:314` for the finish). The new requests of step 1 are where the rule can fail on the server: a digest request must answer only after each write that the same handle accepted before it, as sshfs orders a path request behind the handle's writes (libfuse/sshfs:sshfs.c:1098-1129); and a request for a range must name the file's state it read (size and time of change), so that a resume offset read before a write is discarded (libfuse/sshfs:cache.c:189-196, a counter that each accepted write advances). A failed write may have landed a prefix: the client truncates to the last acknowledged offset, never deletes the file (libfuse/sshfs:sshfs.c:3458-3477). Add to the Prove a test that sends a write and a digest request in one pipeline and checks that the digest covers the write.

## Decision

Recommendation: requests of podssh's own inside SFTP, not a new protocol.
The SFTP server is in M5 (T-112), the client exists (T-133), and standard
tools keep working. A protocol of its own lost: a second wire format to
version, fuzz and test, which no standard tool can use.

The names (2026-11-24, the drafting agent's call): `sha256@podssh` and
`sha256-blocks@podssh`. podssh's own requests already take the form
`NAME@podssh` (`detach@podssh`, `share@podssh`, the critical option
`once@podssh`), so the domain is the one that the operator's earlier work
chose. Lost: a domain name that podssh does not hold (SFTP's draft asks for a
DNS name, but nothing checks it, and a name that another party holds could
clash later); `NAME@openssh.com`, which only OpenSSH may define; and the
draft's `check-file-handle`, which no server that podssh meets serves, and
whose reply names no state of the file.

One codec for both ends (`crates/podssh-ssh/src/sftp/sums.rs`), so that the
client and the server cannot drift. A request that fails on a server that
lists it gives way to the next way of T-134 (the digest command, then the
second read), which then names a failure that is real. Lost: an error at
once, which would stop a copy that the next way verifies. A wrong digest
still fails the comparison (exit 70).

## Prove

```sh
cargo test -p podssh-ssh --test sftp_extensions   # the requests, their limits, the fallback
sh scripts/dev.sh check                           # interop-cp.sh against podssh serve
```

In the gate, `podssh cp` to `podssh serve` checks its digest with no second
read (T-137's counter shows one transfer), and OpenSSH's `sftp` against
`podssh serve` still works. Plant: a server that lists the request and
returns a wrong digest; the copy must then fail with exit 70.

## Start condition

T-112 is done: `podssh serve` has an SFTP server.

## Correction

2026-11-24, at `e9db680f`:

- The start condition holds in substance: T-112's server is on `main`
  (`crates/podssh-ssh/src/server/sftp/`), built and tested; T-112 stays
  `partial` only for its run in the build image (T-251).
- The Premise holds. The server lists `posix-rename@openssh.com`,
  `fsync@openssh.com` and `limits@openssh.com` and no digest
  (`crates/podssh-ssh/src/server/sftp/mod.rs`, `EXTENSIONS`). The client of
  T-133 takes the far digest by a command, else by a second read
  (`crates/podssh-cli/src/cp/transfer.rs`, `far_digest`).
- The donor study's rule needs no new code on the server: it answers each
  request in its order, after the call of the one before returned
  (`serve` in `crates/podssh-ssh/src/server/sftp/mod.rs`), so a digest
  covers each write that its handle took before it. The test pins it.
- The server's calls had one limit of 20 s (`Worker::call`); a digest of a
  long range needs a limit that grows with it, so the worker takes a limit
  for each call (`Worker::call_within`).
- Step 1's digests of blocks are served, and the client can ask for them
  (`Sftp::sums` with a block); their user is T-142, which is open. This
  entry's client uses the digest of a range alone: `far_digest`, and
  `remove_far` of `podssh mv`.

## Done

Drafted 2026-11-24 (no build, no test run here):

- The codec of both requests, the hash of a range, and the client's
  `Sftp::sums`: `crates/podssh-ssh/src/sftp/sums.rs`, with its unit tests
  (each range against the bytes, short reads, a broken request or reply).
- The server: both names in `EXTENSIONS`, the answer in
  `crates/podssh-ssh/src/server/sftp/answer.rs` (`Session::sums`), the hash
  in `fs.rs` (`sum_file`), a limit for each call in `worker.rs`.
- `podssh cp`'s far digest (`crates/podssh-cli/src/cp/digest.rs`,
  `by_request`; `transfer.rs`, `far_digest`) and `podssh mv`'s check before
  it deletes a far source (`moving.rs`, `remove_far`) take the request
  first.
- The test of the Prove, `crates/podssh-ssh/tests/sftp_extensions.rs`: each
  digest against the disk; a digest in the same pipeline as a write; the
  bounds, each refused while the session goes on; `None` from OpenSSH's
  `sftp-server`; a reply that does not fit, a protocol error. A fuzz target
  of the codec, `fuzz/fuzz_targets/sftp_sums.rs`.
- The manual (`notes.rs`, `notes_serve.rs`), `docs/cli.md`, the wire format
  in `docs/design.md` ("podssh's own SFTP requests"), a row of
  `docs/STATUS.md`.

Results:

- `cargo test -p podssh-ssh --test sftp_extensions`: 5 passed (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `cargo test -p podssh-ssh --lib sftp::sums` and `--lib server::`:
  passed (in `cargo test -p podssh-ssh --lib`: 509 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `cargo test -p podssh-cli --lib cp::digest`: passed (in `cargo test -p podssh-cli --lib`: 1279 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `cargo test -p podssh-cli --test serve_sftp_openssh` (OpenSSH's `sftp` and
  `scp` against `podssh serve`, still whole): 3 passed with OpenSSH 9.6p1 (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The manual's tables (`--lib man`, `man_page`): passed (in `cargo test -p podssh-cli --lib`: 1279 passed; `man_page` 11, `man_flag_parity` 6, `man_json` 4, `flag_table` 9, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- Clippy, and `cargo todo remap` of `docs/design.md`, `docs/cli.md`,
  `docs/STATUS.md` and the changed sources: clean (`cargo fmt -- --check`, and `cargo clippy --locked --all-targets` of the gate's packages with `-D warnings -A clippy::collapsible_if`, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1); `cargo todo check` agrees after the merge.

Left: the gate's check of `podssh cp` to `podssh serve` with one transfer by
T-137's counter (`scripts/interop-cp.sh`), and the plant of a server that
lists the request and returns a wrong digest (exit 70); both wait for T-251.
The digests of blocks wait for their user, T-142.

# T-267: A copy follows a source that grows, and does not end

**Source:** CI, the run of `a22e3ec` (2026-10-09): the gate's step
`release` failed three checks of `scripts/interop-cp.sh` and the scripts
that it sources (194 passed, 3 failed), with a change that touched no code
of the copy.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The check "mv of a source that grows" (`scripts/interop-mv.sh:82-93`)
ended at its `--timeout` of 120 s, exit 75 in place of 66, and the
temporary file that it left on the server failed two later checks. The
same check passed in the runs before, with the same copy: a check that
fails at random hides a real failure. And a copy of a file that another
program writes on, such as a log, need not end at all.

## Premise

Read at `a22e3ec`: the copy up over SFTP reads the source until a read
gives no byte (`crates/podssh-cli/src/cp/bysftp.rs:190-216`), and each read
waits for the server's answer to the write before it. The check's writer
adds a byte to the source in a loop, so a read gives no byte only when the
writer adds none for a whole round trip: when the runner does not schedule
it. The check after the read gives 66 to a source whose size moved
(`crates/podssh-cli/src/cp/finish.rs:74-77`), but only once the read
ends. The copy up by exec reads the same way
(`crates/podssh-cli/src/cp/byexec/files.rs:157-183`); the copies down read
the far file until it ends, over SFTP
(`crates/podssh-cli/src/cp/bysftp.rs:383-422`) and with `cat`
(`crates/podssh-cli/src/cp/byexec.rs:333-370`); and so do the far digests
that read the file again (`crates/podssh-cli/src/cp/digest.rs:78-109`,
`crates/podssh-cli/src/cp/byexec.rs:304-331`).

## Approach

1. A copy reads what the source held at the start, and stops with 66, "the
   file changed while it was read", at the first byte past it: the result
   that the check after the read gives such a source anyway, now at once.
2. Down over SFTP, a second look at the far size at that byte: a file of
   `/proc` says 0 and has bytes, and its size stands, so its copy goes on
   as before.
3. The far digest by reading stops one byte past the copy's size: a far
   file that grows ends the read, and its digest differs.
4. Checks in `scripts/interop-cp.sh`: a source that grows, up on each road
   (ports 2201 and 2207) and down on each (2201, 2206, 2207 and 2209): 66,
   and no copy. A native test of the digest by reading, against OpenSSH's
   `sftp-server`.

## Prove

```sh
cargo test -p podssh-cli --lib cp::digest   # the digest by reading stops one byte past the copy
sh scripts/dev.sh check                     # interop-cp.sh and interop-mv.sh, in the build image
```

CI's step `release` passes "mv of a source that grows", the new checks of
a source that grows, and the checks of a temporary file, at the push of the
repair and at the pushes after it. Plant: the digest by reading with no
bound fails the native test.

## Done

2026-10-10. Each road of the copy reads what the source held at the start,
and stops with 66, "the file changed while it was read", at the first byte
past it: up over SFTP (`crates/podssh-cli/src/cp/bysftp.rs:190-216`) and by
exec (`crates/podssh-cli/src/cp/byexec/files.rs:157-183`); down by exec
past the size that `wc -c` gave; down over SFTP after a second look at the
far size, so that a file of `/proc` goes on as before. The far digest by
reading, over SFTP and by exec, stops one byte past the copy's size. One
function, `changed` in `crates/podssh-cli/src/cp/transfer.rs`, gives the
message on each road.
- Native: `cargo test -p podssh-cli --lib cp::digest`, 5 passed, the new
  test against Git for Windows' `sftp-server`; planted, the digest by
  reading with no bound fails it. `cargo test --workspace`: 1066 passed,
  0 failed, 30 ignored.
- The new checks of `scripts/interop-cp.sh`, and "mv of a source that
  grows", run in CI's step `release` at the push of the repair; its result
  goes into `docs/STATUS.md`.
- CI, the run of `5557c62` (37992184997), the first whose gate pulled its
  image (the runs of `a6ef7ba` and `b932993` met Docker Hub's refusal,
  T-268): the step `release`, interop 203 passed, 0 failed; each of the six
  new checks of a source that grows gives 66 and no copy, "mv of a source
  that grows" gives 66, and no temporary file stays. The whole run passed.

# T-296: `cp`, `scp` and `sftp` to a node

**Source:** T-140: the throughput method's SFTP cell on the reverse road
(`crates/podssh-cli/tests/throughput_live.rs`), which `podssh sftp` cannot
reach.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`podssh ssh node://[user@]NAME` reaches the node of a pair through the
relay (T-084), but `podssh cp`, `scp` and `sftp` read `node://user@NAME` as
the host `node`. A user cannot copy a file to or from a node, and the
throughput of SFTP through the live relay cannot be measured: the live
relay reaches the test's server only as a node.

## Premise

- Measured (T-140, 2026-10-12): `podssh sftp -b BATCH node://tester@LABEL`
  exits 69 with "podssh: node: no connection to the server".
- Read: `crates/podssh-cli/src/cp/operand.rs` reads `[user@]host:path` and
  the URIs `scp://` and `sftp://`; `crates/podssh-cli/src/sftp/mod.rs`
  reads its destination with it. `ssh` resolves `node://` in
  `crates/podssh-cli/src/ssh/resolve.rs`.
- Read: `node://NAME/ROUTE` names a route of a node (T-089), so a path
  after the first `/` would mean two things.

## Approach

1. An operand `node://[user@]NAME[/ROUTE]:PATH` for `cp`, `mv` and `scp`,
   the path after the first `:` after the name, and a destination
   `node://[user@]NAME[/ROUTE][:PATH]` for `sftp`: the server is the node,
   reached as `ssh node://` reaches it.
2. A port, `-J` and `--direct` with a node are refused, as for `ssh`
   (exit 64).
3. The throughput method's SFTP cell on the reverse road runs; its figures
   go into `docs/STATUS.md` beside those of T-140.
4. `docs/cli.md` and the manual say it.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test node_copy
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test throughput_live -- --ignored --nocapture sftp_throughput
```

Through the stand-in relay and a pair, as `tests/node_routes.rs` runs them,
`cp` up and down and `sftp` get and put to a node agree with the disk; a
route is taken; a port with a node is refused. The second command measures
through the live relay. Planted defect: a node operand read as a host; the
first test fails.

## Done

2026-10-13. An operand `node://[user@]NAME[/ROUTE]:PATH` for `cp`, `mv`
and `scp`, and a destination `node://[user@]NAME[/ROUTE][:PATH]` for
`sftp`, read in `crates/podssh-cli/src/cp/operand.rs` (a `Remote` that is
a node, whose `destination` is the form that `ssh` resolves, so the label,
the route, the user and each refusal are those of `ssh node://`). The
copy's link (`crates/podssh-cli/src/cp/link.rs`, `hops`) reaches a node
through `reach` in `crates/podssh-cli/src/ssh/node.rs`: the pair and the
channel of T-088, taken as `pipe node:` takes them (the pair first, so a
copy that cannot go makes no key of this client), then a task that
carries the stream over the operator's leg, in the resumable layer when
the node offers it, with a new leg after each lost one, as `pipe node:`
carries its bytes; SSH and SFTP run on that stream as on the first hop of
any road, and the host key is kept under `node://NAME[/ROUTE]`. A port,
`-J` and `--direct` with a node are refused where `ssh` refuses them,
before anything connects (64).

The calls made where the Approach left a choice:

- With no `:` after the name, the path is the login directory, as `host:`
  is; `node://` always names a node, never a local path.
- `--pair-file`, `--client-key`, `--node-key` and `--no-e2e` are rows of
  `cp`, `mv`, `scp` and `sftp` too (`crates/podssh-cli/src/flags/copy.rs`,
  `crates/podssh-cli/src/flags/scp.rs`), in the words of `ssh`'s, so that a
  pair in an operator's file can be named: without them a copy reaches only
  the pairs stored under their label. `--iroh-ticket` is not: the race of
  two roads is the runner of `ssh` alone.
- A copy's session to a node has no relay meter (T-137): the layer moves
  it to a new leg before the relay's limits (T-155), and a node in plain
  mode that the relay cuts is a break, which the copy goes on after
  (T-136).
- A leg that the relay refuses before it starts gives the copy its code
  (69, 77 or 78), as `pipe node:` does. A carriage that fails later is said
  by its task, as `podssh operator` judges it (the channel's refusal, the
  leg's end), and the SSH side sees its stream end.
- Only the copy's link reaches a node: `podssh ping` and `pipe`'s `ssh:`
  call `ssh::transport::reach`, which still refuses a `node://`
  destination. `podssh edit` reads its operand with the same function as
  `cp`, so it reaches a node stored under its label too.

The manual (the notes of `cp`, `scp` and `sftp`, the help of `sftp`'s
destination, and an example of `scp` with an operator's file),
`docs/cli.md` and `docs/STATUS.md`. Tests: `cargo test -p podssh-cli
--test node_copy`:
`a_node_operand_names_its_pair_and_a_port_with_a_node_is_refused`
(offline: with no pair under the label, `cp`, `scp` and `sftp` exit 78 and
name the node and the remedy; with one, 69 at `PODSSH_OFFLINE` and no
token shown; no key of the client made; a port, `-o Port`, `-J`,
`--direct` and a bad route, 64) and
`copies_reach_a_node_and_its_route_through_the_stand_in_relay` (a node in
front of the test's server, with the route `other` to a second server:
`cp` up and down, `scp` up, `sftp`'s put and get, each equal to the
source, and a copy and a get through the route in the second server's
directory; it says that it did not run with no Python, no openssl or no
`sftp-server`): 3 passed on Windows 11, 2026-10-13. The unit tests of
`cp::operand` (a node, its route and the path after the first `:`) and of
`sftp`'s destination: passed. Planted, `node://` read as a host: both tests
failed; restored, they passed. The SFTP cell of the reverse road through
the live relay (`PODSSH_THROUGHPUT_MIB=1 cargo test -p podssh-cli --test
throughput_live -- --ignored --nocapture sftp_throughput`, 2026-10-13, 1
MiB a copy, 12 MiB through the relay): `sftp` to a node, with the layer,
put 0.13 to 1.30 MiB/s and got 0.13 to 0.71 MiB/s, by the requests in
flight (1 to 64 of 32768 bytes, and 1 or 2 of 261120); the run of 20 MiB a
copy moves more than 100 MiB through the live relay and waits for T-251.

# T-297: `cp --parallel K` copies several small files at once

**Source:** T-141, step 5 ("many small files: the same K tasks, one file
each").
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`cp --parallel K` copies one file of more than a chunk as K chunks at once
(T-141), but many small files still go one after the other, each waiting
for its own round trips. A tree of small files through the relay takes the
sum of their latencies.

## Premise

- Read: `crates/podssh-cli/src/cp/session.rs`, `session` copies each source
  in turn through `attempts`, which owns the connection (`link: &mut
  Option<Link>`) to connect again after a break.
- Read: T-141's tasks each open an SFTP session of their own in one
  connection (`crates/podssh-cli/src/cp/chunks.rs`).

## Approach

1. With K > 1 and several sources, copy up to K files at once on the one
   connection, each over an SFTP session of its own, each with its own side
   file; a file of more than a chunk still goes in chunks.
2. A break ends the files in flight where they are; the next connection
   goes on with each from its side file, as one file does now.
3. The report keeps the order of the sources, and the first failure's code.

## Decision

2026-10-13, the calls made in the work:

- **The sessions.** The files go over the connection's own SFTP session
  and K - 1 more, so that K sessions at most share the connection, as the
  Prove counts them. A session that the server does not open is not a
  failure: fewer files go at once, and `-v` says so. OpenSSH opens 10
  sessions on one connection by default (`MaxSessions`), and the far
  digest of each file opens an exec channel too; a digest command that
  cannot start falls back to a second read, as before. K + 1 sessions lost:
  more than K at once. A copy that fails when a session is refused lost: a
  server with fewer sessions than K would fail each copy.
- **A file of more than one chunk** waits, and goes after the others,
  alone, in chunks with the K tasks of T-141, through `session::attempts`.
  Each file's size comes from the look at its source that each attempt
  makes first, so no request is added. Chunks inside a lane lost: up to
  2K - 1 sessions at once, and more than the relay's room in flight. A look
  at each far size before the run, to sort the files, lost: a round trip
  for each file, the cost that this entry removes. One stream in its lane
  lost: slower than T-141's chunks for a large file.
- **The files of a tree** (`cp -r`) go K at once too, though the Approach
  names the sources: the Problem is a tree of small files, the case that
  gains the most. They wait during the walk, which still makes each
  directory and link in its order, and go before each directory's mode is
  set and before `--delete` and `mv -r` look at what was copied. Another
  name of a file that waits sends the files that wait first, so that it
  becomes a hard link to the copy (T-146). `sftp`'s `get -r` and `put -r`
  (T-298) still copy one file at a time over the batch's one session.
- **A break** ends the attempt of each file in flight; no file starts
  after it on that connection. The next connection goes on with each file
  from its record (in memory in the run, and from its side file in the
  next run), at most 5 connections in a row with no new byte in any file
  and no file done, with the relay opener's backoff between them; a
  refused login or another host key ends each file that waits, as for one
  file. A count for each file lost: the files share each connection, so a
  connection that fails, fails each of them.
- **Through the relay** the files share 1.5 MiB in flight, as T-141's
  chunks do (`chunks::share`), and each request checks the session's
  budget (T-137). The K files can pass the budget by K requests at most,
  each of 255 KiB at most: within the 4 MiB between podssh's budget and the
  relay's cap. A session that is spent ends the attempt of each file in
  flight, and a new one goes on at once.
- **The report** takes each answer in the order of the sources: the first
  failure in that order sets the code, not the first in time. `mv` removes
  each source after the copies, in that order, over the connection's own
  session.
- **An interruption** names each partial copy and its side file: the
  record of the copies in progress is a list now
  (`crates/podssh-cli/src/cp/resume.rs`, `each_current`).
- **By exec** each file goes in one stream, in turn, as T-141's chunks do:
  writing at an offset needs `dd`, which T-135's probe does not ask for.
- **The test's server** counts the SFTP sessions of each connection, and
  keeps the most (`crates/podssh-cli/tests/ssh_harness/watch.rs`). The
  break is a cut of the first connection of a user `cut-N-...` after N
  bytes of SFTP input; a refusal of each later login of that user ends a
  run at the cut, for the test of the next run.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_parallel -- small
```

Against the test's server, 50 small files with `--parallel 8` arrive, each
equal to its source, with at most 8 SFTP sessions at once (the server
counts them); the report lists them in their order. Planted defect: two
files into one temporary name; a digest check fails.

## Done

2026-10-13.

- `crates/podssh-cli/src/cp/lanes.rs`: the files K at once, each over an
  SFTP session of its own, each attempt as `session::attempts` makes one
  (the look at the source, the record, the copy, once more from the first
  byte after digests that differ), the files that wait for the next
  connection, and the files of more than one chunk after them.
- `crates/podssh-cli/src/cp/session.rs`: the sources that are files wait,
  then go K at once (each tree after the files named before it); each
  answer goes into the outcome in the order of the sources (`settle`, also
  for one file at a time). `crates/podssh-cli/src/cp/tree_conn.rs` and
  `crates/podssh-cli/src/cp/tree_copy.rs`: the files of a tree.
  `crates/podssh-cli/src/cp/resume.rs`: the look at a far source over a
  given session, and the list of the copies in progress;
  `crates/podssh-cli/src/cp/mod.rs`: the words of an interruption.
- The row of `--parallel` (`crates/podssh-cli/src/flags/copy.rs`), a note of
  `cp` in the manual, `docs/cli.md` and `docs/STATUS.md`.
- Tests, `cargo test -p podssh-cli --test cp_parallel -- small`: 6
  passed on Windows 11. Six tests: 50 files up and back down, 8 at once, at most 8
  SFTP sessions at once and 2 or more, one connection, the report in the
  order of the sources, nothing left; a file of two chunks among 6 goes
  after them in chunks, the report in order; a connection cut after
  1,500,000 bytes, 2 files or more go on where they were over the next
  connection; a run that ends at the cut (the next login refused), then
  the same command goes on from each side file whose temporary file is
  there; the first failure in the order of the sources sets the code (73
  at the rename of the first file onto a directory, though the sixth is
  missing, 66, and fails first), each other file copied; a tree of 36
  files up and down, 8 at once. The unit tests of `lanes.rs` (a file moved
  when its record holds more than before; a source of more than one chunk
  waits): 2 passed. The other tests of `cp_parallel`, `cp_tree`,
  `cp_progress`, `copy_pipeline` and `node_copy`, which go through the
  changed `session.rs`, `tree_copy.rs` and `resume.rs`: passed;
  `cargo test -p podssh-cli`, 788 passed, 0 failed. Clippy refused two
  dereferences that Rust does itself and two `drain(..).collect()` of a
  whole vector, which `std::mem::take` does now.
- Planted defect, two files into one temporary name: in
  `crates/podssh-cli/src/cp/bysftp.rs`, the temporary name of a copy up
  becomes one for its directory (`format!("{dir}.podssh-plant.part")`),
  opened without `EXCLUDE`; the files at once then write one file, and a
  digest check fails (70), or a rename finds no file (73). With `EXCLUDE`
  kept, the second open fails (73): the tests catch both. Planted, the
  one name opened without `EXCLUDE`: the six tests failed; restored, they
  passed.
- In the build image, 2026-10-13: the steps `lint` and `release`, green
  (clippy 1.99 clean; interop 526 passed, `cp` 80 of 80, `mv` 18, `sftp`
  5); and against OpenSSH's `sftp-server` on Linux
  (`PODSSH_TEST_SFTP_SERVER=/usr/lib/ssh/sftp-server`), `cp_parallel` 8,
  `copy_pipeline` 6, `node_copy` 3 and `cp_tree` 3 passed.
- Two repairs after the merge (2026-10-13). The test server's
  `crates/podssh-cli/tests/ssh_harness/mod.rs` had 507 lines with this
  entry's hooks, and the commit of the entry went out so: the state of a
  connection, `Far`, is in `crates/podssh-cli/tests/ssh_harness/far.rs`
  now. And a run of the whole suite failed
  `small_files_go_on_after_a_break_over_the_next_connection` once: a
  temporary file of the first connection stayed in the far directory, as
  the side file named it only once the server had made it, and the cut
  came between the two. The side file names it first now
  (`crates/podssh-cli/src/cp/bysftp.rs`), so the next attempt goes on in
  it or removes it; the test passed 20 runs in a row, and
  `cargo test -p podssh-cli` 788.
- The rate of many small files through the relay by T-157's method, which
  waited for T-251: measured 2026-11-01 (`throughput_live`,
  `cp_small_files_by_tasks`; `docs/STATUS.md`): with one task under a file
  a second through the relay, T-417. The Prove names no interop harness.
# T-298: `sftp`'s `-r`: `get -r` and `put -r` of a directory

**Source:** T-143: `podssh cp -r` copies trees; `sftp -r` and the `-r` of
`get` and `put` stay refused by name (`crates/podssh-cli/src/flags/scp.rs`).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

OpenSSH's `sftp -r` and the `-r` of its `get` and `put` copy directories.
`podssh sftp` refuses both by name, so a batch of OpenSSH's that copies a
tree fails here.

## Premise

- Read: `crates/podssh-cli/src/cp/tree_copy.rs` copies a tree over one
  connection (T-143); `podssh sftp`'s `get` and `put` copy one file each
  (`crates/podssh-cli/src/sftp/run.rs`).

## Approach

1. `sftp -r`, and `get -r` and `put -r` (also `-R`), copy a directory with
   T-143's walk, its checks of names and its copy of each file.
2. The batch's line and the report are as for one file; an item that fails
   is reported, and the command fails at its end.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test copy_pipeline -- tree
```

A batch `put -r dir` and `get -r dir back` against the test's server
copies the tree both ways, equal to the source. Planted defect: `-r`
ignored; the test fails on the directory.

## Done

2026-10-13. `get -r` and `put -r` (also `-R`, and each `get` and `put`
after `sftp -r`, whose row is supported now in
`crates/podssh-cli/src/flags/scp.rs`) copy a directory with T-143's own
code: `tree_copy::copy` walks it, checks each name of a far listing, makes
each directory and link, copies each file, and sets each directory's mode
(and with `-p` its times) after its files. The connection of a tree's copy
is a `Conn` (`crates/podssh-cli/src/cp/tree_conn.rs`): `cp -r`'s connects
again after a break (`session::attempts`), as before; `sftp`'s is the
batch's one session, each file copied by `session::copy`, as its `get` and
`put` copy one. `crates/podssh-cli/src/sftp/commands.rs` reads the switch,
`crates/podssh-cli/src/sftp/run.rs` sends a directory to
`tree_conn::over_session`, and `crates/podssh-cli/src/cp/tree_copy.rs`
takes the `Conn` in place of the connection and its settings.

The calls made where the Approach left a choice:

- Each file of `sftp`'s tree goes over the batch's session, with no side
  file and no new connection after a break: a broken session ends the
  command, as it ends a `get`. A new connection would open the subsystem
  `sftp`, not the one that `-s NAME` named.
- A link is copied as a link, as `cp -r` copies one (T-143's Decision: a
  link to `/` that a walk follows copies the whole host); the source named
  on the line is followed when it is a link to a directory, as `get` and
  `put` follow it. OpenSSH's `sftp` was not read here for its rule.
- The batch prints its line once for the tree (`Fetching SRC to DST`,
  `Uploading SRC to DST`), as for one file; `-v` says each file. Each item
  that fails is said by the walk at once, and the rest goes on; the
  command's own error then names the tree once, with the first failure's
  code, so that no failure is said twice.
- Into a directory that exists the tree goes under it, with its own name;
  else it takes the name given, as `cp -r` places a tree. Several sources
  of one pattern each go under the local directory.

The manual (the notes of `sftp`), the `help` of `sftp`'s commands,
`docs/cli.md` and `docs/STATUS.md`. Tests: `cargo test -p podssh-cli
--test copy_pipeline -- tree`, `sftp_puts_and_gets_a_tree_with_r` (one
batch `put -r dir far` and
`get -R far back`, each tree equal to the source with its empty directory
and names with a space; `sftp -r` and `put dir into` under a directory
that exists; without either, `put dir` ends the batch with 66): 1 passed
on Windows 11.
The unit test of the lines (`get -r`, `reget -pR`, `put -R`, and `-x`
refused) and `--test scp_args` (`sftp -r` goes on to connect, and is no
more among the refused letters): passed. Planted, `-r` ignored: the
test failed, as the first batch exited 66; restored, it passed. `cargo test -p podssh-cli`: 780 passed, 0 failed. Clippy
refused three dereferences that Rust does itself in `crates/podssh-cli/src/cp/tree_conn.rs`;
they are gone. Nothing of the Prove
waits for T-251.

# T-417: `cp` spends some 14 round trips on each small file, so a tree of small files crawls through the relay

**Source:** T-251's measurement of many small files, 2026-11-01 (`cargo test -p podssh-cli --test
throughput_live -- --ignored --nocapture cp_small_files_by_tasks`), which T-297 left to it.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`cp -r` of a tree of small files goes at under a file a second through the relay with the default
of one task: 200 files of 16 KiB did not go up to a node of the live relay within `cp`'s 300 s.
Each file waits for each of its steps in turn, so its round trips, not its bytes, set the time.
A user who copies a source tree, a directory of configuration or a mailbox through the relay
waits minutes for what one archive would carry in seconds.

## Premise

- Read: a file up waits in turn for the target's stat, the temporary file's stat, its open, each
  write, `fsync`, its close, the far digest over an exec channel of its own (an open, an exec, a
  reply and a close), the times, the rename and the times again
  (`crates/podssh-cli/src/cp/bysftp.rs:53-135` and the end of a copy up, now
  `crates/podssh-cli/src/cp/finish.rs:38-110`).
- Measured (this cloud session, 2026-11-01): through the stand-in relay with 50 ms each way, 0.7
  files a second each way with one task, about 14 round trips a file; 4.6 up and 3.2 down with 8.
  Through the live relay to a node: with one task, `cp --timeout 300s` passed before the 200 went
  up (exit 75); with 8, 4.6 up and 1.6 down.

## Approach

Measure each step's round trips first, with `-v` and a count of the SFTP requests of a file. Then,
for a file that one write carries: no stat of a temporary file that no side file names; the far
digest of a small file by a read back in the same SFTP session, or one exec of `sha256sum` for a
batch of the lane's files, in place of an exec channel for each; and more tasks by default when
the sources hold many files (8 fit OpenSSH's 10 sessions a connection). Each change against the
same measurement, and the suites of `cp`.

## Decision

2026-11-01, the calls made in the work:

- **The far digest stays a check that the SFTP server does not answer.** A small file's digest
  read back through the handle that wrote it would save its realpath and a command's channel, but
  the planted subsystem of `scripts/interop-cp.sh`, which flips one byte of the first write and
  of the first read, undoes its own flip on that read, and a corrupt file would pass. The
  command's digest reads the disk through another program, so it stays first, and the read
  again stays its fallback. Lost: the read back of a file of 256 KiB or less (written, and
  removed before the commit).
- **Its round trips overlap others instead.** The server acknowledged each write, so the far
  digest's command reads the bytes as they stay: a copy up starts it beside `fsync` and the
  close, and a copy down beside the close. After holes, or into the destination itself, the size
  is set first, and the digest waits as before.
- **The default of one task stays** (T-141's Decision: several channels are the user's choice,
  after the operator's ruling of 2026-10-08 on several sessions). The lanes already give six
  times the files a second with 8 (T-297); the manual says so.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test cp_parallel
cargo test -p podssh-cli --test cp_meta --test cp_inplace
cargo test -p podssh-cli --test throughput_live -- --ignored --nocapture cp_small_files_by_tasks
```

## Correction

2026-11-01: a new copy makes no stat of a temporary file: only one that goes on in a temporary file
that its side file names looks at it (`crates/podssh-cli/src/cp/bysftp.rs:113-124`). The round trips
of a file up, on a server with a digest command: the target's stat, the open, the write, `fsync`,
the close, the realpath and the command's channel (some three), the mode, the rename. On the
throughput run's server, which runs no command, the channel is refused and a second read follows
(an open, a read, a close): the 14 measured.

## Done

2026-11-01: the far digest's command starts beside `fsync` and the close of a copy up, and beside
the close of a copy down (`crates/podssh-cli/src/cp/finish.rs`, the end of a copy up moved out of
`bysftp.rs`, which held 498 lines). A tree of 50 files or more that go one at a time over SFTP
says once that `--parallel 8` copies 8 at once (`crates/podssh-cli/src/cp/tree_conn.rs`), and the
manual says why. `tests/cp_tree.rs`, `a_tree_of_many_files_one_at_a_time_names_parallel` (60
files: said once up and once down, not with `--parallel 4`, not for a few files): passed; planted,
a threshold of 50,000: failed. Planted, the digest begun before the size is set in place: the
test of `cp --inplace` failed. The suites of `cp` (`cp_parallel`, `copy_pipeline`, `cp_delta`,
`cp_exec`, `cp_inplace`, `cp_meta`, `cp_progress`, `cp_tree`, `node_copy`, `cp_args`, and the unit
tests of `cp::`) passed. The measurement again (`cp_small_files_by_tasks`): through the stand-in
relay with 50 ms each way, 0.8 up and 0.7 down a second with one task (0.7 and 0.7 before), 5.3
and 3.4 with 8 (4.6 and 3.2); to a node of the live relay with 8 tasks, 4.7 and 1.5 (4.6 and 1.6),
and with one task the 200 files still outlast `cp`'s 300 s. Several tasks stay the lever, now
named where it is wanted; the default stays one task (the Decision).

# T-470: `cp --delta` sends the whole file with no word when the server cannot take a delta

**Source:** GitHub #87 (Nemo-010, 2026-11-02, with `podssh 1.0.0 (35a0d19d)`).
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A user gives `--delta` to send less through a slow relay. When the server cannot take a delta,
the copy sends the whole file and says why only at `-v`. The issue changed 13 bytes of a file of
5 MiB on a Go SFTP server with no `copy-data`: the copy sent all 5,242,880 bytes, in the time of a
full copy, and said nothing. After the run, the user cannot tell whether the delta helped.

## Premise

- Read: each reason of a server for a full copy is said with `Log::verbose`, at `-v` alone: no
  `copy-data` for a copy up (`crates/podssh-cli/src/cp/delta.rs`, lines 137-140 at `582b1bf`),
  and no digest of a block, up and down (lines 142-145 and 270-273 there). Only digests that differ
  after a delta are said at the default level (lines 223 and 339 there).
- Read: `Log::info` writes at the default level, and `Log::verbose` at `-v` and above
  (`crates/podssh-ssh/src/log.rs:92-98`); `-q` silences both.
- Read: a copy that goes on in the temporary file of an earlier attempt goes in full, with no word
  (`crates/podssh-cli/src/cp/bysftp.rs`, lines 81 and 262 at `582b1bf`), as `docs/cli.md` said
  (line 1729 at `582b1bf`). The copy by exec,
  for a server with no SFTP, does not read `--delta`: `crates/podssh-cli/src/cp/byexec.rs` names no
  delta, so the flag does nothing there, and nothing says so.
- Read: a copy up makes its temporary file from the old one with `copy-data` alone
  (`crates/podssh-cli/src/cp/delta.rs`, lines 155-170 at `582b1bf`), though the delta already runs
  a command on the server for the digests of the far blocks (lines 101-114 there), and a command
  could make that copy too.
  The issue's server offers `hardlink@openssh.com` and `posix-rename@openssh.com`, and no
  `copy-data` (the issue; not measured here); OpenSSH's `sftp-server` offers `copy-data` (T-142).
- Read: the `done` object of `--jsonl` has no field for a delta
  (`crates/podssh-cli/src/cp/report.rs`, lines 43-51 at `582b1bf`).

## Approach

1. Each reason why `--delta` gives a full copy is one line at the default level, once for each
   file, that names the reason and says that the whole file goes: "SRC: the server has no
   copy-data and runs no command: this copy sends the whole file". The reasons: no `copy-data` and
   no command; no command, `dd` or digest tool for the blocks; a copy by exec; a copy that goes on
   from an earlier attempt. A destination that is not there, or is empty, stays at `-v`: it has no
   older version, and a full first copy is what the user expects.
2. On a server with a command and no `copy-data`, a copy up makes its temporary file from the old
   one there: the file is made over SFTP as now (mode 0600, `CREATE` and `EXCLUDE`), then one
   command fills it (`cat -- OLD > TEMP`, each path one quoted word, as
   `podssh_ssh::exec::shell_word` gives it), so no byte of the old file crosses. Then the blocks
   that differ, the size, the digest and the rename, as now. The order: `copy-data`, the command,
   a full copy.
3. With `--jsonl`, the `done` object of each copy with `--delta` gains `"delta"`:
   `{"blocks": N, "sent": K, "bytes": B}` after a delta, or `{"full": "REASON"}` after a full copy.
4. The row of `--delta` (`crates/podssh-cli/src/flags/copy.rs:55-56`), the manual,
   `docs/cli.md:2585-2596` and `docs/STATUS.md`.

## Decision

- The line is a note, not a refusal: the full copy is still a correct and verified copy, and a
  refusal would fail a copy that works. Lost: the silence of today; an exit that is not zero,
  which would fail each script that gives `--delta` to a server without `copy-data`.
- The temporary file is made over SFTP, then filled by the command: `EXCLUDE` makes the name the
  copy's own, as now, so the command writes into no name that it did not make. A command that
  makes the file too lost: whether `set -C` opens with `O_EXCL` is the far shell's choice, and
  podssh does not know that shell (Inferred). Lost too: a read of the far blocks over SFTP, to
  hash them here, which brings the old file down whole, as many bytes through the relay as the
  full copy sends up.

The calls of the draft (2026-11-02), each for the operator to confirm (Q86):

- The command is `sh -c 'cat -- "$1" >| "$2" && echo podssh-copied' sh OLD TEMP`, as the digests
  of the blocks wrap theirs in `sh -c`, so that a login shell that is not POSIX's still runs it;
  `>|` writes over the file that SFTP made also where `noclobber` is set; and the copy counts only
  with its marker and with the size that SFTP then reads, as the test's server answers a command
  that it does not know with a greeting and 0. Lost: `>` alone, which a `noclobber` refuses; the
  status alone, which would leave a temporary file of no bytes, whose blocks would then differ.
- The digests of the far blocks come first, then the copy of the old file: with no command there,
  nothing could make the temporary file either, and the line names both (`no-copy-data`).
- The reason is kept for the file in the progress record (`Progress::delta_why`): a second
  attempt after a broken connection says nothing more, and its `done` object keeps the first
  reason, not `resumed`. Lost: a line on each attempt.
- The copy by exec looks at the far file once (one command) when `--delta` is given, so that a
  first copy stays at `-v`. Lost: the line at the default level for each copy by exec.
- Each file of a tree says its own line, as item 1 says: a tree of many files on a server with no
  `copy-data` and no command gives a line for each. Lost: one line for the run, which T-472's
  summary may give later.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test cp_delta
cargo test -p podssh-cli --lib cp::delta
sh scripts/dev.sh check   # interop-cp.sh: --delta against a subsystem with no copy-data
```

`cp_delta` gains tests against the test's server whose commands run in sh
(`crates/podssh-cli/tests/ssh_harness/serve.rs:42`), with a user whose subsystem leaves
`copy-data` out of its version reply (new, beside the user `evil-...` of
`crates/podssh-cli/tests/ssh_harness/sftp.rs`): over an older file of 5 MiB with 13 bytes
changed, a copy up with `--delta` sends one block of five, by the command's copy, and the digests
are equal; with the command refused as well, the copy goes in full, exits 0, and stderr says once,
with no `-v`, that the whole file goes; with `-q`, nothing; with `--jsonl`, the `done` object
holds `"delta"`. In the gate, `scripts/interop-cp.sh` checks the same through OpenSSH, with a
subsystem that drops `copy-data` from the version reply, made as its subsystem that flips a byte
is made. Planted defect: the note back at `-v`; the test with no `-v` fails.

## Correction

2026-11-02: the checks through OpenSSH are in `scripts/interop-delta.sh`, which
`scripts/interop-cp.sh` sources while its servers run, as it sources `scripts/interop-sftp.sh`:
`scripts/interop-cp.sh` holds 476 lines, and the 500-line rule holds for scripts too. The test's
server of `ssh_harness::start` does not refuse a command it does not know: it answers it with a
greeting and 0. So "the command refused as well" is that server, whose answer holds no marker,
and the copy of the old file needs one (the Decision).

## Done

Drafted 2026-11-02 by an agent, which built nothing; merged and measured by the main session on
2026-11-03.

- `crates/podssh-cli/src/cp/delta/note.rs` (new): the reasons (`Full`: `no-older-file`,
  `no-copy-data`, `no-block-digests`, `no-far-copy`, `resumed`, `by-exec`, `digests-differ`), the
  `delta` of a result (`Delta`), its JSON, the line, and `full`, which says the line once for a
  file, at `-v` for a first copy and at the default level else, and keeps the first reason. Its
  unit tests: a word for each reason, the line's form, the JSON, once for a file.
- `crates/podssh-cli/src/cp/delta.rs`: `up` and `down` give the copy done or the reason; with no
  `copy-data`, `from_old` makes the temporary file over SFTP (0600, `CREATE` and `EXCLUDE`) and one
  command fills it from the old one by their absolute paths, with a marker and a check of the size;
  `-v` says so. The `done` of a delta holds the blocks, those sent and their bytes.
- `crates/podssh-cli/src/cp/bysftp.rs`: each reason for a full copy, a copy that goes on from an
  earlier attempt included, is said by `full`, and goes into the file's `done`.
  `crates/podssh-cli/src/cp/byexec/files.rs`: with `--delta`, the copy by exec says that it sends
  no delta (at `-v` for a first copy). `Done::delta` (`crates/podssh-cli/src/cp/transfer.rs`) and
  `Progress::delta_why` (`crates/podssh-cli/src/cp/resume.rs`, kept out of the side file); the
  `done` object of `--jsonl` gains `delta` (`crates/podssh-cli/src/cp/report.rs`).
- The row of `--delta`, the notes of `cp` (`crates/podssh-cli/src/man/notes.rs`), `docs/cli.md`
  (the paragraph of `--delta` and the objects of `--jsonl`), and the row of `podssh cp` in
  `docs/STATUS.md`.
- `crates/podssh-cli/tests/cp_delta.rs`: with no `copy-data` (the user `nocopy-...`,
  `crates/podssh-cli/tests/ssh_harness/sftp.rs`), on the server of `start_shell` (Unix) a copy up
  of 5 MiB with 13 bytes changed sends one block of five through the command's copy, and its
  `done` says so; on the server of `start`, the whole file goes, exit 0, the line once with no
  `-v`, none with `-q`, `no-copy-data` with `--jsonl`, and a first copy says nothing with no `-v`.
- `scripts/interop-delta.sh` (new, sourced by `scripts/interop-cp.sh`): OpenSSH on 2214 with a
  subsystem that drops `copy-data` from its version reply, and on 2216 with the same as its
  `ForceCommand` (no command runs): `delta.command`, `delta.no_command`, `.quiet` and `.jsonl`, and
  their two `sshd`; the harness `delta`, 6 checks, floor 6, in `scripts/interop-baseline.txt`.
- Planted defects: `scripts/plants/t470-note-at-v.plant` (group `cli-tests`, with OpenSSH's
  `sftp-server` added in its SETUP: the test with no `-v` must fail) and
  `scripts/plants/t470-note-at-v-interop.plant` (group `copy`: `delta.no_command` must fail), one
  patch: the line at `-v` alone.
- The merge: `cargo test -p podssh-cli --test cp_delta` (Unix), 7 passed; `cargo test -p
  podssh-cli --lib cp::`, 69 passed. The plant `t470-note-at-v`, its patch applied and its RUN run
  by hand (its SETUP is `apk` of the build image, and this host has OpenSSH's `sftp-server`):
  caught, `with_no_copy_data_and_no_command_the_whole_file_goes_and_one_line_says_why` failed.
  rustfmt of `podssh-cli` (a list of `note.rs`'s test) and clippy of `podssh-cli` with
  `-D warnings`, all targets: clean. `cargo todo remap` from the tree before the draft, in place
  of its port.
- Waits for the build image, which this host's Docker did not run: `scripts/interop-delta.sh`
  (`delta.*`), in the gate's step `release` at each push, and the plant `t470-note-at-v-interop`
  (group `copy`), through `plants.yml` on a runner.
# T-471: `sftp`'s `ls -l` is not OpenSSH's long form, and five switches of its `ls` do nothing

**Source:** GitHub #89 (Nemo-010, 2026-11-02, with `podssh 1.0.0 (35a0d19d)`).
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`podssh sftp` says that it works "as OpenSSH's sftp", but its `ls -l` prints the mode, the size
and the name alone: no link count, owner, group or time. A script that reads the long form by its
columns (`awk '{print $3, $4}'`) reads the wrong ones. `ls` also takes `-f`, `-h`, `-r`, `-S` and
`-t`, as OpenSSH's does, and does nothing with them: a batch that sorts by time gets the order of
the names, with no word.

## Premise

- Read: a long line is the type, the nine bits of the mode, the size and the name
  (`crates/podssh-cli/src/sftp/run.rs`, lines 294-310 at `582b1bf`). The type is `d`, `-`, or
  else `?`, so a link, a FIFO, a device and a socket each show `?`, and the set-id and sticky bits
  are not shown. Its unit test holds that form (lines 343-346 there). The file has 352 lines.
- Read: `ls` takes `-1afhlnrSt` and keeps `l`, `n` and `a` alone
  (`crates/podssh-cli/src/sftp/commands.rs`, lines 201-205 at `582b1bf`): `-n` is `-l`, and `-f`,
  `-h`, `-r`, `-S` and `-t` do nothing. `docs/cli.md` (line 1916 at `582b1bf`) names `ls [-la]`.
- Read: the about of `sftp` says "as OpenSSH's sftp" (`crates/podssh-cli/src/flags.rs:452`); the
  issue names it the README's.
- Read: `Sftp::read_dir` keeps the name and the attributes of each entry, and drops the long name
  that the server sends with each (`crates/podssh-ssh/src/sftp/mod.rs`, lines 71-78 and 426-441
  at `582b1bf`); russh-sftp 3.0.1's `File` holds it as `longname`.
- Read, in OpenSSH 10.2p1 (`openssh/openssh-portable:sftp.c` and
  `openssh/openssh-portable:sftp-common.c`, at the tag `V_10_2_P1`, the functions `do_ls_dir`,
  `do_globbed_ls` and `ls_file`): `ls -l` of a directory prints the long name of each entry as the
  server sent it, unless `-n` or `-h` is given or the server offers
  `users-groups-by-id@openssh.com`. Then, and for `ls -l` of a file or a pattern, `ls_file` makes
  the line from the attributes: the mode as `strmode` gives it, `?` for the link count of a remote
  file, the owner and the group by name from that extension, else by number, each 8 wide at
  least, the size 8 wide, the time as `%b %e %H:%M` within the last six months, else as
  `%b %e  %Y`, in the local zone, then the name. Without `-l` or `-1`, the names go in columns of
  the terminal's width, else of 80.
- Inferred from that source, not measured: for the issue's one file, OpenSSH's `sftp` prints `?`
  for the link count and, on the issue's server, which offers no
  `users-groups-by-id@openssh.com`, `0` for the owner and the group; the issue's line is the
  server's long name.
- Read: `chrono`, with its local zone, is a dependency of `podssh-ssh` already
  (`crates/podssh-ssh/Cargo.toml:75`, `crates/podssh-ssh/src/sshsig.rs:16`).

## Approach

1. `Sftp::read_dir` keeps the long name of each entry (empty when the server sent none).
2. `ls -l` of a directory prints each long name, as OpenSSH does, when the server sent them,
   offers no `users-groups-by-id@openssh.com`, and neither `-n` nor `-h` is given. Else, and for a
   file or a pattern, a line made as `ls_file` makes it: the type letter of each kind (`-`, `d`,
   `l`, `p`, `s`, `c`, `b`) and the set-id and sticky bits, `?` for the link count, the owner and
   the group by name from `users-groups-by-id@openssh.com` (asked once for the ids of a listing),
   else or with `-n` by number, the size (with `-h` scaled as OpenSSH's `fmt_scaled` scales it),
   the time in the local zone, and the name, with OpenSSH's widths.
3. The other switches as OpenSSH's: `-a` the names that start with a dot, `-f` no sort, `-r` the
   reverse order, `-S` by size, `-t` by time of change, `-1` one name a line; without `-l` or
   `-1`, the names in columns, as OpenSSH's.
4. The listing goes into a module of its own, so that `crates/podssh-cli/src/sftp/run.rs` stays
   well under 500 lines. The `help` of `sftp`'s commands, the manual, `docs/cli.md:2947-2953` and
   `docs/STATUS.md`.

## Decision

The calls of the draft (2026-11-02), each for the operator to confirm (Q86):

- `-n` shows the numbers also where the server could name them, as OpenSSH 10.4p1 to 10.6p1 do
  (`openssh/openssh-portable` commit a9cb2e30d3 of 2026-06-29, "fix 'ls -n', which was still
  displaying user/group names"). Lost: the names of 10.2p1 and 10.3p1, which upstream calls a
  defect and which a script that asks for numbers cannot read. So the gate does not set `ls -ln`
  beside the image's OpenSSH, which may be 10.3p1; it checks the numbers alone.
- An entry that came with no long name gets the line that podssh makes. Lost: the empty line that
  OpenSSH prints for it (`do_ls_dir` prints `longname` as it is), which a reader of columns cannot
  use.
- The width of the columns is that of the terminal on stdin, as OpenSSH asks it (`TIOCGWINSZ` of
  `fileno(stdin)`). Lost: podssh's own order (stdout, stdin, stderr) of `terminal::size`, which
  gives another width where stdout is a different terminal.
- A pattern is read in the last name only, as the other commands of the session read one (T-139),
  with one matcher for all. Lost: OpenSSH's glob in each name and its braces (`GLOB_BRACE`), which
  no command of `podssh sftp` takes today; a pattern in a middle name is a path that is not there,
  and fails with 66.
- A reply of `users-groups-by-id@openssh.com` that is a status, or that is not of its form, shows
  the numbers with no word, where OpenSSH logs one error line. Lost: a failed `ls` for a listing
  that is still right with the numbers.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib sftp::
cargo test -p podssh-cli --lib sftp::
cargo test -p podssh-cli --test copy_pipeline -- sftp_ls
sh scripts/dev.sh check   # interop-sftp.sh: podssh's ls lines beside OpenSSH's sftp's
```

The unit tests: the line of a file, a directory, a link, a FIFO, the set-id bits, a time of the
last six months and an older one, an owner longer than 8, and `-h`. `sftp_ls` (new) runs one
batch against the test's server (OpenSSH's `sftp-server`, which sends long names and, in 10.2p1,
offers `users-groups-by-id@openssh.com`; `openssh/openssh-portable:sftp-server.c` at the tag
`V_10_2_P1`): `ls -l` of a directory and of a file give seven columns, `?` for the link count, and
the owner and the group by name; `ls -ln` by number; `ls -lt`, `ls -lS` and `ls -lr` their orders;
with the extension hidden from the version reply (a user of the test's server, as T-470 makes
one), `ls -l` of a directory gives the server's long names. In the gate,
`scripts/interop-sftp.sh` runs the same batch through OpenSSH's `sftp` and through `podssh sftp`
against one server, with `TZ=UTC` for both, and the lines must be equal. Planted defect: the owner
left out of a line that the form of `ls_file` makes; the comparison fails.

## Correction

2026-11-02, read in `openssh/openssh-portable` at `V_10_2_P1`, `V_10_3_P1` to `V_10_6_P1` and
`master` (through web.pkgforge.dev's fetch and forge services):
- In 10.2p1 and 10.3p1, `ls -n` still shows the names on a server that offers
  `users-groups-by-id@openssh.com`: `do_ls_dir` and `do_globbed_ls` of `sftp.c` give `ls_file`
  `ruser_name` and `rgroup_name` whatever the switch, and the names that the extension fetched
  come back (`sftp-usergroup.c`). Commit a9cb2e30d3 (2026-06-29) passes no name with `-n`; 10.4p1 to
  10.6p1 hold it. The Premise's "else or with `-n` by number" holds from 10.4p1 on.
- `ls_file` and the code of `ls` are the same from 10.2p1 to 10.6p1 but for `path_strip`, which
  10.6p1 lets return the path whole for an empty strip. `master` (`sftp-common.c` 1.38,
  2026-10-30) writes `error` for a size that `fmt_scaled` cannot write; the releases print what
  their buffer holds.
- OpenSSH sorts with `qsort`. musl's, in the gate's Alpine, is not stable, so two entries of one
  time or one size come in an order that no stable sort copies; the gate's comparison sorts by time
  and by size only in a directory whose files differ in both.
- `get_remote_user_groups_from_dirents` asks the server for the names before each listing, also
  with no `-l`; podssh asks only for a long line that it makes, with the same output.

## Done

Drafted 2026-11-02 by an agent, which built nothing; merged and measured by the main session the
same day.

- `Sftp::read_dir` keeps each entry's long name (`Entry::longname`; empty when the server sent
  none), in `crates/podssh-ssh/src/sftp/mod.rs`.
- `crates/podssh-ssh/src/sftp/long.rs` (new): the line of `ls_file`, with `strmode`'s letter of
  each kind and its set-id and sticky bits, `?`, the owner and the group padded to 8 bytes as
  printf pads, the size as `%8llu` or, with `-h`, as `fmt_scaled` (ported with its rounding), and
  the time as `%b %e %H:%M` within half a year and not ahead, else `%b %e  %Y`, in the local zone
  (chrono). Its unit tests: a file and a directory against lines written by hand from `ls_file`'s
  format, each kind's letter and the special bits, the times on both sides of the half year and
  one ahead, an owner longer than 8, a name of two bytes, and `-h` from `0B` to `8.0E`.
- `crates/podssh-ssh/src/sftp/names.rs` (new): `users-groups-by-id@openssh.com` at version `1`,
  as OpenSSH's client takes it: one request for the ids of a listing, an empty name read as
  none (the number shows), a status read as no names. Its unit tests: the request's bytes and the
  reply's form, also cut short.
- `crates/podssh-cli/src/sftp/listing.rs` (new; `ls` and its line left
  `crates/podssh-cli/src/sftp/run.rs`, now 309 lines): the switches in their order as
  `parse_ls_flags` reads them; a directory as `do_ls_dir` (the server's lines unless the extension,
  `-n` or `-h`); a path or a pattern as `do_globbed_ls` (one directory lists what it holds, else
  each match gets the made line; each path cut as `path_strip` cuts it; a directory marked with
  `/`; a leading dot matched only by a dot, `.` and `..` too); the orders; the columns as OpenSSH
  counts them. `Command::Ls` holds the switches (`crates/podssh-cli/src/sftp/commands.rs`), and
  its `help` line names them.
- The notes of `sftp` (`crates/podssh-cli/src/man/notes.rs`), `docs/cli.md` (the paragraph after
  the commands) and the row of `podssh sftp` in `docs/STATUS.md`.
- `crates/podssh-cli/tests/copy_pipeline.rs`, `sftp_ls_gives_openssh_s_long_form_and_orders`
  (Unix): against OpenSSH's `sftp-server`, the batch of the Prove's paragraph above, as the user
  `u`, then as `noids-u`, whose version reply loses `users-groups-by-id@openssh.com`
  (`crates/podssh-cli/tests/ssh_harness/sftp.rs`, `Mangle`, beside the `../escape` of `evil-`).
- `scripts/interop-sftp.sh`: `sftp.ls.same_as_openssh` (one batch of 17 lines through OpenSSH's
  `sftp` and `podssh sftp`, `cmp` of their stdout, in UTC) and `sftp.ls.numeric`; the harness
  `sftp` has 7 checks and a floor of 7 (`scripts/interop-baseline.txt`).
- Planted defects: `scripts/plants/t471-ls-owner-left-out.plant` (group `copy`: the interop's
  comparison must fail) and `scripts/plants/t471-ls-owner-unit.plant` (group `cli-tests`: the
  unit test of a file's line must fail), one patch: the owner made 8 spaces.
- The merge: `cargo test -p podssh-ssh --lib sftp::`, 9 passed; `cargo test -p podssh-cli --lib
  sftp::`, 9 passed; `cargo test -p podssh-cli --test copy_pipeline` (Unix) against this host's
  OpenSSH 9.6p1 `sftp-server`, 4 passed, `sftp_ls_gives_openssh_s_long_form_and_orders` among
  them. `sh scripts/plant-each.sh --here t471-ls-owner-unit`: caught, the test of a file and a
  directory failed. rustfmt of `podssh-ssh` (one closure of `sftp/mod.rs` wrapped) and clippy of
  `podssh-ssh` and `podssh-cli` with `-D warnings`, all targets: clean. `cargo todo remap` from
  the tree before the draft of each file that it changed, in place of its moves by hand.
- Waits for the build image, which this host's Docker did not run: `scripts/interop-sftp.sh`'s
  `sftp.ls.same_as_openssh` and `sftp.ls.numeric` beside OpenSSH's own `sftp`, in the gate's step
  `release` of CI at each push, and the plant `t471-ls-owner-left-out` (group `copy`), through
  `plants.yml` on a runner.
# T-472: `cp`, `mv` and `run` say nothing of what they did without `-v`, and nothing in a pipe while a copy runs

**Source:** GitHub #90 (Nemo-010, 2026-11-02, measured with `podssh 1.0.0 (35a0d19d)` at about 2
MiB/s through the relay).
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

At the default level, a copy that succeeds says nothing: not what it sent, nor what it left as it
was, nor how long it took. A second `podssh run` that sent one file and left two says so at `-v`
alone. And where stderr is a pipe, as for an agent in a cage, a copy of 70 MiB at 2 MiB/s is 35 s
with no word, which reads as a hang.

## Premise

- Read: at its end, a run of `cp` or `mv` says each file done at `-v` alone
  (`crates/podssh-cli/src/cp/report.rs:37-74`, `:72`), and at the default level only the number of
  deletes (`:34-36`) and a failure. `run` says "files sent N, unchanged M" at `-v` alone
  (`crates/podssh-cli/src/run_cmd/mod.rs`, line 226 at `010abe1`), the line that its test reads
  (`crates/podssh-cli/tests/run_far.rs`, lines 17-20 there).
- Read: the progress line is drawn only when stderr is a terminal and `-q` is not given, unless
  `PODSSH_PROGRESS=line` (`crates/podssh-cli/src/cp/gauge.rs`, lines 23-37 at `010abe1`): T-145's
  Approach chose nothing in a pipe.
- Read: a gauge is made only by the SFTP road's copy of one file in one stream
  (`crates/podssh-cli/src/cp/bysftp.rs:184`, `:375`). The chunks of `--parallel`
  (`crates/podssh-cli/src/cp/chunks.rs`) and the copy by exec (`crates/podssh-cli/src/cp/byexec.rs`)
  draw none, and each file of a tree draws a line of its own, with no count of the run's files.
- Read: the counts that a summary needs are in the run's `Outcome` already: the files done with
  their bytes, the files left as they were, and the deletes
  (`crates/podssh-cli/src/cp/outcome.rs:18-52`, where T-476 moved it from `cp/mod.rs`).

## Approach

1. One summary line at the end of each run of `cp`, `mv` and `run`'s copy, at the default level
   (`-q` silences it), also after a failure, before its error: "3 copied (3.1 MiB), 2 unchanged,
   1 skipped, 1 failed, in 12.0 s (264.5 KiB/s)"; each count of zero is left out but the first.
   With `--jsonl`, a `summary` object on stdout in its place. The skips are those of T-476 and
   T-473.
2. Where stderr is no terminal, a plain line (no carriage return, no escape) at the default level
   each 10 s, once the run has passed 10 s: the run's files done of its files, its bytes, its
   rate, and the file in flight. A run shorter than 10 s writes none. `-q` and
   `PODSSH_PROGRESS=off` silence it; `PODSSH_PROGRESS=line` keeps the line of a terminal, as now.
3. One gauge for the run, fed by each road: one stream, the chunks of `--parallel`, the files K at
   once (one line for the run, not one for each lane), and the copy by exec (the bytes as its
   command takes them). On a terminal, the line names the file in flight and, with several files,
   the run's count.
4. `run` says its summary before the command starts, on stderr, so that the command's stdout stays
   its own; with T-475, the paths that the ignores left out.
5. `scp` and `sftp` keep the output of OpenSSH's, with no summary. The manual,
   `docs/cli.md:2720-2763`, `docs/STATUS.md`, and `crates/podssh-cli/tests/run_far.rs`, which reads
   the summary in place of the line of `-v`.

## Decision

- The summary is at the default level: it is the one fact that a user of a sync wants, the run has
  counted it already, and `-q` still gives a silent run. `scp` keeps OpenSSH's output, as its users
  and their scripts read it. Lost: the summary at `-v` (today); the summary on stdout, which holds
  answers alone (the plan of a dry run, `--jsonl`).
- In a pipe, a plain line each 10 s, and only past 10 s: T-145 kept the line out of a pipe, where
  its carriage returns would make a log of lines that overwrite each other; a plain line, rare and
  late, keeps a short copy silent and shows that a long one lives. Lost: the terminal's line in a
  pipe; a line at each 10 percent, which on a slow link can be minutes apart.
- 2026-11-03, the draft: the summary says "copied" for `mv` too: it counts the copies, each
  verified, and a source that a move did not remove is a failure, said when it came and counted.
  Lost: "moved", which `mv -r` cannot count for each file, as it removes its tree at the end.
- No summary after the `--timeout` (75), whose records went with the run's future, so that a
  summary would say "0 copied"; nor after an interruption (130), whose line names what stays; nor
  for a dry run, whose plan on stdout is its answer; nor for `scp` and `sftp` (step 5). Lost: a
  summary of what a run did before its `--timeout`, which needs the run's records outside its
  future (a change of `session` and of the copy between servers).
- The plain line in a pipe is for `cp`, `mv` and `run` alone: `scp` and `sftp` keep OpenSSH's
  output, which writes nothing there (step 5), `edit`'s copies are its own, and `job`'s streams are
  the jobs'. A control character of a name is a `?` on either line, so that the line stays one
  line and holds no escape, as a far name can hold one. With `--jsonl` the `progress` objects stay
  one for each file each second, as T-145 made them; the run's counts are in the summary.
- Step 4's paths that the ignores left out wait for T-475, which lists them.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test cp_progress
cargo test -p podssh-cli --test cp_tree
cargo test -p podssh-cli --test run_far
```

Against the test's server: a copy of three files in a pipe ends with one summary line on stderr
and nothing on stdout, and none with `-q`; `--jsonl` gives one `summary` object; a copy under `-l`
that lasts 12 s gives one progress line or more in the pipe, with no carriage return, and a copy
of 1 s none; a tree under `--parallel 4` draws one line for the run (`PODSSH_PROGRESS=line`).
`run_far` reads "3 copied", then "0 copied, 3 unchanged", then "1 copied, 2 unchanged", with no
`-v`. Planted defect: the summary at `-v`; the test with no `-v` fails.

## Done

2026-11-03, drafted after T-474's draft, then merged and run by the main session the same day:

- `crates/podssh-cli/src/cp/summary.rs`, new: the counts of a run (copied and their bytes,
  unchanged, skipped, failed), its line and its `summary` object, with unit tests of each.
  `crates/podssh-cli/src/cp/report.rs`: the summary after the objects and before the error that
  nothing said yet, as a line at the default level or with `--jsonl` an object.
  `crates/podssh-cli/src/cp/mod.rs`: the run's start, and no summary for `scp`, a dry run or a run
  that the `--timeout` ended (the Decision).
- `crates/podssh-cli/src/cp/gauge.rs`: one gauge for the run (its files, its bytes, its files in
  flight), which each file's gauge feeds; `Mode::Plain` for a pipe, chosen by `cp`, `mv` and `run`
  alone; the terminal's line names the file in flight and, with several files, the run's count;
  the plain line each 10 s once the run has passed 10 s; a control character of a name is a `?`.
  Unit tests of the choice of the mode and of the lines. The calls of `init` in
  `crates/podssh-cli/src/edit/mod.rs`, `crates/podssh-cli/src/job/mod.rs` and
  `crates/podssh-cli/src/sftp/mod.rs` write no plain line.
- Each road feeds it: `crates/podssh-cli/src/cp/chunks.rs` (a gauge for the file, which each task
  adds to), `crates/podssh-cli/src/cp/byexec/files.rs` (up and down, the bytes as the command
  takes them), and the files at once through each file's own gauge. The count of files:
  `crates/podssh-cli/src/cp/session.rs` (each source of the command line) and
  `crates/podssh-cli/src/cp/tree_copy.rs` (each tree once walked; a file that `run` leaves as it
  was, or a second name by a hard link, passes).
- `podssh run`: `crates/podssh-cli/src/cp/sync.rs` gives the copy's counts and its first failure;
  `crates/podssh-cli/src/run_cmd/mod.rs` says the summary before the command starts, and before
  the error of a copy that failed, in place of the line of `-v`.
- The manual (`crates/podssh-cli/src/man/notes.rs`: `cp`'s summary and progress, `scp` with none;
  `crates/podssh-cli/src/man/notes_run.rs`; `crates/podssh-cli/src/man/facts.rs`, the row of
  `PODSSH_PROGRESS`), `docs/cli.md` (the progress, the summary, and `run`'s copy, which names
  T-474's files at once too), and a row of `docs/STATUS.md`.
- Tests: `crates/podssh-cli/tests/cp_progress.rs`, against the test's server and OpenSSH's
  `sftp-server`, 7 passed: `a_run_in_a_pipe_ends_with_one_summary_line` (three files, no `-v`:
  one summary line, nothing on stdout; none with `-q`; one `summary` object, the last, with
  `--jsonl`; a missing source counted); `a_long_copy_in_a_pipe_says_that_it_lives_and_a_short_one_does_not`
  (12 s under `-l`: a plain line or more, no carriage return and no escape; 1 s: none);
  `the_files_of_a_tree_at_once_draw_one_line_for_the_run` (8 files under `--parallel 4` and
  `PODSSH_PROGRESS=line`: each line drawn holds `of 8 files`). `run_far` reads the summary with
  no `-v`: 1 passed. `cp_args`, with `jsonl_reports_a_failure_as_one_error_object_then_the_summary`:
  9 passed. The other suites: `cp_tree` 8, `cp_parallel` 9, `copy_pipeline` 4, `cp_delta` 7,
  `cp_exec` 6, `cp_inplace` 3, `cp_meta` 7, `node_copy` 3, `run` 2, `scp_args` 6, `edit_args` 5,
  `job` 3, `job_far` 2, `job_queue` 3, `man_page` 10 and `flag_table` 9 passed; the whole lib, 696.
  The merge moved the tests of `crates/podssh-cli/src/man/notes.rs` into `notes_tests.rs`, as the
  draft's lines and the check of curl's flags took it to 505 lines.
- Planted, the summary at `-v` (`scripts/plants/t472-summary-at-v.patch`): its SETUP installs with
  `apk`, so it ran by hand, the patch applied, then taken off: caught,
  `a_run_in_a_pipe_ends_with_one_summary_line` failed.
- Runs in the gate's interop at the push: `scripts/interop-cp.sh`'s `cp.jsonl` (the `done` object,
  then the `summary`) and `scripts/interop-run.sh`'s `run.again` (the summary with no `-v`). The
  gate at `2e3dcec` (run 41613214239) found `scripts/interop-mv.sh`'s `mv.jsonl`, which the draft
  left at one line: it now reads the `done` object first, then the `summary`.

# T-473: `cp` and `mv` have no `--no-clobber`, `--update` or `--backup`

**Source:** GitHub #95 (Nemo-010, 2026-11-02, verified with `podssh 1.0.0 (35a0d19d)`).
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A copy always replaces its destination, with exit 0 and no word. A user who deploys cannot ask
podssh to leave a live file alone, a user who syncs cannot ask it to skip a far file that is newer,
and nobody can keep the old file beside the new one. `--inplace` and `--delta` write over the
destination too.

## Premise

- Measured in the issue: `cp -n`, `--no-clobber`, `-u` and `--backup` are each an unknown flag,
  and a second copy of a changed file replaces the far one with exit 0 and nothing on stderr.
  Read: `CP_FLAGS` has no such row (`crates/podssh-cli/src/flags/copy.rs`, lines 10-82 at
  `38f424c`), and each copy
  ends with a rename over its destination (`crates/podssh-cli/src/cp/transfer.rs:246-265`), by
  `posix-rename@openssh.com` where the server has it
  (`crates/podssh-ssh/src/sftp/mod.rs:432-441`).
- Read: `hardlink@openssh.com` gives a file a second name
  (`crates/podssh-ssh/src/sftp/mod.rs:348-358`, which T-146 uses in
  `crates/podssh-cli/src/cp/meta.rs:394-417`). A hard link is never made over a name that is there
  (POSIX `link()`; Inferred for each server), so it can put a verified file at a name that must
  not be replaced, also when that name came during the copy. Not read here: what each server does
  with SFTP's own rename onto a name that is there.
- Read: OpenSSH's `scp` has none of these flags (its usage, T-139). rsync's manual
  (`RsyncProject/rsync:rsync.1.md` at `v3.4.1`): `--update` skips a file whose destination is
  newer, and copies one whose time is equal when the sizes differ; `--backup` keeps the old file
  with the suffix `~` (`--suffix`), and with `--delete` protects the names with that suffix from
  deletion.
- Read: `run`'s check of a file that did not change compares the size and the time of change in
  whole seconds, as SFTP version 3 carries them (`crates/podssh-cli/src/cp/tree_items.rs:24-32`,
  where T-476 moved it from `tree_copy.rs`).

## Approach

1. Flags of `cp` and `mv` (`scp` keeps OpenSSH's table): `--no-clobber` (`-n`), `--update`
   (`-u`), and `--backup` (`-b`) with `--suffix SUFFIX` (default `~`, as GNU `cp` and rsync have
   it). `--no-clobber` with `--backup` is refused (64), as GNU `cp` refuses it; `--backup` with
   `--inplace` is refused (64), as a copy in place keeps no old file.
2. `--no-clobber`: a destination file that is there stays as it is. The copy looks first, before
   any byte goes, and says it once at the default level ("DST: there, so not replaced"). A name
   that comes during the copy stays too: the verified temporary file takes the name by a hard link
   (`hardlink@openssh.com`; here `std::fs::hard_link`), which refuses a name that is there, and
   then the temporary name goes. With no hard link, the look is the guard, and `-v` says so.
   `mv -n` keeps each source that it did not copy. By exec, `ln` (POSIX), else the look.
3. `--update`: a file goes when its destination is missing, when the source's time of change is
   later, or when the times are equal and the sizes differ, as rsync's does; the times in whole
   seconds, as `run` compares them. A file that does not go is said at `-v`.
4. `--backup`: the old file stays at its name with the suffix. Before the rename, a hard link of
   the old file takes that name (an older backup there goes first), so that the destination's name
   is never missing; with no hard link, a rename of the old file first, and `-v` says that the name
   is missing for that moment. With `--delete`, a name that ends with the suffix is never deleted,
   as rsync protects its backups.
5. Each skip counts in T-472's summary and is a `skipped` object with `--jsonl` (its `"why"`:
   `exists` or `not newer`); `--dry-run` says `skip SRC: exists`, `skip SRC: not newer` and
   `backup DST -> DST~`; the `done` object of a copy with a backup gains `"backup"`.
6. The rows, the manual, `docs/cli.md` and `docs/STATUS.md`.

## Decision

- The names are GNU `cp`'s and rsync's, as OpenSSH's `scp` has none: a user of a sync knows them.
  The exit is 0 after a skip that the user asked for.
- A hard link is the guard of `--no-clobber` and the way of `--backup`: it never takes a name that
  is there, and it leaves the old file where it is until the rename. Lost: a look, then the rename
  (a file that comes between the two is replaced); SFTP's own rename, which version 3 says refuses
  a name that is there, but whose answer on other servers was not read.

The calls of the draft (2026-11-03):

- `-n` with `-u` is `-n`: a name that is there stays, whatever its time, as GNU `cp` reads
  `--update=none`. Lost: a refusal of the pair, which a script that sets both for safety would
  meet.
- `--suffix` with no `-b` is refused (64), and so is a suffix that is empty or holds a `/`, a `\`
  or a NUL: an empty one names the destination itself, and one with a `/` another directory.
  Lost: `--suffix` taken as `-b` too, as GNU `cp -S` is; `--suffix` alone ignored, as rsync
  ignores it with no `--backup`.
- `--update` with no time to compare (a copy by exec on a server with no `stat`) copies the file,
  and says so at the default level. Lost: a skip, which would leave a file out of date with exit
  0 and no failure, the copy a user who asks for `-u` wants.
- A link of a tree under `-n` or `-u` is made only where its name is missing, or names the same
  already; anything else there stays, a skip `exists`. Under `-b` the old name takes the suffix
  by a rename. Lost: `-u` comparing a link's time, which the walk does not keep.
- With `--inplace`, `-n` keeps the look as its guard: the bytes go into the name itself, which no
  hard link can guard. Lost: a refusal of the pair; an exclusive create of the first open, which
  a copy that goes on would meet at its own file.
- A copy that goes on from a record of an attempt before does not look again: it looked at its
  first attempt, and under `-n` the hard link still guards the name at the end.
- Between two servers the look is at the second, before any byte goes there, after the first leg
  came here; under `-u` the first leg keeps the source's time on the local copy, which the look
  compares. Lost: a look at the second server before the first leg, one more connection
  (`AGENTS.md`, rule 2).
- `mv` within one server: under `-n`, a hard link of the source at the destination's name, then
  the source's name goes, so a name that came since the look stays; under `-b`, the backup, then
  the server's rename. By exec, `ln` is not probed: the script tries it, and with no link made
  (no `ln`, a file system with none) the look is the guard, as on the SFTP road.
- `across`, `rename_session` and `remove_session` moved from `cp/mod.rs` to
  `crates/podssh-cli/src/cp/across.rs`, so that `cp/mod.rs` stays under 500 lines; the tests of
  `cp_tree` that the Prove names are in `crates/podssh-cli/tests/cp_tree_clobber/mod.rs`, a module
  of `cp_tree`, whose server and helpers it takes, as `cp_tree.rs` is near 500.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test cp_args
cargo test -p podssh-cli --test cp_tree -- clobber
cargo test -p podssh-cli --lib cp::
```

`cp_args`: `-n` with `-b`, and `-b` with `--inplace`, exit 64 before anything connects, and
`scp -n` is refused, as OpenSSH's `scp` has no `-n`. A new test of `cp_tree`, against the test's
server (OpenSSH's `sftp-server`), up and down: with `-n`, a destination that is there stays, the
copy exits 0 and says so once, and a destination written while a copy under `-l` runs stays too;
with `-u`, an older destination is replaced, a newer one stays, and one of the same time and
another size is replaced; with `-b`, the old file is at `NAME~` and the new one at `NAME`, and
`--delete` leaves `NAME~`; each also in `--dry-run` and in `--jsonl`. Planted defect: the rename
in place of the hard link for `-n`; the check of a name written during the copy fails.

## Done

2026-11-03, drafted by an agent and merged here; the results are the merge's.

- `crates/podssh-cli/src/cp/clobber.rs` (new): the rule (`Mode`: replace, keep, update; the
  suffix of `--backup`) from the command line, with its refusals; the look before any byte goes
  (`before_far`, `before_local`, `judged`, `decide`), which says `DST: there, so not replaced` at
  the default level and a skip of `-u` at `-v`; the placing of a verified file (`place_far`,
  `place_local`, `link_far`, `backup_far`, `done_here`): a hard link under `-n`, the old file at
  the suffix under `-b`; the names that `--delete` keeps (`protect`); a dry run's `skip` and
  `backup` (`planned`, `dry_up`, `dry_down`). Its unit tests in
  `crates/podssh-cli/src/cp/clobber_tests.rs`: the refusals, `decide`, `protect`, the dry run's
  actions, and the placing here (a name that came stays, a missing one is taken, the old file at
  the suffix): 7 passed (`--lib cp::clobber`).
- `crates/podssh-cli/src/cp/pipe.rs`: `Shape::clobber`. `crates/podssh-cli/src/cp/transfer.rs`:
  `Done` gains `backup` and `skipped`, and derives `Default`; `within` looks and places.
  `crates/podssh-cli/src/cp/bysftp.rs`, `crates/podssh-cli/src/cp/finish.rs` and
  `crates/podssh-cli/src/cp/delta.rs`: the look before the first byte, then the placing in place of
  the rename, up and down. `crates/podssh-cli/src/cp/meta.rs`: `hard_link` places by the rule.
- The copy by exec: `crates/podssh-cli/src/cp/byexec/files.rs` looks (`Far::seen`, the far size
  and with `-u` `stat`'s time) and places; `crates/podssh-cli/src/cp/byexec/keep.rs`: the rename's
  script ends with `ln` under `-n` (a name there stays, a copy's temporary file goes, a moved
  source stays; no link made, `mv` after the look), or with the backup by `ln -f`, else `mv`.
  Its test runs both ends under this host's `sh` and `ln` (Unix): `--lib cp::byexec`, 3 passed.
- `crates/podssh-cli/src/cp/moving.rs`: a move within one server looks, keeps the old file, and
  under `-n` moves by a hard link. `crates/podssh-cli/src/cp/across.rs` (new, from `cp/mod.rs`):
  the copy between servers, whose first leg keeps the source's time under `-u`.
- `crates/podssh-cli/src/cp/outcome.rs`: `add` (a file left out is a skip, with its why) and
  `left`; `crates/podssh-cli/src/cp/session.rs`, `crates/podssh-cli/src/cp/tree_conn.rs` and
  `crates/podssh-cli/src/cp/tree_copy.rs` take it, and `mv` keeps a source left out.
  `crates/podssh-cli/src/cp/tree_items.rs`: a link under the rule, another name of a file
  (`second_name`), and `mv -r`, which leaves each file left out with the directories that hold
  it. `crates/podssh-cli/src/cp/report.rs`: `backup` in a dry run and in the `done` object.
  `crates/podssh-cli/src/cp/summary.rs`: the count's comment.
- `crates/podssh-cli/src/cp/mod.rs`: `CpArgs`'s four fields and the rule into the shape.
  `crates/podssh-cli/src/flags/copy.rs`: the rows of `-n`, `-u`, `-b` and `--suffix`.
  `crates/podssh-cli/src/man/notes.rs`: a note of `cp` and one of `mv`. `docs/cli.md`: a paragraph
  of `podssh cp`, the summary, `--jsonl`, and `podssh mv`. `docs/STATUS.md`: a row.
- Tests: `crates/podssh-cli/tests/cp_args.rs`,
  `no_clobber_update_and_backup_refuse_what_does_not_go_together` (the refusals, 64, each flag
  alone going on to connect, 69, and `scp -n`, 64): `cp_args` 10 passed.
  `crates/podssh-cli/tests/cp_tree_clobber/mod.rs` (a module of `cp_tree`): the four tests of the
  Prove's paragraph, `clobber_no_clobber_keeps_a_destination_up_and_down`,
  `clobber_a_name_written_during_the_copy_stays` (a copy of 40,000 bytes under `-l 64`, the
  destination written once its temporary file is seen), `clobber_update_copies_only_what_is_newer`
  and `clobber_backup_keeps_the_old_file_beside_the_new`: 4 passed against the test's server and
  OpenSSH's `sftp-server` (`cp_tree` 12). The other suites of `cp`, whose output with no new flag
  does not change: `cp_delta` 7, `cp_exec` 6, `cp_inplace` 3, `cp_meta` 7, `cp_parallel` 9,
  `cp_progress` 7, `scp_args` 6; `--lib cp::` 104, the lib 724; `man_page` 10, `flag_table` 9,
  `man_flag_parity` 6, `man_json` 4.
- Planted defect: `scripts/plants/t473-rename-for-no-clobber.patch` and `.plant` (group
  `cli-tests`, OpenSSH's `sftp-server` in its SETUP, as T-476's): `-n` places by the rename, as
  with no flag; the test of a name written during the copy must fail. `git apply --check` of the
  patch: passed. Its run, by hand (this host has `sftp-server`): the test of a name written during the copy failed.
- The merge: the draft's new argument of `remove_local` (the sources left out) was missing in its
  unit test, and clippy asked to elide `holding`'s lifetime; clippy, all targets, `-D warnings`:
  clean; rustfmt: clean.
  `scripts/interop-cp.sh` and `scripts/interop-mv.sh` read no new output, as nothing changes with
  no new flag.

# T-474: `cp` copies many small files one at a time unless `--parallel` is given

**Source:** GitHub #100 (Nemo-010, 2026-11-02, measured with `podssh 1.0.0 (35a0d19d)` through
the relay, at some 172 ms of echo latency), and its comment of the same day.
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Through the relay, each small file waits for its own round trips, so a tree of small files takes
their sum. `--parallel 8` takes 6 to 12 times less time, but a user who does not know the flag
waits minutes: 100 files of 2 bytes took 210 s with the default.

## Premise

- Read: `--parallel` is 1 when it is not given (`crates/podssh-cli/src/cp/pipe.rs`, lines 38-44
  at `477b47c`), and files go K at once only with K above 1 (`crates/podssh-cli/src/cp/lanes.rs`,
  lines 33-37 there). A tree of 50 files or more that goes one at a time says once that
  `--parallel 8` copies 8 at once (`crates/podssh-cli/src/cp/tree_conn.rs`, lines 26-28 and 74-87
  there). One K sets both the files at once and the chunks of one large file
  (`crates/podssh-cli/src/flags/copy.rs`, lines 27-28 there).
- Measured in the issue, each tree equal to its source: 12 files of 40 KB, 28 s one at a time and
  8 s with `--parallel 6`; 20 files of 20 KB, 48.9 s and 10.0 s; 100 files of 2 bytes, 210 s, 32 s
  with 8, and 18 s with 16. T-417 measured 0.8 files a second up with one, and 5.3 with 8, through
  the stand-in relay with 50 ms each way.
- Read: T-141 and T-417 kept the default of 1 as their own call ("several channels are the user's
  choice"), after the operator's ruling Q23. Its row reads: several relay sessions for one copy
  when the user asks, a flag sets the number, the default is 1, and
  `docs/decisions.md:101` says "Several channels in one connection come first". The files K at
  once are channels of one connection (T-297), not relay sessions. T-141's Approach kept K at 1
  "until a measurement shows a gain".
- Read: a server that opens fewer sessions gets fewer files at once, with no failure, and through
  the relay the files share 1.5 MiB in flight (T-297's Decision). OpenSSH opens 10 sessions on one
  connection by default, and the far digest of each file opens an exec channel beside its SFTP
  session; a digest that cannot start falls back to a second read (T-297, T-417).

## Approach

1. When the command line gives no `--parallel`, the files of a run over SFTP (several sources, a
   tree with `-r`, and `run`'s copy) go K at once, K the smaller of their number and a default
   that step 3 sets, from 4 to 8. `--parallel 1` keeps one at a time; `--parallel K` sets K, as
   now.
2. The default is for files alone: a file of more than one chunk goes in one stream unless
   `--parallel` is given, as no measurement through the live relay shows that chunks gain by
   default (T-141 measured 1.34 to 1.55 times through the stand-in). So the shape of a copy keeps
   two numbers: the files at once, and the chunks of one file.
3. The measurement, by T-157's method (`throughput_live`, `cp_small_files_by_tasks`), through the
   stand-in relay and the live relay, with K of 4, 6 and 8: the files a second, and the far
   digests that fell back to a second read. The default is the K with the most files a second
   whose digests do not fall back on OpenSSH's 10 sessions.
4. T-417's line about `--parallel` is not said when the default applies, nor after
   `--parallel 1`, which the user chose.
5. The row of `--parallel` names the default; the manual, README.md (its copies, with the
   measured numbers), `docs/cli.md:2550-2584` and `docs/STATUS.md`.

## Decision

- Q23 does not hold this default, so the entry is not blocked: the ruling sets the default of
  relay sessions, and puts several channels in one connection first; the files K at once are such
  channels, over one outbound connection (rule 2 of `AGENTS.md`). The default of 1 was T-141's
  call, until a measurement showed the gain; the issue's measurements through the live relay show
  3.5 to 11.7 times. If the operator reads Q23 as the default of `--parallel` too, a question goes
  to `TODO/PROGRESS.md`, with this default as its recommendation, and the entry is blocked.
- Lost: K of 16, the issue's fastest, which is more than OpenSSH's 10 sessions, so that the server
  refuses some lanes and the digests of others fall back to a second read; a K that follows the
  measured round trip, of which there is none before the first file.
- 2026-11-03, the draft: the default is 4 until step 3's measurement runs. Each file holds its
  SFTP session and, for its far digest, an exec channel beside it (T-417), so K files hold 2K
  channels at most; of the K that step 3 measures, only 4 stays within OpenSSH's 10 sessions of one
  connection, the rule of step 3. A compile-time check holds the constant to it
  (`crates/podssh-cli/src/cp/pipe.rs`, `FILES_AT_ONCE`). If the measurement shows 6 or 8 with no
  digest read again on OpenSSH, the constant, its row and the documents move to it. Lost: 5, the
  most that fits 10 channels, which step 3 does not measure; 8, the issue's count, by its 2K of 16
  channels.
- `scp` takes the default too: it copies as `cp` does, under OpenSSH's command line, which has no
  flag for it, and a user of `scp` through the relay waits as a user of `cp` did. `sftp`'s batch,
  `edit` and `job`'s fetch keep one file at a time (`Shape::default()`), as each copies the files
  that its commands name, one at a time. Lost: `scp` one at a time, as OpenSSH's own copies.
- T-417's line (a tree of 50 files or more one at a time names `--parallel 8`) goes, as step 4
  asks: with the default no tree goes one at a time but after `--parallel 1`, which the user chose.
  Its test in `crates/podssh-cli/tests/cp_tree.rs` now reads that no line names the flag.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test cp_parallel
cargo test -p podssh-cli --test cp_tree
cargo test -p podssh-cli --test throughput_live -- --ignored --nocapture cp_small_files_by_tasks
```

Against the test's server, which counts the SFTP sessions of each connection
(`crates/podssh-cli/tests/ssh_harness/watch.rs:89`): a tree of 20 small files with no
`--parallel` has two sessions or more at once, and the default at most; with `--parallel 1`, one,
and no line about `--parallel`; one file of 25 MiB with no `--parallel` goes in one stream.
Planted defect: the default back to 1; the first check fails.

## Done

2026-11-03, drafted, then merged and run by the main session the same day:

- `crates/podssh-cli/src/cp/pipe.rs`: `Shape` holds two numbers, `files` (the files at once) and
  `tasks` (the chunks of one file); `Shape::default()` keeps one of each, for `edit`, `job` and
  `sftp`'s batch. `FILES_AT_ONCE` is 4 (the Decision), held by a compile-time check to 2K channels
  within OpenSSH's 10; `at_once` gives `(4, 1)` with no `--parallel` and `(K, K)` with
  `--parallel K`. A unit test reads both, and that the row of `--parallel` names the default.
- `crates/podssh-cli/src/cp/mod.rs`: `cp` and `mv` take the shape of `at_once`; `cp::FILES_AT_ONCE`
  is public, for the tests. `crates/podssh-cli/src/cp/sync.rs`: `podssh run`'s copy takes the
  default.
- `crates/podssh-cli/src/cp/lanes.rs`: the lanes follow `shape.files`, not `shape.tasks`; a file of
  more than one chunk still goes after them, alone, in chunks only with `--parallel`.
- `crates/podssh-cli/src/cp/tree_conn.rs`: T-417's line and its threshold go; `batches` takes the
  shape alone (`crates/podssh-cli/src/cp/tree_copy.rs` calls it so). `crates/podssh-cli/src/cp/session.rs`:
  comments.
- The row of `--parallel` (`crates/podssh-cli/src/flags/copy.rs`), the notes of `cp` and `run`
  (`crates/podssh-cli/src/man/notes.rs`, `crates/podssh-cli/src/man/notes_run.rs`), `docs/cli.md`,
  README.md (an example of a tree, and the issue's numbers), and `docs/STATUS.md` (the row of
  `podssh cp`, a row of its own, and T-417's paragraph).
- Tests: `crates/podssh-cli/tests/cp_parallel.rs`, `small_files_go_at_once_with_no_parallel`
  (against the watched server and OpenSSH's `sftp-server`: a tree of 20 small files with no
  `--parallel`, between 2 and the default SFTP sessions at once on one connection and no line
  that names the flag; 20 sources down, the same; `--parallel 1`, one session and no line; one file
  of 25 MiB, one session and no chunks), with the rest of `cp_parallel`: 9 passed.
  `crates/podssh-cli/tests/cp_tree.rs`, `a_tree_of_many_files_names_no_flag` in place of T-417's
  test, with the rest: 8 passed. `cargo test -p podssh-cli --lib cp::`, 91 passed; `--lib man::`,
  37 passed. The other suites of `cp`, whose files of several sources and trees now go 4 at once:
  `copy_pipeline` 4, `cp_delta` 7, `cp_exec` 6, `cp_inplace` 3, `cp_meta` 7, `cp_progress` 4,
  `node_copy` 3, `cp_args` 9, `run_far` 1, `edit_args` 5, `run` 2 and `scp_args` 6 passed.
- The measurement (`cargo test -p podssh-cli --test throughput_live -- --ignored
  cp_small_files_by_tasks`, 2026-11-03, 2,339 s), 200 files of 16 KiB up and back down, files a
  second, and the far digests read again:

  | Cell | Tasks | Up | Down | Digests read again |
  | --- | --- | --- | --- | --- |
  | the stand-in relay, 50 ms each way | 1 | 0.8 | 0.7 | 400 |
  | the stand-in relay, 50 ms each way | 4 | 2.9 | 2.2 | 400 |
  | the stand-in relay, 50 ms each way | 6 | 4.0 | 2.8 | 400 |
  | the stand-in relay, 50 ms each way | 8 | 5.1 | 3.2 | 400 |
  | the stand-in relay, 50 ms each way | default (4) | 2.9 | 2.2 | 400 |
  | a node of the live relay, with the layer | 1 | failed: the 200 did not go within the run's time, as T-417 saw | | |
  | a node of the live relay, with the layer | 4 | 2.8 | 1.3 | 600 |
  | a node of the live relay, with the layer | 6 | 4.5 | 1.5 | 600 |
  | a node of the live relay, with the layer | 8 | 5.6 | 2.0 | 600 |
  | a node of the live relay, with the layer | default (4) | 3.4 | 1.3 | 600 |

  The default, 4, copies 3.6 times as many files a second as one at a time through the stand-in,
  and makes the node's run finish. 6 and 8 go faster still. Each file of each cell read its far
  digest a second time, one at a time too: the test's server (`tests/ssh_harness`) answers the
  commands that the tests name and runs no shell, so the digest's `sh -c` never answers there,
  and the second read is podssh's way for such a server; the column says nothing of the files at
  once. The Decision stands, as 6 and 8 would hold more than the 10 sessions of OpenSSH's
  MaxSessions.
- Planted, the default back to one at a time (`scripts/plants/t474-default-one.patch`): its SETUP
  installs with `apk`, so it ran by hand here, the patch applied, then taken off: caught,
  `small_files_go_at_once_with_no_parallel` failed.
- Waits for the build image (Q88): `scripts/interop-cp.sh` and `scripts/interop-faults.sh`, whose
  copies of several files and trees now go 4 at once against OpenSSH's sshd; the gate's interop
  runs them at the push.

# T-476: `cp -r` says its first failure twice, and exits 66 for a device, FIFO or socket that it skips by design

**Source:** GitHub #105 (Nemo-010, 2026-11-02, verified with `podssh 1.0.0 (35a0d19d)`).
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A tree with two FIFOs gives three lines for two skips, and exits 66, the code of a source that is
missing or cannot be read, though the rest of the tree copied and the row of `-r` calls the FIFO a
skip. A project with a log pipe or a server's socket in it then fails each `cp -r`, which a CI
step reads as a failure, and each `podssh run`, which then runs no command.

## Premise

- Read: an item of a tree that fails is said at once, and the first is kept for the exit
  (`crates/podssh-cli/src/cp/tree_copy.rs`, lines 66-71 at `582b1bf`); at the end, `report` says
  the kept failure again (`crates/podssh-cli/src/cp/report.rs`, lines 69-80 there, line 79). So
  the first failure of a tree is said twice. The issue reads the line said again as the last skip;
  its own output shows `ft/p1`, the first.
- Read, not measured: a list of sources keeps its first failure and says none when it comes
  (`crates/podssh-cli/src/cp/session.rs`, lines 136-141 at `582b1bf`), so the second failure of a
  list is never said, and `--jsonl` gives one `error` object for a run (`report.rs`, lines 69-78
  there).
- Read: a device, a FIFO or a socket of a tree is an `Item::Skip`
  (`crates/podssh-cli/src/cp/tree.rs`, lines 233 and 301 at `582b1bf`), and each skip is a failure
  with the code 66 (`crates/podssh-cli/src/cp/tree_copy.rs`, lines 243-251 and 374-383 there), "a
  source that is missing or cannot be read" (`crates/podssh-cli/src/cp/mod.rs:13-14`). T-143 chose
  it (its Approach, item 3, and its Decision, "as `scp` does"), and the comment of `Item::Skip`
  said so (`tree.rs`, lines 56-57 at `582b1bf`). The row of `-r` says "a device, FIFO or socket
  skipped with a note" (`crates/podssh-cli/src/flags/copy.rs:57-58`).
- Read, in OpenSSH 10.2p1 (`openssh/openssh-portable:sftp-client.c` at the tag `V_10_2_P1`, the
  functions `upload_dir_internal` and `download_dir_internal`): `scp -r` in its SFTP mode, the
  default since OpenSSH 9.0, and `sftp`'s `put -r` and `get -r` log "not a regular file" for such
  a file and go on, with no failure. The old protocol, `scp -O`, counts it as an error and exits 1
  (`openssh/openssh-portable:scp.c`, the functions `source` and `run_err`). So T-143's "as `scp`
  does" holds for `scp -O` alone.
- Read: `--delete` never deletes the name of an item that the source skipped
  (`crates/podssh-cli/src/cp/tree.rs`, lines 140-155 at `582b1bf`), and the check
  `cp.delete.failed` took its failed copy from a FIFO (`scripts/interop-cp.sh`, lines 150-157
  there).

## Approach

1. Each failure is said once, when it comes: `report` says the kept failure only when nothing said
   it before (one file, a connection that failed); the files of a list are said as a tree's are;
   with `--jsonl`, one `error` object for each failure. The exit code stays the first failure's,
   in the order of the sources (T-297).
2. A device, a FIFO or a socket is not copied, and is no failure: one line at the default level
   that names its kind ("SRC: not copied: a FIFO"), a `skipped` object with `--jsonl`, a count in
   T-472's summary, and `skip` in `--dry-run`, as now. The exit stays 0 when nothing else failed.
   `mv -r` removes what it copied, and leaves the special file and the directories that hold it.
   `--delete` goes on, and never deletes the skipped name. `podssh run`, and `sftp`'s `put -r` and
   `get -r`, take the same rule.
3. The other skips stay failures, with their codes: a loop, a depth past 64 levels, a listing or a
   link that cannot be read, a name that is not UTF-8, and a refused name (70).
4. The comments that say that a skip makes the exit not zero
   (`crates/podssh-cli/src/cp/tree.rs:60-61`, and the module comment of
   `crates/podssh-cli/src/cp/tree_copy.rs`), the row of `-r`, the manual, `docs/cli.md:2608-2624`,
   `docs/STATUS.md`, and `scripts/interop-cp.sh`: `cp.tree.up` asks for 0 and the note once, and
   `cp.delete.failed` takes its failed copy from a far directory at the name of a source file (the
   rename onto it fails, 73, as T-297's test makes one fail).

## Decision

- A special file that `-r` cannot copy is a skip, not a failure: OpenSSH's own `scp` and `sftp`
  treat it so, the row of `-r` calls it a skip, and a sync with a FIFO or a socket in its tree must
  not fail at each run. Lost: 66, documented (a project with a socket in it could then never
  `run`); a code of its own for a skip (sysexits has none, and a script reads 0 or not 0); a
  `--strict` flag (`--jsonl`'s `skipped` objects let a script decide); a FIFO made as a FIFO on
  the other side (SFTP version 3 has no request that makes one; Inferred).

The calls of the draft (2026-11-02), each for the operator to confirm (Q86):

- This reverses T-143's call of a skip as a failure (66), as item 2 says; `docs/decisions.md`
  holds no row of it, so no ruling is changed.
- A special file is an item of its own (`Item::Special`, with its kind read from the mode: a
  FIFO, a socket, a character or a block device, else a special file), so that the other skips
  stay failures with no test of their words. Lost: a skip that a text marks as a special one.
- The `skipped` object of `--jsonl` is `{"event":"skipped","source":SRC,"why":"a FIFO"}`, the
  kind as the line says it. Lost: a word of its own (`fifo`); T-473's skips may take theirs.
- `mv -r` leaves each directory that holds a special file, at any depth, and says once that each
  special file stays with them; the rest of the source goes. Lost: the first failed `rmdir` that
  ends the removal, as today, which would leave each other part of the tree too.
- `Outcome` moved to `crates/podssh-cli/src/cp/outcome.rs`, and the steps on one name of
  `tree_copy.rs` to `crates/podssh-cli/src/cp/tree_items.rs`, so that `cp/mod.rs` (497 lines) and
  `tree_copy.rs` (499) stay under 500.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test cp_tree -- special
cargo test -p podssh-cli --test cp_parallel
sh scripts/dev.sh check   # interop-cp.sh: cp.tree.up and cp.delete.failed, as item 4 says
```

A new test of `cp_tree` (Unix), against the test's server (OpenSSH's `sftp-server`): a tree with
a file and two FIFOs (`libc::mkfifo`) goes up and down, exits 0, names each FIFO once on stderr
and no line twice, and copies the file; with `--jsonl`, two `skipped` objects; with `-q`, nothing
on stderr and exit 0. A tree with a name that is not UTF-8 still exits not 0, and says it once.
Two missing sources of one command line are each said once, and the exit is 66. Planted defect:
`report` says the kept failure again; the check of one line each fails.

## Correction

2026-11-02: item 4's failure for `cp.delete.failed` does not fail. A tree's file goes to its own
target path, and `transfer::remote_target` puts a file into a directory that is there at that
name, so a far directory at the name of a source file takes the file (T-297's test fails only as
its destination ends with `/`). The check takes its failure from a far directory that the login
may not write, made by the gate's root (73). `cp_tree`'s `delete_after_a_failed_copy_deletes_nothing`
took its failure from a FIFO on Unix too; it now takes it from a far file where the source has a
directory, whose `mkdir` fails also for root.

## Done

Drafted 2026-11-02 by an agent, which built nothing; merged and measured by the main session on
2026-11-03.

- `crates/podssh-cli/src/cp/outcome.rs` (new, from `cp/mod.rs`): `Outcome::fail` says a failure
  at once and keeps the first for the code, each later one for `--jsonl`; `said` tells `report`
  that the first was said. `report` (`crates/podssh-cli/src/cp/report.rs`) says the first failure
  only when nothing said it, and with `--jsonl` gives an `error` object for each failure and a
  `skipped` object for each special file. A list of sources says each failure when it comes
  (`settle`, `crates/podssh-cli/src/cp/session.rs`), as a tree does (`tree_copy::failed`).
- `crates/podssh-cli/src/cp/tree.rs`: `Item::Special` and its kind (`Special`), from the local
  walk's file type and the far walk's mode; `not_copied`, which `--delete` reads. Its unit tests:
  the kinds by mode, and `to_delete` with a special file and a skip.
- `crates/podssh-cli/src/cp/tree_copy.rs`: a special file is said once at the default level
  ("SRC: not copied: a FIFO"), kept for `--jsonl`, and `skip` in a dry run; no failure, so `mv -r`
  and `--delete` go on. `crates/podssh-cli/src/cp/tree_items.rs` (new, from `tree_copy.rs`):
  `mv -r` leaves a special file and the directories that hold it, and says so once; its unit tests.
  `podssh run` and `sftp`'s `put -r` and `get -r` take the same walk.
- The row of `-r`, the notes of `cp`, `docs/cli.md` (the paragraph of `-r`, the objects of
  `--jsonl`, `get -r` and `put -r`), and the row of `podssh cp` in `docs/STATUS.md`.
- `crates/podssh-cli/tests/cp_tree.rs`: `special_files_are_skipped_once_each_with_exit_0` (Unix),
  the Prove's paragraph above; `delete_after_a_failed_copy_deletes_nothing` takes its failure
  from a far file at a directory's name (the Correction).
- `scripts/interop-cp.sh`: `cp.tree.up` asks for 0, the FIFO's note once and no line twice;
  `cp.delete.failed` asks for 73 from a far directory that the login may not write.
- Planted defect: `scripts/plants/t476-said-twice.plant` (group `cli-tests`, with OpenSSH's
  `sftp-server` added in its SETUP): `report` says the first failure again; the new test fails.
- The merge: `cargo test -p podssh-cli --test cp_tree` (Unix, against OpenSSH's `sftp-server`), 8
  passed, `special_files_are_skipped_once_each_with_exit_0` among them; `--test cp_parallel`, 8
  passed; `--lib cp::`, 73 passed. The plant `t476-said-twice`, its patch applied and its RUN run
  by hand (its SETUP is `apk` of the build image): caught, the test of special files failed.
  rustfmt and clippy of `podssh-cli` with `-D warnings`, all targets: clean. `cargo todo remap`
  from the tree before the draft, in place of its port.
- Waits for the build image, which this host's Docker did not run: `scripts/interop-cp.sh`'s
  `cp.tree.up` and `cp.delete.failed`, in the gate's step `release` at each push.
# T-508: `scp` and `sftp` take no `--timeout`, where `cp` and `mv` need one with no terminal, and no manual says why

**Source:** the report of the operator's testing agents on `v1.0.0` (`35a0d19`), 2026-11-02 (T-500's
Source): its issue 08 (`08-timeout-inconsistent.md`) and its ledger's L-12, L-13 and L-30. With
stdin and stdout pipes, `cp` and `mv` exit 64 and ask for `--timeout`; `scp` and `sftp -b` run;
`scp --timeout 30s` and `sftp --timeout 30s` exit 64 with "unknown flag". `scp` to a server that
sends its version line and then nothing was still running when killed at 30 s. Related: GitHub #6
(T-008) and #12 (T-012), both closed. Read at `01e371e`.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A script that drives the four copy verbs must give `--timeout` to two of them and must not give it
to the other two; no manual says that the split is a choice, or why.

## Premise

- Read: the gate asks for `--timeout` with no terminal of each verb whose table has the flag
  (`crates/podssh-cli/src/dispatch.rs:384-408`, `crates/podssh-cli/src/non_interactive.rs:191-215`);
  `cp` and `mv` have it (`crates/podssh-cli/src/flags/copy.rs:74-75`), and `scp` and `sftp` have
  none, by T-139's Decision: as in OpenSSH, so that a script that runs `scp` in a pipe does not exit
  64, with ConnectTimeout and T-133's limits on each wait.
- Inferred, against the report's evidence: a server that sends its version line and then nothing
  holds the handshake, which ConnectTimeout bounds, 60 s by default
  (`crates/podssh-cli/src/ssh/keywords.rs:41-42`); the report killed `scp` at 30 s, before it.
- Read (L-30): `PODSSH_TIMEOUT` is the default of `--timeout` "for each command that has the flag"
  (`crates/podssh-cli/src/man/facts.rs:122-125`), as the report found; met.
- Read (L-13): the gate runs at the dispatch, before a verb reads its operands
  (`crates/podssh-cli/src/dispatch.rs:384-408`), so with no terminal `cp DIR HOST:` with no `-r`
  gets 64 for the missing `--timeout` first, and on a terminal 66.

## Approach

1. `scp` and `sftp` take `--timeout DURATION`, with `PODSSH_TIMEOUT` as its default, as a bound of
   the whole run (75 when it passes, as `cp`'s); it is never required, so T-139's Decision stands.
   The gate reads a field of the row that bounds and does not require, so that the table still
   decides.
2. The notes of `cp`, `mv`, `scp` and `sftp` say the rule and why: `cp` and `mv` need a bound with
   no terminal; `scp` and `sftp` take one and need none, as OpenSSH's tools run in pipes with no
   such flag, and ConnectTimeout bounds their login.
3. The order of L-13 stays: an error of the command line before a fault of the files.
4. Tests in `crates/podssh-cli/tests/scp_args.rs`: `scp --timeout 30s` and `sftp --timeout 30s -b`
   with no terminal go on to connect (no 64); a server of the test that sends its version line and
   then nothing ends `scp --timeout 2s` with 75 within 5 s, and, with no `--timeout`,
   `-o ConnectTimeout=3` ends it with 255 within 10 s.

## Decision

Recommendation, for the operator to rule: the flag on all four, required on two (the report's
first way, with T-139's reason kept). Lost: required on all four, as each script that runs `scp` in
a pipe would exit 64 (T-139); required on none, which drops the gate of T-008 and T-012 that the
testers of #6 and #12 asked for. L-13's order: a usage error comes before the work in each verb,
so that nothing is done by half.

**Ruled, Q72 (2026-11-02):** `scp` and `sftp` take `--timeout` as an optional bound, `PODSSH_TIMEOUT` as its default, never required; `cp` and `mv` keep theirs.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test scp_args -- timeout
cargo test -p podssh-cli --test non_interactive
```

Planted: the new field read as required: the test of `scp` with no terminal fails with 64.

## Correction

2026-11-03, the draft: item 4's 255 is `ssh`'s code. `podssh scp` exits with `cp`'s sysexits
(EXIT STATUS), and a handshake that ConnectTimeout ends is a hop that could not be reached
(`crates/podssh-ssh/src/run.rs:412` says "Err(timed_out) => return Err(HopError::Unreachable(timed_out)),"),
which a copy takes as a server that cannot be reached, 69
(`crates/podssh-cli/src/cp/link.rs:258`). Read, not measured; the test asks for 69 within 10 s.
The field of the row is `FlagRow::optional` (`crates/podssh-cli/src/flags.rs`), set by
`optional(row(...))` on the row of `--timeout` of `scp` and `sftp`, and false on each other row.

## Done

2026-11-03, drafted by an agent and merged here; the results are the merge's.

- `crates/podssh-cli/src/flags.rs`: `FlagRow::optional`, and `optional`, the row as a bound that is
  never required. `crates/podssh-cli/src/flags/scp.rs`: one row of `--timeout`, in `SCP_FLAGS` and
  `SFTP_FLAGS`, `optional`; the module's comment.
- `crates/podssh-cli/src/dispatch.rs`: the gate takes the row of `--timeout`: an `optional` one
  gives the flag, else `PODSSH_TIMEOUT`, else no bound, with a terminal or not; any other row is
  required with no terminal, as before. `sftp` gets the bound.
  `crates/podssh-cli/src/non_interactive.rs`: `optional_timeout`, which refuses a bad flag (64) and
  a bad variable (78) as `require_timeout_or_env` does. `crates/podssh-cli/src/sftp/mod.rs`:
  `run_sftp` bounds the whole run, the login and the batch, and says "the --timeout of N s
  passed" with 75. `scp` takes the bound of `cp`'s run (`run_cp`'s `deadline`), unchanged.
- `crates/podssh-cli/src/man/notes.rs`: the notes of `cp` (the rule, and why `scp` and `sftp` need
  none), `mv`, `scp` (a note of its own in place of "takes no flag for a time limit") and `sftp`.
  `docs/cli.md`: the bullet of `scp` and `sftp` in place of "No `--timeout`", and the bullet of
  `cp`'s limits. `docs/STATUS.md`: a row.
- Tests: `crates/podssh-cli/tests/scp_args.rs`, `timeout_is_a_bound_that_scp_and_sftp_never_require`
  (offline, no terminal: `scp --timeout 30s`, `scp`, `sftp --timeout 30s -b` and `sftp -b` 69;
  `--timeout 30x` and `0` 64; `PODSSH_TIMEOUT=30x` 78, `30s` 69; `cp` with neither 64) and
  `timeout_ends_scp_and_sftp_at_a_server_that_says_nothing` (a listener of the test on the
  loopback that sends `SSH-2.0-...` and then nothing: `scp --timeout 2s` 75 within 5 s, with "the
  --timeout of 2 s passed"; `sftp --timeout 2s -b` 75 within 5 s; `scp -o ConnectTimeout=3` 69
  within 10 s), each process killed past its limit: passed (`scp_args -- timeout`, 3, with
  `scp_goes_on_to_connect_with_its_own_letters_and_no_timeout`; `scp_args` 8).
  `crates/podssh-cli/tests/non_interactive.rs`, `an_optional_timeout_bounds_and_is_never_required`
  and `scp_and_sftp_pass_the_gate_with_no_timeout` (with neither, `scp` and `sftp` say what their
  command line lacks, never the gate): passed (`non_interactive` 17).
- Planted defect: `scripts/plants/t508-optional-required.patch` and `.plant` (group `cli-tests`, no
  SETUP, offline): the gate's arm of an `optional` row taken out, so each row is required;
  `timeout_is_a_bound_that_scp_and_sftp_never_require` must fail with 64. `git apply --check` of
  the patch: passed. Its run (`sh scripts/plant-each.sh --here`): caught.
- The merge: rustfmt and clippy (all targets, `-D warnings`) clean; the lib 746, `man_page` 10,
  `flag_table` 9, `man_flag_parity` 6, `man_json` 4. `scripts/interop-sftp.sh` runs `scp` and `sftp` with no
  `--timeout`, which still needs none.

# T-510: `edit` with no terminal refuses an editor that needs none, and a copy kept after a conflict stays for ever

**Source:** the report of 2026-11-02 (T-500's Source): its ledger's L-15 and L-16. `podssh edit`
with stdin and stdout not a terminal exits 64 whatever `EDITOR` is, and works under
`script -qec`; after a conflict (73) the copy stays in `edit-HASH` of the cache, which nothing
removes. Read at `01e371e`.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

An agent cannot use `edit`'s check of the far file, by which a change on the server is never lost,
with an editor that is a script (`sed -i`); it must copy down and up with `cp`, with no check. Each
conflict leaves a directory in the cache with no end.

## Premise

- Read, against the report's order: the editor is chosen first, and the terminal checked after it
  (`crates/podssh-cli/src/edit/mod.rs`, lines 90-98 at `0548810`): with no terminal, each editor is
  refused, whatever it is.
- Read: the editor runs on the copy with podssh's own terminal
  (`crates/podssh-cli/src/edit/editor.rs`, line 89 at `0548810`); the check of the far file and the
  copy up need no terminal (`crates/podssh-cli/src/edit/mod.rs`, lines 1-12 there).
- Read: a copy that holds a change stays and is named, by design
  (`crates/podssh-cli/src/edit/mod.rs`, lines 9-12 and 154 at `0548810`), in a new directory of the
  cache for each run (`crates/podssh-cli/src/edit/local.rs`, lines 52-54 there).

## Approach

1. `edit --no-terminal` runs the editor with no terminal: its stdin `/dev/null` and its stdout on
   podssh's stderr, so that `EDITOR='sed -i s/a/b/'` works; `--timeout` bounds the editor's run,
   and the gate asks for it with no terminal, as for `cp`. With no terminal and no flag, the
   refusal names the flag.
2. After a conflict, the line names the directory to remove after the merge: "your copy stays at
   P; rm -r DIR once you merged it".
3. A later `edit` says once that copies kept for more than 7 days are in the cache, with their
   directory; it removes none.
4. Tests in `crates/podssh-cli/tests/edit_args.rs` and against the harness: `--no-terminal` with
   an editor of the test that adds a line: the far file has it, 0; the far file changed meanwhile:
   73, and the copy kept; no `--timeout` with no terminal: 64.

## Decision

A flag, not a guess from `EDITOR`: podssh cannot tell an editor that needs a terminal from one that
does not, and `vi` with no terminal waits for ever. Lost: the editor run with no terminal whenever
there is none. A kept copy is never removed by podssh: each holds a change of the user's.

The calls of the draft (2026-11-03):

- `edit` has a dispatch of its own (`Parsed::Edit`), which the gate of `cp` does not see, so the
  rule is `edit`'s, in the gate's words: with `--no-terminal` and no terminal,
  `require_timeout_or_env`, as for `cp` (64, and 78 for a bad `PODSSH_TIMEOUT`). The refusal of no
  terminal comes first and names `--no-terminal`, so a run with neither flag is told of the flag
  that it lacks, not of a bound for a mode it did not ask for.
- `--timeout` without `--no-terminal` is refused (64), and `PODSSH_TIMEOUT` is read with
  `--no-terminal` alone: on a terminal a person decides how long an edit takes (T-149), and a
  `PODSSH_TIMEOUT` that a script set for `cp` must not end a person's edit. Lost: the bound on a
  terminal too.
- The bound covers the editor's run only, as item 1 says; the fetch and the send keep their own
  limits. When it passes, or the first SIGINT or SIGTERM comes, podssh ends the editor, on Unix
  with its process group, which it gets at its start, so that what a script started dies too
  and holds stderr open no more; the exit is 75, or 130; a copy that holds a change stays,
  named, and one with none goes. Lost: the editor's own process alone (a shell's `sleep` lives
  on and holds podssh's stderr).
- The line of a kept copy names its directory after each failure that keeps one, not after a
  conflict alone, in one helper: each such copy needs the same removal.
- The age of a kept copy is that of the newest file in its `edit-*` directory, else of the
  directory; the line is at the default level, so `-q` silences it.
- `scripts/interop-edit.sh`: `kept` reads the path before `; rm -r`, `edit.far_changed` asks for
  the directory in the line, and a new check, `edit.no_terminal_script`, runs the script editor
  with `--no-terminal` against OpenSSH, with no pty (`scripts/interop-baseline.txt`, the floor 9).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test edit_args
cargo test -p podssh-cli --lib edit
```

Planted: `--no-terminal` that still checks the terminal: the test of the editor of the test fails
with 64.

## Done

2026-11-03, drafted by an agent and merged here; the results are the merge's.

- `crates/podssh-cli/src/edit/mod.rs`: `EditArgs` gains `no_terminal` and `timeout`; `how_of`
  gives how the editor runs, or the refusal (the Decision's order); the run passes it to the
  editor, takes `Ended` (75 and 130 with a copy kept or gone), names the directory of a kept copy
  (`rm -r DIR once you merged it`), and says the kept copies older than 7 days; its unit test,
  `no_terminal_takes_a_bound_and_a_terminal_takes_none`: passed (`--lib edit` 8).
- `crates/podssh-cli/src/edit/editor.rs`: `How` and `Ended`; with no terminal the editor gets
  `Stdio::null()` and podssh's stderr for its stdout, on Unix a process group of its own, and a
  wait of 50 ms steps until its end, the bound or the first SIGINT or SIGTERM, which kill the
  group. `crates/podssh-cli/src/edit/local.rs`: `stale`, `stale_line` and `STALE`, and their test,
  `a_kept_copy_older_than_seven_days_is_named_and_stays`: passed.
- `crates/podssh-cli/src/flags/edit.rs`: the rows of `--no-terminal` and `--timeout`.
  `crates/podssh-cli/src/man/notes_edit.rs`: a note of `--no-terminal`, and the kept copies.
  `crates/podssh-cli/src/man/facts.rs`: `PODSSH_TIMEOUT` is `edit`'s with `--no-terminal` alone.
  `docs/cli.md`: the section of `podssh edit`. `docs/STATUS.md`: a row.
- Tests: `crates/podssh-cli/tests/edit_args.rs`, offline: `with_no_terminal_it_is_64` asks for the
  flag's name; `no_terminal_needs_a_bound_and_gets_past_the_terminal` (64 with no bound, 64 for
  `30x`, 78 for a bad `PODSSH_TIMEOUT`, 64 for `--timeout` alone, and with a bound past the
  terminal to the copy's directory, 78 of `PODSSH_CACHE_DIR=none`);
  `the_help_shows_the_connection_flags_and_no_terminal` in place of
  `the_help_shows_the_connection_flags_and_no_timeout`. Against the test's server and OpenSSH's
  `sftp-server` (Unix): `no_terminal_runs_an_editor_that_is_a_script`, the editor `sh SCRIPT`: a
  line added, 0, stdout empty, no copy left; the far file changed by the script meanwhile, 73,
  the far file as the script left it, the copy kept and its directory named; `sleep 30` under
  `--timeout 2s`, 75 within 20 s: `edit_args` 7 passed, these among them.
- `scripts/interop-edit.sh` and `scripts/interop-baseline.txt`, as the Decision says; `podssh-todo
  interop`: 733 ids meet the baseline. Their run: the gate's interop (the build image).
- Planted defect: `scripts/plants/t510-terminal-still-checked.patch` and `.plant` (group
  `cli-tests`, no SETUP, offline): `how_of` refuses each run with no terminal first;
  `no_terminal_needs_a_bound_and_gets_past_the_terminal` must fail. `git apply --check` of the
  patch: passed. Its run (`sh scripts/plant-each.sh --here`): caught.
- The merge: rustfmt and clippy (all targets, `-D warnings`) clean; the lib 748, `man_page` 10,
  `flag_table` 9, `man_flag_parity` 6, `man_json` 4.

# T-700: `podssh sftp` prints a line before the relay's byte cap stops a transfer

**Source:** GitHub #167
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh ssh` prints one line on stderr when its relay session nears the relay's byte cap
(`crates/podssh-cli/src/ssh/near_cap.rs`, T-461). `podssh sftp` prints none. The meter already stops a
transfer before the cap with "the relay session is near its limits", so no byte is lost, but a user
who starts a large `put` has no earlier notice that the budget is nearly gone.

## Premise

- Read: `near_cap::spawn` has one call site: `crates/podssh-cli/src/ssh/tries.rs:55`. It takes a
  `RelayStatus` (`crates/podssh-cli/src/ssh/near_cap.rs:99`), not a `Meter`. No file under
  `crates/podssh-cli/src/sftp/` calls it.
- Read: `crates/podssh-cli/src/sftp/run.rs:191` hands `self.link.meter` to `bysftp::down` and `up`;
  `crates/podssh-cli/src/cp/link.rs:96-104` stops the transfer with the failure
  "the relay session is near its limits"; `Meter::left` is at `crates/podssh-cli/src/cp/link.rs:83`.
- The issue says the transfer is "cut mid-way". That is not right: the meter stops it before the cap.

## Approach

1. Change `near_cap` so that its reader takes a source of the left bytes (a closure or a trait) in the
   place of a `RelayStatus`; keep `ssh` working with its own source.
2. Spawn the reader beside the sftp session, from `self.link.meter`.
3. Print the line at 80 % and at 95 % of the budget, once each, with the text of
   `near_cap.rs` `line`. Print nothing with `-q`. Add no flag; `PODSSH_SESSION_BUDGET` already
   lowers the budget.
4. Leave `cp` and `scp` as they are (see Decision).

## Decision

The coordinator ruled on 2026-11-09: the 80 % and 95 % line is for `sftp` only. Alternative that lost:
the line for `cp` and `scp` too. It loses because they rotate sessions before the cap (T-137, done)
and a warning there would tell nothing the user can act on.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib near_cap
cargo test -p podssh-cli --lib sftp::
# PODSSH_SESSION_BUDGET=1048576 podssh sftp against a stand-in relay (scripts/fake-relay.py) and a
# put larger than the budget: the line comes first, then the stop.
```

Plant a defect (the reader never starts). The test must fail on it.

## Done

Partial, 2026-11-09: drafted (DRAFT T-700, `3f00b2ec`) and merged by the main session, with no
repair.

- Premise checked at the cited lines: right. `near_cap::spawn` had one call site (`ssh/mod.rs`), and
  `sftp/` did not call it. `near_cap::watch` already took a closure for the count, not a
  `RelayStatus`, so only the lines needed a generalisation.
- `ssh/near_cap.rs`: `watch_lines` (each `(bytes, line)` once, in order; a jump past two marks says
  both; `None` from the count ends it), `sftp_marks` (80 % and 95 % of the budget) and `spawn_sftp`
  (none without a relay, none under `-q`, since `log.info` is hidden there). `watch` is now a one-mark
  case of `watch_lines`: `ssh` keeps its line and its behaviour. The module is `pub(crate)`.
- `cp/link.rs`: `Meter::budget` and `Meter::carried` (the payload so far; `None` with no relay or once
  the session ended). `sftp/mod.rs` spawns the watch after `open_sftp` and aborts it before the close.
- Decision: the line of sftp is its own text (percent, budget, cap, "a transfer that needs more
  stops"), not `line`'s: at 80 % `line`'s "has carried N MiB" would name the budget, not the count.
  Alternative that lost: `line` as it is. `cp` and `scp` get none (the coordinator, 2026-11-09).
- Manual: `man/facts.rs` ("Session limits") and `docs/cli.md` (the near-cap paragraph) say it.
- Tests: `near_cap::tests::sftp_says_80_then_95_once_each`,
  `sftp_says_both_when_the_count_jumps`, `sftp_says_nothing_after_the_end`,
  `sftp_spawns_no_watch_without_a_relay`, and the two old ones: `cargo test -p podssh-cli --lib
  near_cap`, 7 passed; planted, one mark in place of two, three fail. `cargo test -p podssh-cli --lib`:
  1,018 passed; `--test man_page`, `man_flag_parity`: passed; rustfmt: no change.
- Waiting: the run against the stand-in relay (`PODSSH_SESSION_BUDGET=1048576`, a `put` larger than
  the budget: the line, then the stop). No test of `sftp` drives `scripts/fake-relay.py`, and the
  unit tests do not reach the spawn in `sftp/mod.rs`; that run is its check.

2026-11-10: the run against the stand-in relay, as a test.

- `crates/podssh-cli/tests/sftp_near_cap.rs`: `a_put_larger_than_the_budget_says_80_percent_then_stops`
  and `with_dash_q_the_lines_are_not_said_but_the_stop_is`. Each starts `scripts/fake-relay.py` in its
  `rate:1500000` mode (the harness cell `Cell::fake_relay_mode`) and the tests' SSH server with its
  `sftp-server`, and runs `podssh sftp -b` with a `put` of 14 MiB and `PODSSH_SESSION_BUDGET` at 12 MiB.
  The first asserts that stderr holds the 80 % line once, and the meter's "the relay session is near its
  limits" after it, that 95 % came at most once, and that the exit code is not 0; the second, the same
  with `-q`: no line, and still the stop. It skips with a word where Python, openssl or an
  `sftp-server` is not found.
- Measured: `cargo +1.99 test -q -p podssh-cli --test sftp_near_cap`: `test result: ok. 3 passed` (the
  third is the harness's own), 11.7 s, three runs in a row. Planted (`spawn_sftp` returns `None` at
  once): `a_put_larger_than_the_budget_says_80_percent_then_stops` fails with `no "has carried 80 % of the
  12 MiB ..."`; the `-q` test passes, as it should. Reverted.
- The Prove's 1 MiB budget cannot show the line, which the run found: the meter stops a put when
  `Meter::left` is under the request, the 64 KiB of `OVERHEAD` and `RELAY_ROOM`
  (`3 * run::WINDOW` = 1.5 MiB, `cp/chunks.rs`), so under 1.6 MiB before the budget. A budget of 1 MiB
  stops at about 0 %; one under 8 MiB stops before its 80 % mark; one under 32 MiB, before its 95 %.
  At the relay's own 60 MiB, 80 % (48 MiB) has 10 MiB to spare, and 95 % (57 MiB) comes 1.4 MiB before
  the stop at 58.4 MiB, which a link above about 5 MB/s crosses in less than one look of 250 ms
  (`near_cap::EVERY`). So on the real budget the 80 % line comes, and the 95 % one can be missed on a
  fast link; on a small budget (a relay whose `max_session_bytes` is under 10 MiB, T-342) neither
  comes. The test therefore uses 12 MiB and a slow link, and asserts 80 % only. Nothing is changed in
  the code: the choice of marks against the room (marks of the usable budget, `budget - room`, or one
  last line at the stop) is the coordinator's, as the Decision of 2026-11-09 fixed 80 % and 95 % of
  the budget.

# T-779: A copy of 200 MiB through `podssh serve NAME` failed once after 796 s, from a cloud container

**Source:** the first run of `scripts/m5-in-sandbox.sh` on 2026-11-14, from a cloud session (T-113).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

M5's exit in a sandbox, run in this cloud container with both ends there, copied 200 MiB up through the
live relay to `podssh serve NAME` and failed: `podssh: 0 copied, 1 failed, in 796.3 s` (exit 69), and the
copy down then said `podssh: node://NAME: no connection to the server` (69). The second run of the same
script, minutes later, passed (200 MiB up in 50 s, down in 44 s, equal SHA-256), as did two runs in the box
(54 and 63 s up). The script removed its logs with its directory, so the cause is not known: a drop that the
copy should have outlived (T-136 continues from an offset, T-137 opens a new session before the relay's
limits), the agent proxy that each byte crossed twice, or the node.

## Premise

- `scripts/m5-in-sandbox.sh:81` says "cp --timeout 28m": the copy has 28 minutes,
  and failed at 796 s, well before, so its own retries ended it.

## Approach

1. Keep the logs of a failed run (the script does since this entry: its directory stays, with no key and
   no pair) and run it again from this kind of host until it fails, or ten runs pass.
2. From the logs of `cp` and of `serve`'s node: which leg dropped, whether `cp` tried a new session, and
   why it gave up. Repair what the logs name; a drop that the copy should survive is a defect of `cp`.
3. A test that makes the same drop at the stand-in relay, if the logs name one.

## Prove

```sh
sh scripts/m5-in-sandbox.sh target/x86_64-unknown-linux-musl/release/podssh
```

Ten runs in a row from a cloud container pass, or the failure is named and repaired with a test that makes it.

## Done

Partial, 2026-11-14: three more runs of `sh scripts/m5-in-sandbox.sh target/x86_64-unknown-linux-musl/release/podssh`
from this cloud container, with the logs kept on a failure, each passed (200 MiB up in 40, 48 and 44 s, down in 37
s each, SHA-256 equal). The entry waits for the next failure of the script, whose logs it keeps.

2026-11-25: one run of `sh scripts/m5-in-sandbox.sh target/debug/podssh` from a cloud container failed on this host's
full disk, not on the fault of this entry: `write at 195317760: ... No space left on device` (73), then the copy down
found no file (66). A black-box tester's files of 200 MiB beside it had filled the disk. The run does not count; the
entry still waits for a run that fails with free space, whose logs the script keeps.

2026-11-25, with free space: `sh scripts/m5-in-sandbox.sh target/debug/podssh` from this cloud container passed
(each key step ok; 200 MiB up in 115 s and down in 121 s through the live relay, SHA-256 equal). Five runs from a cloud
container have passed since the one failure; it waits for a failure with its logs, or five more.

2026-12-03: five more runs of `sh scripts/m5-in-sandbox.sh target/debug/podssh` from this cloud container, one after
another, each passed with each key step ok (200 MiB up in 126 to 138 s and down in 145 to 158 s through the live
relay, SHA-256 equal), with this session's serve (T-1083's window, T-1075's roads, T-1076's reload) in the binary. Ten
runs in a row from a cloud container have passed since the one failure: the Prove holds. The failure of 796 s was not
seen again; a new one gets an entry of its own, with the logs that the script keeps.

# T-831: A 7-bit transfer envelope for a session whose pty damages ZMODEM

**Source:** the donor study of 2026-11-18, report 01 (trzsz/trzsz at f73b234); the tracker issue is PodUtils/podssh#317.
**Category:** research
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

T-148 moves a file inside a pty session with ZMODEM. ZMODEM escapes a few control bytes and sends
the rest as they are. A multiplexer or a container's tty path can rewrite bytes (tmux repaints
and may convert binary input), so a transfer can stall. trzsz keeps every payload to the
alphabet of base64, so no control byte crosses the pty, and it resynchronizes each line. It needs
its own binary at the far end, as podssh's ZMODEM needs `sz` or `rz`; what it saves is the
second channel. It is not measured whether podssh's ZMODEM fails in these places.

## Premise

- Read: the start of a transfer is found in the output by `crates/podssh-ssh/src/zmodem/detect.rs:1`;
  the keys, the question and the transfer belong to the session (`docs/terminal.md:466`).
- Read: T-148's Correction says the gate has no `sz` or `rz`, so no run of ZMODEM through tmux or a
  container exists in the record.
- Read in the donor report, not verified here: trzsz's lines are `#KIND:` plus base64, resynchronized
  at the last `#KIND:` of a line, with a CR that ends a read joined to the next line
  (trzsz/trzsz:trzsz-libs/trzsz/libs/utils.py:575-588); one frame in flight, its byte count echoed,
  a chunk of 1 KiB that doubles after a fast ack (trzsz/trzsz:trzsz-libs/trzsz/libs/transfer.py:202-205).

## Approach

1. Measure first: podssh's ZMODEM through tmux (normal mode), through `podman exec -t`, and through a
   pty that maps CR and LF, with `scripts/interop-pty.py` as the driver. Write the rate of failures
   and the cause in `docs/terminal.md`. Build only where a fault shows.
2. If one shows: a second carrier in the same session, chosen by the trigger line that the far
   side paints (a printable line, saved cursor first), which the session removes from the display as
   T-148's start is removed. Frames are `#KIND:` lines of base64, one in flight, the received count
   echoed, the chunk doubling after a fast ack and falling to 1 KiB after a slow one; a read that
   fails to parse resynchronizes at the last `#KIND:`.
3. Reuse T-134's rule: a temporary name, SHA-256 of the file, then the rename. Keep MD5 out. Drop the
   donor's loopback listener for bulk bytes: rule 2 of `AGENTS.md` forbids a listener that nobody
   asked for, and this carrier is for the case where no second channel exists.
4. Each wait has a limit (20 s); a stop leaves no half file under the final name.
5. Shared code first: the framing is sans-IO; ask podcrates by a COORD issue whether `pod-term` or
   another crate should hold it before a copy is written here.

## Decision

Step 2, 2026-11-25: how a user starts the envelope at the far end. The codec holds the far role,
and the far end must run it (`docs/terminal.md`, "Roles"), as `sz` and `rz` run ZMODEM's.

- **Chosen: podssh itself, `podssh tx send FILE` and `podssh tx receive [DIR]`.** The far role is
  the same codec of the same tag, so the two ends cannot drift; podssh is one static binary that
  runs on each host where the near end runs, and a host whose only way out is HTTPS can fetch it
  (`podssh update`, the release's installer), or receive it by ZMODEM outside tmux, or have it as
  the server of `podssh serve`. One verb with two words, as `config import` and `detached`, under
  "Copy files"; no flag. Its name is the trigger's (`#PODSSH-TX`), short to type at a far prompt
  as `sz` is. The near end needs nothing new: the session's watch of ZMODEM (`Zmodem`) scans for
  the trigger first and shares its question, its directory, its keys, its write limit and its
  ends, so `crates/podssh-ssh/src/io.rs` and its pump do not change.
- Lost: **a POSIX `sh` script** (base64, `cksum`, `sha256sum` and `stty` of the far host): `cksum`
  is CRC-32/CKSUM, not the frame's CRC-32/ISO-HDLC; `sh` has no read with a time limit, so the
  resend, the 20 s waits and the five CAN cannot hold; it is a second implementation of the wire
  that no test pairs with the codec.
- Lost: **a Python script**: Python is not on each host (the sandboxes of `docs/target-environment.md`
  lack it), and it is a second implementation too.
- Lost: **trzsz's `trz` and `tsz`**: another wire (its own frames, MD5, a listener on the
  loopback, which `AGENTS.md` rule 2 forbids), and a second program to install.
- Lost: **a separate small binary of the far role**: a second artifact to build, sign and ship in
  each release, with no gain over the one static binary, which the far host can run as well.
- Lost: **two verbs, `podssh sz`-like names**: a user of a terminal with its own ZMODEM would read
  them as ZMODEM's, and two verbs double the rows of the manual for one feature.

Beside it: one switch for both watches, `PODSSH_ZMODEM=off` (a second variable would name the same
watch); a receiver at the far end never replaces a name that its directory has (the near end asks
`y`, as for `sz`), and the far end answers `SKIP`; the far end stays for the codec's `LINGER`
after it kept a file (version 2), and Ctrl-C or Ctrl-D from the near end, whose keys pass once its
session ended, ends that wait sooner; a send that ends `Unconfirmed` exits 0 with its words.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test pty_envelope   # frames, resync after junk, limits (after step 2)
cargo test -p podssh-cli --lib tx              # the words of podssh tx and its exit codes
cargo test -p podssh-cli --test flag_table --test man_flag_parity --test man_page
```

The gate's `scripts/interop-pty.py` runs `podssh tx` in tmux against OpenSSH (`pty.envelope.*`).

## Done

Step 1, 2026-11-23: measured in a Claude Code cloud container (OpenSSH 9.6p1 on 127.0.0.1, lrzsz
0.12.21rc, tmux 3.4, podman 4.9.3), `podssh ssh --direct` in a local pty, a new session for each
run, a 1 MiB random file each way with SHA-256 compared and 60 s at most; the table and the commands
are in `docs/terminal.md` ("Where ZMODEM survives"). Passed: the plain shell (`sz` 25 of 25, `rz` 145
of 145), `podman exec -it` (5 of 5 each way), a far pty with `-icrnl -onlcr` (5 and 45 of 45) and with
`inlcr igncr ocrnl onlret` (`sz` 5 of 5); lrzsz sets its tty raw, so the mappings of a pty do not
reach the bytes. Failed: tmux in normal mode, 0 of 5 each way, also with `sz -e` and `rz -e`: tmux
repaints `sz`'s output as a screen and drops ZDLE (0x18) from the header, so podssh finds no start,
and it reads podssh's bytes as keys. Conclusion: the fault that step 2 is for shows, under tmux
(and, by the same mechanism, presumably any program that emulates a terminal between the far
shell and the pty), so step 2 is justified; the container and pty paths need no envelope.

Found beside it, not a fault of the envelope: 3 of 205 runs of `rz` under `inlcr igncr ocrnl onlret`
stopped with podssh silent past its 40 s limit (twice at `16384 of 1048576 bytes`), Ctrl-C and CAN
ignored, while the far `rz` waited in a read on its raw tty; one such podssh outlived its terminal
for 30 minutes, idle, the file open at 851,968 bytes. A transfer that waits must keep its limit, its
keys and the end of the session; this wants an entry of its own (`crates/podssh-ssh/src/io.rs`, the
pump's `zmodem_out` and `io/send.rs`).

2026-11-24: podcrates writes the codec in pod-term (COORD-153, PodUtils/podcrates#258, answering
COORD-137, #346); the design it asked for is in `docs/terminal.md` ("The 7-bit envelope (T-831, step
2): the design for pod-term"): the trigger line `#PODSSH-TX1:S|R:<id>:<crc32>` (a fresh random id
and a CRC, removed from the display), frames `#KIND:<base64>!<crc32>` read across CR, LF, CRLF,
wrapped lines and escape sequences, nine kinds (`HELO`, `OFFR`, `TAKE`, `SKIP`, `DATA`, `ACKN`,
`DONE`, `KEPT`, `STOP`), one `DATA` in flight with the echo of its offset and the received count, a
chunk of 1 KiB to 32 KiB, the resend, the resync, the limits (a frame of 44,032 bytes, 64 KiB of
junk, 20 s each wait), the cancel paths of T-859, T-134's temporary name, SHA-256 and rename, the
sans-IO interface and a table of test vectors (each frame computed with Python's `base64` and
`zlib.crc32`). Step 2 waits for the podcrates tag that carries `pod_term::transfer`; then podssh
wires it into the session as T-148's ZMODEM is wired (the far program, the question, the keys, the
write limit), and the Prove's `pty_envelope` test runs the vectors against it.

Step 2, drafted 2026-11-25 against version 2 of the codec (podcrates `v0.84.0`, COORD-155; the
draft names no tag: the main session takes `v0.84.0`), UNVERIFIED, not built:

- The near end: `crates/podssh-ssh/src/zmodem/session/envelope.rs` (the codec's near role, the
  question, T-134's copy through `files::Incoming`, the read of the file sent at each offset, each
  end in one line), wired into `Zmodem` (`crates/podssh-ssh/src/zmodem/session.rs`: its scan comes
  first while ZMODEM runs nothing; `busy`, `transferring`, `deadline`, `tick`, `take`, `keys`; the
  write limit and `hangup` through `cancel` in `crates/podssh-ssh/src/zmodem/session/acts.rs`).
  `files::open_whole` and `files::read_at` read a file of any size below 2^63.
- The far end: `crates/podssh-ssh/src/zmodem/far.rs`, and the verb `tx` of
  `crates/podssh-cli/src/tx.rs` with its rows (the flag table, the group, the usage, the
  positionals, the parse, the dispatch, the manual's notes, `crates/podssh-cli/tests/flag_table.rs`).
- Tests: `crates/podssh-ssh/tests/pty_envelope.rs` (the vectors T, the exchanges, X1, X2, X4 to X8,
  X10 to X13, X17, X19, X20, byte for byte; the Python-computed `STOP` frames of CAN, `..`, the
  wait and the limit), `crates/podssh-ssh/tests/envelope_ends/mod.rs` (T-859's ends each way), and
  `crates/podssh-ssh/tests/envelope_damage/mod.rs` (a file of 150,000 bytes each way through a model of tmux: rows
  after cursor moves, a far end wider than its pane, a repaint, a status line in a frame, a lost
  write). The gate's `pty.envelope.send`, `.temp` and `.receive` in tmux
  (`scripts/interop-pty.py`, `scripts/interop-baseline.txt`).
- Results, merged by the main session on 2026-11-25 (the draft's diff applied on `main` at `c6fa76a`,
  the record's citation conflicts taken from `main` and moved by `cargo todo remap`):
  `cargo test -p podssh-ssh --test pty_envelope`: 11 passed; `--lib`: 552; `--test zmodem`: 23;
  `cargo test -p podssh-cli --lib` (with `tx`): 1309 passed; `--test flag_table --test
  man_flag_parity --test man_json --test man_page`: each passed. The manual's text rules found 7
  sentences over 25 words in `tx`'s notes and `PODSSH_ZMODEM`'s fact; each was split, and
  `llms.txt` and `llms-full.txt` written again. Clippy (`-D warnings`) found four `&mut PathBuf`
  where `&Path` does (`envelope.rs`) and a needless borrow in the test; each repaired, then clean.
- The run in tmux (OpenSSH 9.6p1 on 127.0.0.1:2201, tmux 3.4, `scripts/interop-pty.py` with a user
  `podtest`): at first `pty.envelope.send` failed: the near end stopped with "no frame in 64 KiB of
  output". tmux's own output (`script` around it) showed why: a `DATA` of 2 KiB is 23 rows at 120
  columns, and tmux, behind its client, scrolled and redrew only the last screen, so the frame's
  `#DATA:` head was never painted; the resend repeats the same bytes, cut the same way. A file of
  500 bytes passed, 3,000 failed. The far end (`crates/podssh-ssh/src/zmodem/far.rs`, `put`) now
  writes a frame in parts of half its pane with 40 ms between them: 3,000 bytes and 1 MiB then
  crossed intact (1 MiB in 52 s), and `pty.envelope.*` passed 3 runs of 3 after the script waited for
  tmux's `[exited]` before its marker (keys typed earlier went to the closing pane). Planted, the
  draft's unpaced `put`: `pty.envelope.send` failed as above. The codec has no way to keep a frame
  within the pane's rows (its chunk is 1 KiB to 32 KiB whatever the pane), which would need no
  pause: asked of podcrates (`TODO/issues.md`, the COORD issue of this merge).
- The draft's own planted defects (the trigger shown, a key passed in a transfer, the rename before
  `Verified`) wait for T-251, as each planted run does until podssh is stable (Q88).
- The draft asked nothing of podcrates; the merge asks the pane's rows (above).


# T-919: `podssh tx`: the manual names the rule of each end for a name that exists, and its usage shows one argument

**Source:** the black-box pass of 2026-11-25 on `podssh tx` (T-831), findings 4 and 15.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Finding 4: `tx send data.bin` into a near directory that has `data.bin` asks "podssh: /tmp/qa4/near/data.bin exists. Replace it?
[y/N]" and replaces on `y`; with no answer it waits with no limit. The manual's notes said only "a name that DIR has already is never
replaced", which is the far end's rule of `receive`; the near end's question was in `docs/cli.md` alone.

Finding 15: `podssh tx --help` showed `[FILE | DIR]...` (repeatable), but a second argument is refused with 64.

## Premise

- The near end asks, and replaces only after `y`: `crates/podssh-ssh/src/zmodem/session/envelope.rs:283` says "exists. Replace it?
  [y/N]" in the question; the far end never replaces: `crates/podssh-ssh/src/zmodem/far.rs:242` says "exists, and was not
  replaced" and the end is `Failure::Stopped`, exit 75.
- The positional of `tx` takes any number of words, `crates/podssh-cli/src/positionals.rs:288`, and `ask` in `crates/podssh-cli/src/tx.rs`
  refused a second one, so the help's "..." promised what the run refused.

## Approach

1. The notes of `tx` (`crates/podssh-cli/src/man/notes_tx.rs`) say both rules: `receive` never replaces a name that DIR has, it
   skips the file and exits 75; at the near end a name that exists asks `Replace it? [y/N]`, and only `y` replaces it.
2. The positional takes at most one word (`num_args(0..=1)`), so the help shows no "..." and clap refuses a second word with 64
   before `ask`. The usage reads `send FILE | receive [DIR]`.
3. `docs/cli.md` says the same, and that the near end's question has no limit by design.

## Decision

- **The near end's wait for an answer keeps no limit.** The design of the envelope has the near end tell the far end that it
  waits (`HOLD`, `docs/terminal.md`, "The 7-bit envelope (T-831, step 2)"): a person answers, and a limit would abandon a
  transfer that a person is about to allow. The alternative, a limit of minutes that counts as "no", loses a file silently
  for a person who stepped away; Ctrl-C at the near end already ends the wait at will. It is now documented in the manual and
  in `docs/cli.md`.
- **The usage reads `send FILE | receive [DIR]`**, as the finding asked, in place of `SUBCOMMAND [FILE | DIR]`; the argument list
  still names SUBCOMMAND and `FILE | DIR`, each once, with no "...".

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib tx::
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_flag_parity --test man_json --test man_page --test flag_table
```

`podssh tx --help` shows `Usage: podssh tx send FILE | receive [DIR]` and `[FILE | DIR]` with no dots; `podssh tx send a b` exits 64.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/man/notes_tx.rs`,
`crates/podssh-cli/src/positionals.rs`, `crates/podssh-cli/src/help.rs` (the usage), `docs/cli.md`, `llms-full.txt` (edited by hand;
write it again with the manual's generator). Test: `the_help_shows_one_argument_and_the_parser_takes_one` in
`crates/podssh-cli/src/tx.rs`. UNVERIFIED: that every sentence of the notes is 25 words or fewer in the test's count, and that clap's
refusal of a second word gives `Parsed::Usage`.

Merged by the main session on 2026-11-25 (after `08abb98`) and run: `cargo test -p podssh-cli --lib` 1319 passed,
`--test flag_table`, `man_flag_parity`, `man_json` and `man_page` passed, `-p podssh-ssh --lib` 556, `--test
pty_envelope` 11, `--test zmodem` 23; `scripts/interop-pty.py` against OpenSSH 9.6p1 through tmux 3.4,
`pty.envelope.*` passed; `llms.txt` and `llms-full.txt` written again; clippy (`-D warnings`) and rustfmt clean.

# T-920: `podssh tx`: the lines that a transfer the near end never took leaves on the screen are documented

**Source:** the black-box pass of 2026-11-25 on `podssh tx` (T-831), finding 17.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

With the near end not watching (`PODSSH_ZMODEM=off`), `tx` exits 75 "no answer from the peer in time" after 120 s, which is right, but
the raw `#PODSSH-TX2:S:...` and `#STOP:...` lines stay on the screen. After Ctrl-C at the near end inside tmux, frame text stays
visible. The manual said only that the near end removes the first line.

## Premise

- The far end writes the trigger and its frames to its own terminal and nothing else: `crates/podssh-ssh/src/zmodem/far.rs:293`
  (`put`) writes each frame in parts of half the pane; its last frame goes at the end in `drive`
  (`crates/podssh-ssh/src/zmodem/far.rs:114`). It keeps no count of the rows that a terminal gave them.
- The near end removes the trigger line from its screen only while it watches; with `PODSSH_ZMODEM=off`, or through a control master,
  it watches for nothing.

## Approach

Say it in the manual and in `docs/terminal.md`: a transfer that the near end never took, or that Ctrl-C stopped, leaves the far end's
lines; `clear` or Ctrl-L removes them.

## Decision

- **Documented, not erased.** An erase by cursor moves ("move up and clear the lines it wrote") needs the number of rows that the
  terminal between the far end and the near end gave the lines, and the far end cannot know it: a line wraps by the pane's width
  (which a resize changes), tmux repaints and skips what scrolls off (`docs/terminal.md`, "tmux skips what scrolls off"), and a
  status line can sit in a frame. A wrong count would clear rows of the shell's own screen, the user's earlier output; lines that stay
  are a smaller harm than output erased. A carriage return and a clear of the current line erases one row at most, so it does
  not help. The alternative, reading the cursor position (`CSI 6n`) before and after, asks the terminal for a reply that a
  terminal in between may drop, and adds a wait to each end.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_flag_parity --test man_json --test man_page
```

The notes of `podssh man tx` and `podssh tx --help` say that the lines stay and that `clear` or Ctrl-L removes them.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/man/notes_tx.rs`,
`docs/cli.md`, `docs/terminal.md` ("What a transfer that the near end never took leaves"), `llms-full.txt` (edited by hand; write it
again with the manual's generator). No code changed. UNVERIFIED: the manual's sentence limit in the test's count.

Merged by the main session on 2026-11-25 (after `08abb98`) and run: `cargo test -p podssh-cli --lib` 1319 passed,
`--test flag_table`, `man_flag_parity`, `man_json` and `man_page` passed, `-p podssh-ssh --lib` 556, `--test
pty_envelope` 11, `--test zmodem` 23; `scripts/interop-pty.py` against OpenSSH 9.6p1 through tmux 3.4,
`pty.envelope.*` passed; `llms.txt` and `llms-full.txt` written again; clippy (`-D warnings`) and rustfmt clean.

# T-921: `podssh tx receive` into a directory that takes no file says that a file could not be created in it

**Source:** the black-box pass of 2026-11-25 on `podssh tx` (T-831), finding 18b.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`tx receive /proc` ended with "podssh tx: /proc/up.bin: No such file or directory (os error 2)" and exit 73. The code is right; the
line is not true to the user: the directory exists, and what failed was the creation of a temporary file in it, whose name the user
never saw.

## Premise

- `crates/podssh-ssh/src/zmodem/files.rs:74` (`Incoming::create`) opens `.NAME.podssh-RANDOM.part` in DIR with `create_new`, so its
  error is about that file; the far end printed the error behind the final name (`dest`).
- The near end's download had the same shape: its line of a file that could not start (`crates/podssh-ssh/src/zmodem/session/envelope.rs:298`) put the error behind the final name.

## Approach

One function, `files::cannot_create(dir, error)`, gives "a file could not be created in DIR: " and the system's words; the far end's
failure (`crates/podssh-ssh/src/zmodem/far.rs:251`) and the near end's line (`crates/podssh-ssh/src/zmodem/session/envelope.rs:298`) both
use it. The exit code stays 73, and the manual's sentence says "cannot be created in DIR, written or kept".

## Decision

- **The line names DIR, not the file.** The final name is one the user typed (or the near end chose); the temporary name is an
  implementation detail that the user cannot act on. The alternative, naming both, makes a long line with a name that is not
  there at the end of the run.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib zmodem::files
```

In a shell on Linux, `podssh tx receive /proc` in a session whose near end sends a file ends with "podssh tx: a file could not be
created in /proc: ..." and exit 73.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-ssh/src/zmodem/files.rs`,
`crates/podssh-ssh/src/zmodem/far.rs`, `crates/podssh-ssh/src/zmodem/session/envelope.rs`, `crates/podssh-cli/src/man/notes_tx.rs`,
`docs/cli.md`. Test: `a_copy_that_cannot_start_names_the_directory` in `crates/podssh-ssh/src/zmodem/files.rs`. UNVERIFIED: that the
test compiles (`Offer`'s four fields, `Incoming` without `Debug`) and that nothing else asserts the old words.

Merged by the main session on 2026-11-25 (after `08abb98`) and run: `cargo test -p podssh-cli --lib` 1319 passed,
`--test flag_table`, `man_flag_parity`, `man_json` and `man_page` passed, `-p podssh-ssh --lib` 556, `--test
pty_envelope` 11, `--test zmodem` 23; `scripts/interop-pty.py` against OpenSSH 9.6p1 through tmux 3.4,
`pty.envelope.*` passed; `llms.txt` and `llms-full.txt` written again; clippy (`-D warnings`) and rustfmt clean.

# T-922: `podssh help` is a documented word, as `podssh help COMMAND` is

**Source:** the black-box pass of 2026-11-25 on `podssh tx` (T-831), finding 18a.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh help` prints the help and exits 0, though `help` is not a listed command, and the manual says that an unknown command is 64.

## Premise

- `crates/podssh-cli/src/tree.rs:168` answers the word `help` as `--help` does (T-868, in `TODO/cli.md`), and `docs/cli.md` says that
  `podssh help COMMAND` prints the help of COMMAND; the manual's options list and its `--help` said only `--help COMMAND`
  (`crates/podssh-cli/src/flags.rs:499`).

## Approach

Name the word where the options before a command are listed: "Print help; --help COMMAND or help COMMAND prints the help of one
command". It is no row of the table of verbs, so that `help` is no verb with flags, and no dispatch changes.

## Decision

- **Document it; do not refuse it.** The owner's rule is to add features and remove none, and a user types `podssh help VERB` (the
  reason of T-868). The alternative, a refusal with 64, would break that, and would leave `podssh help tx` to work in no
  tool the user knows. `help` joins the top-level options' text instead of the list of commands, so that the list of commands
  stays the verbs that run.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib help::
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_flag_parity --test man_json --test man_page --test flag_table
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/flags.rs` (`TOP_OPTIONS`),
`crates/podssh-cli/src/help.rs` (its test of the sentence, and `help_is_a_documented_word`), `llms-full.txt` (edited by hand; write it
again with the manual's generator). UNVERIFIED: that no other test or `scripts/` check holds the old sentence of `-h, --help`
(a search of `crates`, `docs` and the root files found none beyond the two edited).

Merged by the main session on 2026-11-25 (after `08abb98`) and run: `cargo test -p podssh-cli --lib` 1319 passed,
`--test flag_table`, `man_flag_parity`, `man_json` and `man_page` passed, `-p podssh-ssh --lib` 556, `--test
pty_envelope` 11, `--test zmodem` 23; `scripts/interop-pty.py` against OpenSSH 9.6p1 through tmux 3.4,
`pty.envelope.*` passed; `llms.txt` and `llms-full.txt` written again; clippy (`-D warnings`) and rustfmt clean.

# T-924: `cp -r --dry-run` and `mv -r --dry-run` with a source that is one file change nothing

**Source:** the black-box pass of 2026-11-25 on the file commands (binary and documents only, against OpenSSH's sshd and
`podssh serve`), findings 1 and 2.
**Category:** defect
**Milestone:** backlog
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh cp --direct ... -r --dry-run src/f host:dd/f` exited 0, printed nothing and overwrote `dd/f`; with `-b` it made `dd/f~`;
with `--jsonl` it printed a real `done` event. The same with no destination there, and down. `podssh mv -r --dry-run FILE host:x`
moved the file and removed the local source. A dry run must change nothing on any path.

## Premise

- The session took the tree's road only for a source that is a directory (`crates/podssh-cli/src/cp/session.rs:96` is where the
  plan of a file now goes); a file under `-r` fell through to the copy of one file, which knows no dry run.
- A move within one server renamed before any copy (`crates/podssh-cli/src/cp/across.rs:36` is where the dry run now ends it).

## Approach

Under `-r --dry-run`, a source that is no directory is planned by `dry::file` (`crates/podssh-cli/src/cp/dry.rs:156`): the source is
looked at (missing: 66; no regular file: 66), the destination is placed as the copy would place it (`remote_target`, the exec road's
`target`, or `local_target`), and the plan is that of a file of a tree: `skip`, `backup` then `copy`, as `-n`, `-u` and `-b` say.
Nothing is written, moved or removed, and no `done` object is printed. Between servers and within one, the dry run plans `copy`,
`rename` (a move within one server) or `copy` and `delete` (a move between two), and nothing connects for the rename. The help of
`--dry-run` and the manual say that a single file is planned too.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib cp::dry
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_tree -- a_dry_run_of_one_file_changes_nothing_and_plans_it
```

The planted defect: the `continue` after `dry::file` in `session.rs` removed; the test then finds `dd/f~` and a changed `dd/f`.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/dry.rs` (new),
`crates/podssh-cli/src/cp/session.rs`, `crates/podssh-cli/src/cp/across.rs`, `crates/podssh-cli/src/flags/copy.rs` (the row of
`--dry-run`), `crates/podssh-cli/src/man/notes.rs`, `docs/cli.md`. Tests: `cp::dry::tests` (unit), and
`a_dry_run_of_one_file_changes_nothing_and_plans_it` in `crates/podssh-cli/tests/cp_tree_dry/mod.rs`, a module of `cp_tree`.
UNVERIFIED: that it compiles (`far.target` of the exec road reached from `dry.rs`), and `llms-full.txt` written again.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-925: `mv -r DIR host:x --result-file R` names what it removed in `removed`

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 3.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh mv -r DIR host:x --result-file R.json` removed the sources, and the record said `"removed":[]`. A move of single files was
right.

## Premise

- `removed` was the `done` files with `removed == Some(true)` alone (`crates/podssh-cli/src/cp/result.rs:75` now chains the rest);
  the removal of a tree's source (`crates/podssh-cli/src/cp/tree_items.rs:171`, `remove_local`, and `:203`, `remove_far`) set
  no `done` of its files and gave nothing back.

## Approach

`remove_local` and `remove_far` give each path that they removed. `Outcome::removed_in_tree` (`crates/podssh-cli/src/cp/outcome.rs:121`)
marks each file of them in its `done` (so `--jsonl` gives `source_removed` too) and keeps each link and directory apart; `removed`
is each file, then each link and directory, the root of the tree last. The manual of `mv` and `docs/cli.md` say so.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- cp::result cp::outcome cp::tree_items
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_tree -- mv_r_names_each_path_that_it_removed
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/tree_items.rs`,
`crates/podssh-cli/src/cp/tree_copy.rs`, `crates/podssh-cli/src/cp/tree_down.rs` (new: the copy down, moved out of
`tree_copy.rs` for its length), `crates/podssh-cli/src/cp/outcome.rs`, `crates/podssh-cli/src/cp/result.rs`, the manual of `mv`,
`docs/cli.md`. Tests: `a_tree_s_move_names_each_path_that_it_removed` (outcome), the extended
`the_files_go_each_way_by_the_copy_s_direction` and `mv_r_leaves_a_fifo_and_what_holds_it_and_removes_the_rest`, and
`mv_r_names_each_path_that_it_removed` (`cp_tree_dry`). UNVERIFIED: each.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-926: `scp -r` copies a directory reached twice, and a loop is only a directory that is its own ancestor

**Source:** the black-box pass of 2026-11-25 on the file commands (binary and documents only, against OpenSSH's sshd and
`podssh serve`), finding 4.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh scp -r dm host:out`, where `dm` holds `real/` and a link `alias -> real`, ended with "dm/real: not copied: a loop: this
directory is met again" and exit 66, and `real` was never copied. OpenSSH's scp copies the directory twice, once under each name.

## Premise

- The walk that follows links kept a set of each directory seen anywhere in the walk, so the second path to one directory read as a
  loop: here (`crates/podssh-cli/src/cp/tree.rs:293`, `walk_local_in`) by its canonical path, and on the server
  (`crates/podssh-cli/src/cp/tree.rs:401`, `walk_far`) by its `realpath`.

## Approach

A loop is a directory that is its own ancestor on the walk's current path. The local walk keeps a stack of the directories above,
each by its device and inode (its canonical path where the system gives no inode), pushed before its listing and popped after it;
the far walk carries the real paths of the directories above with each directory that waits on its stack. A directory met on two
paths goes twice; `lp/a/up -> ..` is still refused, with the words of `tree::LOOP` ("a loop: a link leads back to a directory that
holds it"). The help of `scp -r` says both.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib cp::tree
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_tree -- scp_r_copies_a_directory_reached_twice
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test flag_table --test man_flag_parity --test man_page
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/tree.rs`,
`crates/podssh-cli/src/cp/tree_tests.rs` (`a_loop_is_an_ancestor_met_again_and_a_directory_reached_twice_goes_twice`, Unix),
`crates/podssh-cli/src/flags/scp.rs` (the row of `-r`); the end-to-end test
`scp_r_copies_a_directory_reached_twice_and_refuses_a_loop` and the words of the manual and `docs/cli.md` came with the draft of
T-924 to T-937 (the next commit). UNVERIFIED: that `DirId::Inode` is unused on Windows only (it carries `allow(dead_code)` there),
and `llms-full.txt` written again for the new help of `scp -r`.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-927: `podssh edit` names the server's partial copy only when the server made one

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 5.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

An edit of a file in a read-only directory ended with "cannot be written in ro/: open ro/.f.podssh-RANDOM.part: permission denied
(...); the partial copy on the server is ro/.f.podssh-RANDOM.part; ...", though no partial copy exists: the open was refused.

## Premise

- The copy up names its temporary file in its record before the server makes it (`crates/podssh-cli/src/cp/bysftp.rs:139`), so
  that a break between the two leaves no file that no record names; the open's failure returned with `?` and left that record,
  which `partial()` of `crates/podssh-cli/src/edit/mod.rs:341` read as a partial copy.

## Approach

T-930's change: a copy that fails for good with no byte in its temporary file drops its record (`Progress::drop_unstarted`), which
also takes it out of the list of copies in progress, so `partial()` names nothing. A failed send still names a partial copy where one
stays: after a break, with bytes in it. The manual of `edit` and `docs/cli.md` say that a partial copy is named only when the server
made one.

## Decision

- **The fix is the record's, not a look at the server.** A stat of the temporary file after the failure would need the connection,
  which a failed send may have lost; the record knows whether any byte went. The alternative, to name the temporary file only after
  its open succeeded, would leave a file that no record names after a break during the open, which T-136 rules out.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib cp::resume::tests::a_copy_that_never_started_keeps_no_record
```

By hand on Linux: `podssh edit --no-terminal --timeout 30s host:ro/f` with `ro/` of mode 0555 and an editor that changes the file
says that the file cannot be written in `ro/`, names the copy here, and names no partial copy.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). With T-930's files, and
`crates/podssh-cli/src/man/notes_edit.rs`, `docs/cli.md`. UNVERIFIED: the run by hand.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-928: `--result-file` in a missing directory is refused first, and the record is a new private file

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 6.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

(a) `podssh cp ... --result-file nodir/R.json`: the copy succeeded, a line said that the result file could not be written, and the
exit was 0, though the documents say that the file is written at the end of each run. (b) An existing result file of mode 0644 was
overwritten in place and stayed 0644, though the manual says "a new file for its owner alone".

## Premise

- The one writer (`crates/podssh-cli/src/ssh/result.rs:203`, `write`) opened FILE with `create` and `truncate`: an existing file
  kept its mode, and a failure was a line with the run's exit code. Nothing looked at FILE's directory first.

## Approach

`no_place` (`crates/podssh-cli/src/ssh/result.rs:174`) says why FILE's directory cannot take it (missing, or no directory). `cp`,
`mv`, `scp` (`crates/podssh-cli/src/cp/mod.rs:267`) and `sftp` refuse such a FILE before anything connects, with 73 and "Nothing has
been attempted". `write` makes a new file of mode 0600 under a private name beside FILE and renames it onto FILE; a FIFO or a device
(`/dev/stderr`) takes the object as before. It says whether it wrote: a run of `cp`, `mv`, `scp` or `sftp` that succeeded and whose
record could not be written at the end exits 73 (`crates/podssh-cli/src/cp/mod.rs:282`). `ssh`, `run` and `each` keep their exit
code, as their record is no part of their work.

## Decision

- **Refuse before connecting (73), and a missing record is no success.** A harness that reads FILE learns nothing from a run that
  wrote none; 73 is the sysexits code of an output that cannot be made. The alternative, a line and exit 0, is what the tester
  found misleading; 64 would call a path that is well formed a usage error.
- **Replace by rename.** It makes "a new file for its owner alone" true, and never writes through a link that was there. The
  alternative, to document that an existing file keeps its mode, leaves a record readable by others where the user asked for none.
- **`ssh`, `run` and `each` keep their code.** Their exit is the remote command's status; turning a 0 of the command into 73
  would mix podssh's fault into it. They share the new private file.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::result
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test result_file --test ssh_result
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/ssh/result.rs` (with
its first unit test, `the_record_is_a_new_private_file_and_its_directory_is_looked_at_first`), `crates/podssh-cli/src/cp/mod.rs`,
`crates/podssh-cli/src/sftp/mod.rs`, the manual of `cp`, `docs/cli.md`. UNVERIFIED: that `result_file` and `ssh_result` still pass
(a write into a FIFO or a device keeps the old path; each other FILE is replaced).

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-929: The lines of the file commands give the system's words without `(os error N)`, and a side file has a stable form

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 7.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The lines kept Rust's suffix: `src/nope: No such file or directory (os error 2)`; `Connection refused (os error 111)` followed by a
second line `no connection to the server`; the same for a broken link, a batch file of `sftp`, a permission refused and a full disk.
The `.resume` side file held Rust's `Debug` text: `"state":"local 3 Some(...) Some((65024, 819359))"`.

## Premise

- Each failure of a copy is `Failed::new(fault, format!("{path}: {e}"))` with an `io::Error` (as in
  `crates/podssh-cli/src/cp/bysftp.rs:66`), and `Display` of `io::Error` adds the suffix. podssh had one helper for it, private
  to the SFTP server (`crates/podssh-ssh/src/server/sftp/fs.rs:53`).
- A connection that failed logged each line of the road, then said its own (`crates/podssh-cli/src/cp/link.rs:184` is the fold
  now).
- `Before::key` (`crates/podssh-cli/src/cp/resume.rs:58`) formatted the state with `{:?}`.

## Approach

`crates/podssh-cli/src/cp/words.rs:9` (`plain`, `said`) drops each `(os error N)`. `Failed::new`, `transfer::from_sftp` and
`Outcome::fail` apply it, so each failure of the copies is in the system's words however it was made; the lines of `edit`, `sftp`'s
batch file, the removal of `mv -r`, the links and directories of a tree, and the record's writer use `said`. A connection that failed
for one cause gives that cause as its one line; several are each said, then the failure. The state of a source is
`local LEN NANOS DEV:INO`, `sftp SIZE MTIME` or `exec LINE` (`-` for what is not known); `resume::upgraded` reads a side file of the
earlier form, so a copy that an older podssh left goes on.

## Decision

- **One helper of the copies, not a change of `podssh-ssh`.** The server's helper is private to its module, and the worker of this
  area does not touch `podssh-ssh`; a move of it into a shared place is for podcrates' error crate (`pod-core`), named here for the
  lead. The alternative, one `.replace` at each call, would miss the next call.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- cp::words cp::outcome cp::resume
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_tree -- a_dry_run_of_one_file_changes_nothing_and_plans_it
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/words.rs` (new),
`crates/podssh-cli/src/cp/transfer.rs`, `crates/podssh-cli/src/cp/outcome.rs`, `crates/podssh-cli/src/cp/link.rs`,
`crates/podssh-cli/src/cp/resume.rs`, `crates/podssh-cli/src/cp/tree_items.rs`, `crates/podssh-cli/src/cp/tree_down.rs`,
`crates/podssh-cli/src/cp/meta.rs`, `crates/podssh-cli/src/edit/mod.rs`, `crates/podssh-cli/src/sftp/mod.rs`,
`crates/podssh-cli/src/ssh/result.rs`, `docs/cli.md`. Tests: `the_rust_suffix_goes_and_the_system_s_words_stay` (one table),
`a_failure_is_said_in_the_system_s_words`, `a_state_has_a_stable_form_and_the_old_one_is_still_read`. UNVERIFIED: that no test
asserts a line with `(os error`, and that the fold of one road's line keeps each test of a refused connection (`cp_args`).

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-930: A copy that failed before its first byte leaves no `.resume` record and no lock file

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 8.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A copy that never started (exit 73 into `/nonexistent/dir/x` or `/etc/x`) left a `.resume` record at offset 0, and empty
`.resume.lock` files gathered in the cache, one for each such run.

## Premise

- The record is written before the server makes the temporary file (`crates/podssh-cli/src/cp/bysftp.rs:139`), and the lock file at
  the load of the record; only `Progress::clear` removes both, and a failure that returned early with `?` (the open refused, a
  local directory missing) never reached it.

## Approach

`Progress::drop_unstarted` (`crates/podssh-cli/src/cp/resume.rs:352`): a copy that failed for good with no byte below its offset and
no chunk done clears its record and its lock, and gives its temporary file to remove, if the server made one. `session::attempts`
(`crates/podssh-cli/src/cp/session.rs:362`) and the files at once (`lanes::attempt`) call it on each final failure; a copy with bytes
keeps its record, so the same command goes on from it. The manual says that such a copy keeps no side file.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib cp::resume
```

By hand: `podssh cp f host:/etc/x` (73), then no `podssh-cp-*.resume` nor `.lock` is new in the cache.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/resume.rs`,
`crates/podssh-cli/src/cp/session.rs`, `crates/podssh-cli/src/cp/lanes.rs`, the manual of `cp`, `docs/cli.md`. Test:
`a_copy_that_never_started_keeps_no_record` (`crates/podssh-cli/src/cp/resume_tests.rs`; the lock file's removal is asserted on
Unix, as Windows removes no file that its lock holds open). UNVERIFIED: each.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-931: The line of `--timeout` names the partial copy that stays, and a bound under a second in ms

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 9.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A `--timeout` that passed during a copy left `.NAME.podssh-RANDOM.part` on the server, and its line did not say so (SIGINT and
SIGTERM name it). `--timeout 1ms` said "the --timeout of 0 s passed".

## Premise

- The line of the bound (`crates/podssh-cli/src/cp/mod.rs:446`) was built from `limit.as_secs()`, and named no partial copy; the
  words of an interruption, a few lines below, did. `sftp` and `edit` built theirs the same way.

## Approach

`words::kept` (`crates/podssh-cli/src/cp/words.rs:55`) gives the partial copies and their records, for the interruption and for the
bound alike; `words::limit` (`:44`) names a bound in whole seconds as `N s`, else as `N ms` (at least 1). `cp`, `mv`, `scp`, `sftp`
and `edit` use it.

## Decision

- **Say ms; refuse nothing.** A bound under a second is a test's or a script's choice, and refusing it would break a command
  line that works. The alternative, a refusal of a bound under 1 s (64), was the tester's other proposal.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib cp::words
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test scp_args --test edit_args
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/words.rs`,
`crates/podssh-cli/src/cp/mod.rs`, `crates/podssh-cli/src/sftp/mod.rs`, `crates/podssh-cli/src/edit/mod.rs`, the manual of `cp`,
`docs/cli.md`. Tests: `a_bound_is_named_as_it_was_given`, `the_partial_copies_are_named_with_their_records`. UNVERIFIED: each;
`scp_args` and `edit_args` assert "the --timeout of 2 s passed", which stays.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-932: `cp --inplace FILE host:DIR` copies into DIR, and the manual says what `--inplace` refuses

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 10.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh cp --inplace FILE host:DIR`, where DIR is a directory or a link to one, copied into the directory and exited 0, though the
manual said "A destination that is a link or a directory is refused (exit 64)".

## Premise

- The copy places the file first, as every copy does (`crates/podssh-cli/src/cp/bysftp.rs:79`: into DIR under its own name), and
  `in_place::check_far` (`crates/podssh-cli/src/cp/in_place.rs:45`) then refuses the name that it would write when that name is a
  link or a directory; down, `check_before` (`:101`) does the same before anything connects. The code was right by its own rule;
  the manual named the operand where it meant the file written.

## Approach

The manual and `docs/cli.md` say it as the code does: the file that `--inplace` would write is refused when it is a link or a
directory (64); a destination directory takes the file under the source's name, as without `--inplace`.

## Decision

- **Keep the placement into a directory; correct the words.** Each copy of `cp`, GNU `cp` and rsync's `--inplace` put a file into a
  directory operand; `--inplace` changes how the bytes are written, not where. The danger that the refusal guards is a write through
  a link into another file, or into a directory's name; DIR/FILE, reached through a link to DIR, is a regular file of that
  directory. The alternative, a refusal of DIR (the tester's proposal), would make `cp --inplace f host:dir/` fail where `cp f
  host:dir/` works.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_inplace
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man::
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/man/notes.rs`,
`docs/cli.md`; no code changed. UNVERIFIED: `llms-full.txt` written again.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-933: `mv -r` renames a directory within one server, and a rename says renamed

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 11.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh mv -r host:m/d host:m/d2` failed with "m/d: not a regular file; podssh mv moves files" and exit 66, though `mv --help`
takes `-r` and the manual says "Within one server the server renames". A rename within one server reported "1 copied (4 B)",
though no byte moved.

## Premise

- `moving::rename` (`crates/podssh-cli/src/cp/moving.rs:204`) refused each source that is no regular file, `-r` or not.
- The summary counted each `done` as copied, with its bytes (`crates/podssh-cli/src/cp/summary.rs:42` now counts a rename apart).

## Approach

With `-r`, a directory source within one server goes to `moving_dir::rename` (`crates/podssh-cli/src/cp/moving_dir.rs:41`): into a
directory that is there under its own name, by `rename` over SFTP or `mv -f` by exec. A name that is there already is never replaced
(73; with `-n` or `-u` the source stays, exit 0), and a directory never moves into itself (64, by the real paths over SFTP). Without
`-r` a directory says "a directory; mv -r moves it". The summary has a count `renamed` (and the key in `--jsonl`): `1 renamed, in
0.1 s`, its bytes not counted as copied.

## Decision

- **A name that is there is refused, not merged.** POSIX `rename` replaces an empty directory and fails on one that holds files;
  podssh's rule is the same for both, so the result does not depend on what the target holds. The alternative, a copy and a delete
  into the existing directory, would turn a rename into a move of each byte.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- cp::summary cp::moving_dir
sh scripts/interop-mv.sh
```

By hand: `podssh mv -r host:m/d host:m/d2` renames the directory, says `1 renamed`, and `host:m/d2` holds what `m/d` held.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/moving.rs`,
`crates/podssh-cli/src/cp/moving_dir.rs` (new), `crates/podssh-cli/src/cp/across.rs`, `crates/podssh-cli/src/cp/summary.rs`, the
manual of `mv`, `docs/cli.md`. Tests: `a_directory_never_moves_into_itself`, `a_rename_counts_apart_with_no_bytes`, and the line
of `the_line_leaves_out_each_count_of_zero_but_the_first`. UNVERIFIED: each; no end-to-end test of a directory's rename (the
test's server is OpenSSH's sftp-server, so one belongs in `cp_tree_dry`).

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-934: A dry run plans only what would change, with one key for each meaning

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 12.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh cp -r --dry-run -n tree host:mir/` listed `mkdir` for directories that were there and `link` for links that were there and
matched. The `--jsonl` plan put a link's target in `destination`, and a skip's reason in `destination` too.

## Premise

- An action was a tuple of three strings (`action`, `from`, `to`), whose meaning changed with the action; only `podssh run` left out
  a directory or a link that was there (`changed_only`).

## Approach

`dry::Planned` (`crates/podssh-cli/src/cp/dry.rs:28`) has `action`, `source`, `destination`, and `target` for a `link` or a
`hardlink`, `reason` for a `skip`; a key that does not apply is null. Its text line is the one of before. Each dry run leaves out a
directory that is there (`crates/podssh-cli/src/cp/tree_copy.rs:240`, and here for a copy down) and plans a link as the copy would
act (`dry::link_plan`, `crates/podssh-cli/src/cp/dry.rs:136`): nothing for a link that names the same, a skip under `-n` or `-u`,
the backup first under `-b`. The manual and `docs/cli.md` give the keys.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- cp::dry cp::clobber
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_tree --test cp_meta --test run_far
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/dry.rs`,
`crates/podssh-cli/src/cp/tree_copy.rs`, `crates/podssh-cli/src/cp/tree_down.rs`, `crates/podssh-cli/src/cp/tree_items.rs`
(`same_link` went into `dry::far_there`), `crates/podssh-cli/src/cp/clobber.rs`, `crates/podssh-cli/src/cp/clobber_tests.rs` (the
lines of the plan), `crates/podssh-cli/src/cp/report.rs`, `crates/podssh-cli/src/cp/sync.rs`, `crates/podssh-cli/src/cp/outcome.rs`,
the manual of `cp`, `docs/cli.md`. Tests: `each_action_has_its_line_and_its_keys` (one table), `a_link_is_planned_only_where_it_would_change`,
`a_plan_names_only_what_would_change_with_a_key_for_each_meaning` (`cp_tree_dry`). UNVERIFIED: each, and that `run_far`'s dry runs
plan as before.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-935: A destination that cannot take several sources, or a tree, is said once with its true reason

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 13.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh cp a1.log a2.log host:gl/a1.log` (a file as the target of several sources) printed "gl/a1.log is not a directory, and
there are several sources" twice, once for each source, with exit 73. A missing directory as that target said "is not a
directory", which is not true. `podssh cp -r tree host:b.txt` (b.txt a file) printed ten lines after the first, one for each item.

## Premise

- Each source looked at the destination for itself (`transfer::remote_target`, `local_target`, the exec road's `target`), and said
  its failure; the tree up made its root with `mkdir` and went on with each item after that failed.

## Approach

`into::several` (`crates/podssh-cli/src/cp/into.rs:21`) looks at the destination once, before any of several sources goes
(`crates/podssh-cli/src/cp/session.rs:66`): a file is "DST: not a directory, and there are several sources", a missing one "DST: no
such directory, and there are several sources" (73), said once. The same words come of `remote_target`, `local_target` and the exec
road's `target` (`into::not_into`, `crates/podssh-cli/src/cp/into.rs:14`). A tree whose root is there and is no directory is refused once (73) before its walk, up
(`crates/podssh-cli/src/cp/tree_copy.rs:207`) and down.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib cp::into
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_tree -- several_sources_and_a_tree_onto_a_file_are_said_once
```

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/into.rs` (new),
`crates/podssh-cli/src/cp/session.rs`, `crates/podssh-cli/src/cp/transfer.rs`, `crates/podssh-cli/src/cp/byexec.rs`,
`crates/podssh-cli/src/cp/tree_copy.rs`, `crates/podssh-cli/src/cp/tree_down.rs`, the manual of `cp`, `docs/cli.md`. Tests:
`a_local_destination_for_several_sources_says_its_true_reason`, `several_sources_and_a_tree_onto_a_file_are_said_once`.
UNVERIFIED: each.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-936: `cp -r` to a server with no SFTP, and `sftp df` with no `statvfs@openssh.com`, exit 69

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 14 (its exit codes).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh cp -r DIR host:x` to a server with no SFTP exited 78, though EXIT STATUS gives 69 for a server with neither SFTP nor the sh
and tools of a copy by exec. `podssh sftp` with `df` on `podssh serve`, which has no `statvfs@openssh.com`, exited 66, the code of a
missing source.

## Premise

- The tree's copy gave `Fault::Capability` (78) for a server with no SFTP (`crates/podssh-cli/src/cp/tree_copy.rs:163` is the line
  now), and `df` read the client's refusal of the missing extension as a status of the source (`transfer::from_sftp` with
  `Side::Source`, `crates/podssh-cli/src/sftp/run.rs:372` is the look now).

## Approach

Both are 69 (`Fault::RelayUnreachable`, EX_UNAVAILABLE): the server lacks what the command needs, as with neither SFTP nor a copy by
exec. `df` looks at the server's extensions first and says "df: the server has no statvfs@openssh.com, so it tells no space". The
manual and `docs/cli.md` say both. `podssh run`'s copy keeps its 78 (`crates/podssh-cli/src/cp/sync.rs`), which its own manual
gives.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test cp_exec --test serve_sftp_openssh
```

By hand: `podssh sftp -b - host` with `df` against `podssh serve` exits 69.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/cp/tree_copy.rs`,
`crates/podssh-cli/src/sftp/run.rs`, the manual of `cp` and `sftp`, `docs/cli.md`. UNVERIFIED: that no test asserts 78 for `cp -r`
by exec, and that `result::class` gives `copy` for it after the login, as for a server with no tools.

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.

# T-937: `sftp put` expands a local pattern, `DIR/.` copies what DIR holds, and the small words of the pass

**Source:** the black-box pass of 2026-11-25 on the file commands, finding 14 (the rest).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh sftp` with `put src/*.txt` failed with 66: the local pattern was read as a name. `podssh cp -r tree/. host:existingdir/`
copied into `existingdir/tree`, where GNU `cp -r`, rsync and the shell's reader of `/.` copy the contents. The note of `--owner`
named the temporary `.part` file, not the destination. `lcd nodir` said "not a directory" for a directory that is missing.

## Premise

- `put` took its operand as one path (`crates/podssh-cli/src/sftp/run.rs:120` is the expansion now); `get` and `rm` expanded a
  pattern on the server, with no rule for a name that starts with a dot.
- The tree up named its root by `Path::file_name`, which reads `tree/.` as `tree` (`crates/podssh-cli/src/cp/tree_copy.rs:193`); down,
  a `.` failed the check of one component.
- The notes of `-p` and `--owner` named the path that they set, the temporary file before its rename
  (`crates/podssh-cli/src/cp/meta.rs:231`, `named`, gives the destination now).
- `lcd` looked at `is_dir` alone (`crates/podssh-cli/src/sftp/run.rs:270` is its missing case now).

## Approach

`put` expands `*` and `?` of the last name of its local path in order, each file into the directory named, as OpenSSH's `sftp` does;
nothing matched is 66. `get`, `rm` and `put` match a name that starts with a dot only with a pattern that does, as glob(3). A source
`DIR/.` copies what DIR holds into the destination, up and down. `meta::named` gives the destination's name for each note of the
owner and the times. `lcd` says "no such directory" for a missing one.

## Decision

- **`DIR/.` is the contents.** GNU `cp -r`, rsync and OpenSSH's `scp` over SFTP read it so; a user who types `/.` asks for it. The
  alternative, to document that `/.` is the directory itself, keeps a reading that no other tool has.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- cp::meta sftp::
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_sftp_openssh --test sftp_near_cap
```

By hand: `put src/*.txt` in a batch sends each `.txt` file of `src`; `podssh cp -r tree/. host:dir/` puts the files of `tree` in
`dir`.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (nothing was built or run). Files: `crates/podssh-cli/src/sftp/run.rs`,
`crates/podssh-cli/src/cp/tree_copy.rs`, `crates/podssh-cli/src/cp/tree_down.rs`, `crates/podssh-cli/src/cp/meta.rs`, the
manual of `cp` and `sftp`, `docs/cli.md`. Test: `a_note_names_the_destination` (one table). UNVERIFIED: each; no end-to-end test of
`put` with a pattern or of `DIR/.` (both by hand above).

Merged by the main session on 2026-11-25 (after `e201cb0`) and run: `cargo test -p podssh-cli --lib` 1347 passed (two
repairs: a test of the side file's old form wrote it with mode 0644, which podssh does not read back, so it now writes
it private as podssh does; and `mv -r --dry-run FILE` now also plans the `delete` of its source), `--test cp_args`,
`cp_delta`, `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `each`, `each_layer`,
`each_node`, `edit_args`, `result_file`, `result_relay`, `scp_args`, `sftp_near_cap` and `ssh_result`: each passed. By
hand against OpenSSH 9.6p1 (`--direct`): `cp -r --dry-run src/f host:dd/f` printed `copy src/f -> dd/f`, exit 0, and
`dd/f` kept its old bytes; `mv -r --dry-run src/f host:dry2` printed the copy and `delete src/f`, exit 0, the source
stayed and `dry2` was not made. Clippy (`-D warnings`) and rustfmt clean; the Windows check clean.


# T-995: `sftp`'s `rm` and `rename` of a missing path exit 73, where a missing path is 66

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

In `sftp -b`, `rm` of a missing file and `rename` of a missing source exited 73 ("cannot be written"), while `cd` and
`ls` of a missing path exit 66, which EXIT STATUS gives a missing source.

## Premise

- Read, at `58a21c1`: `rm`, `rename`, `rmdir` and `chmod` take each SFTP failure as the destination's (line 137 of
  `crates/podssh-cli/src/sftp/run.rs`), and the destination's status is 73 (line 114 of
  `crates/podssh-cli/src/cp/transfer.rs`).

## Approach

A status of `SSH_FX_NO_SUCH_FILE` of these commands is the source's side, 66; each other status stays 73. EXIT
STATUS says it under 66. A test of the binary against the test's server with OpenSSH's `sftp-server`, one table:
`rm`, `rename`, `cd` and `ls` of a missing path each 66.

## Decision

`rename`'s missing path is 66 also where the server's status comes of a missing directory of the new name, as an
SFTP status does not tell the two paths apart; its line names both. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test sftp_batch
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Live, against this host's sshd: `sftp -b` with `rm` of a missing file says "remove /tmp/...: no such file or directory (the server says: No such file)" and exits 66. The planted run waits for T-251.


# T-996: A write that fails on the server names no file, and a full disk is said as "Failure"

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A put onto a full filesystem said "write at 1044480: the server could not do it (the server says: Failure)": no file
named, and nothing of the likely cause.

## Premise

- Read, at `58a21c1`: a write's failure is the step's own words, which name an offset alone (line 201 of
  `crates/podssh-cli/src/cp/bysftp.rs`, the end of the writes and the chunks of `crates/podssh-cli/src/cp/chunks.rs`
  likewise); OpenSSH's `sftp-server` has no code for ENOSPC and answers `SSH_FX_FAILURE`.

## Approach

`transfer::write_failed(target, e)`: the destination named before the step, and "; the server's disk may be full"
after a generic failure (code 4) of a write; each write of `cp`, `scp` and `sftp` takes it (`up` and its chunks). A
table-driven unit test.

## Decision

"may be": a generic failure has other causes (a quota, an I/O error), and the line does not claim one. The name is the
destination's, never its hidden temporary name (T-828). Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib cp::transfer
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-997: A batch file of `sftp -b` that is not text is 66 with the library's words

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`sftp -b FILE` whose bytes are not UTF-8 exited 66 with "stream did not contain valid UTF-8", the library's text.

## Premise

- Read, at `58a21c1`: the batch is read as a string (line 116 of `crates/podssh-cli/src/sftp/mod.rs`), and each
  failure of the read is 66 (line 212).

## Approach

An `InvalidData` read is "the batch file FILE: not text: its bytes are not UTF-8", 65 (bad data); EXIT STATUS says it
under 65. A row of the test `sftp_batch`.

## Decision

65, as each file of podssh that is not the text it must be is bad data (`net`'s, `agent`'s); 66 stays for a batch that
cannot be read. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test sftp_batch
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Live: a batch file of the bytes FF FE says "not text: its bytes are not UTF-8" and exits 65. The planted run waits for T-251.


# T-998: `edit --no-terminal` with no editor variable runs `vi` with no terminal

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`EDITOR='' podssh edit --no-terminal --timeout 5s host:f` fell back to `vi`, which drew its screen as escape codes on
stderr for no one until the bound passed.

## Premise

- Read, at `58a21c1`: the choice falls back to `vi` on `PATH` whatever the run (line 65 of
  `crates/podssh-cli/src/edit/editor.rs`), and it does not know of `--no-terminal` (line 132 of
  `crates/podssh-cli/src/edit/mod.rs`).

## Approach

`choose(env, terminal)`: with no terminal, `VISUAL` or `EDITOR` names the editor, an empty value counts as unset, and
with neither the run refuses with 78 and a line that says so, before anything connects. The manual and `docs/cli.md`
say it; a unit test of the choice and a row of `edit_args`.

## Decision

78, as no editor at all is 78: the setup names none that can run. Lost: a `vi` that a user meant to run with no
terminal; `EDITOR=vi` still names it.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib edit::editor
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test edit_args no_terminal
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1038: `cp HOST:FILE /dev/null` as root renames a plain file over the device

**Source:** the ninth black-box pass (2026-11-26, a debug build of `b562ec9`), finding 2.
**Category:** defect
**Milestone:** backlog
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`podssh cp --direct HOST:/tmp/f /dev/null` (and `/dev/full`) as root exited 0, said "1 copied", and left
`/dev/null` a regular file: the copy wrote `.null.podssh-RANDOM.part` in `/dev` and renamed it onto the device. Each
later write to `/dev/null` on that host then filled a file. A FIFO in a user's directory was replaced the same way,
as any user. OpenSSH's `scp` and `sftp` write into such a destination.

## Premise

- Read, at `b562ec9`: the copy down made its temporary file beside the target whatever the target was (line 402 of
  `crates/podssh-cli/src/cp/resume.rs`), and placed it by `std::fs::rename` (line 328 of
  `crates/podssh-cli/src/cp/clobber.rs`). Up, the far file was placed by a rename too (line 238 of the same file),
  after no look at what the destination is. A copy within one server (`copy-data`) and `mv` within one server
  renamed onto the name the same way. `--result-file` alone had a check (line 188 of
  `crates/podssh-cli/src/ssh/result.rs`).

## Approach

One check, `crates/podssh-cli/src/cp/special.rs`: `local(PATH)` (through a link, as a write goes) and `far(ATTRS)`
(the type bits of an SFTP `stat`) say whether a destination is a character or block device, a FIFO or a socket.

- Down (SFTP and exec): such a destination is opened to write with no create and no truncation, the bytes go in
  order, a block device is synced, and nothing is cut, read back or stamped; the far digest of the source checks the
  bytes that came. No delta, chunks, holes or record to go on from. A FIFO is opened with `O_NONBLOCK`, so one with no
  reader is refused at once (73), then the descriptor is made blocking. A socket is refused (73).
- Up over SFTP: a `stat` of the target; a device or a FIFO is opened `WRITE` only, written, closed, with no fsync
  (`/dev/null` and a FIFO refuse one), no `setstat`, no rename; the verifier is "none: a device keeps no bytes to
  read back". By exec: `test` says "other", and the bytes go by `cat >` into the name, with no digest and no rename.
- `mv` within one server and a copy within one server (`copy-data`) refuse to rename onto one (73).
- A copy into one that broke is an answer, not a continuation: a FIFO's reader has its first bytes.
- `--result-file` takes the same check.
- The manual's note of `cp` and `docs/cli.md` say it. Tests: a table of destination kinds of the local writer
  (`cp::special`'s unit tests: a regular file, a missing name, a directory, a FIFO with and with no reader, a socket,
  `/dev/null`), and `tests/cp_device.rs`: down and up into each kind against `sftp-server`, the FIFO still a FIFO
  and its reader with each byte, `/dev/null` still a character device, and `mv` onto a FIFO refused.

## Decision

- Write into it, as OpenSSH's `scp` and `sftp` do, not refuse: `cp FILE /dev/null` and a copy into a FIFO that a
  program reads are uses. Lost: the verification of a read back, which a device cannot give; the source's digest
  covers the bytes that went.
- A FIFO with no reader is refused, not waited on: a wait with no end breaks the rule that each wait has a bound;
  a bounded wait would race with a reader that starts later. Lost: `cp` started before the FIFO's reader.
- `mv` and `copy-data` within one server refuse, not write into it: `mv` of GNU replaces the device by a rename,
  which is the defect itself; and a far digest of `copy-data` cannot read the bytes back. The line says that
  `podssh cp` writes into it.
- Up by SFTP costs one `stat` more for each file. Lost: a round trip for each file of a tree.
- `podssh tx` (ZMODEM) names files in a directory as the sender offers them, and replaces one only when asked; it
  stays as it is, in `podssh-ssh`, which cannot take this crate's check.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib cp::special
cargo test -p podssh-cli --test cp_device
cargo test -p podssh-cli --test cp_inplace
cargo test -p podssh-cli --test io_error_lines
cargo test -p podssh-cli --test man_page
```

As root in a container, `podssh cp --direct HOST:/tmp/f /dev/null` and `/dev/full`: 0 and 73, `/dev/null` still a
character device.

## Done

Drafted 2026-11-26 by a drafting agent:

- Changed: `crates/podssh-cli/src/cp/special.rs` (new), `crates/podssh-cli/src/cp/special_tests.rs` (new),
  `crates/podssh-cli/src/cp/bysftp.rs`, `crates/podssh-cli/src/cp/byexec.rs`,
  `crates/podssh-cli/src/cp/byexec/files.rs`, `crates/podssh-cli/src/cp/moving.rs`,
  `crates/podssh-cli/src/cp/transfer.rs`, `crates/podssh-cli/src/cp/mod.rs`,
  `crates/podssh-cli/src/ssh/result.rs`, `crates/podssh-cli/src/man/notes.rs`, `docs/cli.md`,
  `crates/podssh-cli/tests/cp_device.rs` (new).

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 317 binaries passed after the merge's repairs (one clone for clippy; a FIFO on the server, which OpenSSH's sftp-server does not write into as it seeks before each write, is refused in its own words, 73, and stays a FIFO, where the test had asked a success); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Live, as root, against this host's sshd: `cp --direct ... podtest@127.0.0.1:/etc/hostname DEV`, where DEV is a character device made with `mknod c 1 3`, copied 3 bytes (0) and DEV stayed a character device. The planted run waits for T-251.


# T-1039: `cp FILE HOST:/proc/NAME` says "no such directory: /proc/", which is there

**Source:** the ninth black-box pass (2026-11-26, a debug build of `b562ec9`), finding 9.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh cp FILE HOST:/proc/qa12` exited 73 with "no such directory: /proc/", though `/proc` exists: the file system
refused the new name with ENOENT, and podssh read that as a missing directory.

## Premise

- Read, at `b562ec9`: a failed create of the temporary file names a missing directory whenever the words say "no
  such file" or "directory nonexistent" (line 157 of `crates/podssh-cli/src/cp/transfer.rs`), over SFTP (line 142 of
  `crates/podssh-cli/src/cp/bysftp.rs`) and by exec (line 177 of `crates/podssh-cli/src/cp/byexec/files.rs`; dash
  says "Directory nonexistent" for each ENOENT); here a NotFound alone did it (line 405 of
  `crates/podssh-cli/src/cp/resume.rs`). Nobody looked whether the directory is there.

## Approach

Before the line names a missing directory, a look: a `stat` of the directory over SFTP, `test -d` by exec (`kind`),
`is_dir` here. A directory that is there gives "TARGET: cannot be written in DIR: WORDS", the server's or the
system's words. A unit test holds the rule (`transfer`'s table of a directory that is there, the login directory
and a missing one).

## Decision

- A look after the failure, not before each copy: it costs a round trip only on the path of a failure.
- The exit stays 73: the destination cannot be written. Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib cp::transfer
cargo test -p podssh-cli --test io_error_lines
```

Against a host with `/proc`: `podssh cp FILE HOST:/proc/qa12` says "cannot be written in /proc/", 73.

## Done

Drafted 2026-11-26 by a drafting agent:

- Changed: `crates/podssh-cli/src/cp/transfer.rs`, `crates/podssh-cli/src/cp/bysftp.rs`,
  `crates/podssh-cli/src/cp/byexec/files.rs`, `crates/podssh-cli/src/cp/resume.rs`.

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 317 binaries passed after the merge's repairs (one clone for clippy; a FIFO on the server, which OpenSSH's sftp-server does not write into as it seeks before each write, is refused in its own words, 73, and stays a FIFO, where the test had asked a success); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1041: `edit` passes over a `PODSSH_CACHE_DIR` that refuses its copy with no word

**Source:** the ninth black-box pass (2026-11-26, a debug build of `b562ec9`), finding 8.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`PODSSH_CACHE_DIR=/proc/nonexist podssh edit HOST:FILE` put its copy in `$HOME/.cache/podssh` and said nothing. The
manual (PODSSH_CACHE_DIR) says "A directory that refuses a write is skipped, and podssh says why".

## Premise

- Read, at `b562ec9`: `Local::make_in` gathers the refusal of each cache directory, but says them only when none took
  the copy (line 43 of `crates/podssh-cli/src/edit/local.rs`); a later directory that takes it drops them. The cache's
  files say it by `chosen_note` (line 136 of `crates/podssh-relay/src/cache.rs`).

## Approach

`Local` keeps the refusals before the directory that took the copy; `Local::cache_note` gives the line of
`chosen_note` for `PODSSH_CACHE_DIR` as the run reads it: a relative path not used, or the named directory's refusal
and where the copy went. `edit` says it once, at the default level, as a warning, before the fetch. A unit test: a
named directory under a regular file refuses, the second takes the copy, and the line names both; a directory that
takes the copy, and no variable, say nothing. `docs/cli.md` says it.

## Decision

- The words of `chosen_note`, so that `edit` and the cache's files say it in one way. Lost: "the file went to" names
  the copy, where a line of `edit`'s own could say "the copy".

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib edit::local
```

## Done

Drafted 2026-11-26 by a drafting agent:

- Changed: `crates/podssh-cli/src/edit/local.rs`, `crates/podssh-cli/src/edit/mod.rs`, `docs/cli.md`.

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 317 binaries passed after the merge's repairs (one clone for clippy; a FIFO on the server, which OpenSSH's sftp-server does not write into as it seeks before each write, is refused in its own words, 73, and stays a FIFO, where the test had asked a success); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1051: `sftp -b` refuses `symlink`, `chown`, `lls` and the rest with 64, where EXIT STATUS gives 70

**Source:** the black-box pass of 2026-11-26 (a debug build of `b562ec9`), finding 10.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`sftp -b` with `ln`, `symlink`, `chown`, `chgrp`, `lls`, `lmkdir`, `lumask` or `progress` ended 64 with "ln: not
implemented yet in podssh sftp", where EXIT STATUS gives 70 to a command that is not implemented. The SFTP client
has the requests for several of them.

## Premise

- Read, at `b562ec9`: `NOT_YET` of `crates/podssh-cli/src/sftp/commands.rs` named eleven commands, and `batch` of
  `crates/podssh-cli/src/sftp/mod.rs` gave each refusal of a line `Fault::Usage` (64).
- Read: the client has `symlink` (in OpenSSH's order of the paths) and `setstat`
  (`crates/podssh-ssh/src/sftp/mod.rs:292`); russh-sftp's `FileAttributes` carries `uid` and `gid`, which SFTP
  version 3 sets together.

## Approach

1. Built: `symlink OLD NEW` and `ln -s OLD NEW` (OLD as typed, NEW under the directory there, as OpenSSH's sftp);
   `chown UID PATH` and `chgrp GID PATH` by number, the other id kept from a `stat`; `lls [PATH]`, the names here,
   sorted; `lmkdir PATH` (`crates/podssh-cli/src/sftp/run.rs:317`).
2. Still refused: `ln` with no `-s` (a hard link, `hardlink@openssh.com`), `lumask`, `progress`, `copy`, `cp`,
   `lchdir`: 70 by `refusal_code` (`crates/podssh-cli/src/sftp/commands.rs:94`); each other fault of a line stays 64.
   `help` lists them as not implemented.
3. The manual's note of `sftp` and `docs/cli.md` name both lists.

## Decision

- `lumask` stays refused: a umask here would have to reach each file that `get` makes, which `cp`'s writer owns
  (another worker's area). Lost: OpenSSH's local umask. `progress` stays refused: podssh's own line of a copy is
  set by `-q`.
- `chown` and `chgrp` take a number only: a name needs the server's names of users, which SFTP version 3 does not
  carry. Lost: `chown alice f`, refused with 64 and its reason.
- `lls` lists names alone and runs no `ls` here: podssh starts no program that the user did not name (AGENTS.md,
  rule 3). Lost: `lls -l`, refused as a switch that `lls` does not take.
- The record's failure class of a refused line stays `usage`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib sftp::
cargo test -p podssh-cli --lib man::
```

`the_links_the_owners_and_the_local_commands_parse_and_the_rest_is_70`: each new form parses; `lumask`, `progress`
and `ln` with no `-s` are 70; a bad number and an unknown word are 64. Live, against OpenSSH's sftp-server: `symlink`,
`chown` of the user's own uid, `lls` and `lmkdir` in a batch, exit 0.

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/sftp/commands.rs`, `crates/podssh-cli/src/sftp/run.rs`,
  `crates/podssh-cli/src/sftp/mod.rs`, `crates/podssh-cli/src/man/notes.rs`, `docs/cli.md`.
- Result:

Merged 2026-11-26 from the worker's draft and built: the relay's tests with the role's features and `cargo test --locked -p podssh-ws -p podssh-ssh -p podssh-cli --no-fail-fast`, 398 binaries passed after the merge's repairs (`each_refusal_is_a_line_with_its_client` took the wrong token's line for port 25's, and now finds each case's line by its target too; `ssh_record` held 255 for a recording that exists, which T-1048 makes 73; one table line of EXIT STATUS joined with the file commands' merge); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1172: An inbox for each session: a terminal or `podssh cp` puts a file on the host and gets its path

**Source:** GitHub #399 (agent-facing events and an in-session upload and download primitive, part of `podssh up`, P2), required item 3
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Pasting a file or a screenshot into a remote terminal should put it on the host and type its path. The owner asks a
control-channel endpoint that takes a local path or bytes, writes them to a per-session inbox, and returns the path;
`podssh cp` is the same path without the terminal.

## Premise

- Read: `podssh cp` moves files over the session's road, on an SSH channel with SFTP or a stream (`crates/podssh-cli/src/flags/copy.rs`),
  and a node has no inbox of its own.
- Read: the resumable layer carries control requests (`keep.v1`, `crates/podssh-cli/src/ssh/attach.rs:1`); an
  endpoint of that kind is where the inbox request goes.
- The paste is the terminal's; podssh gives the endpoint and the CLI.

## Approach

1. `podssh cp --inbox [--session NAME] SRC`: the file goes to a private directory of the session on the host (mode
   0700, a name from a counter and the file's own base name with `/` and control characters removed), and the command
   prints the remote path alone on stdout.
2. A size bound (the default 64 MiB, a flag), the host's free space probed first, and a write with a rename so that a
   broken upload leaves nothing under the final name.
3. The inbox lives with the session and is removed when the session's record is (T-1165's end); the bound of its total
   size is a flag too.
4. A terminal calls the same endpoint with bytes on stdin (`--stdin-name NAME`).

## Decision

- **The command line is `cp --inbox SRC HOST:`**, the host alone as the destination (the entry's `SRC` alone had no
  host). Lost: a new verb `podssh inbox` (one more verb for one flag's work; `cp` has the connection flags, the
  resolution and the relay already); a destination path (the inbox's path is the command's answer, never an input).
- **One upload of its own (`crates/podssh-cli/src/cp/inbox/`), not the copy's pipeline.** The pipeline is made for
  file to file with trees, clobber rules, resume and digests; the inbox wants a directory it checks, bounds, and a
  stdin stream of unknown size. Lost: a copy up to a computed destination (it needs a `mkdir`, the total bound and
  stdin in a plan that has none of them). Cost: no resume and no digest; the server acknowledges each write.
- **SFTP only.** The checks (`lstat` of each directory, `setstat` of the mode, `statvfs`) have no portable exec
  twin; a host with none exits 69 and says so. Lost: a copy by exec with `mkdir -m 700` and `umask 077` (a later
  entry may add it).
- **A name is the time, a random 32-bit nonce and the cleaned base name**, not a counter: a counter needs a listing
  and a lock between two uploads at once; the time and the nonce are unique with none (a pid is not). The listing is
  read for the total bound anyway, but its race would still be there.
- **The session is a name given with `--session`** (default `default`), checked as one path component; the inbox does
  not read the session's record, which T-1165 (blocked) makes. Removal of the inbox with the record waits for it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test node_copy
```

- A 2 MiB file goes to the inbox of a stand-in node and the printed path holds its bytes; a name with `../` stays
  inside; a file past the bound is refused before it is sent.

## Done

Done 2026-12-09: drafted, merged, built and run the same day.

- `crates/podssh-cli/src/cp/inbox/` (`mod.rs`: the request and its refusals, the run; `name.rs`: the session and file
  names; `upload.rs`: the directories, the room, the write and the rename; `tests.rs`), the flags `--inbox`,
  `--session`, `--stdin-name`, `--inbox-max` and `--inbox-total` in `flags/copy.rs`, `CpArgs` and the dispatch at the
  top of `run_copy` in `cp/mod.rs`, `pipe::size` made `pub(super)`.
- The manual (a paragraph of `cp` in `man/notes.rs`, a FILES entry in `man/data_files.rs`), `docs/cli.md`, a row of
  `docs/STATUS.md`, and `node_copy.rs` (`inbox`: 2 MiB file, stdin with `../../evil.txt`, a file past
  `--inbox-max`, `--inbox-total`).
- Found at the merge: the word `_` of the manual read as a variable (now "an underscore"); a complex type (an alias).
  Measured 2026-12-09: `cargo test -p podssh-cli --test node_copy` 3 passed (the inbox's cases among them),
  `--lib` 1652, clippy and `cargo fmt --check`: passed.
- Waits: the removal of an inbox with its session's record (T-1165); a copy by exec; the
  upload's requests one at a time (a pipeline of writes would be faster through the relay); a `blocked` or paste
  hook in a terminal (T-1171).

Found by the gate's `windows` job (a build of `056a79c`, COORD-183, #422): Windows refuses to open a directory ("Access
is denied"), so the inbox said that in place of "not a file". `open_source` now reads the path's kind when the open fails,
and says "not a file" for a directory, as on Unix (`crates/podssh-cli/src/cp/inbox/mod.rs`); `cp::inbox` 8 passed here.

Found by the gate's `windows` job (COORD-184, #423): OpenSSH's SFTP server on Windows names a home as `/C:/...`, so
the inbox printed a path that no Windows program opens. The printed path now drops the slash before a drive
(`native`, `cp/inbox/upload.rs`; the table `a_drive_of_windows_loses_the_slash_that_sftp_puts_before_it`); SFTP keeps
the server's form. `cp::inbox` 9 and `--test node_copy` 3 passed here; Windows waits for the gate.

# T-1128: `host:` as a source, `--dry-run` of one file, a tree between two servers, `mv` onto a file and `-P 0` say what is not true

**Source:** the second outside black-box pass of 2026-12-04 (a debug build of `25d667a`, the documents alone), findings 1, 2, 5, 10 and 13.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

- Finding 1: `podssh cp --direct lh: dl` (also `-r --dry-run`, and `mv lh: ...`) exits 66 with `stat : no such file
  or directory`. The manual says that an empty path, `host:`, is the login directory; as a destination it is.
- Finding 2: `podssh cp --dry-run a.txt lh:/tmp/x2` (and `mv`) exits 64 with "--dry-run, --delete, --exclude and
  --exclude-from go with -r", where the manual and the flag's help say that `--dry-run` takes a single file too.
- Finding 5: `podssh cp -r lh:/src/deep lh2:/r2r/` and `scp -r -3` between two aliases of one server exit 66 with
  "a directory; -r copies it", though `-r` was given. With one alias both sides the line is true ("a directory goes
  up or down, not from one server to another", 64), and the manual never says that a tree cannot go server to
  server.
- Finding 10: `podssh mv lh:yy lh:zz` with `zz` a file renames over it (`1 renamed`, 0); the manual's -r paragraph
  says "A name that is there already is never replaced: the move fails (exit 73)".
- Finding 13: `cp`, `scp` and `mv` with `-P 0` or `-P 70000` say `-p 0: not a port`; in these verbs `-p` is
  `--preserve`.

## Premise

Each line number below reads at `25d667a`.

- `plan::plan` keeps a remote source's path as typed (line 57 at `25d667a` of
  `crates/podssh-cli/src/cp/plan.rs`), and the copy down asks `stat` of it (line 274 at `25d667a` of
  `crates/podssh-cli/src/cp/bysftp.rs`); OpenSSH's `sftp-server` answers "No such file" for "". A destination's
  empty path is read by `remote_target` and `local_target`.
- `tree_of` refuses `--dry-run` without `-r` (line 198 at `25d667a` of `crates/podssh-cli/src/cp/mod.rs`); the plan
  of a single file under `-r --dry-run` (line 96 at `25d667a` of `crates/podssh-cli/src/cp/session.rs`, `dry::file`)
  is the whole work of a dry run of one file.
- Between two servers the copy goes down to a temporary file and up from it, each leg with no tree (line 85 at
  `25d667a` of `crates/podssh-cli/src/cp/across.rs`), so a directory meets the single file's refusal. Within one
  server with `copy-data` the tree reaches `tree_copy::copy`, whose third arm says the true line (line 146 at
  `25d667a` of `crates/podssh-cli/src/cp/tree_copy.rs`).
- The rule of finding 10 sits in `mv`'s -r paragraph (line 268 at `25d667a` of
  `crates/podssh-cli/src/man/notes.rs`) and is `moving_dir`'s; a file's rename goes through `clobber::before_far`,
  which replaces unless `-n`, `-u` or `-b` asks otherwise, as `cp` does.
- `-P` of the copies is the `port` of `SshArgs`, which `resolve` reads as `ssh`'s `-p`
  (`crates/podssh-cli/src/ssh/resolve.rs:176` says "-p {p}: not a port").

## Approach

1. `plan::plan`: a remote source with an empty path is `.`, the login directory, on each road. `mv` refuses a source
   that is the login directory (`host:`, `host:.`, `host:./`) before anything connects (64,
   `moving::login_dir`): its move would rename the home, or empty it file by file.
2. `--dry-run` without `-r`: `Plan::dry_run` carries it; `session` plans a single file with or without `-r`, and
   `across` plans a copy or a move between servers. A directory without `-r` fails as its copy would ("a directory;
   -r copies it", 66). `--delete`, `--exclude` and `--exclude-from` still go with `-r` (64). The flag's help says
   "for a single file, and a tree with -r".
3. A tree between two servers: `across::no_tree_across` looks at the source once, in a connection of its own,
   before the legs (SFTP `stat`, or `test -d` by exec), and refuses a directory with the line of the copy within
   one server (64). The same look takes the copy within one server whose server has no `copy-data`, and `mv -r`
   whose rename the server failed. A file goes as before, with `-r` too.
4. `mv` onto a file: the manual narrows the rule to a directory; a file replaces a file, as `cp` and GNU `mv` do,
   and `-n`, `-u` and `-b` keep it.
5. `-P`: `plan::port_refusal` reads it before anything connects, as `-P PORT: not a port` (64).
6. The manual (`cp`, `mv`), `docs/cli.md`. Tests: unit tables of the empty source, the port and the login
   directory; the offline table of `cp_args` (each verb's `-P`, `mv host:`, the flags of a tree, `--dry-run` of
   one file going on to connect); and `cp_tree`'s module `cp_tree_operands` against OpenSSH's `sftp-server`: the
   dry run of one file with and without `-r` for `cp` and `mv`, `host:` as a source with and without `-r`, and a
   directory between two users of one server (two servers to podssh) and within one, for `cp`, `scp -3` and `mv`.

## Decision

2026-12-04, made with the draft.

- **A tree between two servers is refused, not carried.** The machinery would carry it as two legs through a
  temporary directory (a tree down, then a tree up), but three parts are not there: the up leg names each item by
  its temporary path in each line and in `--jsonl`, where the user named the far one; `--delete` after a down leg
  that lost a file would delete that file's far copy, as the temporary tree lacks it; and `mv -r` would remove the
  source tree with no walk of it left. Refused, with the line that one alias already gives (64), after one look at
  the source in a connection of its own: one login more, only for `-r` between servers. Lost: `cp -r` server to
  server, which `cp -r` down then up does in two commands. `--dry-run` between servers makes no look and plans the
  copy, as before.
- **`mv` onto a file replaces it; the text narrows.** `mv` of GNU and `posix-rename@openssh.com` replace a file,
  as podssh `cp` does, and `-n`, `-u` and `-b` give the other choices; a directory onto a name stays refused, as a
  rename onto a directory that holds files would fail. Lost: a no-clobber default for `mv`, which `-n` gives.
- **The login directory never moves.** `host:` now names it as a source, so `mv -r host: DIR` would empty the home
  file by file, and `mv -r host: host:x` would rename it. Refused before anything connects (64), with what copies
  it. A local `.` stays as it is (GNU `mv` refuses it, in its own words).
- **`--dry-run` alone needs no `-r`.** The flags of a tree (`--delete`, `--exclude`, `--exclude-from`) stay `-r`'s:
  each acts on the items of a walk.
- **`-P` is checked at the command line**, not in `resolve`, which `ssh` shares, where `-p` is the port.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib -- cp::plan cp::moving cp::dry
cargo test -p podssh-cli --test cp_args
cargo test -p podssh-cli --test cp_tree
cargo test -p podssh-cli --test man_page
```

`a_port_that_is_none_names_capital_p`, `an_empty_remote_source_is_the_login_directory`,
`the_login_directory_never_moves`, `the_port_the_login_directory_and_the_dry_run_of_one_file`,
`a_dry_run_of_one_file_needs_no_r`, `an_empty_path_as_a_source_is_the_login_directory` and
`a_directory_between_two_servers_is_refused_in_one_true_line`. By hand, against OpenSSH with two aliases of one
host: `cp -r lh:/d lh2:/x` is 64 with the one line; `cp --dry-run a lh:x` is 0 and plans it; `cp -r lh: dl` copies
the login directory.

## Done

2026-12-09, merged from the draft of 2026-12-04 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1's `sftp-server`):

- `cargo test -p podssh-cli --lib -- cp::plan cp::moving cp::dry`: 11 passed. `--test cp_args`: 11 passed.
  `--test cp_tree`: 20 passed, with the module `cp_tree_operands` against `sftp-server` (the dry run of one file
  with and without `-r`, `host:` as a source, a directory between two users of one server and within one, for `cp`,
  `scp -3` and `mv`). `--test man_page`: 12 passed. `--lib`: 1548 passed.
- Repaired at the merge: the draft's `let refused = ...` in `run_copy` hid the function `refused` of
  `crates/podssh-cli/src/cp/mod.rs`, and the crate did not compile; the binding is `no_move` now.
- `llms.txt` and `llms-full.txt` written again (`podssh man --llms index|full`); `cargo todo remap` of each changed
  file. The by-hand runs of the Prove are the cases of `cp_tree_operands`, which ran them against `sftp-server`.
- The planted defects wait for the release checks (Q88).

# T-1129: an upload into a missing directory, a far name that is not UTF-8, the order of summary and error, `--exclude-from` of no text and the lock file in the cache

**Source:** the second outside black-box pass of 2026-12-04 (a debug build of `25d667a`, the documents alone), findings 7, 8, 14, 18 and the first half of 20.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

- Finding 7: `podssh cp -r src lh:/tmp/bbr/par16/`, the far directory missing and named with a trailing `/`, says
  40 lines (the `mkdir`, each link, and each file "no such directory"), then `0 copied, 1 skipped, 40 failed`, exit
  73. The copy down into a missing local directory makes it and succeeds; the manual says that each failure is said
  once.
- Finding 8: `podssh cp -r lh:/tmp/bbr/nu dlnu`, where the directory holds `bad\xffname.txt`, says `not copied: not
  read: lstat /tmp/bbr/nu/bad�name.txt: no such file or directory` (66): the name reached podssh with U+FFFD in
  place of its byte. The copy up says "the name is not UTF-8, and SFTP names are text here". `-r --delete` leaves
  such a far name in place, and says nothing.
- Finding 14: the order of the summary and the error differs from one failure to another: a `stat` failure and "not
  a directory, so src cannot be copied into it" say the error, then `0 copied, 1 failed`; a glob with no match and
  "several sources" say the summary first. The manual: the summary comes "also after a failure, before its error".
- Finding 18: `cp --exclude-from FILE` whose bytes are not UTF-8 says `--exclude-from exbad: stream did not contain
  valid UTF-8.` (the library's words) and exits 64; the other verbs say "not UTF-8 text" and exit 65.
- Finding 20, first half: a `podssh-cp-*.resume.lock` of zero bytes stayed in the cache after each copy ended.

## Premise

Each line number below reads at `25d667a`.

- `tree_copy::up` copies into the destination when its path ends with `/` (line 174 at `25d667a` of
  `crates/podssh-cli/src/cp/tree_copy.rs`), so the root is `par16/src`, whose parent is missing; the `mkdir` fails
  (line 219 at `25d667a` of the same file) and the walk goes on, each item under it failing on its own.
- `russh-sftp` 3.0.1 decodes a name with `String::from_utf8_lossy` (`try_get_string` in its `src/buf.rs`), so
  `tree::walk_far`'s `lstat` of the name finds nothing (line 426 at `25d667a` of
  `crates/podssh-cli/src/cp/tree.rs`), and line 429 says "not read". `walk_local` has the true words (line 343 at
  `25d667a` of the same file). The `--delete` of the copy down drops each item that is not copied with no word
  (line 174 at `25d667a` of `crates/podssh-cli/src/cp/tree_down.rs`), and the copy up passes them on (line 344 at
  `25d667a` of `crates/podssh-cli/src/cp/tree_copy.rs`).
- `Outcome::fail` says each failure when it comes (line 58 at `25d667a` of `crates/podssh-cli/src/cp/outcome.rs`);
  `report::report` says the summary, then the failure that nothing said (line 106 at `25d667a` of
  `crates/podssh-cli/src/cp/report.rs`): a failure before the walk (a glob, "several sources") comes after the
  summary, one in the walk before it.
- `tree_of` gives the library's words of `read_to_string` and 64 (line 208 at `25d667a` of
  `crates/podssh-cli/src/cp/mod.rs`).
- The lock file of a side file goes only with `Progress::clear` (line 311 at `25d667a` of
  `crates/podssh-cli/src/cp/resume.rs`); a copy that `-n` or `-u` skipped, that failed before its first byte, or that
  kept its record for the next run leaves it. `held` takes the lock with `FileLock::try_lock` (line 438 at
  `25d667a` of the same file), which makes the file. `FileLock` is `pod_core::lock` of PodUtils/podcrates (taken):
  it is used here, not changed.

## Approach

1. `tree_copy::up`: a missing destination is the tree's new root, with a trailing `/` too, as the copy down makes
   it. A directory whose `mkdir` fails is said once, in the words of a file whose directory is missing where its
   parent is missing (`far_dir_failed`, `transfer::not_made`), and each item under it is not tried (`lost`, `under`);
   the copy down does the same with its local directories.
2. `tree::walk_far`: an `lstat` that fails on a name that holds U+FFFD is `Item::Skip` with `tree::NOT_UTF8`, the
   words of the walk up. `mirror::note_unnamed` says each such name that `--delete` leaves ("not deleted: ..."), up
   and down, at the default level; it is no failure.
3. One rule for summary and error: where the run ends with a summary (not `scp`, not `--dry-run`), its first failure
   waits for it, and is the last line; each later one is said when it comes. `outcome::hold_first` sets it for the
   run; an interruption and `--timeout`, which drop the outcome, say the failure that waits before their own line.
4. `tree_of`: bytes of `--exclude-from` that are not UTF-8 are 65 with "not UTF-8 text"; a missing file stays 64
   (`refuse_as`).
5. `resume::side_lock::SideLock`: the lock file goes at the release, while the lock is held, only while the name
   is still the locked file (`still_named`, device and inode). `held` checks the name after each lock, and opens the
   file again (three times at most) where its last holder removed it. Windows removes no open file: it keeps it.
6. The manual (`cp`'s failures, `DIR/.`, FILES, exit 65), `docs/cli.md`. Tests: unit tables (`holds`), the lock's
   life (`no_lock_file_stays_after_its_copy`), `cp_args` (65 and 64), and `cp_tree`'s module `cp_tree_failures`
   against OpenSSH's `sftp-server`.

## Decision

2026-12-04, made with the draft.

- **A missing far destination is made, not refused.** The copy down makes it, and `cp -r src host:new` without the
  `/` already made it; the `/` of a missing name now means the same, as GNU `cp -r src new/` does. Lost: the refusal
  "no such directory" (73) that OpenSSH's scp gives in one line; the true line stays where the parent is missing,
  said once.
- **A directory that cannot be made is said once, and its items are not tried**, up and down: each one would fail
  for the one cause. They count neither as copied nor as failed; the exit code is the directory's.
- **A far name with U+FFFD whose `lstat` fails is read as a name that is not UTF-8.** `russh-sftp` gives no bytes
  of a name, so podssh cannot tell it from a name that holds U+FFFD and went away during the walk; that second case
  is rare and its line was no truer. A name with U+FFFD that `lstat` finds is copied as before. A change of the
  library to give the bytes is a fork of `russh-sftp`, not taken here.
- **`--delete` notes a name that it cannot delete, and does not fail.** The mirror is then not exact, but each
  other delete is right, and the note names the path; a failure would stop each other delete of the run.
- **The first failure waits for the summary**, so that the error is the last line on each path, as the manual
  says; a run that ends with no summary (`scp`, `--dry-run`, `-q` with no summary line) still says it at the end.
  Lost: a failure said at once in a long tree; each later failure is still said when it comes. The state is
  global in the process: one `cp` runs in each.
- **65 only for bytes that are no text**; a missing or unreadable `--exclude-from` stays 64, as a bad operand.
- **The lock file goes while it is held**, with the device and inode check, so that a second run never holds a lock
  of a file that the name no longer leads to; a removal at the release of a file that another run made at the name
  is not done. Lost: nothing; the side file's own rules are those of T-828.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib -- cp::outcome cp::resume cp::tree
cargo test -p podssh-cli --test cp_args
cargo test -p podssh-cli --test cp_tree
cargo test -p podssh-cli --test cp_progress
cargo test -p podssh-cli --test man_page
```

`the_first_failure_waits_for_the_summary_alone`, `no_lock_file_stays_after_its_copy`,
`an_exclude_file_that_is_no_text_is_65`, `an_upload_makes_a_missing_far_directory_and_says_a_lost_one_once`,
`the_summary_comes_before_the_first_error_on_each_path`, `a_far_name_that_is_not_utf8_says_so_and_delete_notes_it`
and `no_lock_file_stays_in_the_cache_after_the_copies`; `cp_progress` and each other `cp_*` suite keep passing with
the summary before the first error. By hand, against OpenSSH: `cp -r src lh:/tmp/new/` is 0 and makes `new`;
`cp -r src lh:/tmp/no/such/` is one line and 73; no `*.resume.lock` stays in the cache.

## Done

2026-12-09, merged from the draft of 2026-12-04 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1's `sftp-server`):

- `cargo test -p podssh-cli --lib -- cp::outcome cp::resume cp::tree`: 25 passed. `--test cp_args`: 12 passed.
  `--test cp_tree`: 24 passed, with the module `cp_tree_failures` against `sftp-server` (an upload into a missing far
  directory, one lost directory said once, a far name that is not UTF-8 and its note under `--delete`, the summary
  before the first error on each path, no lock file left in the cache). `--test cp_progress`: 9 passed.
  `--test man_page`: 12 passed.
- Each other suite of the copies keeps passing with the summary before the first error: `cp_delta` 7, `cp_device` 2,
  `cp_exec` 6, `cp_inplace` 3, `cp_meta` 7, `cp_parallel` 9, `scp_args` 8, `sftp_batch` 2, `sftp_near_cap` 3.
  `--lib`: 1550 passed once `llms-full.txt` was written again.
- The by-hand runs of the Prove are the cases of `cp_tree_failures`, which ran them against `sftp-server`.
- `cargo fmt` of `crates/podssh-cli/src/cp/resume.rs`; `cargo todo remap` of each changed file.
- clippy for `x86_64-pc-windows-gnu` (mingw-w64 13.2) passed once a later commit took the import of `still_named` only
  for the Unix tests that use it.
- The planted defects wait for the release checks (Q88).

# T-1131: An interrupted get or put of `sftp` dies by the signal and starts a new part each run; `sftp -b` drops a line's `-` from its echo

**Source:** the outside black-box pass of 2026-12-04 (the second of that day, the documents alone), findings 4 and 16
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

1. `podssh sftp --direct -b b2.txt -B 1024 lh`, a `get` of a 300 MB file, sent SIGINT after 1.5 s, died by the
   signal (130 by the shell) with no line of podssh. Each run left a new `.NAME.podssh-RANDOM.part`, and a run again
   started a new part from byte 0. The manual's row of `sftp -a` says "go on with an interrupted transfer; podssh does
   so by itself, from its side file". `podssh cp` and `scp` say `podssh cp: interrupted; the partial copy stays at
   ... and the same command goes on from it (its record: ...resume)`, exit 130, and go on from the part.
2. In a batch, the line `-rm nonexist` was printed `sftp> rm nonexist`. OpenSSH's sftp prints the line as written,
   `sftp> -rm nonexist`, and the manual says that the batch "prints each line first".

## Premise

Read at `25d667a`; each line cited is where the code is at the merge:

- `run` of `crates/podssh-cli/src/sftp/run.rs` gave each `get` and `put` a `Progress::default()`: no cache directory
  and no side file's name, so `save` (`crates/podssh-cli/src/cp/resume.rs:374`) wrote nothing, the run's list of
  copies in flight (`each_current`, `crates/podssh-cli/src/cp/resume.rs:412`) never named the part, and no later run
  could find it. `cp`'s attempts name the record by `side_name` (`crates/podssh-cli/src/cp/resume.rs:139`) and load
  it by `Progress::load` (`crates/podssh-cli/src/cp/resume.rs:208`).
- `sftp_run` of `crates/podssh-cli/src/sftp/mod.rs` ran the session in `block_on` with no handler of a signal, so
  SIGINT ended the process by its default action. `cp` selects its run against `interrupted`
  (`crates/podssh-cli/src/cp/mod.rs:457`), says its line with `words::kept` (`crates/podssh-cli/src/cp/words.rs:55`)
  and returns 130 (`crates/podssh-cli/src/cp/mod.rs:477`).
- `batch` of `crates/podssh-cli/src/sftp/mod.rs` printed `text.trim().trim_start_matches(['-', '@'])`, and a line
  that did not parse ended the batch also with `-`, where the manual says that `-` keeps a failure from ending it.
- The copy itself, its temporary name and its digest are `cp`'s (`crates/podssh-cli/src/cp/bysftp.rs`); the SFTP
  client of `crates/podssh-ssh/src/sftp/` holds no record.

## Approach

1. A module of `sftp`'s own, `crates/podssh-cli/src/sftp/kept.rs`: `for_get` and `for_put`
   (`crates/podssh-cli/src/sftp/kept.rs:54`) name the side file by the server (`user@host`), its port, the direction
   and both paths, and load it with the source's state now (`far_over` there, `local` here). A stale record's part
   goes, only by a name that `is_temp` takes. A record that goes on is written once at its start, so that an
   interruption before its next write still names its part. `after_get` and `after_put` drop a record whose part holds
   no byte, as `cp`'s attempts do (T-930).
2. `run`'s `get` and `put` (`crates/podssh-cli/src/sftp/run.rs:198`, `crates/podssh-cli/src/sftp/run.rs:225`) take
   that record in the place of `Progress::default()`; `State` carries the server.
3. `sftp_run` selects the session against `crate::cp::interrupted` (`unless_interrupted`,
   `crates/podssh-cli/src/sftp/kept.rs:113`; `crates/podssh-cli/src/sftp/mod.rs:263`): the first SIGINT or SIGTERM
   says `podssh sftp: interrupted; the partial copy stays at ... (its record: ...)`, records `interrupted` in
   `--result-file`, and exits 130; a second ends podssh at once. The line of `--timeout` names the part too, as `cp`'s.
4. `prefixes` (`crates/podssh-cli/src/sftp/commands.rs:127`) reads a line's `-` and `@` for `parse_line` and for
   `batch` (`crates/podssh-cli/src/sftp/mod.rs:367`): each line is printed as written, and a refused line with `-`
   goes on.
5. The manual's note of `sftp` (`crates/podssh-cli/src/man/notes.rs:283`) and `docs/cli.md` ("`podssh scp` and
   `podssh sftp`") say both.

## Decision

- The glue is in `podssh-cli`'s `sftp` module, not in `podssh-ssh`'s SFTP client: the record, its lock and the copy
  are `cp`'s, all in `podssh-cli`, and the client stays a protocol. `cp`'s files are not changed (T-1128 and T-1129
  hold them); `sftp` calls `resume`, `words::kept` and `interrupted` as they are. Lost: none.
- The side file's name holds `sftp get` or `sftp put` before the source: a get and a put of the same two paths, or
  a `cp` of them, never share a record, so a stale record never makes `sftp` remove a file on the wrong side. Lost: a
  `cp` that goes on from a part of `sftp`'s, which no one asked for.
- One attempt for each command: `sftp` holds one session for the batch, and a connection that breaks ends the run, as
  before. The record makes the same batch go on. Lost: `cp`'s new connection within the run, which would need the
  session rebuilt under a batch in the middle.
- The signal ends the run at the prompt too, with the same line and 130, where it ended the process with no line
  before. Lost: OpenSSH's prompt, which takes Ctrl-C back to a new prompt; that would need the prompt to own the
  signal while no command runs.
- A line with `-` that podssh refuses goes on, as OpenSSH's sftp goes on (`parse_args` before `err_abort`): the
  manual's "one that starts with - does not end the batch when it fails" holds for each failure. Lost: none.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib sftp::
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --test sftp_resume
cargo test -p podssh-cli --test sftp_batch
cargo test -p podssh-cli --test result_file
cargo test -p podssh-cli --test copy_pipeline
cargo run -q -p podssh-cli -- man --llms full > llms-full.txt
```
- `sftp_resume` (with an `sftp-server` on the host): a get interrupted twice keeps one part under one name, the
  second run goes on from a byte past 0, the third ends from a byte past 0 with a file equal to its source and no
  part or record left; a put the same; a source changed since starts over and its old part goes. Each interruption
  says cp's line and exits 130; SIGTERM exits 143 and its line says so.
- `sftp_batch`: `-rm nonexist`, `@pwd`, `-frobnicate`, `pwd` print `sftp> -rm nonexist`, `sftp> -frobnicate`,
  `sftp> pwd`, and exit 0.
- `--lib sftp::`: the prefixes of each line; each direction and pair of paths its own record.
- The planted defect: `for_get` gives `Progress::default()`; `sftp_resume` must fail.

## Correction

2026-12-09, at the merge:

- The table of EXIT STATUS (T-1130) gives 143 at SIGTERM for `cp`, `mv`, `scp` and `sftp`. `unless_interrupted`
  selects against `crate::cp::signalled`, not `interrupted`, and `sftp_run` exits with the code that it gives: 130 at
  SIGINT, 143 at SIGTERM, whose line says `interrupted by SIGTERM`, as `cp`'s does. Its future is boxed, as `cp`'s
  run is (Windows' main thread has 1 MiB of stack). The manual's note of `sftp` and `docs/cli.md` say 143.
- Approach 1's write of a record at its start moved into `Progress::load` of `crates/podssh-cli/src/cp/resume.rs`:
  a resumed `cp` interrupted before its next step of 4 MiB named no part either, as its list of copies in flight
  (`each_current`) is filled by `save` alone. `kept::named` is gone; `sftp` and `cp` share the one write.

## Done

2026-12-09, merged from the draft of 2026-12-04 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1's `sftp-server`):

- `cargo test -p podssh-cli --lib sftp::`: 13 passed; `--lib` (with `man::`): 1554 passed.
- `--test sftp_resume`: 4 passed, with `a_terminated_get_exits_143_and_keeps_its_part`, added at the merge.
  `--test sftp_batch`: 3 passed. `--test result_file`: 6 passed. `--test copy_pipeline`: 4 passed.
- The planted defect (`for_get` gives `Progress::default()`): `sftp_resume`'s three tests of a get failed, the put's
  passed; restored.
- The gap of a resumed `cp` (Correction): `--test cp_progress` gains
  `a_resumed_copy_interrupted_at_once_names_its_part`, which failed ("podssh cp: interrupted", no part) before the
  write in `Progress::load` and passes with it; `cp_progress` 11 passed, `cp_tree` 24, `cp_args` 12, `cp_parallel`
  9, `cp_delta` 7, `sftp_near_cap` 3.
- `llms.txt` and `llms-full.txt` written again (`podssh man --llms index|full`); `cargo todo remap` of each changed
  file.
- clippy passed once a later commit read the part of `sftp_resume` by `std::slice::from_ref`
  (`cloned_ref_to_slice_refs`).

# T-1221: `podssh mv` of one local file named twice copies it twice and removes it after the first

**Source:** the sixth outside black-box pass of T-809 (a tester with a debug binary of `main` at `5ba2419`, the documents alone, against OpenSSH's sshd on the loopback), 2026-12-09; reproduced by the second lead
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh mv m2 ./m2 HOST:/dir/`: "2 copied (6 B), 1 failed", "./m2 could not be checked after the copy (./m2: No such
file or directory), so podssh did not remove it", exit 66; the source is gone after the first copy. The manual: "One file
named twice is refused (exit 64)". A remote file named twice is refused (64).

## Premise

- UNVERIFIED: the check of a file named twice compares the operands as typed, or for the remote side alone; `m2` and
  `./m2` are one local file.

## Approach

1. Before any copy, two local sources that are one file (by device and inode on Unix, by the canonical path elsewhere)
   are refused with one line naming both, exit 64.
2. A table test: `m2 m2`, `m2 ./m2`, `m2 DIR/../m2`, a hard link of `m2`.

## Prove

`cargo test -p podssh-cli --test cp_cli` (or the target of `mv`): each is refused with 64 and nothing is copied.

## Correction

Read at `e2ece038`: the Premise holds in part. The one check, `moving::same_text`, compares the source and the
destination of a move within one server, as typed; two sources were never compared, here or on the server. There is no
target `cp_cli`: the offline test of `mv`'s refusals is `--test cp_args`.

## Done

2026-12-09, Linux x86_64. `mv` refuses two local sources that are one file (device and inode on Unix, the canonical path elsewhere) before any connection: "A and B name one file", exit 64 (`cp/moving.rs`, `named_twice`). `cargo test -p podssh-cli --lib` (1679 passed), `-p podssh-ssh --lib` (723), and `--test` `cp_args` (13), `cp_delta` (7), `cp_device` (2), `cp_exec` (6), `cp_inplace` (3), `cp_meta` (7), `cp_parallel` (9), `cp_progress` (11), `cp_tree` (24), `edit_args` (8), `scp_args` (8), `sftp_batch` (4), `sftp_near_cap` (3), `sftp_resume` (5); clippy and fmt of the gate clean. Live, against OpenSSH's `sshd` on the loopback: `mv m2 ./m2 HOST:DIR/` says "m2 and ./m2 name one file. Nothing has been attempted.", exit 64, and `m2` stays.

# T-1222: An `sftp` glob `get` that meets a remote name that is not UTF-8 says the file does not exist, and stops the batch

**Source:** the sixth outside black-box pass of T-809 (a tester with a debug binary of `main` at `5ba2419`, the documents alone, against OpenSSH's sshd on the loopback), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A remote `in/bad\xffname`; the batch line `get "/srv/in/*" gl3`: "Fetching /srv/in/bad<U+FFFD>name ..." then "stat
/srv/in/bad?name: no such file or directory (the server says: No such file)", exit 66; the later matches are not fetched.
`podssh cp -r` of the same tree says "not copied: the name is not UTF-8, and SFTP names are text here" and copies the rest.

## Premise

- UNVERIFIED: the glob's matches are made text (with U+FFFD) before the `stat`, so the name asked is not the name that is
  there.

## Approach

1. A match whose name is not UTF-8 is skipped with `cp`'s line, and the other matches are fetched; the exit says one was
   not copied (66), as `cp -r` does.
2. A test against a server of the tests with such a name.

## Prove

`cargo test -p podssh-cli --test sftp_cli` (or its target): the glob fetches the others and says the one.

## Correction

Read at `e2ece038`: podssh makes no name text itself. The SFTP library gives a name of the listing that is not UTF-8
with U+FFFD in place of its bytes (as `cp -r`'s walk found, T-1129), and `State::expand` keeps it, so the `stat` of the
copy down asks for a name that is not there; that failure ends the batch. The target is `--test sftp_batch`; there is no
`sftp_cli`. A `put` with a local pattern dropped such a name with no word (`State::expand_here`).

## Done

2026-12-09, Linux x86_64. A glob match of `sftp` `get` or `put` whose name is not UTF-8 is said with `cp -r`'s line, the others are copied, and the command ends "PATTERN: N of its M matches not copied", exit 66 (`sftp/run.rs`). `cargo test -p podssh-cli --lib` (1679 passed), `-p podssh-ssh --lib` (723), and `--test` `cp_args` (13), `cp_delta` (7), `cp_device` (2), `cp_exec` (6), `cp_inplace` (3), `cp_meta` (7), `cp_parallel` (9), `cp_progress` (11), `cp_tree` (24), `edit_args` (8), `scp_args` (8), `sftp_batch` (4), `sftp_near_cap` (3), `sftp_resume` (5); clippy and fmt of the gate clean. Live: `get "DIR/in/*"` over `f1`, `bad\xffname` and `f3` fetches `f1` and `f3`, says the third, and exits 66.

# T-1223: `sftp`'s `put` and `get` do not take a new connection when the session breaks, as `cp` does

**Source:** the sixth outside black-box pass of T-809 (a tester with a debug binary of `main` at `5ba2419`, the documents alone, against OpenSSH's sshd on the loopback), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A server session killed during `put big /srv/bigk` of a `-b` batch: "R/bigk: write at 9400320: the server closed the SFTP
session", exit 70, no new connection, and the line does not name the part and its record. `podssh cp` and `scp` in the
same case say "a new connection in 0.6 s (1 of 5)" and finish. The manual: "get and put copy as podssh cp does".

## Premise

- UNVERIFIED: `sftp` holds one session for the batch and its copy has no reconnect.

## Approach

1. A `put` or `get` whose session breaks takes a new connection and resumes, as `cp` does, and the batch goes on in the
   new session; or the manual says that `sftp` does not, and the line names the part and its record and `reput`/`reget`.
   Write the choice in `## Decision`.
2. A test of a session cut mid-put.

## Decision

The manual says that `sftp` takes no new connection, and the line of a get or a put whose session broke names the part
and its record and `reget` or `reput`; the batch ends there (70) unless its line has `-`. A reconnect lost: `State`
borrows one `Link` for the whole batch (`crates/podssh-cli/src/sftp/run.rs`), and so do `tree_conn::over_session` of
`get -r` and `put -r` and the near-cap watcher of the session's meter. A new connection inside the batch would make
`State` own an `Option<Link>`, open a new SFTP session with the first one's host-key pin and login, take the working
directories again, run the attempts of `cp::session::attempts` around `bysftp::up` and `down` with their backoff and
their limit of tries, and start the watcher again: a change of most of the session's code, for a batch that a later
line would meet broken anyway. The part and its record already let the same batch, or `reget`/`reput`, go on with no
byte sent twice (T-1131).

## Prove

`cargo test -p podssh-cli --test sftp_cli`.

## Correction

Read at `e2ece038`: the Premise holds. `sftp::session` opens one `Link`, and `State::run` copies each file with one call
of `bysftp::up` or `down`, with none of `cp`'s attempts. There is no target `sftp_cli`: the test of a cut session is in
`--test sftp_resume`, beside the interrupted get and put.

## Done

2026-12-09, Linux x86_64. As the Decision says: `sftp` takes no new connection, and a `get` or `put` whose session breaks names its part and its record, and `reget` or `reput`, which go on from it (`sftp/kept.rs`); the manual says one session holds the batch. `cargo test -p podssh-cli --lib` (1679 passed), `-p podssh-ssh --lib` (723), and `--test` `cp_args` (13), `cp_delta` (7), `cp_device` (2), `cp_exec` (6), `cp_inplace` (3), `cp_meta` (7), `cp_parallel` (9), `cp_progress` (11), `cp_tree` (24), `edit_args` (8), `scp_args` (8), `sftp_batch` (4), `sftp_near_cap` (3), `sftp_resume` (5); clippy and fmt of the gate clean. `sftp_resume`'s `a_put_whose_session_breaks_names_its_part_and_reput_goes_on` cuts a 30 MB put and resumes it.

# T-1224: The smaller lines and documents of `cp`, `mv`, `scp` and `edit` from the sixth outside pass

**Source:** the sixth outside black-box pass of T-809 (a tester with a debug binary of `main` at `5ba2419`, the documents alone, against OpenSSH's sshd on the loopback), 2026-12-09
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. A missing local directory with a slash (`... nodir/`) says "nodir/: Not a directory", exit 73; without the slash,
   "no such directory: nodir".
2. A copy that fails after its first byte keeps a part (`.NAME.podssh-*.part`) and its last line does not name it, where
   an interrupt and `--timeout` do; the manual says "a failure removes the temporary file".
3. `edit` whose editor removed the copy says the directory "stays", which holds no change.
4. A lone FIFO named as a source fails (66, "not a regular file"); the manual says a FIFO is skipped with one line and no
   failure, as OpenSSH's do (OpenSSH's `scp` fails on a lone one).
5. `mv` of several sources within one server is refused (64, "a copy from server to server takes one source at a time"),
   where the server renames each; the manual names no such limit for `mv`.
6. `mv` of a missing source says the "different hosts ... not atomic" warning first, and "No such file or directory" in
   capitals, where `cp` says it in its own words.
7. The manual: `cp` and `scp` replace a read-only destination file by rename, where OpenSSH's `scp` fails.
8. The manual: `cp H:/f H:/f` is taken (a rewrite through a temporary file), where `mv` of the pair is refused.
9. A destination of the loopback (`127.0.0.1`) is tried through the relay first, which reaches the relay's own loopback,
   then directly; the line or the manual should say why, or the loopback go direct.

## Premise

- UNVERIFIED: each as the tester saw it at `5ba2419`.

## Approach

Each item: the true line, the behaviour of the manual, or the manual's sentence; a table test where items share a rule.

## Decision

- Item 4: a lone FIFO, device or socket named as a source keeps failing (66), as OpenSSH's `scp` fails on one ("not a
  regular file"); the manual's skip is the rule of a tree, and now says so. Lost: a skip with no failure, which would
  give 0 to a command whose one source was not copied.
- Item 5: `mv` of several sources within one server stays refused (64), and the manual says so. Lost: a rename of each,
  which needs `plan::plan` to know the verb, a destination that must be a directory, a dry run, a record and the
  fallback of a copy and a delete (`across::across`) for each source: each of them takes one source today.
- Items 7 and 8: the manual says what podssh does; the behaviour stays. A rename onto a read-only file is what the
  temporary name gives, and `cp H:f H:f` rewrites a file through a temporary one with no loss.
- Item 9: a sentence of the manual; the order of the roads stays, as the brief of this entry asks.

## Prove

`cargo test -p podssh-cli` of the targets of `cp`, `mv`, `scp` and `edit`.

## Correction

Read at `e2ece038`, item by item:

1. Holds: `transfer::local_target` took `nodir/` for the file itself, so the temporary file went beside it and the
   rename onto `nodir/` failed with the system's "Not a directory".
2. Holds: `session::attempts` keeps a part that holds bytes (T-930) and its line did not name it; the manual's "A failure
   removes the temporary file" was true only before the first byte.
3. Holds: `digest::of_file` of a copy that is gone gave the system's line and "DIR stays" (`crates/podssh-cli/src/edit/mod.rs`).
4. Holds; see the Decision.
5. Holds: `plan::plan` refuses several sources from server to server for each verb.
6. In part: the line of a missing local source came from `resume::local`, in the system's words with a capital ("No such
   file or directory"), for `cp` as for `mv`; the copy by exec and the servers' lines say it in lower case. The notice
   came before it.
7. to 9. Hold as the tester read them; each is a sentence.

## Done

2026-12-09, Linux x86_64. Each of the nine items as its Decision says: a missing `DIR/` is "no such directory" (73); a copy that fails after its first byte names its part and record; an editor that removed the copy says so and the directory goes; the manual on a lone FIFO, `mv` within one server, a read-only destination, `cp H:f H:f` and the loopback through the relay; a missing local source in podssh's words. `cargo test -p podssh-cli --lib` (1679 passed), `-p podssh-ssh --lib` (723), and `--test` `cp_args` (13), `cp_delta` (7), `cp_device` (2), `cp_exec` (6), `cp_inplace` (3), `cp_meta` (7), `cp_parallel` (9), `cp_progress` (11), `cp_tree` (24), `edit_args` (8), `scp_args` (8), `sftp_batch` (4), `sftp_near_cap` (3), `sftp_resume` (5); clippy and fmt of the gate clean.

# T-1240: An SFTP copy waited out its --timeout after its session ended, and a test interrupted a put before any record

**Source:** the gate's `gate (ssh)` job at `3d42b12` (run 48393232381, 2026-12-09): `sftp_resume`'s `a_put_whose_session_breaks_names_its_part_and_reput_goes_on` exited 75 after the 120 s `--timeout`, where a broken session gives 70 at once
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

1. A put whose SSH session ended under it (the server's connection cut after N bytes) waited out its `--timeout`
   (75) about once in twenty runs on a loaded host, where it says at once that the session broke (70) and keeps its
   part. The client's TCP connection was gone (no socket of it in any state), and its writes in flight waited for
   replies.
2. Under load, `an_interrupted_put_goes_on_from_its_part_there` failed 7 times in 12 (four copies of the suite at
   once): the run after the interruption went on "at byte 0".

## Premise

1. `crates/podssh-ssh/src/sftp/pipeline.rs` waited for each reply with `tokio::time::timeout(self.limit, ...)` alone:
   `DATA_WAIT` is 60 s for the first, and the drain of the others waits as long again for each. russh-sftp fails only
   the requests that it holds when its reader ends; a write sent as the channel closed has no one to answer it.
2. `crates/podssh-cli/src/cp/resume.rs` writes the side file at each step of `SAVE_EVERY` (4 MiB) of acknowledged
   bytes, and a put has up to 64 writes of 255 KiB in flight: the part on the server can pass 6 MiB while no step was
   acknowledged, so the record holds 0. The test interrupted once the part passed 6 MiB, not once a record held more.

## Approach

1. The SFTP session's stream is watched (`crates/podssh-ssh/src/sftp/gone.rs`): its reader's EOF or error marks the
   session gone, and each wait of the pipeline (reads and writes) ends then, after a grace of 1 s for replies already
   read, as `SftpError::Closed` ("the SFTP session ended with no reply"), which cp takes as a broken session.
2. The test waits, after the part passes its mark, for a side file that records progress before it interrupts.

## Decision

- For item 2, saving the offset reached at the interruption (the record's offset raised to the copy's latest) lost:
  for a get, the offset reached runs ahead of the bytes flushed to the local part when the future is dropped, so the
  next run met a record past its part and began a second one (12 of 12 failed). The record keeps only steps that are
  true; an interruption before the first step goes on from 0, which loses time and no byte.

## Prove

`cargo test -p podssh-ssh --lib sftp`; `cargo test -p podssh-cli --test sftp_resume`, and the suite four and eight at
once.

## Done

2026-12-09, Linux x86_64: `crates/podssh-ssh/src/sftp/gone.rs` (new: `Gone`, `Watched`, `next`; its unit test
`a_wait_ends_at_the_stream_s_end_or_its_limit` on a paused clock: the limit with the stream open, a reply there first,
and the end after the grace, not the limit), `sftp/mod.rs` (the stream wrapped in `over`), `sftp/pipeline.rs` (each wait
through `gone::next`); `crates/podssh-cli/tests/sftp_resume.rs` (`recorded`). Measured: `cargo test -p podssh-ssh --lib`
728 passed; `cargo test -p podssh-cli --test sftp_resume` 5, and the `cp_*`, `edit_args`, `scp_args`, `sftp_batch` and
`sftp_near_cap` targets passed; clippy clean. Under load, before: the break test hung to 75 in 1 of 16 and 1 of 24 runs
(eight at once), the put test failed 7 of 12 (the suite four at once); after: 0 of 32 and 0 of 12.

# T-1309: Copies use one stream unless `--parallel` is given, and no measurement compares them

**Source:** dot-bridge's needs, 2026-12-25 (S17), no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A large file goes in one stream unless `--parallel` is given. Five tries with no new byte end a copy, so a break of
minutes can end it. Nothing measures several streams against one.

## Premise

- `--parallel K` takes 1 to 16 (`crates/podssh-cli/src/cp/resume.rs:74`), and with none a large file is one stream
  (`crates/podssh-cli/src/cp/resume.rs:79`).
- `TRIES` is 5 (`crates/podssh-cli/src/cp/resume.rs:36`, `crates/podssh-cli/src/cp/session.rs:282`).

- Asked by dot-bridge, 2026-12-29: `cp -r` copies several files at once by default.

## Approach

Measure one stream against several through a delayed path. Choose the default from the numbers, and let the retry
limit be a time that is a setting.

## Prove

A measurement in `docs/STATUS.md`: several streams beside one, up and down. A copy goes on after a break of 45 s. To beat (dot-bridge,
2026-12-29): 6 MB/s for one file each way; a copy goes on when one of two ways dies.

## Done on the copy branch

A stock OpenSSH server over the rootless forwarder took 63.25 s up and 79.89 s down for 1 GiB at 285 ms.
The 2,000-file tree took 11.65 s up and 12.01 s down at that delay. The forwarder's loss setting delays reads
to model retransmission. It does not reproduce TCP congestion control. The comparison runner is
`scripts/bench-cp/local.py`. The outage runner checks the final digests after 45 s without a connection,
and with `--lose-one` after one of two active connections ends.

# T-1373: A recursive copy changes the mode of a directory that was there, and from Windows it locks it

**Source:** the first users of the candidate of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

`cp -r` and `scp -r` from Windows left the far top directory as `drw-r--r--`, which nobody can enter, and ended with 0. `cp -r SRC/. HOST:`
did it to a directory that was there. A home directory that its group can write, or that nobody enters, is one whose keys `sshd` refuses.

## Premise

- Measured by the users: three runs from Windows to Linux; Linux to Linux gave the source's mode.
- Read: `crates/podssh-cli/src/cp/tree_copy.rs` set the source's bits on each far directory, made or not, and
  `crates/podssh-cli/src/cp/transfer.rs` makes up 0644 where the host has no bits. `v1.1.0-beta.3` has both.
- Read: a copy down of such a directory says "0 copied" and ends with 0, as OpenSSH's `sftp-server` lists no name that it cannot look at.

## Approach

As `cp` and `scp`: a directory that is there keeps its mode but with `-p`, up and down; a new one has the source's from its first moment. A
host with no bits makes up none for a directory, and a file that a copy from there replaces keeps its own (`crates/podssh-cli/src/cp/bits.rs`).

## Decision

`-p` sets the mode of a directory that is there, as `scp -p` does. Lost: never to touch it, which leaves no way to mirror modes.

## Prove

`cargo test -p podssh-cli --test cp_tree a_directory_that_was_there_keeps_its_mode`, `cargo test -p podssh-cli --lib cp::bits` on Unix and Windows,
and `cp -r` from a real Windows to Linux.

## Done

2026-12-29: 19 test programs of the copies passed on Linux, `cp_tree` with 26 tests and the library with 1851. Both new tests fail on the program
of `998f5b53f`. Twelve copies over the relay to an OpenSSH on another Linux, with `cp` and `scp`: each directory kept its mode, where six of the
twelve were wrong before (0700 became 0775). From a real Windows the same twelve were right too:
a file over one of 0600 stayed 0600, and a new directory got the default of the server.
The two tests need an `sftp-server`: they run in the gate's step `ssh`, which fails where one says that it did not, and on macOS. CI's
step `ts` has none, and was red on `067e21101` as they lacked the guard of the others. On Windows only `cp::bits` runs by itself.

# T-1387: A new file that `cp` or `scp` writes from Windows gets 0644, against a stricter umask of the server

**Source:** dot-bridge's test of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

A file that the server's owner wants closed is readable by others. New folders are right.

## Premise

- Measured, 2026-12-29, by two users: with `sftp-server -u 077`, a new file from Windows is 0644, where stock `scp` makes 0600.
- `scp --help` words the rights in a way that does not say this.

## Approach

Where the source system has no mode, send none or leave the mode to the server, for `cp`, `scp`, `-p` and `-r`. Correct the help.

## Prove

From Windows to an OpenSSH with umask 077: a new file is 0600; a file that was there keeps what stock `scp` keeps.

## Done

2026-12-29, not yet seen on Windows: the first new file of a directory is opened with no mode, its mode is read and it is set to 0600 before its
first byte; at the end each new file there gets the mode that was read. By exec `chmod -- =rw` applies the login's umask. Where no mode is told
the file stays 0600. `crates/podssh-cli/tests/cp_new_mode.rs` against `sftp-server -u 077`, `027` and `022` with a build that plays a client without modes:
six of its first seven tests fail with the old 0644. Host to host from such a client the mode of the first host goes along.
Next: `scripts/windows-cp-modes.py` on Windows.

# T-1388: `cp` and `scp` end with 69 when their first login is dropped, and do not dial again

**Source:** dot-bridge's test of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A line that breaks during the first login ends the copy. A mux says 75 for the same break.

## Premise

- Measured by dot-bridge, 2026-12-29, with a door that ends the login at piece 1, 2, 5 or 6: 8 of 8 ended with 69.

## Approach

One more try after a loss before anything was sent, or exit 75. Keep 77 for a refusal (T-1375).

## Prove

With the door: the copy works at the second try, or gives 75; a refused key stays 77 with one login. A unit test with a stand-in: `cargo test -p podssh-cli`.

# T-1389: `cp` with no terminal asks for `--timeout`, where `scp` does not

**Source:** a user's trial of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A script that copies gets 64 from `cp`, and the same copy with `scp` runs.

## Premise

- Measured, 2026-12-29, by a user: `cp` without a terminal ends with 64 and asks for `--timeout`.

## Approach

Read why `cp` asks. Give it a bound by default, as `scp`, or say in the manual why it cannot have one.

## Prove

`cp` with its stdin from no terminal and no `--timeout` copies, and a stalled copy still ends.

# T-1405: podssh's own downloads begin slowly, and a small `scp` can take 15 s

**Source:** a user's trial of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A short copy takes much longer than its size asks for.

## Premise

- Measured by a user, 2026-12-29: 40 MB in 108 to 214 s with podssh's own copy, `scp` 74 to 78 s.
- Measured by a user the same day: 2.5 MB with `scp` in 7 and 15 s. No figure of stock `scp` on that way.

## Approach

Measure beside stock `scp` on a path with the same delay, with the window and the rate over time. Repair the start.

## Prove

The times of podssh and stock `scp` for 2.5 MB and 40 MB in `docs/STATUS.md`, with podssh no slower by more than a tenth.

# T-1425: A copy between two far hosts goes through a local temporary file, and takes no folder

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** open

## Problem

`cp A:x B:y` downloads the whole file and then uploads it. `-r` between two hosts is refused. A copy that was killed starts again from
the first byte.

## Premise

- Read: `crates/podssh-cli/src/cp/across.rs:78` makes a new local directory of a random name for each run, so a second run cannot go on.
- Read: `crates/podssh-cli/src/cp/across.rs:135` refuses a folder. The head of the file gives one connection at a time (`AGENTS.md`,
  rule 2).

## Approach

First the direct road, where A reaches B or both hold podssh and a relay pair: the bytes go from A to B, and only the control goes
through this host. No key of the user stays on A or B. Else stream through this process with no local file, folders too, with pieces and
SHA-256, and resume with the same command. Where rule 2 allows one connection alone, that fallback stays as today with one line; a new
exception is the owner's. Ask PodUtils/podcrates before a transfer piece that `podnet` also needs is written here. T-1309 holds the
streams and the retry time.

## Prove

A copy of a folder between two `sshd` is byte equal with no file of it on this host; a kill and the same command go on at the offset.
Run with `cargo test -p podssh-cli`.

## Done on the copy branch

The SFTP path streams files and trees between two sessions. The stock-server test uses two daemons,
kills the client after a checkpoint and compares the restarted tree with the source. The direct path
belongs to podnet. The shared pieces and resume format belong to podcrates. Existing non-SFTP,
delta, inplace and special-target file copies retain their staged path.

# T-NEW-CP-1: Describe progress and totals for copy clients

## Problem

A client needs progress from concurrent streams and a final count even when the count exceeds 65,535 files.

## Approach

Extend the JSONL stream with a numeric worker identifier, file and byte counts, rate, resumed bytes
and a stable error kind. Keep the existing events and exit codes. Put the exit table in the copy manual.

## Prove

Check a real transfer over 4 GiB and a tree past 65,535 files. Check that a resumed copy reports
the saved bytes, including a short final chunk completed before the first chunk.

## Done

A 4 GiB plus ten-byte sparse file and a tree of 65,537 empty files each went up and down over SFTP.
The final JSON totals, the tree digests and the sparse allocation passed. The resume-map test caught
an overcount of the short final chunk before the repair.
