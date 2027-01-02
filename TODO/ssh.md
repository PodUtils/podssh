The SSH client of `podssh ssh`: the messages of a refused login and of a
dropped session, exit codes, host keys and `known_hosts`, and client
features that need no local listener.

# T-023: With `PubkeyAuthentication=no`, the denial still says "no key was offered; use -i FILE" (GitHub #7)

**Source:** GitHub #7 (Nemo-010, 2026-10-08), measured by the reporter
through the relay with the static release binary, and again on `3a88e1d`.
Read here on `3ee70dc`; not measured here, because it needs a server.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

With `-o PubkeyAuthentication=no`, a refused login still ends with the note
"no key was offered: no agent answered and none of these could be used: ...;
use -i FILE". The user turned keys off, so the note names a wrong cause and a
wrong remedy. The same note comes when `PreferredAuthentications` leaves out
`publickey`, or when the server does not accept `publickey`.

## Premise

Read:

- `resolve` removes `publickey` from the methods when `PubkeyAuthentication`
  is `no` (`crates/podssh-cli/src/ssh/login.rs:63-71`). The chain then
  never offers a key (`crates/podssh-ssh/src/auth.rs:128-130`).
- The denial adds the notes of the keys with no condition
  (`crates/podssh-ssh/src/auth.rs` line 115 at `475aea9`). `PublicKeys::notes` writes "no key
  was offered" when nothing was offered (`crates/podssh-ssh/src/keys.rs:210-234`).
- The reporter's output (GitHub #7): the line
  `Permission denied (publickey,keyboard-interactive).`, the note about
  keyboard-interactive, then the wrong note.
- The gate's check "password with BatchMode" runs this case against OpenSSH
  (`scripts/interop.sh:172-175`). It only looks for the password note, so its
  output holds the wrong note today (inferred, not measured).

## Approach

1. In `authenticate`, add the notes of `PublicKeys` only when `publickey` is
   in `opts.methods` and in the server's first answer
   (`crates/podssh-ssh/src/auth.rs` lines 64-68 at `9fefff2`). Keep that first list: `allowed`
   changes in the loop.
2. When the user turned `publickey` off, write one true note instead:
   "publickey was not tried: -o PubkeyAuthentication=no", or
   "PreferredAuthentications does not list publickey". The module's rule is
   that a refusal says what was tried and what helps
   (`crates/podssh-ssh/src/auth.rs:10-11`).
3. When the server does not accept `publickey`, say nothing about keys:
   `-i FILE` cannot help.
4. Give the note about skipped encrypted keys
   (`crates/podssh-ssh/src/keys.rs:229-235`) the same condition as step 1.
5. Keep `PublicKeys::new` for each login (`crates/podssh-ssh/src/auth.rs:79`),
   so that only the notes change. No document changes: `docs/cli.md:8944-9216`
   already says that a refusal names the remedy.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- denial_notes
sh scripts/dev.sh check
```

The first runs a new unit test in `crates/podssh-ssh/src/auth.rs`. It tests
a pure function that builds the notes from the methods, the server's first
list and the keys offered: no key note when `publickey` is off or not
accepted, and the old note when keys were tried and failed. Planted defect:
put back the unconditional `notes.extend`, and the test fails. The second
runs the gate, where `scripts/interop.sh:172-175` also asserts that the
output has `publickey was not tried` and not `no key was offered`.

## Done

2026-10-08, in the commit "A refusal names keys only when keys were
tried".

- `auth::key_notes`, a pure function: the notes about keys only when
  `publickey` was among the methods and the server accepted it at first
  (the first list is kept, since `allowed` changes in the loop); else no key
  note. When the user turned `publickey` off, one note: "publickey was not
  tried: -o PubkeyAuthentication=no", or "... PreferredAuthentications does
  not list publickey". `Options` carries that reason (`publickey_off`), set
  where `resolve` removes the method. The note about skipped encrypted keys
  comes from the same key notes, so it has the same condition.
- `cargo test -p podssh-ssh -- denial_notes`: passes. Planted (the function
  returns the key notes with no condition): it fails.
- `scripts/interop.sh` asserts the note against OpenSSH. Planted, with the
  gate's binary of `3cd368b` (before this change), in the container: "FAIL
  keys turned off: the wrong note", with "no key was offered: no agent
  answered and none of these could be used: ...; use -i FILE"; interop 99
  passed and 1 failed. With this change, `sh scripts/dev.sh check`: green,
  interop 100 of 100.
- Found on the way: two scripts of T-057 built the new numbers of
  `docs/STATUS.md` (the faults, the gate, the man page, the binary size)
  and never wrote them. The numbers of this gate run are there now.

# T-024: The first line about a dropped session is generic; name the hop that broke (GitHub #17)

**Source:** GitHub #17 (talaria0101, 2026-10-08) and its comments; sandbox A
of T-001 (edge KTM), where `scripts/sandbox-check.sh` met the same drop. The
reporter used the static release binary. Read here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

When the relay drops a session, `podssh ssh` prints a generic line first,
then the relay's reason:

```text
podssh: railway.new: the connection closed unexpectedly
podssh: the relay closed the connection (code 1011): write failed: Network connection lost.
```

The first line does not say which hop broke: the link to the relay, the
relay's link to the target, or the SSH server. The reason that an SSH server
sends with its disconnect is not shown at all.

## Premise

Read:

- `describe` maps `Disconnect`, `HUP`, `RecvError`, `SendError` and an
  unexpected EOF to one sentence (`crates/podssh-ssh/src/run.rs:474-480`).
  `run` prints it first, and the relay's reason second
  (`crates/podssh-ssh/src/run.rs` lines 38-46 at `80f20bf`,
  `crates/podssh-ssh/src/relay_stream.rs:51-67`).
- The form `HOST: the connection closed unexpectedly` comes only from the
  handshake (`crates/podssh-ssh/src/run.rs` lines 108-122 at `80f20bf`).
  Thus both reported drops happened before the first key exchange ended.
- The handler keeps no SSH_MSG_DISCONNECT: it has no `disconnected` callback
  (`crates/podssh-ssh/src/handler.rs` lines 31-59 at `80f20bf`), and the
  default of russh 0.64.1 drops the reason.
- The relay's contract gives no close codes for the forward path;
  `docs/relay.md:840-851` lists them, read from the relay's source.
  `1011 write failed: ...` means that the relay could not write to the
  target. The KTM report saw it with 0 bytes, on a target that the relay
  could dial but not use (read in the report, not verified here).
- The reporter's second comment reads `1011` as "relay backpressure, over 1
  MiB queued". That row is in the contract's table of reverse close codes
  (`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:160-166`, row
  `crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:185`). On the
  forward path, backpressure closes with `1013` at 2 MiB (`docs/relay.md:822`,
  `docs/relay.md:833-845`). The comment on the SSH window
  (`crates/podssh-ssh/src/run.rs` lines 25-29 at `80f20bf`) also cites the
  reverse row.

## Approach

1. Classify a forward-path close in one place, next to
   `close_code_and_reason` (`crates/podssh-ws/src/close.rs:19-27`), which
   `podssh ssh` and `podssh proxy` both use. Map the code and the reason of
   `docs/relay.md:845-851` to a hop. Relay to target: `1011` with
   `connect failed`, `write failed`, `target closed before sending anything`
   or `wrong target banner`, and `1013 target write backlog`. Client to
   relay: `1011` with `client send failed` or `client error`,
   `1013 client receive backlog`, and no Close. A relay limit: `1001`,
   `1009`. A normal end: `1000`. Give an unknown code as it is.
2. Keep the server's SSH_MSG_DISCONNECT: implement `Handler::disconnected` in
   `crates/podssh-ssh/src/handler.rs`. Store the reason code and the text,
   made safe with `podssh_ws::text::one_line`, as the handler stores
   `refusal` (`crates/podssh-ssh/src/handler.rs:46-48`).
3. In `run` (`crates/podssh-ssh/src/run.rs` lines 34-48 at `80f20bf`), write one first line from
   three sources, in this order: a relay close other than 1000, the server's
   disconnect, then `describe`. Example: "railway.new: the relay lost its
   connection to railway.new:22 (relay close 1011: write failed: Network
   connection lost.)". Keep the code and the reason verbatim:
   `scripts/interop-faults.sh:244` looks for them.
4. Write a second line that says what to do. For the hop from the relay to
   the target: another relay host (`--relay-host`), and
   `podssh relay trace HOST:PORT` when T-058 exists.
5. Use the same classification in `podssh proxy`
   (`crates/podssh-cli/src/proxy.rs` lines 252-280 at `80f20bf`). Keep `CODE REASON` in its line:
   `scripts/interop-faults.sh:265` looks for `1009 session byte cap`.
6. Correct the comment on the window (`crates/podssh-ssh/src/run.rs` lines
   25-29 at `80f20bf`). The window of 512 KiB stays: it is below both limits.
7. Update `docs/relay.md` (lines 155-158 at `80f20bf`) and `docs/STATUS.md:857`. T-025 uses the
   classification for its retry rule. T-227 is a different path
   (`--direct`).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws -- forward_close
cargo test -p podssh-ssh -- first_line
sh scripts/dev.sh check
```

The first test has one case for each row of `docs/relay.md:845-851`, and one
for an unknown code. The second builds the first line from each kind of
`RelayEnd`, from a server disconnect, and from a bare russh error. In the
gate, a new stand-in relay in `scripts/interop-faults.sh` (mode
`close:1:1011`, with its name added at `scripts/interop-faults.sh`, lines 11-12 at `981b8fc`) drops
the session during the handshake. The first line must name the relay's link
to the target and keep `write failed: fault injection`, and must not be the
generic sentence. Planted defect: return `describe` alone, and that check
fails.

## Done

2026-10-08, in the commit "A dropped session names the hop that broke".

- `forward_close` in `crates/podssh-ws/src/session.rs` maps each code and
  reason of the forward path to a part: the relay's link to the target, the
  link between podssh and the relay, a limit of the relay, a normal end, or
  an unknown code. Each part has a sentence and a remedy (`--relay-host`,
  `podssh doctor`, and the idle cut, the byte cap and the time cap).
- `podssh ssh`: `failure_lines` in `crates/podssh-ssh/src/run.rs` writes
  the first line from a relay close other than 1000 (or a link that broke
  with no Close), else from the server's disconnect, which the handler now
  keeps, else from `describe`. The code and the reason stay as the relay
  wrote them. `podssh proxy` uses the same parts.
- The comment on the SSH window cites the forward path: `1013` at 2 MiB.
- `docs/relay.md` (the close codes) says what podssh prints.
- Prove: `cargo test -p podssh-ws -- forward_close` (each row of the table
  and an unknown code) and `cargo test -p podssh-ssh -- first_line` passed.
  `sh scripts/dev.sh check`: green; interop 101 of 101, and the new check
  "closed with 1011 during the handshake: the first line names the relay's
  link to the target" passed.
- Plant: the gate's binary of `475aea9` (before this entry), run in the
  container with `scripts/interop.sh`. The new check failed, as it must:
  "first line: podssh: 127.0.0.1:2201: the connection closed unexpectedly".
- Left for T-058: the remedy names `podssh relay trace HOST:PORT` when that
  command exists.

# T-025: Try a dropped forward session again when it is safe, by the relay's close reason (GitHub #17)

**Source:** GitHub #17, and the comments of talaria0101 on #17, #19 and #25
(2026-10-08); GitHub #25 (the retry and backoff ask, from the
ImKKingshuk/USBoverSSH report). Measured by the reporter; read here on
`3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A relay drop ends `podssh ssh` with 255, also when nothing has run on the
server yet. One reporter saw 1 drop in 180 short sessions from one edge
(KTM), and one more in a run of `scripts/sandbox-check.sh`. A script cannot
retry safely: it cannot tell a drop before the command started from a drop
after it.

## Premise

Read:

- `podssh_relay::open` fails over and repeats rounds only until the
  WebSocket upgrade succeeds (`PodUtils/podssh:crates/podssh-relay/src/open.rs:212-298`).
  After the upgrade, a relay close ends the run
  (`crates/podssh-ssh/src/run.rs`, lines 38-47 at `981b8fc`).
- Both reported drops printed `HOST: the connection closed unexpectedly`,
  which only the SSH handshake prints (`crates/podssh-ssh/src/run.rs:405-442`).
  At that point no request has reached the server.
- The command starts with the exec, shell or subsystem request
  (`crates/podssh-ssh/src/session.rs:154-191`). `-W` reads stdin only after its
  channel opens (`crates/podssh-ssh/src/forward.rs:77-117`). `-N` never reads
  stdin (`crates/podssh-ssh/src/run.rs:237-242`).
- Measured by the reporter (read in the reports, not verified here): on one
  target the drop came back 3 times in 3, while other targets worked in the
  same minute, also with a client that shares no code with podssh. A blind
  retry can fail again.
- `podssh proxy` is a byte pipe and cannot know when a replay is safe. This
  entry is for `podssh ssh` only.

## Approach

1. Make `run_inner` (`crates/podssh-ssh/src/run.rs:207-256`) report the phase
   that a failure reached: the handshake, the authentication, the session
   request sent, or data moved. Keep the exit codes of OpenSSH.
2. In `connect_and_run` (`crates/podssh-cli/src/ssh/mod.rs`, lines 99-126 at `97146aa`, which
   reaches the relay through `crates/podssh-cli/src/ssh/transport.rs:187-253`), open a
   new relay session and run again only when the failure came before the
   session request, and before `-W` read a byte of stdin.
3. Decide by the close, with the classification of T-024. The link from the
   client to the relay, or no Close: go to the next relay host, as `open`
   does for a failed upgrade (`PodUtils/podssh:crates/podssh-relay/src/open.rs:71-126`). The
   link from the relay to the target: try once more, then stop. Never retry
   `1001`, `1009` or `1013`.
4. Wait with the jittered backoff that exists
   (`PodUtils/podssh:crates/podssh-relay/src/open.rs:421-435`). Bound the whole by the rounds
   of `ConnectionAttempts` (`crates/podssh-cli/src/ssh/resolve.rs:458`) and
   the deadline of each host.
5. Never prompt again without a person: under `BatchMode`, or with no
   terminal and no `SSH_ASKPASS`, a retry that needs a prompt stops. Keep a
   typed password in memory (zeroized) for the retry; do not ask twice.
6. Say each retry on stderr, with the hop and the reason. Document the rule
   in `docs/cli.md:8386-8545`, and add a row to `docs/STATUS.md`.

## Decision

Recommendation: retry inside podssh, and only before the session request.
Only podssh knows whether the request was sent, and `podssh ssh` keeps the
exit code 255 of OpenSSH (`docs/cli.md:8396-8399`). The alternative, a distinct
exit code for the caller to retry on, lost: it breaks scripts that expect
OpenSSH's codes, and a caller that retries each 255 runs a command twice.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- retry_phase
sh scripts/dev.sh check
```

The unit test checks the rule: which phases and which closes allow a retry.
In the gate, `scripts/fake-relay.py` gets a mode that drops only its first
session during the handshake, beside the modes at
`scripts/fake-relay.py:23-41`. Through it, `exit 5` still gives 5, with one
retry note. A second case drops after the exec request: exit 255, and a file
that the command appends to has one line. Planted defect: retry in each
phase, and that file has two lines.

## Done

2026-10-11. `podssh ssh` tries a session again when the relay dropped it
before any request reached the destination:

- `crates/podssh-ssh/src/retry.rs` keeps how far the run got (the
  handshake, the login, logged in, a request sent), and `retry_phase` is
  the rule: before the request only; the next relay host for a drop of the
  link to the relay or no Close; once more for the relay's link to the
  target; never 1001, 1009 or 1013, nor a frame that broke RFC 6455, nor
  a failure with no drop of the relay (a refusal, a host key, a login).
- The request is the command, the shell or the subsystem
  (`crates/podssh-ssh/src/session.rs`), the connection of `-W`, the
  forwards of `-R`, and the wait of `-N`.
- `run_outcome` gives the code, the rule's answer and the lines of the
  failure; `connect_and_run` tries again (`tries` in
  `crates/podssh-cli/src/ssh/mod.rs`) with the backoff of a failed upgrade,
  the relay hosts turned for the next host (`transport::reach_skipping`),
  at most `ConnectionAttempts` times the relay hosts, and says each try on
  stderr. A try after the first asks nothing: a key that a passphrase
  opened and a password that the server took are used again (as
  `--persist`), and a login that needs a prompt stops.
- `scripts/fake-relay.py` has `dropfirst:BYTES:CODE` and
  `dropfirstat:SECONDS:CODE`; the test's SSH server has `append PATH STATUS
  DELAY`. `docs/cli.md` and THE RELAY in the manual say the rule.

Prove, native, Windows: `cargo test -p podssh-ssh -- retry_phase`, 3
passed; `cargo test -p podssh-cli --test faults -- --ignored drop`, 2
passed: a drop during the handshake (the relay lost the target) is tried
once more, with one note, and the status 5 comes back, the command run
once; a drop 3 s after the command started gives 255, no try, and one run.
Planted (the Prove's plant): a retry in each phase failed the unit test,
and the second case's command ran again (exit 0 where 255 was due).

In the build image (`sh scripts/dev.sh run`, a debug build of the binary),
2026-10-11: `scripts/interop.sh` 239 passed, 0 failed, with the gate's two
cases against OpenSSH: a drop during the handshake is tried once more and
the command runs once (exit 5); a drop after the command started is not
tried again (exit 255, one run). The planted run in the build image waits
for T-251.

# T-026: A session that ends with no exit status never reads as a success

**Source:** GitHub #23 (the ask "Never report success when the session died
without an exit status"), and the sleepinginsummer/agent-ssh-cli report in
GitHub #21 (item 10). Read here on `3ee70dc`.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A script must not read exit 0 when the server gave no exit status. podssh
follows OpenSSH on its main path, but two paths still give 0 with no status:
`-N` ended by the server, and a closed stdout before the status came. The
exit codes of OpenSSH for these paths are not measured.

## Premise

Read:

- A channel that closes with no `exit-status` and no `exit-signal` gives 255
  (`crates/podssh-ssh/src/io.rs`, line 226 at `8cf2587`,
  `crates/podssh-ssh/src/session.rs:21-22`,
  `crates/podssh-ssh/src/session.rs:50`). A channel that ends with no Close
  is `Lost`: an error, and 255 (`crates/podssh-ssh/src/io.rs:379`,
  `crates/podssh-ssh/src/session.rs:51`).
- A closed stdout (EPIPE) gives the status so far, or 0 when none came
  (`crates/podssh-ssh/src/io.rs`, lines 200-204 at `8cf2587`).
- `-N` gives 0 when the connection ends with no error
  (`crates/podssh-ssh/src/run.rs`, lines 141-149 at `8cf2587`). russh 0.64.1 ends the session with
  no error when the server sends SSH_MSG_DISCONNECT.
- `-W` gives 0 when the far end closes and when stdout closes
  (`crates/podssh-ssh/src/forward.rs:125-129`), and 255 when the connection
  died (`crates/podssh-ssh/src/forward.rs:149-156`).
- An exit status above 255 gives 255 (`crates/podssh-ssh/src/io.rs`, lines
  209-211 at `8cf2587`).
  OpenSSH passes the value to `exit()`, so 256 reads as 0 there. podssh's
  rule is safer, and stays.
- `docs/cli.md`, line 610 at `8cf2587`, says only that a closed stdout ends
  the session cleanly.

## Approach

1. Measure first, in `scripts/interop.sh`, with the `ssh` of OpenSSH as the
   control: the client is in the image since T-238 (`openssh-client-default`,
   `scripts/interop.sh:24-25`). Compare the exit codes of both clients for:
   `-N` ended by the server (sshd with `UnusedConnectionTimeout 2`); `'yes'`
   into `head -c 1` (a closed stdout); `-W` when the far end closes; `-W`
   when stdout closes.
2. Where podssh gives 0 and OpenSSH does not, follow OpenSSH. For a closed
   stdout: stop writing, send EOF, wait at most 5 s for the status, then give
   it, or 255 with a note.
3. For `-N`, print the server's disconnect reason (T-024), and use the
   measured code.
4. Make the mapping from `io::End` to an exit code a pure function in
   `crates/podssh-ssh/src/session.rs`, with a test for each variant.
5. Write the measured rule in `docs/cli.md:8386-8545`, and the measurement in
   `docs/STATUS.md`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- exit_code_of_end
sh scripts/dev.sh check
```

The unit test covers each `End` variant, a status of 256, and a closed
stdout before and after the status. In the gate, `scripts/interop.sh` asserts
that podssh's code equals the code of OpenSSH for the four cases of step 1,
and that a case with no status never gives 0. Planted defect: make
`End::NoStatus` give 0, and the unit test fails.

## Correction

The title is a goal that podssh already meets on its main path: a Close or a
lost channel with no status gives 255. The open work is `-N`, a closed
stdout, and `-W`. Also, `docs/STATUS.md`, line 76 at `8cf2587`, says that
Tailscale SSH sends no status for a login shell, and that both clients exit
0. With no status, podssh gives 255
(`crates/podssh-ssh/src/session.rs:50`), so that server probably sends an
exit status of 0. Check it with `ssh -v` of OpenSSH, which
logs each `exit-status` request, and correct the row.

## Done

2026-10-11. `podssh ssh` never ends as a success with no exit status:

- A closed stdout: podssh stops writing, sends the end of input, and waits
  `io::STATUS_WAIT` (5 s) for the status. It gives that status, whether it
  came before or after the close, or 255 with a note
  (`crates/podssh-ssh/src/io.rs`: `Out`, `end_with`).
- `-N` that the server ends: 255, with the words of the server's
  SSH_MSG_DISCONNECT (`handler::take_last_disconnect`, read in
  `crates/podssh-ssh/src/run.rs`). A connection that broke was 255 already.
- `-W` keeps 0 when the far end closes and when stdout closes, and 255 when
  the connection died; the interop run compares it with OpenSSH.
- `io::status_code` maps an `exit-status` request: 255 above 255.
  `session::code` maps each `End`, with a test for each variant.
- `docs/cli.md` (the exit codes) and the manual's row of 255 say the rule.
  The Tailscale row of `docs/STATUS.md` is corrected as far as the record
  allows: podssh gave 255 then too for a Close with no status, so that 0
  was a status of 0 from the server.

Prove, native, Windows: `cargo test -p podssh-ssh -- exit_code_of_end`, 3
passed; `cargo test -p podssh-cli --test ssh_exit_status`, 3 passed, against
the test's SSH server, which gained `spew`, `spew-mute` and the user `kick`.
Planted, each restored: `End::NoStatus` as 0 failed two unit tests;
OpenSSH's `exit(256)` (the status masked to 8 bits) failed one; the old rule
of a closed stdout (the status so far, or 0) failed
`a_closed_stdout_with_no_status_is_never_a_success`; the old rule of `-N`
(0) failed `a_dash_n_session_that_the_server_ends_is_255_with_its_words`.

Waits for T-251, which names both: the run of `scripts/interop.sh` in the
build image, whose `scripts/interop-status.sh` compares the codes of OpenSSH's `ssh` and of podssh for
the four cases of step 1 and asserts that `-N` and `yes` never give 0; and
the check of the Tailscale row with `ssh -v`, as the two tailnet hosts were
offline on 2026-10-11.

2026-10-11, in the build image (`sh scripts/dev.sh run`, a debug build of the binary): `scripts/interop.sh` 237 passed, 0 failed, in 480 s: the four cases give OpenSSH's codes (255, 255, 0
and 0), and `-N` and `yes` never 0. Before it, CI's step `release` at
`bc59415` hung until its limit: the block's new sshd took port 2205, which
`scripts/interop-cp.sh` uses, and its clients had no time limit. Repaired:
port 2210, the sshd stopped after the block, and each client ended at 60 s.
The planted runs in the build image wait for T-251.

CI at `615c415` failed once in the gate's step `iroh`: `tests/ssh_exit_status.rs` read 64 KiB of
`spew-mute` before it closed stdout, but podssh had no stdin, so it sent the end of input at
once, and `spew-mute` stops at the end of input: under load, fewer than 64 KiB came
(`UnexpectedEof`). The test now holds stdin open, so that the remote writes until podssh itself
sends the end of input when its stdout closes, which is the case of step 1. 2026-10-11:
`cargo test -p podssh-cli --test ssh_exit_status` passed 20 runs in a row on Windows, and 20 in
the build image (`sh scripts/dev.sh run`).

# T-027: Host certificates and `@cert-authority` in `known_hosts` (GitHub #29)

**Source:** GitHub #29 (2026-10-08; read by the reporter, not measured); the
lablup/bssh report in GitHub #18, #20 and #22 (item 8, "`@cert-authority`
rejection"); the known gap in `docs/STATUS.md`, line 314 at `33c9a31`, and `SECURITY.md`,
lines 131-133 at `33c9a31`.
Each claim read again here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A host that the user trusts through a `@cert-authority` line, and through no
plain key line, cannot be reached. Under strict checking, or with no
terminal, podssh refuses it as unknown. With `accept-new`, podssh records the
host's plain key, and the trust in the CA is lost for that host: the user
ends up with pinned keys where the CA was the intent.

## Premise

Read:

- `known_hosts` parses the marker (`crates/podssh-ssh/src/known_hosts.rs:34-40`,
  `crates/podssh-ssh/src/known_hosts.rs:272`), and the lookup uses only lines
  with no marker, besides `@revoked`
  (`judge`, `crates/podssh-ssh/src/known_hosts.rs:122-139`). `CertAuthority` has two
  hits in `crates/` and `docs/`: the definition and the parse.
- The check takes the plain key of what russh gives
  (`crates/podssh-ssh/src/handler.rs`, line 99 at `33c9a31`). The comment at
  lines 96-98 there says that OpenSSH falls back the
  same way when no CA line matches; podssh never looks for a CA line.
- The refusal comes from the policy: `crates/podssh-ssh/src/hostkey.rs:194-198`
  (`yes`), `crates/podssh-ssh/src/hostkey.rs:204-208` (BatchMode),
  `crates/podssh-ssh/src/hostkey.rs:236-244` (no terminal). `accept-new`
  records the plain key (`crates/podssh-ssh/src/hostkey.rs:203`). GitHub #29
  cites line 91 at `22c3b88`, which builds the question about other key types.
- `ssh-key` 0.7.0-rc.11 is in the tree (`Cargo.lock`).
  `Certificate::validate_at` checks the signature, the SHA-256 fingerprint of
  the CA and the validity window. The caller must check the certificate type,
  the principals and the critical options (the crate's documentation).

## Approach

The order of GitHub #29: parse the certificate, look up a CA line, and fall
back to the plain key only when no CA line matches.

1. Ask for certificates: when a `@cert-authority` line matches the name of a
   hop, set `host_key_certificates` in `client_config`
   (`crates/podssh-ssh/src/run_config.rs:17-84`) to the algorithms of
   `preferred.key`. A host with no CA line keeps today's negotiation.
2. Add a lookup of CA keys in `crates/podssh-ssh/src/known_hosts.rs`, beside
   the `@revoked` arm (`crates/podssh-ssh/src/known_hosts.rs:123-125`). Match CA
   lines with the name `host` or `[host]:port`
   (`crates/podssh-ssh/src/known_hosts.rs:89-96`).
3. In `check_server_key` (`crates/podssh-ssh/src/handler.rs:176-219`), branch on
   `PublicKeyOrCertificate`. For a certificate: `validate_at` with the clock
   and the fingerprints of the matching CA keys; the type must be `host`; a
   principal must equal the host name or `HostKeyAlias`, with no port;
   refuse unknown critical options; refuse a `@revoked` CA key or host key.
   On success, accept and record nothing.
4. A certificate from a CA that matches no line: check its plain key as
   today, as OpenSSH does. A certificate from a matching CA that fails a
   check: refuse, and name the check (expired, principal, type). Each refusal
   prints the host key's fingerprint and the CA's fingerprint.
5. In an expiry refusal, name the clock: a sandbox clock can be wrong
   (`crates/podssh-cli/src/doctor/clock.rs`).
6. Keep the test `a_cert_authority_line_does_not_make_a_key_known`: a CA line
   never makes a plain key known. Correct `crates/podssh-ssh/src/handler.rs`, lines
   96-98 at `33c9a31`. When certificates work, change `docs/STATUS.md`, line 314 at
   `33c9a31`, and `SECURITY.md`, lines 131-133 at `33c9a31`.

GitHub #29 notes that the bssh report in #18, #20 and #22 asks podssh to
keep refusing a certificate that no trusted CA signed. Verification keeps
that refusal, so the two asks agree.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test known_hosts -- cert_authority
sh scripts/dev.sh check
```

The tests in `crates/podssh-ssh/tests/known_hosts.rs` make certificates with
`ssh-key`. A CA-signed host key is accepted under strict checking, and
nothing is recorded. A certificate whose CA is not in the file is refused,
and the message has both fingerprints. An expired certificate, a wrong
principal, a user certificate and a revoked CA are refused. In the gate,
`scripts/interop.sh` signs sshd's host key with
`ssh-keygen -s CA -h -n 127.0.0.1`, sets `HostCertificate`, and runs podssh
with a file that holds only a `@cert-authority` line: exit 0 under
`StrictHostKeyChecking=yes`.
Planted defect: accept each certificate, and the wrong-principal test fails.

## Correction

GitHub #29 says that podssh drops a certificate that russh gives. In fact no
certificate comes: russh 0.64.1 offers certificate algorithms only from
`Preferred::host_key_certificates`, which is empty by default, and
`client_config` does not set it (`crates/podssh-ssh/src/run_config.rs:17-84`). So
a server always presents its plain key. The words "checked as plain keys"
in `docs/STATUS.md` and `SECURITY.md` were not exact either: podssh never
asks for a certificate. They were corrected in the change that wrote this
entry. The effect that GitHub #29 gives is correct.

## Done

2026-10-11. podssh checks host certificates against the `@cert-authority`
lines, in the order of GitHub #29:

- `client_config` asks for certificates, of each algorithm of
  `preferred.key` but SHA-1 RSA, when a `@cert-authority` line names the
  hop (`hostcert::trusted_for`); a host with no CA line keeps today's
  negotiation.
- `crates/podssh-ssh/src/hostcert.rs`: a certificate's host key or CA
  marked `@revoked` is refused; a CA that no line names gives a check of the
  plain key, as OpenSSH falls back, and a refusal there names both
  fingerprints; from a CA of a line, the validity window (an expiry names
  this host's clock and `podssh doctor`), the signature
  (`Certificate::validate_at`), the type `host`, a principal equal to the
  host or `HostKeyAlias` with no port, and no critical option. Each refusal
  names the host key's and the CA's fingerprints.
- `Policy::check_offer` takes what the handler gives (`Offer`): a valid
  certificate is accepted with no record, and meets the run's pin; the
  fingerprints of `--host-key-fingerprint` decide alone, as for a plain key.
  The test `a_cert_authority_line_does_not_make_a_key_known` stays.
- podssh asks for a principal where OpenSSH takes a host certificate with
  none: a certificate with no principal is valid for no host here, which
  `docs/cli.md` says.
- `docs/cli.md`, the manual's note on host keys, `SECURITY.md` and the
  component row of `docs/STATUS.md` say it; the gap is gone from both.

Prove, native, Windows: `cargo test -p podssh-ssh --test known_hosts --
cert_authority`, 4 passed; `cargo test -p podssh-cli --test ssh_host_keys`,
7 passed: russh's server with a host certificate of a CA of the file, which
holds only that CA line, gives exit 0 under strict checking, and nothing is
recorded; one for another principal gives 255 and the check. Planted, each
restored: each certificate accepted (the Prove's plant) failed the test of
the checks; no CA looked up failed the accept and the checks.

In the build image (`sh scripts/dev.sh run`, a debug build of the binary),
2026-10-11: `scripts/interop.sh` 241 passed, 0 failed, with the gate's case:
OpenSSH's host key signed with `ssh-keygen -s` and `HostCertificate` on port
2211, and a `known_hosts` with only the CA line: exit 0 under
`StrictHostKeyChecking=yes`, and nothing recorded. The planted run in the
build image waits for T-251.

# T-028: `accept-new` when `known_hosts` cannot be written: verify, and say that the key was not recorded

**Source:** the lablup/bssh report in GitHub #18, #20 and #22 (item 8:
"`accept-new` must still verify when there is no home directory/unusable
file"; read in the report). Read here on `3ee70dc`.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Under `accept-new`, a key that podssh cannot record is trusted again at each
run, with no check: the relay in the middle could present another key next
time. podssh says so in words that hide this. With no `HOME`, it blames a
missing configuration; after a failed write, it says that the key "will be
checked again next time". A `known_hosts` that exists but cannot be read
counts as empty, so `accept-new` accepts any key for that host.

## Premise

Read:

- With no `HOME`, the list of user files is empty
  (`crates/podssh-cli/src/ssh/login.rs:48-52`). `record` then says "no
  known_hosts file is configured" (`crates/podssh-ssh/src/hostkey.rs`, lines
  163-169 at `bc59415`).
- A failed write logs "it will be checked again next time", and the key is
  accepted (`crates/podssh-ssh/src/hostkey.rs`, lines 170-179 at `bc59415`).
- The lookup skips a file that it cannot open or read, as if it were missing
  (`crates/podssh-ssh/src/known_hosts.rs`, lines 100-105 at `bc59415`). A key recorded in an
  unreadable file never makes a key "changed".
- The lookup runs before `record`, so a changed or revoked key in a readable
  file is still refused (`crates/podssh-ssh/src/hostkey.rs:73-151`).
- `podssh doctor` fails when the default file cannot be written
  (`crates/podssh-cli/src/doctor/host.rs:84-111`).

Not measured here: each case needs a server.

## Approach

1. In `entries_for` (now `scan` and `read_file`,
   `crates/podssh-ssh/src/known_hosts.rs:163-219`), tell a
   missing file (NotFound) from a file that cannot be read (another error,
   or not a regular file). Give the unreadable files to the policy.
2. In `Policy::check` (`crates/podssh-ssh/src/hostkey.rs:73-151`), refuse an
   unknown key under `accept-new` and `no` when a user file exists and cannot
   be read: podssh cannot verify. Name the file, the error, and the remedy
   (`-o UserKnownHostsFile=FILE`, or the fingerprint of T-031).
3. Reword `record` (`crates/podssh-ssh/src/hostkey.rs`, lines 190-202 at
   `b657023`), at INFO: the
   key is accepted for this connection only; it was not recorded, and why
   (`HOME` is not set, `UserKnownHostsFile none`, or the write error); the
   next run cannot detect a changed key.
4. Check the file type before the open: a FIFO blocks an open for reading.
5. Update `docs/cli.md:8944-9216` (one line) and the manual's note on host keys
   (`crates/podssh-cli/src/man/notes.rs`, lines 60-66 at `33c9a31`).

## Decision

Recommendation: no other place for host keys; say clearly that the key was
not recorded. A fallback directory moves the trust without the user's
choice, and `docs/target-environment.md:116-118` forbids a silent fallback
that changes the behaviour. The alternative, the token cache's chain of
directories (`docs/target-environment.md`, lines 85-89 at `4dd52f8`), lost: a key recorded in
`$TMPDIR` or `/dev/shm` is invisible to the user and to OpenSSH, and it
outlives the user's intent.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test known_hosts -- unreadable
cargo test -p podssh-ssh -- not_recorded
sh scripts/dev.sh check
```

The first test makes the user file a directory, so a read fails also for
root. Under `accept-new`, an unknown key is refused, and the message names
the file. The second test checks the three messages of step 3. In the gate,
`scripts/interop.sh` runs `accept-new` with `UserKnownHostsFile` set to a
directory (exit 255, the file named), and with a file under `/proc` that
cannot be created (exit 0, and the note "not recorded"). Planted defect:
skip an unreadable file again, and the first test fails.

## Done

2026-10-11. Under `accept-new` and `no`, a key that podssh cannot verify is
refused, and a key that it cannot record is said to hold for this
connection only:

- `known_hosts::scan` reads each file's type before the open, and tells a
  missing file (NotFound, NotADirectory) from one that exists and cannot be
  read (another error, a directory, a FIFO or any file that is not
  regular). The null device reads as empty. `lookup_all` gives the
  unreadable files with the result; `lookup` and `entries_for` keep their
  form.
- `Policy::check` refuses an unknown key under `accept-new` and `no` when a
  user file cannot be read, with the file, its error and
  `-o UserKnownHostsFile=FILE`; under `yes`, `BatchMode` and the question,
  the same file is named in a note. An unreadable global file is said at
  VERBOSE only.
- `record` says, at INFO, that the key holds for this connection only, was
  not recorded, and why: `HOME` is not set (on Windows, neither `HOME` nor
  `USERPROFILE`), `UserKnownHostsFile` is none, or the write's error
  (`Options::no_user_known_hosts`, set in `crates/podssh-cli/src/ssh/resolve.rs`).
- `docs/cli.md` and the manual's note on host keys say the rule.

Prove, native, Windows: `cargo test -p podssh-ssh --test known_hosts --
unreadable`, 1 passed (the FIFO test runs on Unix); `cargo test -p
podssh-ssh -- not_recorded`, 1 passed; and `cargo test -p podssh-cli --test
ssh_host_keys`, 3 passed: the binary against the test's SSH server refuses
with 255 and names a directory as the user file, connects with 0 and the
note when the file cannot be written, and with no home says why. Planted,
each restored: an unreadable file skipped again (the Prove's plant) and a
policy that ignores the unreadable files each failed the first test; the
old words failed the second.

Waits for T-251: the two cases of `scripts/interop.sh` in the build image,
and the FIFO test, which CI's Linux steps run at each push.
2026-10-11, in the build image (`sh scripts/dev.sh run`, a debug build of the binary): `scripts/interop.sh` 237 passed, 0 failed, in 480 s: both cases pass (255 and the file named; 0 and
the note).

# T-029: Two processes that record the same new host key at the same time

**Source:** the lablup/bssh report in GitHub #18, #20 and #22 (item 8:
"first-use recording serialized across processes"; read in the report).
Read here on `3ee70dc`.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Two runs of podssh that meet the same new host at the same moment both
record it. With the same key, the file gets a second line. With two
different keys (one from a man in the middle, on one of the paths), both are
recorded, and later each is accepted as known.

## Premise

Read: the check reads the files, then `record` appends; nothing between them
sees another process (`crates/podssh-ssh/src/hostkey.rs:73-151`,
`crates/podssh-ssh/src/hostkey.rs`, lines 190-202 at `b657023`). `append`
opens the file for appending and writes one line
(`crates/podssh-ssh/src/known_hosts.rs`, lines 281-314 at `b657023`),
so two lines do not mix, but nothing stops the second record. A lookup
accepts a key that any plain line of the host holds
(`crates/podssh-ssh/src/known_hosts.rs:126-129`), so two recorded keys of one
type are both "known". OpenSSH appends the same way (not measured here). Not
measured: a race needs two processes; the test below makes it certain.

## Approach

1. In `append` (`crates/podssh-ssh/src/known_hosts.rs:349-426`), lock the open
   file with `std::fs::File::try_lock`. It is stable since Rust 1.89, the
   minimum that `crates/podssh-ssh/Cargo.toml:8` declares, and it needs no new
   dependency (`flock` on Unix, `LockFileEx` on Windows). Try again for 5 s at
   most; never wait without a limit.
2. Under the lock, read the file again and look the name up. The same key:
   write nothing. Another key of the same type: return a new result, and let
   `record` refuse with the changed-key message
   (`crates/podssh-ssh/src/hostkey.rs:371-395`). Else append.
3. Hold the lock only for the read and the write, never across a prompt.
4. When the file system refuses locks, append as today, with a verbose note
   (a fallback that says so, `AGENTS.md:478`).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test known_hosts -- recorded_meanwhile
cargo test -p podssh-ssh --test known_hosts -- concurrent_append
```

The first test calls the new append on a file that already holds a line for
the name, as another process leaves it after podssh's lookup. The same key
adds no line; a different key is refused. The second test starts 16 threads
that record one new key: the file has one line for it. Planted defect: drop
the second lookup, and the first test fails.

## Correction

`File::try_lock` on Windows takes `LockFileEx` over the file's bytes, a
mandatory lock: each other reader of the file fails meanwhile with os error
33, and since T-028 the lookup takes such a file as unreadable and refuses
an unknown key under `accept-new`. OpenSSH's reads would fail too. The lock
on Windows is one byte far past any end of the file, which no read meets;
on Unix `File::try_lock` is an advisory `flock`, which no reader sees.

## Done

2026-10-11. `known_hosts::append` locks the first user file for the read
and the write, waits 5 s at most for another writer, and reads the file
again under the lock (`crates/podssh-ssh/src/known_hosts/lock.rs`). The same
key recorded meanwhile adds nothing (`Recorded::Already`); another key of
the type is refused with the changed-key message, and a key revoked
meanwhile with the revoked one (`Recorded::Changed`, `Recorded::Revoked`).
A file system that takes no locks gets the line without one, said at
VERBOSE; a lock that another writer holds for 5 s makes the key one that
holds for this connection only (T-028). `docs/cli.md` says the rule.

Prove, native, Windows: `cargo test -p podssh-ssh --test known_hosts --
recorded_meanwhile`, 1 passed; `-- concurrent_append`, 2 passed (sixteen
threads write one line, and a lookup during writes reads the file each
time); the three tests 10 runs in a row. Planted, each restored: no second
lookup (the Prove's plant) failed the first test and the test of sixteen;
no lock failed the test of sixteen; a lock of the file's bytes failed the
readers' test with os error 33.

The Unix lock (`File::try_lock`, `flock`) runs in CI's Linux steps at each
push.

# T-030: Each hop of a `-J` chain checks its own host key

**Source:** the l0ng-ai/tty7 report in GitHub #20 ("Per-hop `known_hosts`",
`l0ng-ai/tty7:crates/tty7-core/src/daemon/ssh/connect.rs`, lines 396-398,
487 and 556; read in the report, not verified here). Read here on `3ee70dc`.
**Category:** chore
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

In a chain `-J a,b c`, each hop is a different server. The key of one hop
must never be checked under the name of another hop, or a key can be
accepted for the wrong host.

## Premise

Read: each hop gets its own name for the check, its host and its port, as
`host` or `[host]:port` (`crates/podssh-ssh/src/run.rs`, lines 269-283 at `e85e6d2`;
`crates/podssh-ssh/src/known_hosts.rs:89-96`). `HostKeyAlias` applies to the
destination only (`crates/podssh-ssh/src/run.rs`, lines 270-273 at `e85e6d2`). The order of
host-key algorithms comes from the keys recorded for that hop
(`crates/podssh-ssh/src/run_config.rs:18-46`). The gate's check "-J through
OpenSSH to Dropbear" (`scripts/interop.sh:359-360`) passes only when this
holds: both hops are 127.0.0.1, both keys are Ed25519 and differ, and each
is recorded under its own port.

## Approach

The code is correct (see the Correction). The work is a direct regression
test, and a documented difference from OpenSSH.

1. Move the name of a hop (`crates/podssh-ssh/src/run.rs`, lines 269-275 at `e85e6d2`) into a
   function. Test it: a jump hop on port 22, a jump hop on port 2222, and the
   destination with and without `HostKeyAlias`.
2. In `scripts/interop.sh`, after the `-J` check, start from an empty file
   under `accept-new`. The file must then hold exactly `[127.0.0.1]:2201` and
   `[127.0.0.1]:2203`. Then change only the jump's line: the run must exit
   255, and the message must name `[127.0.0.1]:2201`.
3. Write in `docs/cli.md:132-198` that podssh applies the `-o` options to each
   hop, because it reads no `ssh_config`. The manual of OpenSSH says that
   command-line options apply to the destination only (ssh(1), option `-J`;
   confirm with `ssh -v` in the harness). T-043 brings settings for each
   host.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- hop_key_name
sh scripts/dev.sh check
```

The unit test fixes the name of each hop. In the gate, the two new checks of
step 2 pass. Planted defect: give each hop the destination's name, and both
the unit test and the changed-jump check fail.

## Correction

The premise that a hop can be checked under another hop's name is wrong for
`3ee70dc`: each hop is checked under its own name and port. The entry is
now a regression test and one line of documentation.

In the work (2026-10-11), a defect of the destination's name: under
`HostKeyAlias`, podssh filed the key as `[alias]:port` off port 22, where
OpenSSH files the alias as it is. Measured against GitHub's SSH on
`ssh.github.com` port 443, with no key offered: with `-o HostKeyAlias=ghalias`,
OpenSSH 10.3p1 filed `ghalias`, and podssh `[ghalias]:443`. The function of
step 1 gives the alias alone, and the gate checks it beside OpenSSH. The reason
of step 3 is out of date: podssh reads `ssh_config` since T-043, and applies the
destination's settings of the file to each hop, as it applies `-o`; a jump host
takes no block of its own name, as OpenSSH's does (T-290).

## Done

2026-10-11. The name of each hop's key is `hop_key_name`
(`crates/podssh-ssh/src/run.rs:317-328`), which each hop's check takes
(`crates/podssh-ssh/src/run.rs:365-366`); the destination's `HostKeyAlias` is
filed as it is, with no port, as OpenSSH files it (the Correction).
- `cargo test -p podssh-ssh --lib -- hop_key_name`: 1 passed: a jump hop on
  port 22 and on port 2222, with and without the alias set, and the destination
  with and without `HostKeyAlias`. Planted, each hop named as the destination
  (the Prove's plant): the test failed; restored.
- Against GitHub's SSH on `ssh.github.com` port 443, with no key offered and
  `-o HostKeyAlias=ghalias`: after the change podssh filed `ghalias`, as OpenSSH
  10.3p1 did, and under `StrictHostKeyChecking=yes` each tool took the key that
  the other had filed and went on to the login.
- A new harness, `scripts/interop-hostkeys.sh:1-59`, sourced after the check of
  `-J` (`scripts/interop.sh:361-362`), has four checks (its floor is 4):
  `hostkeys.jump_names`, from an empty file under accept-new, `-J` through
  OpenSSH to Dropbear files `[127.0.0.1]:2201` and `[127.0.0.1]:2203`;
  `hostkeys.jump_changed`, with the jump's key changed, exits 255 with a
  message that names `[127.0.0.1]:2201`; `hostkeys.alias_no_port` and
  `hostkeys.alias_read`, with `HostKeyAlias` and `-p 2201`, both tools file
  `alias-t030` and each reads the other's file. The gate runs them at this push;
  a run in the build image stalled on the download of the crates, and the
  checks' plant waits for T-251.
- `docs/cli.md:167-176` and the manual's note of host keys
  (`crates/podssh-cli/src/man/notes_ssh.rs:361-372`) say how each hop is checked,
  and which settings hold for each hop.
- `cargo test -p podssh-ssh`: 141 passed; `cargo test -p podssh-cli`:
  563 passed, 0 failed, 31 ignored; clippy; rustfmt.

# T-031: Accept only the host key that a fingerprint names, for scripts with no `known_hosts`

**Source:** the sleepinginsummer/agent-ssh-cli report in GitHub #21 (item 6,
`trust-host --fingerprint`); the willykeenan/warren report in GitHub #18
(item 4, `trust NAME --expect FINGERPRINT`). Read in the reports. Read and
measured here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

An agent in a new sandbox has no `known_hosts`, but often gets the
fingerprint of the server from its operator. Today it must choose between
`accept-new` (trust on first use, with the relay in the middle) and the
refusal of an unknown host. podssh has no flag that says: accept this key,
and no other.

## Premise

- Read: the host-key question accepts a typed fingerprint
  (`crates/podssh-ssh/src/hostkey.rs:228-252`), and an `SSH_ASKPASS` program
  can answer it (`crates/podssh-ssh/src/prompt.rs:50-73`). A script then
  needs an askpass program that it can run, which a noexec sandbox can
  refuse.
- Read: OpenSSH has no keyword for this. podssh refuses
  `KnownHostsCommand` (`crates/podssh-cli/src/ssh/options.rs:298-302`,
  `crates/podssh-cli/src/ssh/keywords.rs:143`).
- Measured, offline (`PODSSH_OFFLINE=1`):
  `podssh ssh --host-key-fingerprint SHA256:abc example.invalid true` gives
  `unknown flag '--host-key-fingerprint'`, exit 64.

## Approach

1. Add the long flag `--host-key-fingerprint SHA256:B64[,SHA256:B64...]` to
   `SSH_FLAGS` (`crates/podssh-cli/src/flags.rs:115-310`), and to `ONCE`
   (`crates/podssh-cli/src/ssh/args/once.rs:7-64`). Refuse a malformed value with
   exit 64 before anything connects.
2. Carry it in `Options` (`crates/podssh-ssh/src/options.rs:195-349`) and
   `Policy` (`crates/podssh-ssh/src/hostkey.rs:27-50`), for the destination
   only, as `HostKeyAlias` (`crates/podssh-ssh/src/run.rs:322-328`).
3. In `Policy::check`, refuse a revoked key and a changed key first, as today
   (`crates/podssh-ssh/src/hostkey.rs:137-140`). Then accept a key whose SHA-256
   fingerprint (`crates/podssh-ssh/src/known_hosts.rs:442-445`) is in the
   list, and record nothing. Refuse any other key, also under `accept-new`
   and `no`, with the fingerprint seen and the ones expected.
4. Jump hops keep the normal policy; say so in the help.
5. Name the flag in the refusal of an unknown key when a user
   `known_hosts` cannot be read (`unverifiable` in
   `crates/podssh-ssh/src/hostkey.rs`, T-028), next to
   `-o UserKnownHostsFile=FILE`.
6. The flag's row gives the help and the manual. Update `docs/cli.md:67-1109`,
   and add an example to `crates/podssh-cli/src/man/examples.rs`.

## Decision

Recommendation: a podssh flag. OpenSSH has no `-o` keyword for it, and a
podssh `-o` keyword would break a configuration file that OpenSSH also
reads. The alternative, an askpass program that answers with the
fingerprint, lost: it needs a file that can run, and it parses a prompt.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_args -- host_key_fingerprint
cargo test -p podssh-ssh -- pinned_fingerprint
sh scripts/dev.sh check
```

The first test parses one and two fingerprints, and refuses a malformed value
and a second flag with exit 64. The second checks the policy: the pinned key
is accepted and not recorded; another key is refused under `accept-new`; a
revoked or changed key is refused, also when pinned. In the gate,
`scripts/interop.sh` connects with an empty `known_hosts` and the fingerprint
of `$W/host_ed25519.pub`: exit 0, and the file stays empty. A wrong
fingerprint gives 255. Planted defect: fall back to `accept-new` when the pin
does not match, and the second test fails.

## Done

2026-10-11. `--host-key-fingerprint SHA256:B64[,...]` (`SSH_FLAGS`, `ONCE`)
names the only keys that the destination may present:

- `hostkey::parse_fingerprints` takes the form that `ssh-keygen -l` prints,
  and refuses a value that is not `SHA256:` and the base64 of 32 bytes
  (padding is dropped), before anything connects (64).
- `Policy::fingerprints`, set for the destination only (`run.rs`, as
  `HostKeyAlias`): after a revoked and a changed key, which are refused
  first, the named keys decide alone, also for a key that `known_hosts`
  holds, under each `StrictHostKeyChecking`; the named key is recorded
  nowhere, and another is refused with both fingerprints.
- The refusal of T-028 for a user file that cannot be read names the flag
  as a remedy. `docs/cli.md`, the flag's row (the help and the manual) and
  an example of the manual say the rule.

Prove, native, Windows: `cargo test -p podssh-cli --test ssh_args --
host_key_fingerprint`, 1 passed; `cargo test -p podssh-ssh --
pinned_fingerprint`, 2 passed; and `cargo test -p podssh-cli --test
ssh_host_keys`, 5 passed, the binary against the test's SSH server: the
server's fingerprint gives 0 and no `known_hosts`, another gives 255 and
both fingerprints. Planted, each restored: a fallback to `accept-new` when
no fingerprint matches (the Prove's plant), and the check after the arm of
a known key, each failed the policy's test.

Waits for T-251: the two cases of `scripts/interop.sh` in the build image.
2026-10-11, in the build image (`sh scripts/dev.sh run`, a debug build of the binary): `scripts/interop.sh` 237 passed, 0 failed, in 480 s: both cases pass (0 and nothing recorded; 255).

# T-032: Run a remote command under `sudo` or `su`, with the password from `SSH_ASKPASS`

**Source:** the sleepinginsummer/agent-ssh-cli report in GitHub #21 (item 7,
`--sudo` and `--su`, `sleepinginsummer/agent-ssh-cli:native/src/privilege.rs`);
the totoshko88/RustConn report in GitHub #24 (item 8, sudo and su
injection). Read in the reports. Read and measured here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

An agent with no terminal cannot run `sudo` on the server when `sudo` asks
for a password: the prompt goes to a remote pty that nobody types into, or
`sudo` refuses with no tty. A password on the command line is not
acceptable.

## Premise

- Read: podssh asks for passwords on the terminal or through `SSH_ASKPASS`
  (`crates/podssh-ssh/src/prompt.rs:50-73`), and refuses when nobody can
  answer (`crates/podssh-ssh/src/prompt.rs:83-93`). A remote command is one
  string for the remote shell (`crates/podssh-ssh/src/session.rs:159-174`).
  Local stdin goes to the channel only after the exec request
  (`crates/podssh-ssh/src/io.rs`, lines 148-157 at `3e42773`).
- Measured, offline: `podssh ssh --sudo example.invalid id` gives
  `unknown flag '--sudo'`, exit 64.

## Approach

1. `--sudo`: send `sudo -S -k -p M1 -- sh -c 'printf %s M2 >&2; CMD'`, with
   CMD quoted for the shell. M1 and M2 are random markers of this run.
2. Hold local stdin until M2 comes. When M1 comes on stderr (or in the pty's
   output), ask with `prompt::ask`, send the password and a newline once, and
   remove M1 from the output. When M2 comes, remove it and start to copy
   stdin. A second M1 (a wrong password) ends the session with a clear
   message.
3. When neither marker comes within 30 s (as `LEAST`,
   `crates/podssh-ssh/src/reply.rs:15`), stop with 255 and say why.
4. `--su`, a second step: `su` reads only a terminal, so it needs `-tt`. Send
   the password only for a prompt that ends the output with no newline after
   it, before M2, and once.
5. Put the filter in a new module, crates/podssh-ssh/src/elevate.rs. Hook it
   into `handle_msg` (`crates/podssh-ssh/src/io/msg.rs:11-98`) and the stdin
   branch (`crates/podssh-ssh/src/io.rs:263-356`), and keep `io.rs` under 500
   lines.
6. Pitfalls: with a NOPASSWD rule, M1 never comes, so no password is sent;
   `-k` makes `sudo` ask also with cached credentials; the remote login shell
   must read POSIX quoting (say so in the help).
7. Add the rows of `--sudo` and `--su` to `crates/podssh-cli/src/flags.rs`,
   and a paragraph to `docs/cli.md`.

## Decision

Recommendation: `sudo -S` with markers that podssh chooses, on stderr, with
no pty. podssh then knows the exact prompt, and never types a password into
an unknown program. The alternative, to match a prompt text such as
"Password:" in a pty, lost: the text depends on the language, and a wrong
match sends the password as input.

Taken, with these calls made in the work (2026-10-11). The markers are
`podssh-ID-password` and `podssh-ID-started`, ID 64 random bits in hex:
letters, digits and `-`, as a `[` would make a glob of the word in the
remote shell. `--sudo` refuses `-t`, as `sudo -S` on a pty would have the
password echoed, and asks for no pty; `--su` refuses `-T`, and asks for one.
On a second prompt podssh ends the input, and sudo exits with its refusal,
rather than asking again. A run with either flag makes a connection of its
own, with no `ControlPath`: a master's session would run the command with
no filter. With `BatchMode`, a prompt ends the input. su's own output is
shown only when the command never starts.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- elevate
sh scripts/dev.sh check
```

The unit test checks the quoting of the command, the removal of both
markers, one password for each M1, and a marker split across two reads. In
the gate, `scripts/interop.sh` installs `sudo`, gives `podtest` a rule with a
password, and runs `--sudo ... 'id -u'` with `SSH_ASKPASS`: the output is
`0`, exit 0. With a NOPASSWD rule, the askpass program never runs (it writes
a log file when it runs). Planted defect: send the password at once, without
M1, and the NOPASSWD check fails.

## Done

2026-10-11. The markers, the command and the filter in
`crates/podssh-ssh/src/elevate.rs:1-419`. The session wraps the command
(`crates/podssh-ssh/src/session.rs:159-174`, the question at
`crates/podssh-ssh/src/session.rs:353-362`), and the pump filters the output,
asks, and holds its input until the start (`crates/podssh-ssh/src/io.rs:220-243`,
`crates/podssh-ssh/src/io.rs:443-450`). The flags at
`crates/podssh-cli/src/flags.rs:238-243`, and their check in
`crates/podssh-cli/src/ssh/elevate.rs:1-43`.
- `cargo test -p podssh-ssh -- elevate`: 5 passed: the quoting of the
  command, both markers removed, one password for each prompt, a marker split
  across two reads, and su's prompt and own output.
- `cargo test -p podssh-cli --test ssh_sudo`: 5 passed, against the test
  server's sudo and su (`crates/podssh-cli/tests/ssh_harness/mod.rs`): one
  question through `SSH_ASKPASS`, and the input after the password, never
  with it; a wrong password ends with sudo's refusal; a NOPASSWD rule asks
  nothing; su's prompt is answered, and its refusal shown; the usage errors.
  Planted, each restored: the password asked at once (the Prove's plant)
  failed three tests, the NOPASSWD one among them; the input not held failed
  three; the markers left in the output failed two.
- `scripts/interop-sudo.sh:1-50`, a new harness of three checks against
  OpenSSH's sshd and Alpine's sudo in the box: `sudo.password`, `sudo.wrong`
  and `sudo.nopass`. The gate runs them at this push; their plant in the box
  waits for T-251.
- `docs/cli.md:944-967` and a note of the manual say what the flags do.
- `cargo test -p podssh-ssh`: 147 passed; `cargo test -p podssh-cli`:
  570 passed, 0 failed, 31 ignored; clippy; rustfmt.

# T-033: Record a session as asciicast v2, and play it again

**Source:** the rssh-org/rssh report in GitHub #24 (item 2, "Session
recording in asciicast v2"); the Petyok/SSHub report in GitHub #22 (item 8,
session logging and a log browser). Read in the reports. Read and measured
here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A user or an agent cannot keep a record of what a session showed, with its
timing, for an audit or to show a problem again. podssh has no recording
and no player.

## Premise

- Read: each output of a session passes `handle_msg`
  (`crates/podssh-ssh/src/io/msg.rs:11-56`), and each window change passes the
  resize branch (`crates/podssh-ssh/src/io.rs:400-405`). The size at the start
  is `terminal::size` (`crates/podssh-ssh/src/terminal/mod.rs:102`).
  `podssh-ssh` has no JSON dependency
  (`crates/podssh-ssh/Cargo.toml:12-38`).
- Measured, offline: `podssh ssh --record /tmp/s.cast example.invalid` gives
  `unknown flag '--record'`, exit 64. `podssh replay /tmp/s.cast` gives
  `unknown subcommand 'replay'`, suggests `podssh relay`, and exits 64.

## Approach

1. `podssh ssh --record FILE`: create FILE with mode 0600, never over a file
   that exists. Write the asciicast v2 header (`version` 2, `width`,
   `height`, `timestamp`, `env.TERM`). Then write one line for each event:
   `[seconds, "o", data]`, and `[seconds, "r", "COLSxROWS"]` for a resize.
2. Put the writer in a new module, crates/podssh-ssh/src/record.rs: JSON
   string escapes by hand (no new dependency), and a UTF-8 decoder that
   keeps a split character for the next read.
3. Never record input. Do not write the command line in the header: it can
   hold a secret.
4. Playback: a new verb `podssh play FILE`, with `--speed` and
   `--idle-limit`. Not `replay`: it is one edit from `relay`, and the
   suggestion step would mix them (`docs/cli.md:2501-2510`). Add it to `VERBS`
   (`crates/podssh-cli/src/flags.rs:415-495`), to
   `crates/podssh-cli/src/positionals.rs`, to dispatch, and to `DISPATCHED`
   (`crates/podssh-cli/tests/flag_table.rs:110-153`).
5. Refuse a file whose header is not version 2. Skip unknown event types.
6. Write the risks in the manual: the output can hold secrets (a printed
   key, a password that a remote program echoes); a recording sends control
   sequences to your terminal again, so play only files that you trust.

## Decision

Taken, with these calls made in the work (2026-10-11). The file is made as
the run starts, not as the command line is read, so `-G` makes none; one that
exists is refused with 255, before anything connects. The output of stdout
and of stderr is recorded, as the terminal shows both, after the filter of
`--sudo` (T-032), so no marker is kept. `-N` and `-W`, which open no session,
and `--persist`, whose sessions follow one another, are refused with 64, and
a recorded run makes a connection of its own, with no `ControlPath`. `podssh
play` takes the file's `idle_time_limit` when `--idle-limit` is not given,
refuses a bad file with 1 and a bad flag with 64, and is the one verb of a new
group of `--help`, "Recordings".

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- asciicast
sh scripts/dev.sh check
```

The unit test checks the header, the escapes of control bytes and quotes, a
UTF-8 character split across two reads, and the resize event. In the gate,
`scripts/interop.sh` records `-tt ... 'printf hi; exit 3'`: exit 3; Python's
`json.loads` reads each line; the mode is 0600; a second run onto the same
file is refused; `podssh play` prints `hi`. Planted defect: cut the data at a
byte boundary, and the UTF-8 test fails.

## Done

2026-10-11. The recorder in `crates/podssh-ssh/src/record.rs:1-153`, which a
session starts with the size of its start
(`crates/podssh-ssh/src/session.rs:222-229`) and its output passes through
(`crates/podssh-ssh/src/io.rs:130-210`). The flag at
`crates/podssh-cli/src/flags.rs:240-241`, its check and its file in
`crates/podssh-cli/src/ssh/recording.rs:1-42`; the verb in
`crates/podssh-cli/src/play.rs:1-147`, its flags in
`crates/podssh-cli/src/flags/play.rs:1-14`.
- `cargo test -p podssh-ssh -- asciicast`: 4 passed: the header and both
  events, the escapes of quotes and control bytes, a character split across
  two reads, and a file for the first session alone.
- `cargo test -p podssh-cli --test ssh_record`: 4 passed: against the test's
  server, a session recorded and played again, the file of mode 0600 on Unix
  and never written over (255, the file as it was); `-N`, `-W` and
  `--persist` refused with no file made; `podssh play` with its timing,
  `--speed` and `--idle-limit`, events of other kinds passed over, and its
  refusals. Planted, each restored: the data cut at a byte boundary (the
  Prove's plant) failed the UTF-8 test; a quote left unescaped failed the
  test of the escapes; a file written over failed the session's test.
- `scripts/interop-recording.sh:1-40`, a new harness of three checks against
  OpenSSH's sshd in the box: `recording.session` (exit 3, Python's
  `json.loads` reads each line, mode 600), `recording.no_overwrite` and
  `recording.play`. The gate runs them at this push.
- At `e58ebcd` the gate's step release failed: the three checks ran `podssh
  ping` (`podssh: unknown flag '-t'`, 64), as `scripts/interop-ping.sh`,
  sourced by the faults harness before them, had put its own helper `p` in
  place of the one of `scripts/interop.sh`. The next commit names that helper
  `ping_via` (`scripts/interop-ping.sh:10-16`), so that each later harness
  gets `podssh ssh`.
- `docs/cli.md:968-983` and `docs/cli.md:6891-6903`, the manual's notes and an
  example, say what the flag and the verb do, and their risks.
- `cargo test -p podssh-ssh`: 151 passed; `cargo test -p podssh-cli`:
  574 passed, 0 failed, 31 ignored; clippy; rustfmt.

# T-034: `podssh agent`: an SSH agent inside podssh, with no separate binary

**Source:** the operator's ruling of 2026-10-08 on Q5: the agent and the
credential helper are parts of podssh (`docs/decisions.md`). The key stores
that the reports in GitHub #21, #22 and #24 ask for (read in the reports).
Read and measured here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

On a host with no `ssh-agent`, a user with an encrypted key types its
passphrase at each run, and a script must answer it through `SSH_ASKPASS`
each time. The hosts that podssh is for often have no OpenSSH program that
runs: with no user database entry, OpenSSH's programs stop at once
(`docs/target-environment.md:37-48`). podssh has no agent of its own.

## Premise

- Read: podssh uses an agent that `SSH_AUTH_SOCK` names, today. On Unix it
  connects to that socket, or to `IdentityAgent PATH`; on Windows it tries
  the named pipe of `SSH_AUTH_SOCK`, then the pipe of the OpenSSH agent, then
  Pageant (`crates/podssh-ssh/src/keys.rs:378-418`, `connect_agent`). It offers the agent's
  keys first (`crates/podssh-ssh/src/keys.rs:242-321`), and skips the agent's
  certificates (`crates/podssh-ssh/src/keys.rs:250-253`).
- Read: russh 0.64.1, which the binary links, has an agent server
  (`russh::keys::agent::server::serve`): identities, signatures, add and
  remove, lock, and the lifetime and confirm constraints. It has no handler
  for the extension message (27).
- Read: an agent listens. The operator's ruling on Q1 (2026-10-08) allows a
  local listener when the user asks for it and a probe at run time allows
  the bind; AF_UNIX by default. Sandbox A allowed a bind for AF_UNIX (T-001);
  the Podman box refuses each `bind` (`scripts/box/seccomp.json:11-18`).
- Measured, offline: `podssh agent` gives `unknown subcommand 'agent'`, exit
  64.

## Approach

1. A verb `podssh agent` in the same binary. It probes, then listens on an
   AF_UNIX socket of mode 0600, in a directory of mode 0700 that it makes,
   with the owner checks of the token cache
   (`crates/podssh-relay/src/cache.rs:1-13`). On Windows: a named pipe that
   only the user can open. It prints the line
   `SSH_AUTH_SOCK=PATH; export SSH_AUTH_SOCK;` on stdout, as `ssh-agent -s`
   does.
2. Serve the agent protocol with russh's server, so that OpenSSH's `ssh` and
   `ssh-add` and podssh's own client (unchanged) use it.
3. `podssh agent add FILE`, as `ssh-add FILE`: ask the passphrase once (the
   terminal, `SSH_ASKPASS`, or T-228), and send the decrypted key;
   `-t SECONDS` gives a lifetime. Also `list`, `remove` and `lock`. Keys stay
   in memory only, zeroized at removal and at exit.
4. On Linux, check the peer of each connection (`SO_PEERCRED`): refuse
   another uid.
5. Remove the socket and its directory at exit (SIGTERM, SIGINT, SIGHUP).
6. When the probe fails, refuse with the reason and the other ways: key
   files with `-i`, and the helper of T-228.
7. In the same commit: the verb in `VERBS`
   (`crates/podssh-cli/src/flags.rs:415-495`), in
   `crates/podssh-cli/src/positionals.rs` and in `DISPATCHED`
   (`crates/podssh-cli/tests/flag_table.rs:110-153`); `docs/cli.md`;
   "Nothing listens" in `SECURITY.md:303-338`; `docs/STATUS.md`.

## Decision

Recommendation: the agent stays in the foreground, and the user starts it
with `&`. podssh refuses to go to the background (`-f`,
`crates/podssh-cli/src/flags.rs:282-283`), and one life cycle is easier to
test. The alternative, the fork of `ssh-agent`, lost: it works on Unix only,
and it hides a failure that comes after the fork.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli -- agent_socket
sh scripts/dev.sh check
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

The unit test checks the socket: mode 0600 in a directory of mode 0700,
removed at exit. In the gate, `scripts/interop.sh` starts `podssh agent`
with `&`, adds `$W/id_enc` with its passphrase from `SSH_ASKPASS`, then
OpenSSH's `ssh-add -l` lists the key, and `podssh ssh -o BatchMode=yes`
logs in with no `-i`. After a kill, the socket is gone. In the box, where
each bind is refused, `podssh agent` refuses with the probe's reason.
Planted defect: make the socket with the default umask, and the mode test
fails.

## Done

2026-10-11. `podssh agent` is a verb of the same binary
(`crates/podssh-cli/src/agent/`):

- With no subcommand it serves russh's agent server, in the foreground, on
  `agent.sock` in a new directory of mode 0700 in `XDG_RUNTIME_DIR` or the
  temporary directory (`--socket PATH` names another; on Windows the named
  pipe `\\.\pipe\podssh-agent-USER-PID`). It binds through `podssh pipe`'s
  listener: `PODSSH_LISTEN=no` refuses it with 78, the socket is made under
  umask 0177 (mode 0600), a peer of another uid is closed (`SO_PEERCRED`,
  as `tokio`'s `peer_cred` reads it), and on Windows a client must run as
  this user. It prints `SSH_AUTH_SOCK=PATH; export SSH_AUTH_SOCK;` and
  `echo Agent pid N;`, and removes the socket and its directory at SIGINT,
  SIGTERM and SIGHUP (129, 130, 143). A refused bind names the reason and
  the ways with no agent.
- `add FILE...` (`-t`, `--lifetime SECONDS`), `list` (1 with no key, as
  `ssh-add -l`), `remove FILE...` or `remove --all`, `lock` (the password
  asked twice) and `unlock` talk to the agent of `SSH_AUTH_SOCK`, podssh's
  or OpenSSH's; a passphrase is asked on the terminal or through
  `SSH_ASKPASS`.
- A key added for a confirmation of each use is never used: nobody can
  confirm one. russh's agent keeps no comment (its client sends none, its
  server drops one), so `list` shows the size, the fingerprint and the
  type. russh 0.64.1's client sends its request to remove all keys with no
  length, which no agent understands; `remove --all` removes each key in
  turn.
- `pub use russh;` in `podssh-ssh` names the one russh that the binary
  links; `futures-util`, which russh pulls in, gives the stream of clients.
  The verb is in `VERBS`, the positionals, `DISPATCHED`, the manual's notes,
  `docs/cli.md` and "Nothing listens" of `SECURITY.md`; the listener scan
  of `scripts/check-repo.py` allows its bind.

Prove, native, Windows: `cargo test -p podssh-cli -- agent_socket` (the
named pipe of this user and process) and the usage test, 2 passed;
`cargo test -p podssh-cli --test agent_cli`, 3 passed: the agent on its
named pipe, `list` 1 when empty, `add`, `list` with the key's fingerprint,
`podssh ssh` in with the agent's key and no `-i` to a server that needs a
key, out with 255 after `remove --all`, and 78 with `PODSSH_LISTEN=no`.

In the build image (`sh scripts/dev.sh run`, a debug build), 2026-10-11:
the test of Unix (mode 0600 in a directory of mode 0700, both gone at the
end) passed, and with the default umask planted (the Prove's plant) it
failed, 0755 where 0600 was due; `scripts/interop.sh` 249 passed, 0
failed, with `scripts/interop-agent.sh`: OpenSSH's `ssh-add -l` lists the
key that `podssh agent add` took with its passphrase from `SSH_ASKPASS`,
`podssh ssh -o BatchMode=yes` logs in through it with no `-i`, and after a
kill the socket and its directory are gone.

Waits for T-251: the box (`scripts/test_in_box.sh`), where each bind is
refused and `podssh agent` must refuse with the probe's reason.

CI at `f7d5640` failed in each Linux step of the gate: `tests/agent_cli.rs`
ended the agent through its guard, whose kill is SIGKILL, so the agent
could not remove its socket, and the test's check of the socket failed and
`/tmp/podssh-agent-PID` stayed (the check of T-272). The test now sends
SIGTERM, as a user does, waits for exit 143, checks that the socket and
its directory are gone, and gives the agent `TMPDIR` in its scratch
directory, so a failure leaves nothing outside it. In the build image,
2026-10-11: 3 passed, and nothing was left in `/tmp`.

2026-10-30, later: on macOS (T-218's trial, run 41074530703, both Macs) the
agent of two tests ended before its first line: its socket's path, under a
`TMPDIR` that is long on macOS (`/var/folders/...`) and longer with a test's
scratch directory, passed the bytes of `sun_path`, and the bind failed. The
agent's directory now goes under `/tmp` when its socket's path would not fit
in `sun_path` with its NUL, by the size of libc's `sockaddr_un` (104 bytes
on macOS and the BSDs, 108 on Linux). A first repair took `doctor`'s bound
of 100 bytes, and the next run on the arm64 Mac moved a path of 100 to 103
bytes, which fits, out of the test's directory. Linux: `agent::serve` 2
passed (a path that fits by a byte stays, one byte more goes under `/tmp`),
`agent_cli` 6, `agent_sk` 1; planted, a limit that never falls back, one
that forgets the NUL, and the bound of 100: the new test failed each time.

# T-227: `--direct` has no limit on a stuck write, but the relay leg fails after 60 s (GitHub #36)

**Source:** GitHub #36 (2026-10-08): read by the reporter and marked
plausible; the hang was not observed. Each link read again here on
`3ee70dc`.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On the relay road, a write that makes no progress for 60 s ends the session.
On the direct road (`--direct`), nothing limits a write. If the peer stops
reading below SSH (a TCP zero window that never opens, or a path that drops
each packet after the connection is up), `podssh ssh --direct` can wait for
ever. `docs/design.md`, line 202 at `cafcdb4`, says "A stuck write | Fails
after 60 s" and names no road.

## Premise

Read:

- `client_config` sets `inactivity_timeout: None`
  (`crates/podssh-ssh/src/run_config.rs:73`). russh 0.64.1 races each write against
  that timer in `flush_or_timeout`; with `None`, the timer never fires, so
  only the write can end the wait.
- The relay leg limits each write: `WRITE_TIMEOUT` is 60 s
  (`crates/podssh-ws/src/client.rs:49-50`, given to the session at
  `PodUtils/podssh:crates/podssh-ws/src/client.rs:204`), and `write` applies it
  (`PodUtils/podssh:crates/podssh-ws/src/session.rs:420-427`). Then the copy task stops
  (`crates/podssh-ssh/src/relay_stream.rs:226-242`), the next ping meets the
  same limit and ends the read task (`PodUtils/podssh:crates/podssh-ws/src/session.rs:329-332`,
  `crates/podssh-ssh/src/relay_stream.rs:250-261`), and russh's next write
  fails. So the relay road ends a stuck write in about 60 to 130 s.
- The direct road gives russh the TCP stream with only `nodelay` set
  (`crates/podssh-cli/src/ssh/transport.rs`, lines 99-101 at `cafcdb4`,
  `PodUtils/podssh:crates/podssh-ws/src/dial.rs:241-243`).
- russh takes SSH window credit before it writes, so a remote program that
  stops reading makes the session idle, not stuck (GitHub #36). Only a stall
  below SSH causes the hang.
- The stand-in relay's `stall:` mode reads the client's frames and drops them
  (`scripts/fake-relay.py:351-355`), so no fault tests a stuck write today.
  GitHub #36 cites it as scripts/box/fake-relay.py, which does not exist.
- The reporter measured a zero-window stall outside podssh: after 2.0 MiB,
  the write stayed blocked (read in the issue, not verified here).

## Approach

1. Measure first, on an unchanged tree. Add a plain TCP forwarder to the
   fault harness (a new mode of `scripts/fake-proxy.py`, or a new script)
   between podssh and OpenSSH on port 2201. It passes the handshake and the
   session request, then stops reading from podssh, with a small receive
   buffer. Run `timeout 300 podssh ssh --direct ... 'cat >/dev/null'` with
   20 MB on stdin. Exit 255 with a message: correct the document only. Exit
   124 (the time limit): change the code, as below.
2. Preferred change: wrap the direct stream in a writer that fails a write
   that makes no progress for 60 s, with the constant of the relay leg
   (`crates/podssh-ws/src/client.rs:49-50`). Only
   `crates/podssh-cli/src/ssh/transport.rs:314-367` changes, and both roads behave
   the same.
3. The other change: set `inactivity_timeout` at
   `crates/podssh-ssh/src/run_config.rs:73`. russh resets that timer only in a loop
   round that sent no keepalive, podssh's keepalive interval is also 60 s
   (`crates/podssh-ssh/src/options.rs:413`), and the timer also ends a
   session that is only idle. Measure an idle session with
   `ServerAliveInterval=0` before this choice.
4. Keep the forwarder as a fault in `scripts/interop-faults.sh`, with the
   exit code and the time as its check.
5. Name both roads in the row of a stuck write (`docs/design.md:764`), and add the fault to
   `docs/STATUS.md`. This is not the path of GitHub #17 (T-024, T-025): there
   the relay closes the session.

## Decision

Recommendation: the writer with the limit of 60 s. It gives `--direct` the
rule of the relay leg, and it does not change how russh times an idle
session. The alternative, `inactivity_timeout`, is one line, but it
interacts with the keepalives and can end a healthy idle session.

## Prove

```sh
export CARGO_BUILD_JOBS=4
sh scripts/dev.sh check
cargo test -p podssh-cli -- direct_write_limit
```

In the gate, the new fault exits 255 within 90 s, with a message that names
a stuck write; on the unchanged tree it reaches the time limit of 300 s
(exit 124). The unit test drives the wrapper with a writer that never
completes, under tokio's paused clock: the write fails at 60 s. Planted
defect: remove the wrapper, and the fault reaches the time limit.

## Done

2026-10-11. The Decision's writer: `podssh_ws::write_limit::WriteLimit`
wraps the direct TCP stream (`crates/podssh-cli/src/ssh/transport.rs`), and
fails a write, a flush or a shutdown that makes no progress for
`podssh_ws::client::WRITE_TIMEOUT` (60 s), the relay leg's limit. Each byte
that goes resets the count, and each wait counts on its own; reads pass
with no limit. A lost session, `-N` and `-W` now say the cause that russh
gives only to the handler (`handler::take_last_error`), where they said
that the connection was lost. `docs/design.md` names both roads.

Prove, native, Windows: `cargo test -p podssh-cli -- direct_write_limit`,
4 passed under tokio's paused clock: a writer that never completes fails at
60 s, and so does its flush after it; a real socket of the loopback whose
peer reads nothing fails at 60 s; a peer that reads takes 16 MiB; a quiet
peer passes ten minutes. The ignored test, run with `--include-ignored`:
the binary with 20 MB on stdin, through a forwarder that passed 64 KiB and
then read nothing, ended with 255 after 60.1 s and named the stuck write.
Planted: with no writer (the Prove's plant), the binary still waited at the
test's limit of 300 s. The test of the writer that never completes found a
defect first: the timer stayed armed after it fired, and the next wait
failed at once; it is repaired.

Waits for T-251: step 1's measurement and step 4's fault in the gate,
`scripts/stall-forward.py` between podssh and OpenSSH in
`scripts/interop-faults.sh` (255 within 90 s, the stuck write named).
2026-10-11, in the build image (`sh scripts/dev.sh run`, a debug build of the binary): `scripts/interop.sh` 237 passed, 0 failed, in 480 s: the fault ends with 255 in 60 s, and names the
stuck write. The run on an unchanged tree waits for T-251.

2026-11-03, on a cloud container's host: `faults.stuck_write` gave 255 after 240 s on the
keepalives, not the stuck write; the gate's runners pass it within 60 s. A larger file did not
change it, so the cause is not the host's TCP buffers: T-598.

# T-228: A credential helper inside podssh, for passphrases and passwords

**Source:** the operator's ruling of 2026-10-08 on Q5 (`docs/decisions.md`);
the reports in GitHub #21 (yituorou/meatshell: encrypted passwords;
sleepinginsummer/agent-ssh-cli: an encrypted `secrets.json`), GitHub #24
(rssh-org/rssh: secrets at rest; totoshko88/RustConn: key stores and a
script) and GitHub #22 (Petyok/SSHub: KeePassXC). Read in the reports. Read
here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh asks for a key passphrase or a server password at each run, on the
terminal or through `SSH_ASKPASS`. A script must keep an askpass program
that it can run, and a sandbox can refuse to run a file from each directory
that it can write (sandbox A: `/tmp`, `/dev/shm` and `$HOME`, T-001). Other
clients store credentials; podssh stores none.

## Premise

Read, at `4cfbd5f`:
- A prompt goes to `SSH_ASKPASS` or to the terminal; with neither, podssh
  refuses and names the remedy (`crates/podssh-ssh/src/prompt.rs:50-93`).
  The askpass program's answer is zeroized
  (`crates/podssh-ssh/src/prompt.rs:137-156`).
- The prompts for a credential: the passphrase of a key file
  (`crates/podssh-ssh/src/keys.rs`, lines 211-236), the password
  (`crates/podssh-ssh/src/auth.rs`, lines 231-274), and the answers of
  keyboard-interactive (the same file, lines 176-229).
- podssh stores no credential but the relay token cache, readable by the
  owner only (`crates/podssh-relay/src/cache.rs:1-13`).
- russh's agent server has no handler for the extension message (27), so a
  store in `podssh agent` (T-034) needs a handler of podssh's own.

## Approach

1. The store lives in `podssh agent` (T-034), behind an extension message of
   the agent protocol (names such as `store@podssh` and `lookup@podssh`, to
   fix in `docs/cli.md`). Only a connection from the same uid can use it
   (T-034, step 4).
2. `podssh agent add-password [USER@]HOST[:PORT]` reads the password from
   the terminal, `SSH_ASKPASS` or stdin, never from argv. A passphrase is
   stored for a key file that the agent does not hold; `podssh agent add`
   (T-034) holds the decrypted key instead.
3. Before each prompt of the Premise, `podssh ssh` asks the agent that
   `SSH_AUTH_SOCK` names. When it has nothing, the prompt goes on as today.
   A credential that the server refuses is removed, and never tried twice.
4. Keep each credential zeroized in memory, for the agent's life or a `-t`
   lifetime. Never put it in a log, a URL or argv; `-v` names the source
   ("from podssh agent"), never the value.
5. `BatchMode` forbids prompts, not a lookup in the store.
6. `podssh doctor` says whether the store answers and how many entries it
   holds, never which. The host-key question is not a credential: the helper
   never answers it (T-031 pins a key).

## Decision

Recommendation: a credential lives in the memory of `podssh agent`, for its
life, and nowhere on disk. A file is a new target, and its passphrase must
come from a prompt at each start, which is the problem again. The
alternative, a file encrypted with a passphrase, lost for now: it adds a
format, a key derivation and the case of a lost passphrase. It can be a
later step if a credential must outlive a restart of the agent.

Taken, with these calls made in the work (2026-10-11). The store is
`crates/podssh-ssh/src/credential_store.rs`, a layer in front of russh's agent server: it reads
each message of a client, answers the four requests of the store itself, and passes each other
message to russh's server, and its answer back. It reads the answers to a lock and an unlock
(22 and 23), and while the agent is locked the store answers FAILURE. A frame over 256 KiB ends
the connection, as OpenSSH's agent bounds its own. A password's name is `USER@HOST:PORT`, the
host in lower case and an IPv6 address in brackets; a passphrase's is the key file's absolute
path. `add-password` names the user, the host and the port as `podssh ssh` would log in, its
ssh_config read; `add-passphrase` keeps only a passphrase that opens its file, and refuses a
file that needs none, with 65. keyboard-interactive takes a kept password only for a round of
one prompt with no echo whose text holds "password", in any case; a round of other prompts goes
to the terminal as before. The same prompt asked again, or a failure, is a refusal, and the
agent forgets the password. `IdentityAgent none` asks no agent, so no store either. A question
to the store has 5 s, its connection included. An agent that answers FAILURE or
EXTENSION_FAILURE (28), or closes the connection at the question, has no store, and the prompt
goes on.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- credential_store
sh scripts/dev.sh check
```

The unit test stores and looks up a password and a passphrase over a socket
pair, refuses a lookup for another host, and removes a refused password. In
the gate, `scripts/interop.sh` starts `podssh agent`, stores the password of
podtest from stdin, and runs `podssh ssh` to port 2201 with
`-o PubkeyAuthentication=no -o BatchMode=yes` and no `SSH_ASKPASS`: exit 0.
During the run,
`ps -ef` shows the password in no argv, and the output of `-vvv` does not
hold it. Planted defect: log the value at `-vvv`, and that check fails.

## Done

2026-10-11. `podssh agent add-password [USER@]HOST[:PORT]` and `add-passphrase FILE` keep a
server's password and a key file's passphrase in the memory of `podssh agent`, for its life or
`-t SECONDS`. `podssh ssh` asks the agent of `SSH_AUTH_SOCK` before the prompt of a key file's
passphrase, of a password, and of the one password prompt of keyboard-interactive, also under
`BatchMode`, and the agent forgets what a server or a key file refuses. `podssh doctor` has a line
`agent`: none runs, the count that `podssh agent` keeps, or an agent with no store. `docs/cli.md`
gives the extension messages and the exit codes; the manual's EXIT STATUS has 65 and the 69 of
`podssh agent`.
- `cargo test -p podssh-ssh --lib -- credential_store`: 6 passed, on Windows and in the build
  image: a password and a passphrase kept and found under their names, and none for another host,
  port, user or kind; a refused password forgotten; a locked agent silent until the unlock, with
  the agent's own messages passed to its server; an agent with no store, which answers FAILURE or
  28, or closes the connection; a lifetime; a frame over the bound.
- `cargo test -p podssh-cli --test agent_store`: 4 passed, on Windows and in the build image,
  against russh's server on the loopback, which takes only a password or only
  keyboard-interactive. `add-password` took the password on stdin, and `podssh ssh -o
  BatchMode=yes -o PubkeyAuthentication=no`, with no `SSH_ASKPASS`, logged in by each method;
  `-vvv` named the agent as the source of the password, never the value. A refused password was
  forgotten: in two runs the server saw it once. `podssh doctor` said that the agent keeps 1, and
  named no user, host or secret. Planted: the value in a debug line beside the line that names the
  source; the tests of the password and of keyboard-interactive failed.
- The doctor's tests failed in their first run on this host, where no agent runs: russh's stream
  to Pageant opens when no Pageant runs, and closes at the first request, so the line said FAIL.
  podssh now asks for Pageant's window first (`crates/podssh-ssh/src/keys.rs:402-406`), which also
  spares `podssh ssh` that stream, and reads an agent that closes the connection at the store's
  question as one with no store (`crates/podssh-ssh/src/credential_store.rs:368-375`). The
  doctor's tests: 10 passed, on Windows and in the build image.
- `cargo test -p podssh-ssh -p podssh-cli`: 630 passed, 0 failed, 31 ignored, on Windows; clippy
  with all features.
- In the build image, the step `release` (a static build): interop 312 passed, 0 failed, and the
  agent harness 22 of 22, at its floor (`scripts/interop-baseline.txt`, 333 ids). podtest's
  password, from stdin, logged in to OpenSSH's sshd on port 2201 under `BatchMode`, with no
  `SSH_ASKPASS` and no keys; `ps -ef` showed it in no argv during the run, and `-vvv` said "the
  password for podtest@127.0.0.1:2201 from podssh agent", never the value. After `remove --all`,
  the kept passphrase of `id_enc` opened it under `BatchMode`. That run's tree lacked what came
  after it: the Pageant check, the closed connection and 28 as no store, the doctor's test, the
  name of 65, and texts. The plant in the gate waits for T-251.

# T-229: Hardware keys (FIDO2 `sk-` keys) in `podssh keygen`, the client and `podssh agent`

**Source:** the operator's ruling of 2026-10-08 on Q5 (`docs/decisions.md`);
the totoshko88/RustConn report in GitHub #24 (item 6: FIDO2 and PKCS#11;
read in the report). Read and measured here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

A FIDO2 security key keeps the private key in the device, and each login
needs a touch. OpenSSH supports such keys (`sk-ssh-ed25519@openssh.com`,
`sk-ecdsa-sha2-nistp256@openssh.com`). podssh cannot make one, cannot sign
with the key file of one, and has no agent to hold one.

## Premise

- Measured, offline: `podssh keygen -t ed25519-sk -f FILE` gives
  `unknown key type "ed25519-sk": ed25519 (the default), ecdsa or rsa`,
  exit 64, and writes nothing.
- Read: the default key files leave out the types of security keys
  (`crates/podssh-ssh/src/options.rs`, lines 392-399 at `c7c5aa6`). `known_hosts::key_type` names
  them (`crates/podssh-ssh/src/known_hosts.rs:432-433`), and `ssh-key`
  0.7.0-rc.11 has their algorithms.
- Read: podssh offers each key that an agent lists
  (`crates/podssh-ssh/src/keys.rs:242-321`), so an `sk-` key in OpenSSH's
  `ssh-agent`, with its device present, can work today. Not measured.
- Read: `-I` (PKCS#11) is refused by name
  (`crates/podssh-cli/src/flags.rs:286-289`).
- A device needs USB access (`/dev/hidraw*` on Linux) or the WebAuthn API of
  Windows. A sandbox has neither, so each use needs a probe.

## Approach

1. Measure first, on the operator's Windows machine with a real key:
   `ssh-keygen -t ed25519-sk` and `ssh-add` of OpenSSH 10.3p1, then
   `podssh ssh` through that agent. The result tells whether step 2 starts
   with a test or with a change.
2. The client with a key file: sign through the device. On Windows, the
   WebAuthn API of the system through `windows-sys` (no C to compile). On
   Linux, CTAP2 over `/dev/hidraw*` in Rust, after a probe of access. Ask for
   the touch on stderr, and limit the wait to 30 s. With no person, nobody
   touches the key: say so, also under `BatchMode`.
3. `podssh keygen -t ed25519-sk` and `-t ecdsa-sk`, with `-O resident` and
   `-O application=`, write the key handle file of OpenSSH. The `ssh-keygen`
   of OpenSSH must read it (a check in `scripts/interop-keygen.sh`).
4. `podssh agent` (T-034) holds key handles, and signs through the device.
5. Probe each step; with no device, refuse with the reason before anything
   is written. Never assume a device.

## Decision

The calls of the draft of 2026-10-13:

- **The run with a device waits for the operator; the entry closes on its
  native Prove.** Step 1 measures with a real key on the operator's
  machine, and no session has a key. The Prove names the run with a real
  key as a measurement of the operator, apart from its unit test and the
  gate's checks, which need no device; T-181 closed in the same way, its
  serial device waiting for hardware. Where no device is, podssh refuses
  with the reason, so a defect of the device layer cannot pass as a
  success. The alternative, `blocked` with a `## Blocker` on the operator
  until the run, lost: the code and each test that needs no device would
  wait with it. Step 2 starts with the change: the agent's road of step 1
  needs no change of the login (the agent signs), and podssh now says the
  touch for it.
- **Linux: CTAP2 over `/dev/hidraw*` in podssh's own Rust**
  (`crates/podssh-ssh/src/sk/`): the framing of CTAPHID, the part of CBOR
  that CTAP2 uses, and the PIN protocol one, with aws-lc-rs, which the
  binary links already, for its ECDH, AES-256-CBC and HMAC. The probe
  lists the `hidraw` devices, keeps those whose report descriptor has
  FIDO's usage page 0xF1D0 (in sysfs, else by `HIDIOCGRDESC`), and opens
  each; most systems give that access through a udev rule. Lost: libfido2
  (C, with libcbor, libcrypto and libudev to link into a static binary),
  and the crates `ctap-hid-fido2` and `authenticator` (new trees of
  dependencies, with hidapi or udev). A device of U2F only (CTAP1) is
  refused by name: Ed25519 needs CTAP2, and the devices sold since 2018
  speak it. With several devices, `keygen` asks the user to name one, and a
  signature goes to the device that answers a silent request (no touch)
  for the key, as OpenSSH's `sk_select_by_cred` does; a touch to choose a
  device (OpenSSH's `sk_select_by_touch`) lost, as it asks each device for
  a touch.
- **Windows: the WebAuthn API of the system, loaded at run time.**
  windows-sys gives the types of `webauthn.h`, and podssh loads
  `webauthn.dll` with `LoadLibraryExW` (System32 only) and
  `GetProcAddress`. windows-sys's own functions of the library link it at
  load time, so podssh would not start on a Windows without it (Windows 10
  before 1903, Windows Server 2016); the load is the probe. The raw HID of
  a FIDO device lost: since Windows 10 1903 only an administrator opens
  it. The client data that Windows hashes is podssh's data itself, as
  libfido2 gives it to Windows for OpenSSH, so the device signs SHA-256 of
  the data, as PROTOCOL.u2f wants. Windows' own dialog asks for the touch
  and the PIN; its owner is the window in front, else the console's, and a
  session with neither is refused. Windows tests the user's presence each
  time, so a key made with `no-touch-required` asks for a touch there.
- **macOS and each other system: no way to a device, said by the probe.**
  macOS gives a FIDO device through IOKit only, an API of frameworks with
  a run loop of its own, and no macOS host is here to test it. A key that
  an agent holds (OpenSSH's `ssh-agent` with its helper) still signs
  through the agent, and podssh says the touch. IOKit through FFI, with no
  test, lost for now.
- **30 s for each operation of a device, the touch included**
  (`TOUCH_LIMIT`): podssh's own timer and CTAPHID's CANCEL on Linux,
  `dwTimeoutMilliseconds` on Windows. The time does not count against
  `ConnectTimeout`, as an agent's does not (`answer::within_signing`). The
  server is asked first whether it takes the key (russh's query), so a key
  that it refuses asks for no touch. Lost: no limit, as libfido2 waits,
  which can hold a script for ever; and `ConnectTimeout`, which a person
  needs for the touch.
- **`BatchMode` does not stop the touch.** The touch is no question: its
  line goes to stderr, and the wait has its 30 s, also under `BatchMode`;
  when nobody touches the key, podssh says so and goes on to the next key.
  `BatchMode` forbids only the PIN of a key made with `verify-required`.
  OpenSSH does the same. Lost: skip each security key under `BatchMode`,
  which loses a key that a script with a person at it, or a key with
  `no-touch-required`, can use.
- **The probe of a login comes before the key goes to the server.** With
  no device, the key file is skipped, `-v` says why, and so does the
  message of a login that fails. Lost: the probe after the server took the
  key, which needs a signature that cannot verify to go on.
- **`keygen` asks for the passphrase before the touch**, after the probe:
  a run with nobody to ask stops before the device makes a key, which
  stays in the device when it is resident. OpenSSH asks after the touch. A
  refusal exits 1, as `ssh-keygen` and podssh's other failures of `keygen`
  do.
- **`podssh agent` keeps a security key in its front**, beside the store of
  T-228, as russh's agent server cannot sign with one: it takes `ssh-add`'s
  request with the constraint `sk-provider@openssh.com` (whatever it
  names), lists the keys after russh's, signs in the device, and asks for a
  PIN only through `SSH_ASKPASS` with `SSH_ASKPASS_REQUIRE=force`, as the
  agent runs in the background, where a read of the terminal stops it. A
  PIN on the agent's terminal lost.
- **`PODSSH_SK_DEVICE`**: a path of `/dev/hidraw*` (Linux), or `none`,
  which turns security keys off. The client and the agent take no
  `-O device=`, and a test on a host with a device needs a way to have
  none. `-O device=` alone lost.
- **The default identity files take `id_ecdsa_sk` and `id_ed25519_sk`**, in
  OpenSSH's order, so `-G` prints OpenSSH's lines.
- **The tests of the format use bytes that OpenSSH wrote**, published as
  the test vectors of ssh-key 0.7.0-rc.11 (see the Correction). A device in
  software (aws-lc-rs) speaks CTAPHID and CTAP2 in the tests of the flows,
  and ssh-key, which podssh does not use to sign, verifies each signature.
- **`-O challenge=` and `-O write-attestation=` are refused**: podssh keeps
  no attestation of a device.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- sk_signature
sh scripts/dev.sh check
```

The unit test checks the format of an `sk-` signature against bytes captured
once from OpenSSH and a real key. In the gate, with no device,
`podssh keygen -t ed25519-sk` and a login with an `sk-` key file refuse with
the reason, and no file is written. The run with a real key is a measurement
of the operator, recorded in `docs/STATUS.md`. Planted defect: skip the
probe, and the refusal check fails with an error of the device layer.

## Correction

- The Prove's unit test was to check the format "against bytes captured
  once from OpenSSH and a real key". No session has a key, and none
  captured bytes. `sk_signature` checks podssh's signature against bytes
  that OpenSSH wrote, the test vectors of ssh-key 0.7.0-rc.11: an SSH
  signature of `ssh-keygen -Y sign` with the key `id_sk_ed25519_2.pub`
  (counter 9), and an agent's signature with `id_sk_ecdsa_p256_2.pub`
  (counter 236), each of "testing". Their source does not name the device
  that made them, so "a real key" is not shown; the operator's run with a
  device captures one.
- Step 3's check, that OpenSSH's `ssh-keygen` reads a key file of
  `podssh keygen -t ed25519-sk`, needs a device, which the build image has
  not. `scripts/interop-keygen.sh` reads instead a file that podssh's
  writer made (`keygen -c` of a file built as `ssh-keygen` writes one); a
  file of `podssh keygen` with a device waits for the operator's run.
- Step 2 names "`windows-sys` (no C to compile)": windows-sys's functions
  of webauthn.dll link the library at load time, so podssh loads it at run
  time, with windows-sys's types (the Decision).

## Done

2026-10-13.

- `crates/podssh-ssh/src/sk/` (new): the probe and the way to a device
  (`linux.rs`: `/dev/hidraw*`, the report descriptor, `flock`;
  `windows.rs`: webauthn.dll at run time; `other.rs`: the refusal),
  CTAPHID (`hid.rs`), CBOR (`cbor.rs`), the commands of CTAP2 (`ctap.rs`),
  the PIN protocol one (`pin.rs`), the flows over a channel (`flow.rs`),
  the formats of PROTOCOL.u2f and of a device's answers (`format.rs`), the
  keys of `podssh agent` (`agent.rs`) and the signers of a login
  (`signer.rs`). Each refusal of the probe starts "no security key: ".
- `podssh keygen -t ed25519-sk` and `-t ecdsa-sk`
  (`crates/podssh-cli/src/keygen_sk.rs`), with `-O resident`,
  `verify-required`, `no-touch-required`, `application=`, `user=` and
  `device=`; `KeyKind::Sk` in `crates/podssh-ssh/src/keygen.rs`.
- The login: a key file of a security key signs in its device after the
  probe, with the line of the touch and 30 s
  (`crates/podssh-ssh/src/keys.rs`); an agent's key says the touch; the
  signature that stands in for a device that did not sign carries the
  flags and the counter (`crates/podssh-ssh/src/answer.rs`); `-Y sign` with
  a key file of one (`crates/podssh-ssh/src/sshsig.rs`); the default `_sk`
  identity files.
- `podssh agent`: the front keeps, lists, signs with and removes security
  keys (`crates/podssh-ssh/src/credential_store.rs`); `podssh agent add`
  sends one as `ssh-add` does, with `sk-provider@openssh.com`.
- The manual: `PODSSH_SK_DEVICE`, the notes of `keygen`, `ssh` and
  `agent`, the rows of `-t` and `-O`; `docs/cli.md` ("Security keys") and
  README.
- Tests: `cargo test -p podssh-ssh --lib -- sk::` (CBOR, CTAPHID, CTAP2,
  the PIN protocol, the flows against a device in software, the formats,
  the agent's keys, the probe of Linux), with the three `sk_signature`
  tests: 25 passed on Windows 11, 35 on Linux in the build image (the
  probe of Linux among them). `cargo test -p podssh-cli --test keygen_sk
  --test agent_sk --test ssh_config --test ssh_args`: passed;
  podssh-ssh and podssh-cli together, 1031 passed, 0 failed.
- The merge found three defects of the draft. Clippy refused seven lines
  (keys passed by reference to `agreement::agree`, a `drop` of a value with
  no `Drop`, a loop on a condition that the loop does not change). The
  manual's scan of the variables reads each file up to its first item of
  the tests, and `sk/mod.rs` declared its device in software first, so
  `PODSSH_SK_DEVICE` read as unread: that module is last now. And the fake
  device of `flow_tests.rs` checked the PIN's hash and its proof with
  `pin::pin_hash` and `pin::auth`, the code under test, so the plant of the
  PIN's whole hash passed: the fake makes both by CTAP2 now, and
  `the_cipher_is_aes_256_cbc_with_an_iv_of_zeros` checks the cipher of the
  PIN protocol against NIST SP 800-38A's vector.
- Planted, each restored: the counter little-endian in
  `format::signature_blob` failed the two tests of OpenSSH's bytes and
  two more; the PIN's whole hash in `pin::pin_hash` failed
  `a_pin_goes_through_the_pin_protocol`; the whole HMAC in `pin::auth`
  failed it and `a_pin_is_checked_and_proved`; no CANCEL in
  `hid::Channel::cbor` failed `no_answer_cancels_and_says_why` and
  `nobody_touches_the_device`.
- In the build image (the steps `lint` and `release`, 2026-10-13): green,
  clippy 1.99 clean; interop 526 passed, 0 failed; `keygen` 92 of 92 with
  the 5 checks `keygen.sk.*` (with no device, the probe's reason and no
  file; OpenSSH's `ssh-keygen -y` of podssh's rewrite of a key file; a
  login that says the reason), and `agent` 30 of 30 with the 4 checks
  `agent.sk.*` (OpenSSH's `ssh-add` gives `podssh agent` a key of a
  security key, `ssh-add -l` lists it, a login through it with no device
  gives 255, `ssh-add -d` takes it back). The Prove's plant, the probe of
  Linux skipped so that the device layer meets `/dev/hidraw0` unchecked,
  in the image: `keygen.sk.nothing_written` and `keygen.sk.login_no_device`
  failed, each with the device layer's error in place of the probe's
  reason; `keygen.sk.no_device`, which reads the exit code alone, passed.
- Waits for the operator: the run with a real key on Linux and on Windows
  (step 1): `podssh keygen -t ed25519-sk` and `-t ecdsa-sk` (also with
  `-O resident` and `-O verify-required`), OpenSSH's `ssh-keygen -y` of the
  file, a login with `podssh ssh -i` to sshd, `podssh agent add` and a
  login through it, and a capture of a signature for `sk_signature`;
  recorded in `docs/STATUS.md`. Until then the code that speaks to a
  device is tested against a device in software only.

# T-236: Authentication has no time limit, but the comment of `connect_timeout` says that it has

**Source:** the writer of `TODO/copy.md` (2026-10-08). Read again here on
`3ee70dc`, and in russh 0.64.1 in the local cargo registry.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`ConnectTimeout` (60 s by default) limits the SSH handshake only. During the
authentication, podssh waits for each answer of the server with no limit. A
server that stalls after the key exchange holds `podssh ssh --direct` for
ever, and a run through the relay until the relay's idle cut (180 s). The
comment of the field says that the limit covers the authentication too.

## Premise

Read, at `9fefff2`:

- The comment says "Bound on the SSH handshake and authentication"
  (`crates/podssh-ssh/src/options.rs` lines 202-203 at `8d668b7`). The manual says "the
  SSH handshake" only (`crates/podssh-cli/src/ssh/keywords.rs` line 28 at `8d668b7`,
  `crates/podssh-cli/src/flags.rs` lines 167-168 at `8d668b7`).
- `connect` limits `connect_stream` only
  (`crates/podssh-ssh/src/run.rs` lines 137-159 at `8d668b7`); `auth::authenticate` runs
  with no limit (line 160 at `8d668b7` there).
- In russh 0.64.1, an authentication request waits for its reply with no
  limit (`wait_recv_reply`), and keepalives start only after the
  authentication succeeds. So nothing ends the wait on the direct road.
- On the relay road, nothing moves while podssh waits, so the relay closes
  the session after 180 s with no payload (`docs/relay.md:698`). The relay's
  own keepalive frames keep the ping watcher content meanwhile.
- A prompt has its own limit when nobody watches the terminal (60 s, T-005;
  `docs/cli.md:9208-9213`). A person who types slowly must not meet a limit
  of the server.

Not measured: it needs a server that stalls.

## Approach

1. Measure first, with the forwarder of T-227 in the fault harness, set to
   pass the key exchange, then to hold the server's replies. Run
   `timeout 300 podssh ssh --direct ... true`: the reading predicts the time
   limit (exit 124).
2. Limit each wait for an answer of the server with `ConnectTimeout`, at
   `9fefff2`: the `none` request (`crates/podssh-ssh/src/auth.rs` lines
   64-68), a key (`crates/podssh-ssh/src/keys.rs` lines 73-76 at `8d668b7`), an agent key
   (line 148 at `8d668b7` there), keyboard-interactive (`crates/podssh-ssh/src/auth.rs`
   lines 162-165 and 194 at `8d668b7`) and the password (lines 214-218 at `8d668b7` there).
3. Do not count a local prompt: each prompt runs before its request
   (`crates/podssh-ssh/src/auth.rs:306-311`). Pitfall: an agent that asks its
   user to confirm a signature (`ssh-add -c`) runs inside the agent request.
4. On expiry, end with 255, and name the step, as "HOST did not answer the
   publickey request within 60 s".
5. Make the comment and the manual (`crates/podssh-cli/src/ssh/keywords.rs:41-42`,
   `crates/podssh-cli/src/flags.rs:180-181`) say the same: the handshake, and
   each answer during the authentication.
   `docs/cli.md:9243-9245` asks for a limit on the whole operation.

## Decision

Recommendation: a limit on each answer of the server, not one limit on the
whole authentication. A person at a prompt can take minutes, and one total
limit would cut a slow typist off. The alternative, russh's
`inactivity_timeout`, lost: it also acts after the login, and it interacts
with the keepalives (T-227).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- auth_answer_limit
sh scripts/dev.sh check
```

The unit test runs a russh server in the process (`russh::server` is built
for each target that podssh has), which completes the key exchange and never
answers a request to log in. With a limit of 2 s, under tokio's paused clock,
podssh ends with the new message. In the gate, the fault of step 1 exits 255
within 90 s. Planted defect: remove the limit around the publickey request,
and the unit test reaches its own time limit.

## Done

2026-10-08, in the commit "Each answer of the server while logging in has a
time limit".

- `crates/podssh-ssh/src/answer.rs` (new): `within` limits one wait for the
  server with `ConnectTimeout`, and names the request: "HOST did not answer
  the first request to log in within 60 s". `within_signing` does the same
  for an agent key, but leaves out the time that the agent spends signing
  (`Timed` wraps the agent and records it), and never ends a wait while the
  agent signs.
- The limit is on the `none` request, each key, each agent key, the
  keyboard-interactive request and its answers, and the password. Each
  prompt runs before its request, so a person who types slowly never meets
  it. The comment of `connect_timeout`, the manual (`-o ConnectTimeout` and
  `--ConnectTimeout`) and `docs/cli.md` say the same.
- Step 1 was measured in the gate rather than first: `scripts/fake-stall.py`
  (new) forwards to OpenSSH and drops the server's bytes after its
  NEWKEYS, so the client waits for the answer to its first request to log
  in. T-227 has no forwarder yet.
- Prove: `cargo test -p podssh-ssh -- auth_answer_limit`: 3 passed. A russh
  server in the process stops answering the first request, then (in the
  second test) the publickey request: each ends with the message, at 2 s.
  The third shows that 3 s in the agent do not count against 2 s, and its
  control ends at the limit. `sh scripts/dev.sh check`: green; interop 102 of
  102; the new fault exits 255 after 10 s with `-o ConnectTimeout=10`.
- Plant: no limit around the publickey request; the unit test reached its
  own limit ("nothing ended the wait within 30 s"). The gate's binary of
  `02e4e1f`, before this entry, in the container: the new fault check
  failed, "exit 143 after 90s" (`timeout 90` ended it).

# T-237: The client accepts each channel that the server opens; OpenSSH refuses a channel that it did not ask for

**Source:** found while writing T-035, T-036 and T-037 (2026-10-08). Read
here on `3ee70dc`, and in russh 0.64.1 in the local cargo registry.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A server can open channels toward the client: `forwarded-tcpip` (for `-R`),
`auth-agent@openssh.com` (for `-A`), `x11`, `session`, `direct-tcpip`, and
the two streamlocal kinds. podssh asks for none of them, but it accepts each
one. OpenSSH refuses a channel that it did not ask for, and warns about an
agent or X11 channel. A server can thus make podssh read and discard data
with no end.

## Premise

Read:

- podssh's handler implements `check_server_key`, `auth_banner` and (since
  T-024) `disconnected`, and no callback for a channel
  (`crates/podssh-ssh/src/handler.rs` lines 44-88 at `8d668b7`).
- In russh 0.64.1, the default callbacks for the seven kinds above accept
  the channel. A channel of an unknown kind is refused
  (`should_accept_unknown_server_channel` returns false by default).
- russh reopens the window of a channel when data arrives
  (`adjust_window_size`, on each `CHANNEL_DATA`), whether or not the program
  reads it. Then it queues the data and ignores a failed send. The default
  callback drops its `Channel`, so such data is read and thrown away, and the
  window never closes. Each byte crosses the relay and counts toward its
  64 MiB (`docs/relay.md:700`).
- A channel that podssh keeps and does not read is worse: its queue fills
  (`channel_buffer_size`), and then the whole session stops reading.
- Nothing connects such a channel to a local service today, so no data
  leaks.

Not measured: OpenSSH's server opens no such channel unasked, so the
measurement needs a test server.

## Approach

1. In `crates/podssh-ssh/src/handler.rs`, implement the seven callbacks:
   reject with `AdministrativelyProhibited` (to drop the `reply` does it),
   and drop the channel.
2. For `auth-agent@openssh.com` and `x11`, log a warning at INFO, as OpenSSH
   does: the server tried agent (or X11) forwarding that podssh did not ask
   for.
3. Keep one place that knows what podssh asked for; nothing today. T-035,
   T-036 and T-037 each turn on one kind, only for their own requests.
4. The rule for those entries: read an accepted channel at once, or close
   it; never keep one unread.
5. Add the rule to `SECURITY.md` (section "Design rules").

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh -- unrequested_channels
```

The test runs a russh server in the process over a pipe. After the login,
the server opens each of the seven kinds (russh's server `Handle` has a call
for each): each open fails with `AdministrativelyProhibited`, and an exec on
a session channel still returns its exit status. For the agent and X11
kinds, the log has the warning. Planted defect: remove the callback for
`forwarded-tcpip`, and its open succeeds, so the test fails.

## Done

2026-10-08, in the commit "A channel that podssh did not ask for is
refused".

- `crates/podssh-ssh/src/handler.rs`: the seven callbacks for a channel
  that the server opens (`forwarded-tcpip`, `forwarded-streamlocal`, the
  agent, `session`, `direct-tcpip`, `direct-streamlocal`, X11) go to one
  method, `unasked`, the one place that decides. It refuses with
  "administratively prohibited", and warns at INFO for an agent or X11
  channel, as OpenSSH does. Its comment gives the rule for T-035, T-036 and
  T-037: accept only the kind asked for, and read an accepted channel at
  once or close it.
- `SECURITY.md` (section "Design rules") has the rule.
- Prove: `cargo test -p podssh-ssh -- unrequested_channels` passed. A russh
  server in the process, after the login, opens each of the seven kinds
  through its `Handle`: each open fails with `AdministrativelyProhibited`,
  an exec on a session channel that podssh opens still returns exit status
  0, and the log has both warnings.
- Plant: the callback for `forwarded-tcpip` removed. The test failed:
  "forwarded-tcpip: the client accepted a channel that it did not ask for".

# T-238: `%` tokens differ from OpenSSH: some stay literal, `%u` gives the remote user, and an unknown token is kept

**Source:** the writer of `TODO/config.md` (2026-10-08; T-043 names it).
Measured here on `3ee70dc`, and against OpenSSH 10.3p1 with `ssh -G`, which
does not connect.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

OpenSSH expands `%` tokens in `IdentityFile`, `UserKnownHostsFile`,
`IdentityAgent` and other paths. podssh expands only `%d`, `%h`, `%r`, `%u`
and `%%`, and keeps each other token as text. So `-o IdentityFile=~/.ssh/id_%p`
names another file in podssh than in OpenSSH, with no message. `%u` is
worse: podssh gives the remote user, and OpenSSH the local user.

## Premise

Measured, offline, with `MSYS_NO_PATHCONV=1` and `PODSSH_OFFLINE=1`. podssh
expands the `-E` path before it connects, so the name of the log file shows
the result:

- `podssh ssh -E DIR/p%p-u%u-r%r-h%h-n%n-L%L-l%l-i%i-C%C-pct%%.log -l remoteuser -p 2222 example.invalid true`
  made the file `p%p-uremoteuser-rremoteuser-hexample.invalid-n%n-L%L-l%l-i%i-C%C-pct%.log`.
- OpenSSH, `ssh -F /dev/null -G -l remoteuser -p 2222 example.invalid` with
  `-o ControlPath=/x/p%p-u%u-r%r-h%h-n%n-L%L-l%l-i%i-pct%%`, exit 0, prints
  `/x/p2222-uLOCALUSER-rremoteuser-hexample.invalid-nexample.invalid-LLOCALHOST-lLOCALHOST-iUID-pct%`.
  `UserKnownHostsFile` is expanded the same way. `LOCALUSER`, `LOCALHOST` and
  `UID` stand for the local user, host name and user id. `%C` gives 40 hexadecimal digits, `%k` the
  `HostKeyAlias`, and `%j` is empty with no `ProxyJump`.
- OpenSSH refuses an unknown token: `-o ControlPath=/x/%Q` gives
  `unknown key %Q`, exit 255. podssh accepts `-o IdentityFile=/x/%Q`.
- OpenSSH opens `-E FILE` with the name as typed (`-E DIR/ossh-p%p-h%h.log`
  made `ossh-p%p-h%h.log`); podssh expands it.

Read, at `5c7a1ad`: `expand_path` knows `%d`, `%h`, `%r`, `%u` and `%%`,
maps `%u` to the remote user, and keeps other tokens as typed
(`crates/podssh-cli/src/ssh/resolve.rs` lines 328-355). It serves the key
files, the `known_hosts` files, `IdentityAgent` and `-E` (lines 118-130,
200-204 and 223 there).

## Approach

1. Expand the tokens of ssh_config(5) for these paths: `%%`, `%C`, `%d`,
   `%h`, `%i`, `%j`, `%k`, `%L`, `%l`, `%n`, `%p`, `%r` and `%u`. `%u` is the
   local user, `%r` the remote user, `%n` the destination as typed, `%k` the
   `HostKeyAlias` or the host.
2. Take the local user from `USER`, `LOGNAME` or `USERNAME`, as `Env` does
   (`crates/podssh-cli/src/ssh/resolve_env.rs:185-191`), and the host name from the
   system; never `getpwuid` (`crates/podssh-cli/src/ssh/tokens.rs:232-244`).
3. Compute `%C` as OpenSSH does, and check it against `ssh -G` (step 6).
4. Refuse an unknown token with exit 64, before anything connects, and name
   it.
5. Do not expand `-E`, as OpenSSH does not.
6. T-043 uses the same function for `ssh_config`. Name the tokens in the
   manual's notes and in `docs/cli.md:67-1109`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_args -- percent_tokens
sh scripts/dev.sh check
```

The test expands each token for a fixed user, host and port, and refuses
`%Q` with exit 64. In the gate, `scripts/interop.sh` compares podssh's
expansion of `%C`, `%L`, `%l`, `%i` and `%u` with the `ControlPath` that
`ssh -G` prints in the same container; add `openssh-client` to the packages
(`scripts/interop.sh:24-25`) when T-026 has not. Planted defect: map `%u` to
the remote user again, and both checks fail.

## Done

2026-10-08, in the commit "The % tokens are OpenSSH's".

- `crates/podssh-cli/src/ssh/tokens.rs` (new) expands the 13 tokens with
  the values of OpenSSH 10.3p1, read in its source (`sshconnect.h`,
  `DEFAULT_CLIENT_PERCENT_EXPAND_ARGS`; `ssh.c`; `ssh_connection_hash` in
  `readconf.c`): `%u` is the local user, `%r` the remote one, `%h` the host
  lowercased unless it is an address, `%n` the host as typed, `%k` the
  alias (lowercased) or `%n`, `%j` the host of the last jump hop, `%L` the
  first label of the local host name, `%C` the SHA-1 of `%l%h%p%r%j`. The
  local host name and user id come from the system (`gethostname`,
  `getuid`; `COMPUTERNAME` on Windows, which has no user id), never from
  the user database. An unknown token, a `%` at the end, or a token whose
  value is unknown is refused with exit 64, before anything connects.
- `-i`, `IdentityFile`, `UserKnownHostsFile`, `GlobalKnownHostsFile` and
  `IdentityAgent` use it. `-E FILE` is opened as typed, as OpenSSH opens
  it. `keygen` takes the host name from the same function.
- Prove: `cargo test -p podssh-cli --test ssh_args -- percent_tokens`
  passed: each token for a fixed user, host and port (`%C` computed apart,
  with Python's hashlib), `%Q` refused with exit 64, `%u` with no local user
  refused, `-E` as typed. `sh scripts/dev.sh check`: interop 103 of 103; the
  new check "% tokens: podssh expands %C %L %l %i %u %r %h %p %n %j %k as
  ssh -G does" passed (the container's package `openssh-client-default` is
  `ssh`). In that run, the record step failed only because the citations of
  this change were not yet moved (`keygen.rs` got shorter); after the remap,
  `cargo todo check` agrees.
- Plant: `%u` as the remote user again; the unit test failed (`...-remoteuser`
  for `...-envuser`). The gate's binary of `8d668b7`, before this entry:
  the new check failed, "podssh wrote .../%C-%L-%l-%i-podtest-podtest-
  127.0.0.1-%p-%n-%j-%k; ssh -G gives .../185b8d38...-0-root-podtest-...".

# T-257: An RSA user key signs through the `rsa` crate, which is open to a timing attack

**Source:** the first run of `.github/workflows/deny.yml` on 2026-10-09
(T-216): advisory RUSTSEC-2023-0071 for `rsa` 0.9.10 and 0.10.0-rc.18.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The private-key operations of the `rsa` crate are not constant-time (the
Marvin attack), and no fixed version exists. `podssh ssh` signs with an RSA
user key through russh and ssh-key, which use that crate, so each login with
such a key shows a server the timing of one signature. `podssh keygen -t rsa`
makes its keys with the same crate.

## Premise

Read: `rsa` 0.10.0-rc.18 comes into `podssh-ssh` through russh 0.64.1 and
ssh-key 0.7.0-rc.11 (`cargo tree -i rsa@0.10.0-rc.18`); `podssh keygen` makes
an RSA key with `RsaKeypair::random` (`crates/podssh-ssh/src/keygen.rs`, line 67 at `ff75425`),
and its default is Ed25519 (`crates/podssh-ssh/src/keygen.rs:36`). `rsa`
0.9.10 comes into `podssh-ws`, which only verifies signatures with public keys
(`PodUtils/podssh:crates/podssh-ws/src/crypto/rsa_sig.rs:10-12`): the attack needs the private
key. The binary already links aws-lc-rs, whose RSA is constant-time, for the
ciphers of russh (`docs/decisions.md`, the SSH client).

## Approach

1. Sign with an RSA user key through aws-lc-rs: russh can authenticate with a
   signer of the caller's (the path that an agent takes), so the key is read
   once into an aws-lc-rs key pair, and only the signature leaves it.
2. Make RSA keys in `podssh keygen` with aws-lc-rs too, and write them in
   OpenSSH's format as now.
3. Test against OpenSSH: a login with an RSA key to the gate's sshd, and
   `ssh-keygen -Y verify` on a signature; a plant that signs with the old path
   is found by a source sweep that names `rsa::` outside verification.
4. Keep the ignore of RUSTSEC-2023-0071 in `deny.toml` while `rsa` stays in
   the graph for verification, with its reason changed to say that no
   private-key operation uses it; remove the gap from `SECURITY.md`.

## Decision

Taken, with these calls made in the work (2026-10-11). A key file's RSA key is read into an
aws-lc-rs key pair (`crates/podssh-ssh/src/rsa_key.rs`): its PKCS#1 form is built from the OpenSSH
key, whose mpints are the contents of DER integers, with d mod (p - 1) and d mod (q - 1) computed
in constant time by crypto-bigint, and aws-lc-rs checks the key as it parses it. It signs each
login on the path that an agent takes, and puts the signature after the data as an agent does.
aws-lc-rs signs no SHA-1 and takes keys of 2048 to 8192 bits, so a key file is offered to no
server that lists only `ssh-rsa`, and at no other size; each refusal comes before the request, as
russh waits for the signature of a key that the server took and drops each other message.
`podssh keygen -t rsa` makes 2048, 3072, 4096 or 8192 bits, the sizes that aws-lc-rs makes, and
reads its PKCS#8 back into ssh-key's types. The one way to russh's own signing is `russh_key`,
which hands it a key that is not RSA. Beyond the Approach: russh's agent server signs a key that
it holds through `rsa`, and with SHA-1, so the front of `podssh agent` answers FAILURE to a
request to add an RSA key, and `podssh agent add` names the reason. The `ssh-keygen -Y verify` of
step 3 needs a signature in SSHSIG form, which podssh does not make (T-020): russh's server in the
tests, and OpenSSH's sshd in the gate, verify the signatures of the logins instead. The sweep
cannot see a `russh_key` that lets an RSA key through; the login with a key of 1024 bits, which
aws-lc-rs refuses and the `rsa` crate would sign, finds that plant.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --no-fail-fast
sh scripts/dev.sh check     # the interop logins, an RSA key among them
```

Both pass, and no private-key operation of the `rsa` crate is left in the
source. Planted defect: sign with `RsaKeypair` again; the sweep must fail.

## Done

2026-10-11. An RSA user key signs through aws-lc-rs, `podssh keygen -t rsa` makes its key there,
and `podssh agent` keeps no RSA key; `deny.toml` gives the new reason for RUSTSEC-2023-0071, and
`SECURITY.md` has the rule in place of the gap.
- `cargo test -p podssh-ssh --lib -- rsa_key credential_store keygen`: 18 passed, on Windows. A
  key that aws-lc-rs made, through OpenSSH's format and back, signs with SHA-512 and SHA-256, and
  aws-lc-rs's verifier takes each signature; its CRT exponents are those that aws-lc-rs wrote; a
  key whose d does not match its primes is refused; SHA-1 is never signed; a key of 1024 bits, and
  each size that aws-lc-rs does not make, is refused. Against russh's server in the process, which
  checks that a signature has the algorithm of its request and verifies it, the key logged in with
  SHA-512 and with SHA-256, and was offered to no server that lists only `ssh-rsa`, nor at 1024
  bits, the reason in the log. The agent's front answered FAILURE to three requests to add an RSA
  key, and russh's server saw only the Ed25519 key.
- `cargo test -p podssh-ssh --test no_rsa_private_op`: 2 passed: no private-key operation of `rsa`
  in the source, and each of eight planted lines found.
- Planted: russh's own signing for each key in `keys.rs`, as before T-257: the sweep named
  `keys.rs:86`, and the login at 1024 bits failed. A `russh_key` that lets an RSA key through: the
  login at 1024 bits failed.
- `cargo test -p podssh-ssh -p podssh-cli`: 640 passed, 0 failed, 31 ignored, on Windows; clippy
  with all features. The logins of the gate with an RSA key (`ssh.auth.key.rsa`, OpenSSH's sshd)
  run in CI at this push.

# T-269: A session can wait for ever when its link ends while it sends

**Source:** T-156's controls (2026-10-10): a session of the forward road
whose relay host stopped in the middle of 20 MiB up and back did not end in
7 of 54 runs, and said nothing after its login.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A session of `podssh ssh` whose link ends while it sends can wait for ever,
with no exit and no word, where it should end with 255 and the reason. A
user sees a session that hangs.

## Premise

Measured: a hung run of the control held no TCP connection (the relay
host's reset had come through), and `-vv` printed nothing after the login.
Read at `b62d657`: the session's loop awaited each send of stdin's bytes on
the channel inside its `select!` (now `crates/podssh-ssh/src/io.rs:291-306`),
and a send waits for the channel's window; while it waited, the loop read
none of the channel's messages, which carry the end. And in the relay
stream, the task that sends stopped reading the pipe when a send failed,
while the task that receives could wait for russh to read (now
`crates/podssh-ssh/src/relay_stream.rs:205-302`): russh, which waited on a
write into the pipe, read nothing, so neither task ended.

## Approach

1. While a send waits, the loop reads the channel's messages, and their
   end ends the session.
2. In the relay stream, each task's end with the link stops the other: the
   pipe closes, and a write of russh's that waits on it fails.
3. Tests: the relay stream's deadlock (the link breaks while russh writes
   and does not read; russh's write must fail); a command that exits, and a
   connection that ends, while the window is spent
   (`crates/podssh-cli/tests/window_lost.rs`, with `hold` and `quit` of the
   tests' server); and T-156's control of a stopped relay host, run many
   times.

## Prove

```sh
cargo test -p podssh-ssh --lib relay_stream
cargo test -p podssh-cli --test window_lost
```

With T-156's checks: its control of a stopped relay host, 40 runs and no
hang. Plant: the relay stream's receiving task with no stop fails its test.

## Done

2026-10-10. The session's loop reads the channel's messages while a send
waits for the window (`crates/podssh-ssh/src/io.rs:291-306`), and in the
relay stream each task's end with the link stops the other
(`crates/podssh-ssh/src/relay_stream.rs:205-302`).
- T-156's control of a stopped relay host (the forward road, 20 MiB up and
  back, the relay host's connections end with RST at 8 MiB; a limit of 60 s
  for each run): before, 7 of 54 runs never ended; with the loop's change
  alone, 0 of 40; with both changes, 0 of 70 (30 of them with lines of
  debugging). Each other run ended with 255 in about 4 s.
- Native: the relay stream's new test passes, and fails on the planted
  deadlock (the receiving task with no stop: russh's write did not end
  within 10 s). `crates/podssh-cli/tests/window_lost.rs`: a command that
  exits (3) and a connection that ends (255) while the window is spent, 2
  passed; they pass on the old loop too, as russh wakes a send that waits
  when a channel or a direct connection ends. `cargo test --workspace`:
  1069 passed, 0 failed, 30 ignored.
- CI, the run of `3022d13` (37999580675): each job passed.

# T-284: `podssh agent` signs with a key added for a confirmation of each use

**Source:** the planning of T-257 (2026-10-11): a read of russh's agent server.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`ssh-add -c` adds a key that an agent may use only after the user confirms each use. `docs/cli.md`
says that `podssh agent` never uses such a key, as nobody can confirm one; it signs with it,
unasked. Each process that reaches the agent, a server through `-A` among them, signs with a key
that the user meant to guard.

## Premise

Read in russh 0.64.1's `src/keys/agent/server.rs` (the local cargo registry): the server keeps the
constraint of a key (lines 296-297), and when a request to sign names such a key, it takes a future
that is always ready with `true`; it never calls the agent's `confirm` (lines 348-356).

Read: podssh's `confirm` refuses (`crates/podssh-cli/src/agent/serve.rs:206-209`), and is never
called. `docs/cli.md:6785-6786` says that the key "is never used".

## Approach

1. The front of `podssh agent` (`serve_client`, beside the refusal of an RSA key of T-257) reads a
   request to add a key with constraints (25) as russh's server reads it: the key, the comment,
   then each constraint. It answers FAILURE to one that asks for a confirmation (2), so that the
   agent holds no key that could sign unasked; `ssh-add -c` fails, as with an agent that cannot
   confirm. A request that does not parse goes on to russh's server, which refuses it.
2. `docs/cli.md`: such a key is refused when it is added.
3. In the gate, OpenSSH's `ssh-add -c` to `podssh agent` fails, and `ssh-add -l` lists nothing.

## Prove

```sh
cargo test -p podssh-ssh --lib -- credential_store
```

A request to add an Ed25519 key with the confirm constraint gets FAILURE, and russh's server never
sees it; one with the lifetime constraint alone goes on. Planted: the front passes the confirm
constraint on; the test fails.

## Done

2026-10-11. The front of `podssh agent` reads a request to add a key with constraints as russh's
server reads it, and answers FAILURE to one with the confirm constraint
(`crates/podssh-ssh/src/credential_store.rs:259-277`); `docs/cli.md` says that such a key is
refused as it is added.
- `cargo test -p podssh-ssh --lib -- credential_store`: 8 passed, on Windows. Requests to add an
  Ed25519 key with the confirm constraint, alone and after a lifetime, got FAILURE, and russh's
  server saw neither; with a lifetime alone, and with none, the key went on. Planted: the front
  passes the confirm constraint on; the test failed.
- `scripts/interop-agent.sh` has the check `agent.confirm_refused`: OpenSSH's `ssh-add -c` to
  `podssh agent` fails, and `ssh-add -l` lists no key (the baseline: 334 ids, the agent's floor
  23). It runs in CI's gate at this push.

# T-285: A login waits out its limit after the agent fails to sign

**Source:** the planning of T-257 (2026-10-11): a read of russh's client.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

When the server takes the offer of an agent's key and the agent then fails to sign (it refuses,
its key is gone, or it closes), podssh logs "the agent could not sign" and offers the next key.
russh drops that request, as it still waits for the first signature: the login waits until
`ConnectTimeout` and fails, where it could go on with the next key or method.

## Premise

Read in russh 0.64.1's `src/client/encrypted.rs` (the local cargo registry): after the client asks
its caller for a signature, it takes the caller's messages until one is a signature, and drops each
other (lines 287-299).

Read: podssh offers the next key after a signature that failed
(`crates/podssh-ssh/src/keys.rs:277`).

## Approach

1. When the agent fails to sign, give russh a signature that cannot verify (the algorithm's name
   and no bytes), so that russh sends the request and the server refuses it; then go on with the
   next key, as after any refusal. `-v` says "the agent could not sign", as now.
2. A test with russh's server in the process and an agent that refuses to sign: the login goes on
   with the next key, a key file, at once, under a limit of 10 s.

## Prove

```sh
cargo test -p podssh-ssh --lib -- agent_sign
```

Before the repair the test runs into its limit; after it, the key file logs in. Planted: give russh
the agent's error, as now; the test fails.

## Done

2026-10-11. When the agent fails to sign, the signer keeps the reason and gives russh a signature
that each server decodes and none verifies, of the key's own kind: Ed25519 64 bytes of zero, RSA
zeros of the modulus's length, ECDSA r and s of 1 (`crates/podssh-ssh/src/answer.rs:48-108`); an
empty one, the first try, made russh's server close the session, as it cannot decode it. The login
says why at `-v` and goes on with the next key (`crates/podssh-ssh/src/keys.rs:269`).
- `cargo test -p podssh-ssh --lib -- agent_sign`: 1 passed, on Windows: for an Ed25519, an ECDSA
  and an RSA key whose agent refuses to sign, russh's server in the process refused the signature
  that stood in, and a key file logged in at once on the same connection. Planted: the agent's
  error given to russh, as before; the request of the key file got no answer within the limit of
  10 s, and the test failed.
- `cargo test -p podssh-ssh`: 111 passed, 0 failed; clippy with all features.

# T-287: An encrypted key of PKCS#8 or of PuTTY is never asked for, and an encrypted ECDSA key in PEM is refused with its passphrase

**Source:** the work of T-018 (2026-10-11): `podssh keygen -p` on keys that OpenSSH's
`ssh-keygen -m` made, and on the PuTTY keys of ssh-key's tests.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh ssh -i FILE` asks for the passphrase of a key only when russh says that it is encrypted
(`crates/podssh-ssh/src/keys.rs:284-285`). russh says so for a key of OpenSSH and for an RSA key
in PEM, but not for three others. An encrypted key of PKCS#8 (`BEGIN ENCRYPTED PRIVATE KEY`) is
read as a plain one, and fails on its DER. An encrypted key of PuTTY fails with ssh-key's "private
key is encrypted". A key in PEM encrypted with another cipher than AES-128-CBC is read as a plain
one. For each, podssh logs that it could not use the key file, and offers the next key: the user is
never asked. An encrypted ECDSA key in PEM is asked for, and then refused with its own passphrase,
as russh reads a decrypted PEM key only as RSA. `podssh keygen -p` and `-c` (T-018) read keys the
same way.

## Premise

Measured on Windows with `podssh keygen -p` (2026-10-11), on keys that the `ssh-keygen` of
OpenSSH for Windows 10.0p2 made with `-m PKCS8` and a passphrase (RSA and ECDSA): "not a private
key that podssh reads: Der: unexpected ASN.1 DER tag: expected INTEGER, got SEQUENCE", before any
question. On the encrypted PuTTY keys of ssh-key 0.7.0-rc.11's tests (`tests/examples`, Ed25519,
ECDSA and RSA, versions 2 and 3): "SshKey: PPK parsing error: private key is encrypted". On an
ECDSA key made with `-m PEM` and a passphrase: "incorrect passphrase" with the right one.

Read in russh 0.64.1 (the local cargo registry): `decode_secret_key` takes a PEM key as encrypted
only with the line `DEK-Info: AES-128-CBC,` (`src/keys/format/mod.rs`, lines 59-68), and
`decode_pkcs5` decodes the decrypted bytes only as an RSA key of PKCS#1 (`src/keys/format/pkcs5.rs`,
lines 31-35). Without a passphrase, `decode_pkcs8` decodes an encrypted document as a plain one
(`src/keys/format/pkcs8.rs`, lines 19-25). ssh-key 0.7.0-rc.11 refuses an encrypted PuTTY key with
no passphrase (`src/ppk.rs`, lines 350-353), and russh passes that on as `Error::SshKey`.

## Approach

1. One reader of a key file's text in podssh-ssh, for `podssh ssh -i`, `podssh agent`'s files and
   `podssh keygen -p` and `-c`: before russh, it finds an encrypted key by its text (a PEM key
   with `Proc-Type: 4,ENCRYPTED`, `BEGIN ENCRYPTED PRIVATE KEY`, a PuTTY key whose `Encryption`
   is not `none`), and with no passphrase answers "encrypted", so that podssh asks.
2. With the passphrase: PKCS#8 and PuTTY go to russh, which opens them. A PEM key encrypted with
   AES-128-CBC, AES-192-CBC or AES-256-CBC, of any kind, is decrypted here as OpenSSL wrote it
   (the key from MD5 of the passphrase and the salt, as `EVP_BytesToKey` makes it), and its DER
   goes to russh as a plain key. Another cipher (DES-EDE3-CBC) is refused by name.
3. Tests with the keys that OpenSSH's `ssh-keygen -m PEM` and `-m PKCS8` make, and with PuTTY
   keys: each is asked for, and opens with its passphrase; a wrong passphrase is refused.

## Prove

```sh
cargo test -p podssh-ssh --lib -- key_file
cargo test -p podssh-cli --test keygen -- formats
```

Plant: answer as russh does, with no look at the text; the tests of the question fail.

## Done

2026-10-11. `podssh_ssh::key_file` (`crates/podssh-ssh/src/key_file.rs:25-43`) reads each key
file: `podssh ssh -i` (`crates/podssh-ssh/src/keys.rs:276-326`), `podssh agent add` and
`add-passphrase`, and `podssh keygen -p` and `-c`. It finds an encrypted key by its text (a PEM key
with `Proc-Type: 4,ENCRYPTED`, `BEGIN ENCRYPTED PRIVATE KEY`, a PuTTY key whose `Encryption` is
not `none`) and answers "encrypted" with no passphrase. It decrypts a PEM key of AES-128-CBC,
AES-192-CBC, AES-256-CBC or DES-EDE3-CBC, its key made as OpenSSL's `EVP_BytesToKey` makes it, and
gives russh the plain key of the same label. A PKCS#8 key goes to russh, whose `pkcs5` now has the
schemes of OpenSSH's `ssh-keygen -m PKCS8` (PBKDF2 with HMAC-SHA1: its feature `sha1-insecure`)
and of OpenSSL's `-v2 des3` (its feature `3des`), turned on in `crates/podssh-ssh/Cargo.toml`
with no new crate; one of PBES1 or of a scheme of PKCS#12, a DSA key and a PEM key of another
cipher are refused by name before the question.
- `cargo test -p podssh-ssh --lib -- key_file`: 8 passed: the key of a passphrase equals OpenSSL
  3.5.7's for 16, 24 and 32 bytes; ECDSA keys in PEM of each of the four ciphers, an RSA key of
  AES-128-CBC and of DES-EDE3-CBC, a PKCS#8 key of russh's, of OpenSSH's scheme and of OpenSSL's
  `-v2 des3` are each asked for, open with their passphrase and refuse another; a PuTTY key is
  asked for by its `Encryption` line; DES-CBC, DSA and a scheme of PKCS#12 are refused by name.
  `cargo test -p podssh-cli --test keygen -- formats`: 1 passed. Planted, each restored: russh's
  answer with no look at the text (the Prove's plant) failed 7 of the 8 tests and the test of the
  CLI ("Der: unexpected ASN.1 DER tag"); `pkcs5` without `sha1-insecure` failed the test of
  OpenSSH's scheme.
- Against files on Windows (2026-10-11): `podssh keygen -p` wrote, from each key that OpenSSL
  3.5.7 encrypted in PEM (AES-128-CBC, AES-192-CBC, AES-256-CBC, DES-EDE3-CBC; ECDSA and RSA) and
  in PKCS#8 (PBES2 with AES-128-CBC, AES-256-CBC or Triple DES, and scrypt), and from those that
  the `ssh-keygen` of OpenSSH for Windows 10.0p2 encrypted with `-m PEM` and `-m PKCS8`, the key
  that this `ssh-keygen` reads from the original; the scrypt key, which this `ssh-keygen` does not
  read, was written too. The encrypted PuTTY keys of ssh-key 0.7.0-rc.11's tests (Ed25519, ECDSA
  and RSA, versions 2 and 3) became keys that OpenSSH reads. OpenSSL's `-v1 PBE-SHA1-3DES` was
  refused at once: "a scheme of PKCS#12 (1.2.840.113549.1.12.1.3)".
- `scripts/interop-keygen.sh` has six new checks, `keygen.formats.*` (the floor of keygen is 41):
  an ECDSA key that OpenSSH's `ssh-keygen` encrypted in PEM and in PKCS#8 logs in to sshd, its
  passphrase asked through `SSH_ASKPASS`, and `-p` writes the same key in the format of OpenSSH.
  The gate runs them at this push.
- `cargo test -p podssh-ssh`: 120 passed; `cargo test -p podssh-cli`: 544 passed, 0 failed, 31
  ignored; clippy. In the build image: the tests of `key_file` and `keygen`, and of `podssh
  agent`, passed.
- At `fbb9b94` the gate's step lint failed in CI on the format of
  `crates/podssh-ssh/src/key_file_tests.rs` and of `crates/podssh-cli/tests/keygen.rs`, which
  rustfmt had not been run on. `f6b7676` formats the first; its check of the format had run on the
  working tree, where the second was formatted and not committed, and the gate failed again on it.
  `63cad33` (T-019) formats the second: `cargo fmt` of the gate's packages, in a clean tree of
  `63cad33`, finds nothing.

# T-356: russh 0.65.0 fixes six advisories, three of them in the client, and gives the session binding

**Source:** T-341's first reading of the vendored crates' upstreams, 2026-10-31: crates.io's
newest russh is 0.65.0, of 2026-10-25, where vendor/russh holds 0.64.1.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podssh's SSH client is russh 0.64.1, vendored with one patch. A server that podssh reaches, or
anything in its path before the host key is checked, can make it grow its memory with no bound,
stall a channel's writes for ever, or end it with a stack overflow; russh 0.65.0 fixes the
three. cargo-deny will not say so when RustSec publishes them, as it passes over a path
package (T-341).

## Premise

- Read, the release notes of russh v0.65.0, through forge.web.pkgforge.dev on 2026-10-31
  (https://github.com/warp-tech/russh/releases/tag/v0.65.0): six security fixes.
  GHSA-4p9f-7p9m-5vfg, the client takes any number of EXT_INFO messages (commit `b33e93b`, in
  `russh/src/client/encrypted.rs` and `client/mod.rs`); GHSA-fw5c-8223-6h42, a peer's maximum
  packet size of zero stalls a channel's writes (`39cb9db`, in `client/encrypted.rs` and
  `parsing.rs`); GHSA-3hm4-p7h4-rvwp, nested OpenSSH certificates exhaust the stack (`730d663`,
  in `client/kex.rs`, `keys/agent/client.rs` and `keys/key.rs`); and three of the agent and
  pageant: GHSA-9wfm-jcj8-jfv9 and GHSA-662x-8wvj-2276, allocations that an agent's client sets,
  and GHSA-vp5q-ff62-jwqv, an agent server that never calls `Agent::confirm`.
- Read: podssh runs russh's client and its agent server (`crates/podssh-cli/src/agent/serve.rs:14`),
  and russh's SSH server only in tests; the agent refuses a key added for confirmation as it is
  added (`crates/podssh-cli/src/agent/serve.rs:199-203`, T-284), and its front bounds each frame
  (`crates/podssh-cli/src/agent/serve.rs:217-225`).
- Read, through forge.web.pkgforge.dev on 2026-10-31: advisory-db's directory of russh holds
  RUSTSEC-2026-0154 alone; none of the six is there yet.
- Read: the same release adds `AgentSessionBinding` to the client (#794): "Exposes the verified
  initial key-exchange data", for `session-bind@openssh.com`. `vendor/README.md` lines 108-119 at `80e26fc` said the
  patch and the tree go when a release of russh gives a client the binding.
- Read: the breaking changes of 0.65.0 are in the server's `Handler` (`auth_publickey_offered`,
  `auth_publickey`) and the removal of the feature `async-trait`.

## Approach

1. Read `AgentSessionBinding` of 0.65.0 against what podssh's patch keeps: the server's host
   key, the session identifier of the first key exchange and the server's signature of it. If it
   holds them, podssh-ssh takes it; `[patch.crates-io]`, vendor/russh and
   vendor/patches/russh go, and the lock names crates.io's russh 0.65.0 with its checksum, which
   cargo-deny checks again. Else vendor/russh becomes 0.65.0 with the patch moved onto it.
2. The breaking changes, in podssh's code and in the servers of its tests.
3. Tests of the three fixes of the client, through a stand-in server of the tests: a flood of
   EXT_INFO ends with an error and bounded memory; a channel whose peer gives a maximum packet
   size of zero is refused; a host key that nests certificates gives an error, not an abort.
   Each runs against 0.64.1 first, where it must fail.
4. `vendor/README.md`, `docs/development.md` (the vendored crates), STATUS.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test --workspace
cargo deny --locked check advisories licenses bans sources
```

The three tests of the client fail on 0.64.1 and pass on 0.65.0; the agent's session binding
(T-279) passes with the same bytes; the gate's interop suites pass in CI.

## Correction

Approach item 1 holds: 0.65.0's `AgentSessionBinding` keeps the server's host key, the exchange
hash of the first key exchange and the server's signature of it, as the server sent them, and
none for a re-key. It reaches the client's `Handle` (`agent_session_binding`) once `connect` has
seen the first key exchange, not the handler's `kex_done`, so podssh takes it there, before the
server can ask for the agent. Approach item 3: the test of a maximum packet size of zero runs
through podssh's client, against a russh server that gives one; a flood of EXT_INFO and nested
certificates need a server that writes SSH by hand, which podssh's tests do not have, and russh's
commits carry their own tests (`b33e93b`, `730d663`, and `39cb9db`'s of the parser). No test runs
against 0.64.1 first: podssh's code now takes 0.65.0's type. The test's assertion names what
0.64.1 did, a write that waits for ever, and its control is the same server with packets of
32 KiB.

## Done

2026-10-31: done. CI at `1a9aefe` (build run 41177809365, which carries the change of `3504c1a`):
each step of the gate passed, among them `ssh` with the interop suites against OpenSSH and Dropbear,
`m6`, `release` and `lint`; the job `windows` passed, its console checks against MSYS2's sshd
among them; the job `macos` passed its default tests (its other step, T-340's trust settings,
failed on the runner's authorization, which this entry does not touch).

- podssh-ssh, podssh-cli's tests and the fuzz workspace take crates.io's russh 0.65.0 with its
  checksum; `[patch.crates-io]` keeps iroh-relay alone, and vendor/russh with its patch is gone
  (and the map of `AGENTS.md`, the section of `vendor/README.md`). cargo-deny checks russh again: `cargo deny --locked check advisories
  licenses bans sources`, exit 0, and with each feature; `scripts/check-vendored-advisories.py`
  now reads 32 path packages, exit 0.
- The binding: podssh-ssh's own `SessionBinding`, from russh's `AgentSessionBinding`;
  `run::connect` hands it from the client's handle to the agent's forward, whose clones share
  it (`agent_forward::Forward::set_binding`). T-279's tests pass with it: the bind before the
  server's first byte, checked as OpenSSH's agent checks it against the server's host key.
- The breaking change: the stand-in servers of the tests take `PublicKeyOffer` and
  `VerifiedPublicKey`, and accept a channel through its `ChannelOpenHandle`.
- `answer::tests::a_server_whose_packets_hold_no_byte_is_refused_not_waited_for`: a russh server
  with a maximum packet size of zero; podssh's client ends at once with "Disconnected", where
  0.64.1 waited on the write for ever; its control, packets of 32 KiB, takes the write. Planted, a
  control of zero: failed.
- The agent: russh 0.65.0's server asks `Agent::confirm`, which podssh's agent answers with a
  refusal (the front still refuses such a key as it is added); russh's request to remove each
  key still has no length in 0.65.0, so podssh removes them in turn, as before.
- Tests: `cargo test -p podssh-cli`, 1005 passed, 0 failed, 47 ignored (117 binaries);
  `cargo test --workspace --exclude podssh-cli`, 1247 passed and the record's test, which passed
  once the record's citations moved; podssh-ssh 300 passed; clippy `-D warnings` clean for
  podssh-ssh and podssh-cli.
- T-341's watch: its plant set only the line "Upstream read" to 0.0.0, which failed while
  russh's copy was older than its release; with russh gone, the first crate's copy is its newest
  release and the plant passed. The plant now takes the copy as 0.0.0 too, and fails again.
- The TruffleHog allowlist: the push removed the 13 lines of russh's test keys with the copy, and
  the job `secrets` failed from 27b8d8f on (run 41175920199: two of them unknown, keys of
  russh's keys tests in the copy, added in 922f1aa2cde7), as the scan reads each
  commit of the history, which keeps the copy. The 13 lines are back, with that reason. Measured:
  `scripts/secrets-report.py` over those findings, exit 1 without the lines and 0 with them.


# T-391: `--persist` that never gives up, for a tunnel of `-N`

**Source:** the operator, 2026-11-01: the study of Nemo-010/d-mon (T-389's Source); its third
finding.
**Category:** feature
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh ssh --persist -N -R ...` keeps a reverse tunnel across lost links, but gives up after 10
attempts within 300 s of a loss: an outage of the relay or of the server's network of more than 5
minutes ends the tunnel for good, and the server is locked out.

## Premise

- Read: `ATTEMPTS` is 10 and `WITHIN` 300 s (`crates/podssh-cli/src/ssh/persist.rs:25`), and a
  connection of less than 30 s counts in the round of the loss before it.

## Approach

`--persist=always` (and `-o Persist=always`): no limit of attempts, with the backoff of the relay
(1 to 30 s with jitter, at most 5 minutes apart after an hour of failures), and a line for each
attempt, then one each 10 attempts. A refusal that cannot change (an unknown host key, a refused
authentication: 255 with its cause) still ends the run. The default stays as it is.

## Decision

A flag of its own, `--persist-forever`, in place of `--persist=always`: `--persist` takes no value
today, and a value of its own would change how `--persist DEST` is read. `--persist` has no form of
`-o`, so neither has this. The wait is the relay's backoff, as a node's (1 s doubling to 30 s, with
a jitter of half either way), with no longer pause after an hour: an attempt is one connection,
and a server waits for its tunnel no longer than it must. Lost: a growing pause, which a relay with
many such clients would want; it can come with a ruling of the relay's operator. The first
connection that fails is a loss too, so that a unit that starts the tunnel before the network
is up keeps trying; its prompts may still ask, as no session owns the input before a login.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib ssh::persist
cargo test -p podssh-cli --test persist persist_forever
```

## Done

2026-11-01: `podssh ssh --persist --persist-forever` never gives up.

- `crates/podssh-cli/src/ssh/persist.rs`: `next_wait` (no limit with `forever`) and
  `attempt_words` (the first 10 attempts said, then one in 10); a reach or a login that failed
  before the first attach is a loss with `forever`, after its lines; batch mode only after a
  login. `--persist-forever` without `--persist` is refused (64). The manual's paragraph of
  `--persist` and `docs/cli.md` say it.
- Tests: `cargo test -p podssh-cli --lib ssh::persist`, 3 passed (the limit of 10 attempts and 5
  minutes; `forever` outlasts both, its wait at most the backoff's 45 s; the attempts said);
  `cargo test -p podssh-cli --test persist`, 7 passed, two new:
  `persist_forever_keeps_trying_a_server_that_is_not_there` (`--persist` alone ends with 255 at the
  first failure; with `--persist-forever` the third attempt comes and the run goes on) and
  `persist_forever_without_persist_is_a_usage_error`. Planted, a first failure final again with
  `forever`: the first test failed. The manual's tests (`man_flag_parity`, `flag_table`,
  `man_page`, `man_json`) passed; clippy `-D warnings`: clean.
- The entry's Prove named a test of ten failed attempts after a loss; the unit test shows the
  limit lifted, and the integration test the attempts going on, in 5 s in place of the 5 minutes
  that ten real attempts take.

# T-460: A reply to a global request that carries data ends the connection: a quiet minute with keepalives, and a refused `-R`

**Source:** GitHub #83 (Nemo-010, 2026-11-02): against a Go SSH server (`SSH-2.0-Go`, behind a
gateway), `podssh ssh HOST 'sleep 100; echo alive'` ends after 62 s with "SshEncoding: unexpected
trailing data at end of message (15 bytes)" and 255; `-o ServerAliveInterval=20` ends it at 21 s,
`=0` keeps it, and a command that prints each second lives; its comment: on that server no
interval holds a quiet session past the relay's idle cut. GitHub #85 (the same day):
`-N -R 12345:127.0.0.1:9` against a Go server ends 0.7 s after the login with "the connection was
lost while the forwards were asked for". Read at `f8d15bf`.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A server built on Go's x/crypto/ssh may answer a global request with data after the reply's type.
russh, podssh's SSH client, ends the whole connection on such a reply: on a failure of any
request, and on a success of a keepalive or a ping. podssh's keepalives are on by default, each
60 s, so on such a server each session that goes quiet for a minute dies, and the only way out,
`ServerAliveInterval=0`, gives the session to the relay's idle cut at 180 s. `-R`, whose
`tcpip-forward` such a server refuses, ends the run as a lost connection, where podssh should warn
and go on. OpenSSH's client reads no data of either reply, and keeps the session.

## Premise

Read in russh 0.65.0, the version of the lock (cargo's registry), its `src/client/encrypted.rs`: a
REQUEST_SUCCESS that answers a keepalive or a ping must end where its type ends (`ensure_end`,
lines 971-976), and so must each REQUEST_FAILURE, before russh looks at which request it answers
(lines 1041-1043); the `?` of each ends the session's task. `ensure_end` gives ssh-encoding's
`TrailingData` (russh's `src/parsing.rs`, lines 13-22), whose words are those of #83. The
generic `Handle::send_global_request` keeps a success's data (`GlobalRequestResponse::Other`,
lines 1032-1033), but not a failure's. russh's API sends no channel request of a free name (its
`src/channels/mod.rs`), and no SSH_MSG_IGNORE.

Read, through fetch.web.pkgforge.dev on 2026-11-02: Go's x/crypto/ssh gives each reply of a global
request a field for the rest of the message (`golang/crypto:ssh/messages.go`,
`globalRequestSuccessMsg` and `globalRequestFailureMsg`), and `Request.Reply(ok, payload)` sends
that payload in a failure too (`golang/crypto:ssh/channel.go`, `Reply`; `golang/crypto:ssh/mux.go`,
`ackRequest`); the reply to a channel's request carries none. OpenSSH's client reads no data of
either reply: `client_global_request_reply` calls the callback of the request, and its keepalive
registers none (`openssh/openssh-portable:clientloop.c`, `client_global_request_reply` and
`server_alive_check`).

- Read: keepalives are on by default, each 60 s (`crates/podssh-ssh/src/options.rs:413`), as
  russh's own (`crates/podssh-ssh/src/run_config.rs:71-72`), so that the relay's idle cut never
  meets a quiet session; `-o ServerAliveInterval=0` turns them off, with the warning of the cut
  (`crates/podssh-cli/src/ssh/resolve.rs:374-377`) that #83's comment reads. T-332's question on
  `--direct` sends russh's ping (`crates/podssh-ssh/src/io.rs:304`), which the same reply ends.
- Read: the handler keeps russh's error in podssh's words, and a lost session names it
  (`crates/podssh-ssh/src/handler.rs:253`, `crates/podssh-ssh/src/session.rs:34-37`); a decode
  error has no words of podssh's (`crates/podssh-ssh/src/run_words.rs:35`), so #83 read russh's.
- Read: a forward that the server refuses is a warning, and the run goes on
  (`crates/podssh-ssh/src/remote.rs:125-131`); a refusal with the connection gone ends the run as
  lost, with no cause (`crates/podssh-ssh/src/remote.rs:122-123`). `tcpip_forward` gives the same
  `None` for an error and a refusal (`crates/podssh-ssh/src/remote.rs:163`).
- Inferred: #85's server sent a failure with data. A failure with none, or a success with data
  (which russh reads as a refusal when more than a port came), leaves the connection up, and
  podssh would have warned (`crates/podssh-ssh/src/remote.rs:130`); the connection was gone 0.7 s
  after the login, as the failure's decode ends it. #83's 15 bytes are a failure's too, then: a
  Go server that knows no `keepalive@openssh.com` refuses it.
- Read: the project carries a patched crate in `vendor/` through `[patch.crates-io]`, iroh-relay's
  (`vendor/README.md:228-247`, `Cargo.toml:262-264`), and watches its upstream (T-341); russh's
  copy went with T-356, as 0.65.0 gave what its patch had added.

## Approach

1. A stand-in of the report's server first: a Go server on x/crypto/ssh, the library under
   gliderlabs/ssh, of a few lines in scripts/interop-go-ssh/ (new), which runs a command, refuses
   `tcpip-forward`, and answers each other global request with `Reply(false, payload)` of 15
   bytes; a second mode answers with `Reply(true, payload)`. Its harness, scripts/interop-go-ssh.sh
   (new, its checks in `scripts/interop-baseline.txt`), runs in a workflow of its own with Go on
   the runner, as `.github/workflows/build.yml` sets Go up for T-385's transports. Run first on
   the code of now: a quiet session ends with 255 at about 60 s, and `-R` as lost, #83 and #85
   reproduced.
2. russh 0.65.0 into vendor/russh from cargo's copy, with one patch
   (vendor/patches/russh/0001-reply-data.patch): a reply's data after its type is read as RFC
   4254, section 4, leaves it ("response specific data"), and dropped where podssh needs none: a
   success that answers a keepalive, a ping, `no-more-sessions@openssh.com` or a cancel, and a
   failure that answers any request. A success of `tcpip-forward` for port 0 reads its port and
   drops the rest. Each drop is a debug line, never an end. The patch's tests, in russh's own way
   of crafted messages (as its `third_ext_info_is_rejected`): a failure with 15 bytes after a
   keepalive, a success with data after a ping, and a failure with data after `tcpip-forward`,
   each leave the session up and give the caller its answer.
3. `[patch.crates-io]` takes it, as iroh-relay's; `vendor/README.md` gets its section (the
   upstream, the patch and why, how to carry it to another version); T-341's watch reads it, and
   cargo-deny and `scripts/check-vendored-advisories.py` read it as a path package.
4. The words where a message still does not decode: `describe` names a message of the server
   that podssh could not read, then russh's words; a connection lost while the forwards were asked
   for names russh's cause, as a lost session does (the reading of T-464).
5. The patch offered to russh upstream. That is the operator's to send, as no session changes
   another repository (`docs/decisions.md:103` says "no session changes another repository"); the
   copy goes once a release of russh reads such replies.
6. `docs/cli.md` (the keepalive, and `-R`'s refusal), `docs/STATUS.md`.

## Decision

- A copy of russh with a patch, as iroh-relay's: it repairs both reports, and each request whose
  reply a Go server fills. Lost: podssh's own keepalive through `send_global_request`, which
  keeps a success's data but still ends on a failure's, the reply that Go gives to a request that
  it does not know (Premise); a keepalive that asks for no reply, which keeps the idle cut away
  but finds no dead far end for ServerAliveCountMax, and leaves `-R` broken (and russh's
  `send_keepalive(false)` queues a reply that never comes; `send_global_request` with no reply
  does not); a keepalive as a request on the session's channel, which Go answers with no data
  (#83's third ask): russh's API sends none of a free name; and a wait for a release of russh, as
  no entry waits for another party.
- #83's second ask, a failure that names the keepalive and its workaround: with the patch the
  session lives, so no workaround is said; a message that still does not decode names itself
  (Approach item 4).
- The stand-in is built in the Go of `images/derper/Dockerfile`, pinned to a digest, against
  x/crypto v0.58.0 checked by Go's checksum database, and runs on the Alpine of
  `images/box/Dockerfile`: the harness then runs the same on a runner and on any host with a
  container engine, as `scripts/interop-wstunnel.sh` does, and `scripts/check-repo.py` keeps
  each image in one place. Lost: `actions/setup-go` on the runner (Approach item 1), which ties
  the harness to GitHub's runners and to a Go that no file of the repository pins.
- The plants run on the runner (the group `host-gossh` of `plants.yml`), as the harness starts
  containers of its own. The Prove's plant of the copy with no patch is the failure's reading
  put back (`t460-failure-data-ends`), the reply of #83; the others would fail the same tests.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib client::reply_data
cargo test -p podssh-ssh --lib -- run::tests
sh scripts/interop-go-ssh.sh
```

Against Go's x/crypto/ssh, in the harness's workflow: `sleep 100; echo alive` with the default
keepalive exits 0 and prints `alive`, and with `-o ServerAliveInterval=20` too, in both modes;
`-N -R 12345:127.0.0.1:9` warns "remote port forwarding failed for listen port 12345" and waits,
and with `-o ExitOnForwardFailure=yes` exits 255 with that error. Planted: the published russh
(the patch's line of `[patch.crates-io]` gone): the quiet session ends with 255 at about 60 s, and
the harness fails; the patch's tests fail on the copy with no patch.

## Done

Drafted 2026-11-02 by an agent, which built nothing; merged and measured by the main session the
same day. The WIP `818f7fe` (branch `worktree-agent-t460-ssh`) is carried onto
`main` here, with what it left.

- `vendor/russh`: crates.io's russh 0.65.0, the crate that cargo unpacked of that release file
  for file (`diff -r`, 2026-11-02, but `.cargo-ok`), and the same tree with
  `vendor/patches/russh/0001-reply-data.patch` applied: the patch is the whole difference. In
  `src/client/encrypted.rs`, `drop_reply_data` (a debug line) in place of `ensure_end` for each
  failure, before russh looks at which request it answers, and for the success of a keepalive,
  a ping, `no-more-sessions@openssh.com`, a cancel and `streamlocal-forward`; a success of
  `tcpip-forward` gives its port, then drops the rest. Its 5 tests in `src/client/reply_data.rs`
  (crafted packets through `process_packet`, as `third_ext_info_is_rejected`): a failure with
  15 bytes after a keepalive, then a ping answered; a success with data after a keepalive and a
  ping; a failure with gliderlabs/ssh's words after `tcpip-forward` (a refusal), then a cancel
  taken; a success of port 0 with data (its port); and replies with no data, as before.
  `cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib
  client::reply_data`: 5 passed. `diff -r` of `vendor/russh` against cargo's own copy of
  russh 0.65.0 with the patch applied: no difference (but `.cargo-ok` and
  `.cargo_vcs_info.json`).
- `Cargo.toml`: `[patch.crates-io]` takes `vendor/russh`, and `exclude` keeps it out of the
  workspace; `fuzz/Cargo.toml` the same; both locks' `russh` with no source and no checksum.
  `vendor/README.md`'s section (the upstream, the release read, the patch and why, how to carry
  it). `AGENTS.md`'s map, Dependabot's comment, `docs/development.md` (check 10, the watch).
  `scripts/check-vendored.py` watches russh again; `scripts/check-vendored-advisories.py` reads
  it as each path package, unchanged.
- `scripts/check-repo.py`, check 10 (`scripts/repo_scans.py`, `patch_misses`): each package of
  a `[patch.crates-io]` must come from its path in its lock, with no `[[patch.unused]]`; two
  planted locks (the release, an unused patch) must be found, and a lock of the path not.
  `python scripts/check-repo.py`: each check passed, check 10 with its "2 planted locks found".
- `describe` names a message of the server that does not decode, then russh's words
  (`a_message_that_does_not_decode_names_the_server`); a connection lost while `-R`'s forwards
  were asked for names the server's words of a DISCONNECT, else russh's error
  (`crates/podssh-ssh/src/remote.rs`, `lost_while_asked`). `cargo test -p podssh-ssh`: 309
  passed, none failed (1 ignored).
- `scripts/interop-go-ssh.sh` with its stand-in `scripts/interop-go-ssh/main.go` (Go's
  x/crypto/ssh v0.58.0; a failure, or a success, with 15 bytes for each global request but
  `tcpip-forward`, which it refuses with 27): 8 checks, `go-ssh.*` in
  `scripts/interop-baseline.txt` (floor 8); `.github/workflows/go-ssh-interop.yml` runs it;
  the release check's row `actions.gossh` (`scripts/release-check-catalog.sh`). UNVERIFIED:
  `gh workflow run go-ssh-interop.yml --ref main`, 8 of 8, and first on the code before the
  patch (the plant below): #83 and #85 reproduced.
- Plants: `t460-published-russh` (the patch's line of `[patch.crates-io]` gone, the lock on
  crates.io's russh: `go-ssh.quiet.failure.default` must fail) and `t460-failure-data-ends` (a
  failure read with `ensure_end` again: the patch's first test must fail), group `host-gossh`.
  UNVERIFIED: `gh workflow run plants.yml --ref main -f group=host-gossh`, or on a host with
  Docker, `sh scripts/plant-each.sh --here t460-published-russh t460-failure-data-ends`.
- `docs/cli.md` (a refused `-R` and the keepalive against Go's servers).
- The merge: `cargo build`; clippy of `podssh-ssh` with `-D warnings`, all targets: clean; `cargo
  deny check`: advisories, bans, licenses and sources ok, russh a path package. In GitHub Actions at
  `7f31fef` (2026-11-02): `go-ssh-interop.yml` (run 41496677959), `interop-go-ssh: 8 passed, 0
  failed`, each quiet session alive after 100 s and `-R`'s refusal a warning (or 255 with
  `ExitOnForwardFailure=yes`); the plants of `host-gossh` (run 41496696749), 2 caught:
  `t460-failure-data-ends` (the patch's test of a failure with data failed) and
  `t460-published-russh` (3 passed, 5 failed, "unexpected trailing data at end of message (15
  bytes)"). The rest the draft named for the main
  session: `cargo todo interop`; `cargo todo remap` of
  `Cargo.toml`, `docs/development.md`, `vendor/README.md`, `AGENTS.md`, `docs/cli.md` and
  `docs/STATUS.md` (the draft moved their citations by hand, `Cargo.toml:211` among them);
  and TruffleHog: the test keys of russh 0.65.0 are where 0.64.1 held them, so after the commit
  on `main` add to `.github/secrets-allow.txt`, with that commit's first 12 digits for COMMIT
  (and the draft branch's commit, if it is pushed):

```text
PrivateKey vendor/russh/src/keys/mod.rs:279 COMMIT  # ED25519_KEY of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:289 COMMIT  # ED25519_AESCTR_KEY of russh's keys tests, password test
PrivateKey vendor/russh/src/keys/mod.rs:385 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:406 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:428 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:547 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:583 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:601 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:620 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:658 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/mod.rs:693 COMMIT  # a test key of russh's keys tests
PrivateKey vendor/russh/src/keys/format/tests.rs:9 COMMIT  # a test key of russh's format tests
PrivateKey vendor/russh/src/helpers.rs:286 COMMIT  # a test key of russh's helpers tests
```

  The scan's own findings are the list to trust: a key that it finds elsewhere goes in too.
- The patch for russh upstream (Approach item 5) is the operator's to send.

# T-461: A link that ends after the exit status and before the output's end gives that status: output cut at the relay's 64 MiB exits 0

**Source:** GitHub #84 (Nemo-010, 2026-11-02):
`podssh ssh --result-file r.json HOST 'head -c 70000000 /dev/zero' > out.bin` exits 0, stderr
empty, with 67010560 bytes of 70000000; the file holds `"exit":0` beside the relay's close 1009
`session byte cap`, in three runs and in a second sandbox; with 100000000 bytes the run exits 255
with the cap's words. Read at `f8d15bf`.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The relay ends a session at 64 MiB, both ways together. When the server's exit status came before
the last of the output, and the relay then cut the session, `podssh ssh` exits with that status,
0 here, and says nothing, also at `-v`; the bytes after the cut are lost. A script reads a success
and a cut file. The relay's close is in `--result-file` alone.

## Premise

- Read: when the channel ends with the connection, the session gives the status if one came, and
  is lost only with none:
  `crates/podssh-ssh/src/io.rs` line 273 at `582b1bf` said "None => return status.map(End::Status)", and so does
  the wait of a send (`crates/podssh-ssh/src/io.rs`, line 356 at `582b1bf`). The channel's EOF
  is not kept: it falls through (`crates/podssh-ssh/src/io/msg.rs`, lines 70-72 at `582b1bf`). So
  a status, then a lost link, reads as the command's end.
- Read: a run that ends with a code prints no line, whatever the relay's close
  (`crates/podssh-ssh/src/run.rs:72`); the lines of a close, with "a session carries 64 MiB at
  most" (`PodUtils/podssh:crates/podssh-ws/src/close.rs:91-93`), come for a run that failed alone
  (`crates/podssh-ssh/src/run.rs:101-121`).
- Read: the exec of the copy and the probes takes the same rule: a status, then a lost channel, is
  its end (`crates/podssh-ssh/src/exec.rs`, line 109 at `582b1bf`).
- Read: the relay stream counts the payload both ways, as the relay counts its cap
  (`crates/podssh-ssh/src/relay_stream.rs:133-137`), and `podssh cp` opens a new relay session
  before the cap with that count (T-137; the cap and the budget,
  `PodUtils/podssh:crates/podssh-relay/src/relay.rs:25` and `PodUtils/podssh:crates/podssh-relay/src/relay.rs:61`). A session of
  `podssh ssh` cannot go on in a new relay session: its SSH connection is one, and a plain sshd
  keeps nothing to resume; a node's layer moves its session before the cap (T-155).
- Read, through fetch.web.pkgforge.dev on 2026-11-02: OpenSSH's client ends its loop on a closed
  or failed read with a message, and returns the status that came
  (`openssh/openssh-portable:clientloop.c`, `client_process_net_input` and the end of
  `client_loop`), so it exits with the status in #84's case too.
- Inferred: a server sends the status when the command exits, while the command's last output can
  still wait for the client's window, in the server's buffers or a gateway's (RFC 4254 orders
  them in no way). The cut can then come between them, as in #84; with 100000000 bytes the command
  was still writing at the cut, and no status had come.

## Approach

1. The end of the output is the channel's EOF or its Close. The loop keeps the EOF; a link that
   ends after a status and before either is a cut: the run fails with 255, its line "the
   connection to HOST was lost before the output ended (the remote command had exited with N)",
   then the relay's lines (its close, and the remedy of the cap), as for a lost session. A status
   and an EOF, then a lost link, keep the status, as now.
2. `--result-file`: `"end": "lost"`, `"exit": 255`, and the remote `"status"` kept, so that a reader
   sees both; the class of the failure is `relay` when the relay closed abnormally, as now.
3. The same rule in the exec's finish (`exec.rs`), for the copy by exec and the probes.
4. Near the cap, a line on stderr once the payload passes the budget of the relay's limits (60
   MiB): "this relay session has carried 60 MiB, and the relay ends it at 64 MiB; podssh cp
   copies more on new sessions", not with `-q`.
5. `docs/cli.md` (the exit codes, the relay's cap), the manual's note, `docs/STATUS.md`.
6. Tests: the tests' SSH server (`crates/podssh-cli/tests/ssh_harness/mod.rs`) gets a command
   `cut N`: the exit status 0, then N bytes, then the end of the connection with no EOF and no
   Close; and `cut-eof N`, with the EOF before the end.
   `podssh ssh --direct` on `cut 1000000` exits 255 with the line, and on `cut-eof 1000000` exits
   0; the result file holds each.

## Decision

- A status that came before the output's end, then a cut link, is no success: 255, as a lost
  session. Lost: OpenSSH's reading, which exits with the status (Premise): podssh cannot tell a
  clean close of the target from the relay's cut on every road, and a success that lost bytes is
  the worse error. Lost: the status with a warning: a script reads the code, not the line. Lost:
  the rule on an abnormal close of the relay alone, as a reset on `--direct` loses bytes the same
  way.
- No rotation for `podssh ssh`, which #84 names as the ideal: the far end of a plain sshd keeps
  nothing to go on with (Premise); a node's layer does it already (T-155). No refusal up front: the
  size of a command's output is not known before it runs.
- The same rule in a session through a control master, which then tells its client no status
  (so it exits 255, as with none), and in `--persist`, which then ends with the lines of the cut and
  attaches nothing again: the shell had ended. Lost: the rule in the exec alone (Approach item 3),
  which leaves the same success with lost bytes on those two roads.
- The tests' server cuts a connection through a stream of its own that the command breaks (its
  reads end, its writes fail), 2 s after its last message is queued, so russh drops it with no
  DISCONNECT, as the relay's cap leaves the SSH inside it. Lost: a DISCONNECT, which is a word of
  the server and no cut; and a handler's error, which ends the session before the queued bytes and
  the EOF go out, so `cut-eof` could not be told from `cut`.
- The warning near the cap lives in `podssh ssh`'s run on the relay's road (`ssh/near_cap.rs`),
  which knows the relay's limits and `PODSSH_SESSION_BUDGET` as `podssh cp` reads them, and reads
  the count each 250 ms. Lost: the relay stream of `podssh-ssh`, which knows no limits of a relay.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib -- exit_code_of_end
cargo test -p podssh-cli --test ssh_exit_status -- cut
cargo test -p podssh-cli --test ssh_result -- cut
```

Planted: a cut read as its status: the tests of `cut` fail. Live, through the live relay to
railway.new's sshd: `head -c 70000000 /dev/zero` never exits 0 with fewer bytes than asked, in 5
runs; `head -c 50000000 /dev/zero` exits 0 with each byte. The gate's interop against OpenSSH and
Dropbear (`scripts/interop.sh`, T-026's codes) keeps each status, and waits for the release's
checks.

## Done

Drafted 2026-11-02 by an agent, which built nothing; merged and measured by the main session the
same day.

- `crates/podssh-ssh/src/io.rs`: `End::Cut(status)`, and `link_ended(status, eof)`: a status with
  the output's end (the channel's EOF, kept in `Out`, before or after it) is the command's end; a
  status alone, then a lost link, is a cut; none is a loss. Both waits of the channel (the loop and
  a send) read it. `io/msg.rs` keeps the EOF. `outcome.rs` gives `lost` for a cut, and the status
  stays in the record. `session.rs`: `cut(host, status)`, the words "the connection to HOST was
  lost before the output ended (the remote command had exited with N)", which `code` gives as the
  failure; the run's failure lines then add russh's cause and the relay's close with its remedy,
  as for a lost session, and the class is `relay` after the relay's abnormal close, else `session`.
  `cargo test -p podssh-ssh --lib -- exit_code_of_end`: 5 passed, the new
  `exit_code_of_end_when_the_link_ends_after_the_status` among them.
- The same rule in `exec.rs`'s finish (the copy by exec, the probes): a status, then a lost link,
  with no EOF and no Close, is `ExecError::Lost`; in `mux/msession.rs` (a session through a control
  master gives no status); and in `persist.rs` (the lines of the cut, and no attach again).
- `crates/podssh-cli/src/ssh/near_cap.rs`: one line at INFO (so none with `-q`) once a relay session
  has carried the budget of the relay's limits, 60 MiB, or `PODSSH_SESSION_BUDGET`'s less: "this
  relay session has carried 60 MiB, and the relay ends it at 64 MiB; podssh cp copies more on new
  sessions"; `podssh ssh` runs it beside each try on the relay's road. Its 3 tests, on tokio's
  paused clock: `cargo test -p podssh-cli --lib -- ssh::near_cap`, 3 passed.
- The tests' server: each connection on a stream that a command can cut with no word
  (`crates/podssh-cli/tests/ssh_harness/cut.rs`); `cut N` (the status 0, N bytes, the cut) and
  `cut-eof N` (the EOF before the cut). `channel_eof`'s body moved to `ssh_harness/eof.rs`, as
  `mod.rs` was at 499 lines. Tests: `ssh_exit_status` (`cut 1000000`: 255 with the line within
  10 s; `cut-eof 1000000`: 0 and each byte) and `ssh_result` (`lost`, 255 and `status` 0 beside
  them; then `status` and 0): `cargo test -p podssh-cli --test ssh_exit_status --test ssh_result
  -- cut`, 2 and 1 passed; and each other test of the server's users, as each connection now runs
  on the cuttable stream: 1366 passed, 0 failed, 52 ignored (Unix, 2026-11-02, at the merge of T-460 to T-464, run in chunks of 15 targets, each chunk's binaries deleted after it, as the disk holds no more).
- The plant `t461-cut-is-status` (a cut read as its status; group `cli-tests`), `sh
  scripts/plant-each.sh --here t461-cut-is-status`: caught, the test of a cut after the status
  failed.
- The manual: the row of 255, the note of `--result-file`, the note of the keepalives (the line
  near the cap), and the session limits of the variables; `docs/cli.md` (the result file, and a
  bullet on the cut beside T-026's).
- The merge: clippy of `podssh-ssh` and `podssh-cli` with `-D warnings`, all targets: clean;
  `cargo fmt -p` of both. Waits for the checks of the release: the live run of the Prove through
  the live relay to railway.new (`head -c 70000000 /dev/zero` in 5 runs never 0 with fewer bytes,
  and `head -c 50000000 /dev/zero` 0 with each byte), 350 MB, more than a live test with its entry
  carries (AGENTS.md, section 6), and railway.new refused each login on 2026-11-02 (the bundle's
  L-02), so a target with a shell behind the relay is the release check's to name; the interop of the gate against OpenSSH and Dropbear (`scripts/interop.sh`, T-026's
  codes), which waits for the release's checks; and `cargo todo remap` of each file that the
  draft changed and an entry cites (`docs/cli.md`, `docs/STATUS.md`,
  `crates/podssh-ssh/src/io.rs`, `crates/podssh-ssh/src/io/msg.rs`,
  `crates/podssh-ssh/src/session.rs`, `crates/podssh-ssh/src/exec.rs`,
  `crates/podssh-ssh/src/persist.rs`, `crates/podssh-ssh/src/mux/msession.rs`,
  `crates/podssh-cli/src/man/notes_ssh_more.rs`, `crates/podssh-cli/src/man/facts.rs`,
  `crates/podssh-cli/src/ssh/mod.rs`, `crates/podssh-cli/tests/ssh_harness/mod.rs`): the draft
  moved their citations by hand.
- The Premise's quote of `crates/podssh-ssh/src/io.rs` reads at `582b1bf` now, the tree before
  the repair, as its line is gone.

# T-462: A `-J` hop whose channel opens and then carries nothing ends in a bare handshake timeout, and the open has no limit

**Source:** GitHub #86 (Nemo-010, 2026-11-02):
`podssh ssh -v -J USER@HOST USER@HOST 'echo via-jump'` against a Go SSH server logs in to the hop,
says "SSH handshake with HOST", and 60 s later "HOST: the SSH handshake did not finish within
60 s", 255; the issue reads it as a hop with no `direct-tcpip`. Read at `f8d15bf`.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A hop that takes the channel to the next hop and then carries nothing gives, after 60 s, a line
that names a handshake, and never the hop or its channel; with no `-v` nothing is said in the
60 s. A user debugs the destination, or the network. And the open of the channel waits for the
hop's answer with no limit.

## Premise

- Read: each later hop is reached on a `direct-tcpip` channel of the one before
  (`crates/podssh-ssh/src/run.rs`, lines 165-168 at `582b1bf`); the open waits for the hop's
  answer with no limit, and
  a refusal is named at once in the hop's words (`crates/podssh-ssh/src/forward.rs:19-21`), which
  `crates/podssh-cli/tests/jump_hop.rs:180` tests ("administratively prohibited").
- Read: "SSH handshake with" is said once the channel opened (`crates/podssh-ssh/src/run.rs:401`),
  and its limit, ConnectTimeout (60 s by default, `crates/podssh-ssh/src/options.rs:415`), gives a
  line with the next hop's label alone (`crates/podssh-ssh/src/run.rs:406-407`).
- Inferred, against the issue's reading: #86's hop opened the channel, as the handshake's line
  came, and nothing of an SSH server answered on it within 60 s. A hop with no `direct-tcpip`
  refuses the open, and podssh names that at once.
- Read: `--direct` marks the first byte that comes through a proxy, and a failure with none heard
  names the proxy (`crates/podssh-cli/src/ssh/transport.rs:108-134`, T-317); a hop's channel has no
  such mark.

## Approach

1. The open of a hop's channel has ConnectTimeout's limit, and its line names the hop and the
   target: "the hop HOP did not answer the open of a channel to DEST:PORT within 60 s".
2. `-v`: "the hop HOP opened a channel to DEST:PORT" once it opened.
3. The channel's stream marks its first byte, as `--direct`'s does. A handshake that runs out with
   nothing heard says "the hop HOP opened its channel to DEST:PORT, and no byte came on it within
   60 s: no SSH server answered behind the hop"; with a byte heard, the line of now.
4. `-v` says the wait: a line after 10 s with nothing from DEST through HOP, and each 10 s after.
5. Tests, in `crates/podssh-cli/tests/jump_hop.rs`: the harness's `direct-tcpip` to a listener of
   the test that reads and never writes, with `-o ConnectTimeout=3`, ends with 255 within 10 s and
   names the hop and its channel; a hop that never answers the open (a user of the harness whose
   server never answers `direct-tcpip`) gives the open's line after 3 s; the refused hop's test
   stays.

## Decision

The open's limit is ConnectTimeout, as for the handshake that follows it: one setting for the
whole reach of a hop. Lost: a limit of its own, which nobody set. The lines of the wait are for
`-v` alone, as each other line of the reach is: without `-v` podssh says nothing until it fails,
as OpenSSH does. Lost: a line at 10 s for each run, which a script's stderr would get in each slow
login.

- A channel that closes before any byte came names the hop too ("and it closed before any byte
  came"), as no SSH server answered behind it either: a login that heard nothing and failed before
  the limit is that case, and one that failed at the limit is #86's. The line of the login goes to
  `-v`. Lost: that line alone for a closed channel, "HOST: the connection closed unexpectedly",
  which names the destination as #86's line did.
- The reach lives in a module of its own, `crates/podssh-ssh/src/hop.rs`, beside `run.rs`, which
  stays under 500 lines; its stream marks the first byte as `--direct`'s mark of its proxy does,
  a copy of a few lines, as `podssh-ssh` cannot reach `podssh-cli`'s. Lost: a new class of
  `HopError` for a silent hop, which `cp`, `pipe` and `--persist` read: a silent hop is unreachable
  to them, as before.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib -- hop::tests
cargo test -p podssh-cli --test jump_hop
```

Planted: the first byte always marked as heard: the test of the silent channel fails, with the old
words.

## Done

Drafted 2026-11-02 by an agent, which built nothing; merged and measured by the main session the
same day.

- `crates/podssh-ssh/src/hop.rs`: `Reach`, the reach of each later hop: the open of its
  `direct-tcpip` channel within the hop's ConnectTimeout ("the hop HOP did not answer the open of a
  channel to DEST:PORT within N s"), `-v`'s "the hop HOP opened a channel to DEST:PORT", and the
  login on `Heard`, a stream that marks its first byte; while nothing came, `-v` says "nothing yet
  from DEST:PORT through the hop HOP, after N s" each 10 s; a failure to reach with nothing heard
  says "the hop HOP opened its channel to DEST:PORT, and no byte came on it within N s: no SSH
  server answered behind the hop" at the limit, else "and it closed before any byte came", and the
  login's own line goes to `-v`. `run.rs`'s `connect_hops` takes it for each hop after the first.
  Its 5 tests in `crates/podssh-ssh/src/hop_tests.rs` (the mark, a stream with nothing, the wait's
  lines on tokio's paused clock, the words of each failure, the open's line); `test-util` of tokio
  for `podssh-ssh`'s tests. `cargo test -p podssh-ssh --lib -- hop::tests`: 5 passed.
- The tests' server: a user `pass-mute-...` whose server never answers a `direct-tcpip` open
  (`ssh_harness/pass.rs`, `ssh_harness/forward.rs`'s `never`). Three tests in
  `crates/podssh-cli/tests/jump_hop.rs`, each with `-o ConnectTimeout=3`: a target behind the hop
  that reads and never writes (255 within 10 s, the line, and `-v`'s open), one that closes at once
  (the closed line), and the mute hop (the open's line after 3 s and before 10 s); the refused
  hop's test stays. `cargo test -p podssh-cli --test jump_hop` (Unix): 6 passed.
- The plant `t462-always-heard` (the mark set at the start; group `cli-tests`), `sh
  scripts/plant-each.sh --here t462-always-heard`: caught, the silent channel's test failed.
- The manual's note of `-J` (`notes_ssh_more.rs`), `docs/cli.md` (the destination's bullet),
  `docs/STATUS.md`.
- The merge: clippy of `podssh-ssh` and `podssh-cli` with `-D warnings`, all targets: clean; the
  whole suite of `podssh-cli`: 1366 passed, 0 failed, 52 ignored (Unix, 2026-11-02, at the merge of T-460 to T-464, run in chunks of 15 targets, each chunk's binaries deleted after it, as the disk holds no more). Waits: a live run against a Go server as
  #86's, which the tests' russh server stands in for, waits for T-460's harness of Go's x/crypto/ssh
  (`scripts/interop-go-ssh.sh`), whose server could take a mode with a hop's silent channel; and
  `cargo todo remap` of each file that the draft changed and an entry cites
  (`crates/podssh-ssh/src/run.rs`, `crates/podssh-cli/src/man/notes_ssh_more.rs`,
  `crates/podssh-cli/tests/ssh_harness/mod.rs`, `docs/cli.md`, `docs/STATUS.md`): the draft moved
  their citations by hand, and `crates/podssh-ssh/src/run.rs:183-195` in T-347's Premise
  (`TODO/roads.md`) by reading.

# T-463: A warning before the relay's idle cut, while the user can still act

**Source:** GitHub #98 (Nemo-010, 2026-11-02, a request): the relay ends a session after 180 s
with no payload; podssh says so once at the connect when keepalives are off, and after the cut;
`sleep 175` with `-o ServerAliveInterval=0` printed nothing between. It asks for a line at about
150 s of silence, the terminal's title with a pty, `--idle-warn SECONDS`, and `-q` to silence it.
Read at `f8d15bf`.
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A session that crosses the relay with keepalives off, or slower than the idle cut, gets no word
before the cut: a shell left idle, or a script that waits on a lock, is gone at 180 s, and the
first word is the cut's. A warning 30 s before would let the user press a key, or know why.

## Premise

- Read: the warning at the connect, on the relay's road when ServerAliveInterval is off or at least
  the cut (`crates/podssh-cli/src/ssh/resolve.rs:374-377`); after the cut, the relay's close with
  its remedy (`PodUtils/podssh:crates/podssh-ws/src/close.rs:88-90`). The cut is the relay's, from its limits
  (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:97-100`), counted on payload alone (`docs/relay.md:698`).
- Read: the relay stream counts the payload both ways
  (`crates/podssh-ssh/src/relay_stream.rs:133-137`), and keeps the time of the relay's last frame
  of any kind, keepalives among them (`PodUtils/podssh:crates/podssh-ws/src/session.rs:291-294`,
  `crates/podssh-ssh/src/relay_stream.rs:202`); it kept no time of the last payload before this
  entry's draft (read at `582b1bf`). So #98's
  reading that the client already knows the time of the last byte holds for no clock that the cut
  counts: russh's keepalive counts SSH's packets in.
- Read: the notice of a silent far end (T-302) has the places that this needs: the window's title
  with a pty on a terminal that keeps the stack of titles, taken back before the far end's next
  bytes, and none with `-q` or for output that goes elsewhere
  (`crates/podssh-ssh/src/notice/mod.rs:229-244`, `crates/podssh-ssh/src/notice/title.rs`).
- Read: with T-460, the default keepalives hold a quiet session on the servers of #83 too; the
  warning is for `ServerAliveInterval=0`, an interval at or above the cut, and `podssh proxy`
  under a client with none.

## Approach

1. The relay stream keeps the time of the last payload, either way, beside its count.
2. A watch of each session on the relay's road (`podssh ssh`, and `podssh proxy`, whose stderr its
   client shows): when the payload's age reaches the cut less the lead (30 s: at 150 s of 180),
   one warning, and none again until a payload crossed. With a pty on a terminal that keeps the
   title stack, in the title, as T-302's notice, taken back at the next payload; else one line on
   stderr: "the relay ends this session in 30 s, as nothing crossed it for 150 s: a key, or -o
   ServerAliveInterval below 180, keeps it".
3. `--idle-warn SECONDS`, the lead; 0 turns it off, and so does `-q`. The manual, the table of
   `podssh man --json`, `docs/cli.md`.
4. On a road with the relay's cut alone: not on `node://` (the layer's heartbeat), `--direct`, the
   iroh road or DERP.
5. Tests, on tokio's paused clock: no payload for 150 s gives the warning once; a payload at 140 s
   moves it; the title with a pty, and its return at the next byte; none with `-q`, none with 0.

## Decision

- A line on stderr also where stderr is no terminal: the agents and scripts that #98 names read
  stderr from a pipe, and a cut session is theirs too. T-302's notice stays out of a pipe, as it
  counts its seconds up; this one is a single line. Lost: a terminal alone.
- `--idle-warn SECONDS`, as #98 asks, with no `-o` keyword, as OpenSSH has none of it.
- The lead is 30 s, or a sixth of a shorter cut, which a relay's limits may give (T-342).
- The warning keeps nothing alive: podssh sends nothing that the user turned off. Lost: an
  SSH_MSG_IGNORE as the cut nears, which needs no reply and which each server ignores (RFC 4253,
  section 11.2): it would undo the `ServerAliveInterval=0` that the user set, and russh 0.65.0 has
  no call that sends one.
- The work goes by Q85 (2026-11-02: the testers' features go too), in the order of the work order.
- The title is T-302's: the warning goes there through the session's `Silence`, which the notice
  reads at its tick, where the session shows that notice in the title (`Silence::titled`); the
  notice of a silent far end takes the title's place when both stand, and the far end's next bytes,
  or a payload that the watch sees, take it down. Lost: a title of the watch's own, which would
  push the terminal's stack a second time beside the notice's, and write at no boundary of the
  output.
- The watch lives beside the run, as the line near the cap (T-461): a task of `podssh ssh` on the
  relay's road alone (no layer), and one of `podssh proxy` on the relay's end of its pipe, which
  keeps the same clock (`notice::idle::Crossed`). Not with `--persist` or `--upgrade` in this
  draft: the first attaches its shell again after the cut, and both reach the relay through runs of
  their own; a later entry may give them the watch. Lost: the watch inside the session's pump,
  which `podssh proxy` has none of.
- `--idle-warn` is parsed after the resolve, in `podssh ssh`'s run, as
  `crates/podssh-cli/src/ssh/resolve.rs` is at 500 lines; its value goes in
  `podssh_ssh::Options::idle_lead`. A value that is not a whole number of seconds is refused with
  64 before anything connects. Lost: a time with a unit (`30s`), as the flag's name says seconds,
  as `ConnectTimeout` does.
- For the operator to confirm (Q86): the live run goes to the operator's server of
  `PODSSH_THROUGHPUT_SSH`, which Q38 names for the throughput run, for 3 minutes with nothing
  sent: no test target of `AGENTS.md` gives a shell behind the relay's forward road (railway.new's
  service runs no command, GitHub's endpoint gives no session, a node has no idle cut). Lost: no
  live run, which leaves the Prove's line unchecked; and the loop of the live relay to a node of
  the session's own (T-157's cell), whose node:// leg has no idle cut, though its forward session
  has, and which a session could build later.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib -- notice::idle
cargo test -p podssh-cli --lib -- ssh::idle_warn
cargo test -p podssh-cli --test ssh_args -- idle_warn
cargo test -p podssh-cli --test proxy -- idle_warn
cargo test -p podssh-cli --test relay_live -- --ignored idle_warn
```

The live test, through the live relay with `-o ServerAliveInterval=0` and `sleep 200`, to the server
of `PODSSH_THROUGHPUT_SSH`: the line at about 150 s, then the cut's at 180 s, each once (`sleep 175`,
#98's, ends before the cut). Planted: the payload's time never moved: the test of a payload at 140 s
fails.

## Done

Drafted 2026-11-02 by an agent, which built nothing; merged and measured by the main session the
same day.

- `crates/podssh-ssh/src/notice/idle.rs`: `Crossed`, the time of the last payload (a count of
  milliseconds after its start, which clones share); `lead` (30 s, or a sixth of a shorter cut, or
  the one asked; none for 0; never at the cut); `Idle`, whose `at` waits until the cut less the
  lead, then warns once, and gives `Crossed` at the next payload; the words of the line and of the
  title; `watch`, the loop. Its 8 tests in `notice/idle_tests.rs`, on tokio's paused clock: the
  warning once at 150 s, a payload at 140 s moves it, a payload after it ends it, the watch ends
  with its session, the lead, the words, and the title up and down through a `Notice`.
  `cargo test -p podssh-ssh --lib -- notice::idle`: 8 passed.
- `crates/podssh-ssh/src/notice/mod.rs`: `Silence::set_idle` and `idle`; the notice puts the
  warning in the title at its tick where no notice of silence shows, takes it down with the far
  end's next bytes (which also end the warning) or once the watch says a payload crossed, gives the
  title's place to the notice of silence, and takes it back at its drop. The notice's other tests
  hold as before: `cargo test -p podssh-ssh --lib -- notice`, 15 passed, and
  `cargo test -p podssh-ssh --test silent_notice`, 5 passed.
- `crates/podssh-ssh/src/relay_stream.rs`: `RelayStatus::last_payload`, marked by each count of
  payload (a keepalive of the relay carries none). `podssh_ssh::Options::idle_lead`.
- `crates/podssh-cli/src/ssh/idle_warn.rs`: `lead_of` (whole seconds, 0 for none, else the refusal
  with its remedy), `spawn` for `podssh ssh` (none with `-q` or 0; the title through `Silence`
  where the session shows it there, else a line at INFO; aborted at the run's end, beside T-461's
  line near the cap) and `spawn_proxy` (a line on stderr). Its 2 tests. `cargo test -p
  podssh-cli --lib -- ssh::idle_warn`: 2 passed.
- The flag `--idle-warn SECONDS` on `ssh` (`flags/idle.rs`, `SshArgs::idle_warn`, once) and on
  `proxy` (`PROXY_FLAGS`, `Parsed::Proxy`, `ProxyArgs`); `podssh proxy` keeps the clock in the
  relay's end of its pipe (`pipe/relay.rs`, `carry_watched`). Tests: `tests/ssh_idle/mod.rs`, a
  module of `ssh_args.rs` (3: as typed, whole seconds, once) and `tests/proxy.rs` (1: it reaches
  the verb, and a bad value is 64). `cargo test -p podssh-cli --test ssh_args` (29 passed) and
  `cargo test -p podssh-cli --test proxy` (10 passed).
- The live test in `crates/podssh-cli/tests/relay_live.rs` (`--ignored`), which fails with no
  server named. Measured in its place, 2026-11-02, on this host: podssh's relay role (`podssh relay
  serve`, whose cut is the contract's 180 s with no payload) on the loopback in front of OpenSSH's
  sshd, and `podssh ssh -o ServerAliveInterval=0 HOST 'sleep 200; echo alive'` through it (a
  scratch script with throwaway keys, removed after): one line "the relay ends this session in
  29 s, as nothing crossed it for 150 s: a key, or -o ServerAliveInterval below 180, keeps it",
  then the role's close 1001 ("idle timeout") with its remedy, 255 after 180 s, and no "alive".
- The plant `t463-payload-never-moves` (group `resume`). `sh scripts/plant-each.sh --here
  t463-payload-never-moves`: caught, `a_payload_at_140_s_moves_the_warning` failed.
- The manual's notes of `ssh` (the keepalives) and `proxy`, the help of each row (and so `podssh
  man --json`), `docs/cli.md` (a bullet beside `--result-file`), `docs/STATUS.md`.
- The merge: rustfmt of `podssh-cli` (one call of `ssh/mod.rs` wrapped) and clippy of
  `podssh-ssh` and `podssh-cli` with `-D warnings`, all targets: clean after one repair (a slice
  of one clone in `idle_tests.rs`, `std::slice::from_ref`); the whole suite of `podssh-ssh`: 326
  passed, 0 failed, 1 ignored; the whole suite of `podssh-cli`: 1366 passed, 0 failed, 52 ignored (Unix, 2026-11-02, at the merge of T-460 to T-464, run in chunks of 15 targets, each chunk's binaries deleted after it, as the disk holds no more); `cargo todo remap` from the tree before the draft of each file that it changed.
  Waits: the live test through the live relay, to the server of `PODSSH_THROUGHPUT_SSH`, which this
  session has not (its target is a call for the operator to confirm, Q86); and the watch for
  `--persist` and `--upgrade` (Decision), for a later entry.

2026-11-15, the operator's ruling "the wide-area measurements run in a netem lab, a real path optional"
(`docs/decisions.md`): its live run of a session silent 3 minutes runs through the lab's shaped link to an sshd of the lab, with a proxy of the lab that holds an idle tunnel as the reporter's did. The lab is GitHub Actions' runner with `tc netem` on its loopback, as
`feel-netem.yml`, with podssh's own sshd and proxy behind a shaped link, and profiles of latency, jitter, loss and rate
that the entry names; it needs no secret. A run on the operator's real path (Q38) stays an optional extra, if
`PODSSH_THROUGHPUT_SSH` and `PODSSH_THROUGHPUT_KEY` are ever set; the record says that a lab shows no real
ISP's queues, middleboxes or NAT.

# T-464: A connection that ends right after the login reads as a refused session, or as a loss with no cause

**Source:** GitHub #104 (Nemo-010, 2026-11-02): against a stopped sandbox whose gateway
(`SSH-2.0-Go`) still logs in, `podssh ssh -v HOST 'echo hi'` says "the server refused to open a
session: Disconnected", on another run "...: Channel send error", then "the relay closed the
connection (code 1000): target closed", 255; four times in an afternoon, each time read as a fault
of the relay. GitHub #85 (the same day): the lost connection while `-R`'s forwards were asked for
names no cause. Read at `f8d15bf`.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

When the server ends the connection between the login and the first channel, podssh says that the
server refused a session, with russh's words; the server refused nothing. A refusal and a lost
connection read alike, so a user cannot tell a far host that has stopped from a server that
refuses a session, and debugs the relay.

## Premise

Read in russh 0.65.0, the version of the lock (cargo's registry), its `src/client/mod.rs`:
`channel_open_session` gives `SendError` when the connection's task went before the request
(lines 849-852), `Disconnect` when it went before the answer (lines 768-771), and
`ChannelOpenFailure` for the server's refusal alone (lines 765-766). So the words that #104 reads
as the server's are russh's.

- Read: each error of the session's open gives "the server refused to open a session", with
  russh's words after (`crates/podssh-ssh/src/session.rs`, lines 62-63 at `582b1bf`), and that
  open has no limit, where the exec's and SFTP's have one (`crates/podssh-ssh/src/exec.rs:85`,
  `crates/podssh-ssh/src/sftp/mod.rs:179`). `describe` reads `Disconnect` and `SendError` as a
  connection that closed (`crates/podssh-ssh/src/run.rs:477-479`); the session's open does not
  call it. The other opens give one line for each error alike (read at `582b1bf`:
  `crates/podssh-ssh/src/exec.rs` line 84, `crates/podssh-ssh/src/mux/msession.rs` line 65,
  `crates/podssh-ssh/src/sftp/mod.rs` line 170, `crates/podssh-cli/src/ping/far.rs` line 51).
- Read: the handler keeps the server's DISCONNECT in words, and russh's error
  (`crates/podssh-ssh/src/handler.rs:235`, `crates/podssh-ssh/src/handler.rs:253`); the open reads
  neither. The relay's close with 1000 comes as a line after the message
  (`crates/podssh-ssh/src/run.rs:108-111`).
- Read: the lost connection of `-R`'s requests names no cause
  (`crates/podssh-ssh/src/remote.rs`, lines 87-88 at `582b1bf`), where a lost session names
  russh's (`crates/podssh-ssh/src/session.rs:34-37`).

## Approach

1. One reading of an open's error, for each place that opens a channel after the login (the
   session, `-R`'s requests, the exec, SFTP, a control master's session, `ping`):
   `ChannelOpenFailure` is a refusal, in OpenSSH's words of its reason ("open failed:
   administratively prohibited"); `Disconnect`, `SendError` or a closed handle is a connection
   that ended: "the server ended the connection right after the login, before a session opened",
   with the server's own words when it sent a DISCONNECT, else russh's cause from the handler;
   then one line of what it may mean: "the far host may be stopped, the login may no longer be
   valid, or the server takes no more sessions".
2. The session's open within ConnectTimeout, as the exec's and SFTP's opens have their limits.
3. Tests: the tests' SSH server (`crates/podssh-cli/tests/ssh_harness/mod.rs`) gets a user whose
   server ends the connection when a session channel is asked for, and one whose server refuses
   it (administratively prohibited);
   `podssh ssh --direct` exits 255 with the line of each; and `-R` to a server that ends the
   connection at `tcpip-forward` names the cause.

## Decision

The words name what podssh knows, the order of the events, and then say what it may mean, with no
product's name: a sandbox is #104's case, not each server's. Lost: #104's own sentence ("the
sandbox may be stopped, the token expired"). The cause comes first and the reading second, so a
script that reads the first line gets the fact.

- The line of what it may mean is the message's second line, indented by two spaces, as the
  lines of a host key's refusal follow their first: one message, so the relay's close and the
  result file's class come after it as for each failure. Lost: a line of its own at INFO, which
  `-q` would hide while the error stays, and which would come before the cause.
- A refusal's words are OpenSSH's `reason2txt` (`openssh/openssh-portable:channels.c`, read
  through fetch.web.pkgforge.dev on 2026-11-02: "administratively prohibited", "connect failed",
  "unknown channel type", "resource shortage", else "unknown reason") after "open failed: ", as
  its client says "channel N: open failed: REASON"; a reason that russh does not know gives the
  server's words, made safe. A control master keeps its "Session open refused by peer" for a
  refusal, OpenSSH's words of a master.
- An exec whose connection ended is `ExecError::Lost`, no longer `Refused`: `podssh job` read a
  refusal as "runs no command for podssh job: it needs a shell", and `cp` as an answer of the
  server, where a link that broke is the fault (`crates/podssh-cli/src/job/far.rs:211`,
  `crates/podssh-cli/src/cp/byexec.rs:68-69`); `--persist`'s probe then connects again.
- The tests' server ends the connection in two ways: a DISCONNECT with words (`gone-said-...`,
  #104's gateway as a server that says why) and a cut with no word (`gone-...`, through T-461's
  stream), each at the open, whose reply it holds unanswered, as a drop of it would refuse.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib -- unopened::tests
cargo test -p podssh-cli --test ssh_exit_status -- after_login
```

Planted: the refusal's words for each error, as now: the test of the user whose server ends the
connection fails.

## Correction

Read with T-460's draft in the tree, 2026-11-02:

- The lost connection of `-R`'s requests names its cause there already: the server's words of a
  DISCONNECT, else russh's error (`lost_while_asked`, `crates/podssh-ssh/src/remote.rs:135-145`),
  as T-460's Approach item 4 took this entry's reading. Here `-R` keeps that line, and gets the
  test of Approach item 3.
- The lock's russh is `vendor/russh` there, crates.io's 0.65.0 with T-460's patch, which adds 5
  lines to `src/client/mod.rs` above that code: the code that the Premise reads in cargo's copy is
  at `vendor/russh/src/client/mod.rs:1079-1082` (`SendError`), `vendor/russh/src/client/mod.rs:989-992`
  (`Disconnect`) and `vendor/russh/src/client/mod.rs:979-980` (`ChannelOpenFailure`).
- russh closes the queue of the connection's requests before it calls the handler's
  `disconnected` (`vendor/russh/src/client/mod.rs:1653-1662`): an open that fails with
  `SendError` can come before the handler kept the cause. The reading waits for the cause, half a
  second at most.
- `ChannelOpenFailure::Other` keeps the server's words of a reason that russh does not know
  (`vendor/russh/src/lib_inner.rs:414`); the known ones keep none.

## Done

Drafted 2026-11-02 by an agent, which built nothing; merged and measured by the main session the
same day.

- `crates/podssh-ssh/src/unopened.rs`: `read` gives `Refused` (russh's `ChannelOpenFailure`, in
  OpenSSH's words of its reason), `Ended` (`Disconnect`, `SendError`, `HUP`, `RecvError`, an
  unexpected EOF, or a closed handle; with the server's words of its DISCONNECT, else russh's
  cause, after a wait of 500 ms at most for the handler to keep one, `handler::cause_kept`) or
  `Other`; `words` says "the server refused to open WHAT: open failed: REASON", or "the server
  ended the connection right after the login, before WHAT opened: CAUSE", then "  the far host
  may be stopped, the login may no longer be valid, or the server takes no more sessions". Its 3
  tests. `cargo test -p podssh-ssh --lib -- unopened::tests`: 3 passed.
- The session's open (`session.rs`, `open_session`) within ConnectTimeout, with those words; the
  exec's (`exec.rs`: a refusal stays `Refused`, an ended connection is `Lost`), SFTP's
  (`sftp/mod.rs`), a control master's session (`mux/msession.rs`) and `podssh ping`'s
  (`crates/podssh-cli/src/ping/far.rs`) read the same way. `-R` keeps T-460's line.
- The tests' server (`crates/podssh-cli/tests/ssh_harness/gone.rs`): `gone-said-...` (a
  DISCONNECT at the session's open), `gone-...` (a cut at it, with no word), `gone-fwd-...` (a
  DISCONNECT at `tcpip-forward`) and `nosession-...` (administratively prohibited); each other
  user's session opens, and its `tcpip-forward` is refused, as before. Four tests in
  `crates/podssh-cli/tests/ssh_exit_status.rs` (`..._after_login_...`): 255 and the order of the
  events with no "refused"; 255 with no words; the refusal's reason, with no line of what it may
  mean; and `-N -R` with the server's words. `cargo test -p podssh-cli --test ssh_exit_status`
  (Unix): 9 passed, the four among them; each test of the server's other users, as each session's
  open and each `tcpip-forward` now pass `gone.rs`: the whole suite below.
- The plant `t464-ended-is-refused` (the session's open says the refusal's words for each error
  again; group `cli-tests`). `sh scripts/plant-each.sh --here t464-ended-is-refused`: caught, 3 of the 4 tests failed.
- The manual's row of 255, `docs/cli.md` (a bullet beside T-461's), `docs/STATUS.md`.
- The merge: rustfmt and clippy of `podssh-ssh` and `podssh-cli` with `-D warnings`, all targets:
  clean; the tests of `cp`, `job` and `--persist` whose server ends a connection at an exec, which
  now read `Lost` where they read `Refused`, and the whole suite of `podssh-cli`: 1366 passed, 0 failed, 52 ignored (Unix, 2026-11-02, at the merge of T-460 to T-464, run in chunks of 15 targets, each chunk's binaries deleted after it, as the disk holds no more);
  `cargo todo remap` from the tree before the draft of each file that it changed and an entry
  cites, in place of the draft's moves by hand. Waits: a live run against a far host that stops
  behind a gateway, as #104's, which no test target gives.

# T-500: A destination with no user name is refused when `USER`, `LOGNAME` and `USERNAME` are unset, where OpenSSH reads the user database

**Source:** the report of the operator's testing agents, a black-box test of `v1.0.0` (`35a0d19`)
on a Debian 13 guest with a curated environment, 2026-11-02: its issue 01 (`01-no-user-name.md`)
and its ledger's L-01. `env -u USER -u LOGNAME -u USERNAME podssh ssh --direct 127.0.0.1 'id -un'`
exits 64 with "no user name: give one with user@host or -l USER", and so do `cp`, `mv`, `scp`,
`sftp`, `health`, `ping`, `run`, `each`, `containers` and `job`; OpenSSH 10.0p2 on the same host
logs in as the uid's entry of `/etc/passwd`, and podssh with `-l agent` does too. Read at
`01e371e`.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

An agent's harness, `env -i`, `docker exec` with an environment of its own and many runners start
podssh with none of the three variables, and the process still runs as a uid with an entry in
`/etc/passwd`. Each command that logs in then refuses a destination with no user name (64), the
one that a hosted service prints (`ssh railway.new`) among them, and the user does not know which
name to give. OpenSSH on the same host connects.

## Premise

- Read: the local user is `USER`, else `LOGNAME`, else `USERNAME`, else `root` for uid 0 alone
  (`crates/podssh-cli/src/ssh/resolve_env.rs:40`, `crates/podssh-cli/src/ssh/resolve_env.rs:63-70`);
  with none, a destination with no user, no `-l` and no `User` is refused
  (`crates/podssh-cli/src/ssh/resolve.rs:229`), and so is a jump host
  (`crates/podssh-cli/src/ssh/jump.rs:273-274`). Each verb of the report resolves its destination
  there, so one change serves all eleven.
- Read: the manual says that podssh never reads the user database
  (`crates/podssh-cli/src/man/facts.rs:222-225`); the reason is in
  `docs/target-environment.md:37-44`: on hosts with no passwd entry, OpenSSH's tools exit 255 ("No
  user exists for uid 0"), so podssh takes the name from the environment. The rule is no row of
  `docs/decisions.md`; T-222 (on hold) says the same of the shell of `podssh serve`.
- Read: the same name is `%u`, `Match localuser` (`crates/podssh-cli/src/ssh/config/matching.rs:113`),
  the nick of `chat`, and the default comment of `keygen`, "never from the user database"
  (`crates/podssh-cli/src/man/notes_keygen.rs:68-69`).
- Read, against the report: the README of this repository holds no prompt with `ssh railway.new`
  (no line of `README.md` names Railway, at `01e371e` and at `35a0d19`); that one-liner is
  Railway's own page. Its L-02, Railway's refusal of each login of the day, is the service's state,
  as `docs/STATUS.md` records in the row of `podssh ssh node://`, and no defect of podssh.

## Approach

1. `PODSSH_USER` first, then the three variables (Q68), then the name of the effective uid's entry, when the host has one: on
   Linux and the BSDs the first line of `/etc/passwd` whose uid field is the euid, read as a file
   (no NSS, which a static binary lacks); on macOS `getpwuid_r`. A file that is missing or
   unreadable, or that has no such line, gives no name and no error, so a host with no entry is as
   now. uid 0 with no entry stays `root`. A variable that is set still wins.
2. With no name from any of them, the refusal says what was read and what to do: "no user name:
   PODSSH_USER, USER, LOGNAME and USERNAME are not set, and uid 1000 has no entry in
   /etc/passwd: give user@host, -l USER, PODSSH_USER, or User in ssh_config".
3. `-v` says once where the name came from: "the user name agent is uid 1000's entry in
   /etc/passwd, as USER, LOGNAME and USERNAME are not set".
4. One function gives the name to each user of it: the login, the tokens, `Match localuser`, the
   nick of `chat` and the comment of `keygen`. The manual's VARIABLES (`USER`), the notes of
   `keygen` and `docs/target-environment.md` say the new order.
5. Tests: the function over the text of a passwd file and a uid: the entry's name; no line for
   the uid, a line with too few fields, an empty file: none, and the refusal's words; uid 0 with no
   entry: `root`. In `crates/podssh-cli/tests/ssh_args.rs`, `podssh ssh -G` with the three
   variables removed gives the entry's name as its `user` line, on a Unix host that has one.

## Decision

Recommendation, for the operator to rule, as the manual and `docs/target-environment.md:42-44`
state "never the user database" as a rule: read the entry last, after the variables, and go on without
it. The rule's reason holds: a host with no entry gives the refusal of now, and nothing fails where
an entry is missing, which is where OpenSSH fails. Lost: a new variable, `PODSSH_USER` (the report's
third way): `USER` is the variable that each tool reads, and `PODSSH_SSH_CONFIG` with `Host *` and
`User NAME` already sets a name once for a harness. Lost: the refusal alone with better words (its
second way): the name that it would print is the entry's, which it would read anyway.

**Ruled, Q68 (2026-11-02):** the entry last, and `PODSSH_USER` too, against the loss above: `PODSSH_USER` names the login first, then `USER`, `LOGNAME` and `USERNAME`, then the entry. The Approach says it.

The draft's calls (2026-11-02), where the ruling left a choice:
- The effective uid, as Q68 says. Lost: the real uid, which OpenSSH's `ssh` reads: the two differ
  in a setuid run alone, and podssh is never one.
- On macOS `getpwuid_r` first, then `/etc/passwd` as a file, which holds the system's own accounts
  (rule 7, a fallback). Lost: `getpwuid_r` alone. On Linux and the BSDs the file alone, as Q68
  says: a static binary has no NSS.
- The file's lines as the C library reads them: a comment, a line of NIS (`+`, `-`), a line of
  fewer than 7 fields and a name with a blank or a control character are passed over, and the
  first entry of the uid wins; at most 16 MiB is read. A file that is missing or unreadable gives
  no name and no error.
- The refusal names `USER` as a variable, as Q68 says it names `-l`, `PODSSH_USER` and `USER`: "no
  user name: PODSSH_USER, USER, LOGNAME and USERNAME are not set, and uid 1000 has no entry in
  /etc/passwd: give user@host or -l USER, set PODSSH_USER or USER, or set User in ssh_config". Lost:
  the Approach's "give user@host, -l USER, PODSSH_USER, or User in ssh_config", where `USER` reads
  as `-l`'s placeholder alone. A jump host's refusal has the same facts and no `-l`, which is the
  destination's in OpenSSH.
- The line of `-v` names the local user name ("the local user name agent is uid 1000's entry in
  /etc/passwd, as PODSSH_USER, USER, LOGNAME and USERNAME are not set"), whether the login or only
  `%u` takes it. Lost: the Approach's "the user name", which reads as the login's when `-l` gives
  another.
- The nick of `chat` and of `chat --irc` takes the one function, so uid 0 with no variable is
  `root` there too, where it was `podssh`. Lost: `podssh` for chat alone, two rules for one name.
  `doctor`'s line of the user database reads the four variables and names `PODSSH_USER` and `USER`.
- `resolve.rs` was at 500 lines: the relay road's CA trust is `tls_trust`, the same code, which made
  the room for the line of `-v`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib ssh::resolve_env
cargo test -p podssh-cli --test ssh_args -- user_database
```

Planted: the entry never read: the test of a host with no variables fails with the old refusal.

## Done

Drafted on 2026-11-02 by a drafting agent, which built nothing; merged and measured by the main
session on 2026-11-03. The Premise and the Decision read the tree at
`582b1bf`; their citations name the lines that this change rewrote.

- `crates/podssh-cli/src/ssh/resolve_env.rs`: `local_user()`, the one function of the local user's
  name (`PODSSH_USER`, `USER`, `LOGNAME`, `USERNAME`, then the euid's entry, then `root` for uid 0),
  with `UserFrom` (where it came from), `Env::login_user` (the name or the refusal) and
  `Env::user_note` (the line of `-v`). `Env` gains `user_from`. Its tests are
  `crates/podssh-cli/src/ssh/resolve_env_tests.rs`: the passwd text and a uid, the variables' order,
  the fallbacks, the refusal's and the note's words. `cargo test -p podssh-cli --lib ssh::resolve_env`: 6
  passed.
- `crates/podssh-cli/src/ssh/resolve.rs` and `crates/podssh-cli/src/ssh/jump.rs` refuse through
  `login_user`; the note joins the notes of `-v`. `crates/podssh-cli/src/ssh/tokens.rs` (`%u`),
  `crates/podssh-cli/src/chat/args.rs`, `crates/podssh-cli/src/chat/irc/plan.rs`,
  `crates/podssh-cli/src/keygen.rs` (its comment, through `Env::from_process`) and
  `crates/podssh-cli/src/doctor/unix.rs` take the same name. `Match localuser` takes it through
  `Env::user`, as before.
- `crates/podssh-cli/tests/ssh_user/mod.rs`, a module of `tests/ssh_args.rs`: resolved, the entry is
  the login with its line of `-v`, and a host with none refuses the destination and a jump host
  with 64; against the binary on Unix, `podssh ssh -G` with the four variables removed prints the
  euid's entry as its `user` line (as root it runs the binary as another uid of `/etc/passwd`, as
  uid 0 falls back to `root` anyway), and `PODSSH_USER` beats `USER`. `cargo test -p podssh-cli
  --test ssh_args -- user_database`: 3 passed, on Linux as root (uid 0), so the binary ran as
  another uid of `/etc/passwd` from `target/`; the whole `ssh_args`, 32 passed. macOS and Windows:
  CI's build at the push.
- The manual: `PODSSH_USER` joins the row of `USER`, `LOGNAME` and `USERNAME` in ENVIRONMENT
  (`crates/podssh-cli/src/man/facts.rs`), with the order, the refusal and `-v`; the notes of
  `keygen` (`crates/podssh-cli/src/man/notes_keygen.rs`). `cargo test -p podssh-cli --lib
  man::`, 37 passed, and `cargo test -p podssh-cli --test man_page`, 10 passed.
- `docs/target-environment.md` ("No user database"): the user database last, nothing fails with no
  entry; `docs/cli.md` (`%u`, and the comment of `keygen`).
- Planted: `scripts/plants/t500-entry-never-read.plant`, the file of the user database renamed to
  one that does not exist. `sh scripts/plant-each.sh --here t500-entry-never-read`: caught, the test of
  the binary failed.
- The merge: `cargo todo remap` from the tree before the draft of each file that it changed, in
  place of its text diff; rustfmt of `podssh-cli` (`%u` of `tokens.rs`) and clippy of `podssh-cli`
  with `-D warnings`, all targets, on Linux: clean; macOS and Windows: CI's build at the push.
# T-501: `--su` waits for ever when its password cannot be given: a cancelled `SSH_ASKPASS` leaves su waiting, and podssh with it

**Source:** the report of 2026-11-02 (T-500's Source): its issue 02 (`02-su-hang.md`) and its
ledger's L-03, L-05 and L-11. With an `SSH_ASKPASS` that exits 1 and `SSH_ASKPASS_REQUIRE=force`,
`podssh ssh --direct --su agent@127.0.0.1 'id -un'` prints "the password for the remote command:
cancelled" and runs on: killed at 30, 45, 150 and 180 s, with the far `su -c` still waiting for its
password; `--sudo` with the same helper ends with 1 in 1 s, and so does OpenSSH with `su -c`. With
no helper and no terminal, `--su` says at once that podssh may ask none, and ends 30 s later with
255 (L-05). Read at `01e371e`.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

An agent whose askpass helper fails (a call of `pass`, `gpg` or a keychain, a helper that cannot
run) gets a run that never ends, after a line that reads like an end. That breaks the README's
promise for a host with no terminal: podssh never waits for input that cannot come. With no helper
the run ends, but 30 s after the line that gave the reason, with a line that says the command never
asked.

## Premise

- Read: `su` reads a terminal alone, so `--su` asks for a pty, and `--sudo` for none
  (`crates/podssh-cli/src/ssh/elevate.rs:32-36`); `sudo -S` reads the channel
  (`crates/podssh-ssh/src/elevate.rs:1-10`).
- Read: at su's prompt, podssh drops the deadline of the start and asks on a thread
  (`crates/podssh-ssh/src/elevate.rs:345-349`). A cancelled answer (a helper that exits not 0 is
  `Cancelled`, `crates/podssh-ssh/src/prompt.rs:27-31`), and each other failure of the question,
  give a line and the end of the channel's input, and no new deadline
  (`crates/podssh-ssh/src/elevate.rs:378-384`); with no deadline the wait has no end
  (`crates/podssh-ssh/src/elevate.rs:234-239`, `crates/podssh-ssh/src/elevate.rs:355-361`).
- Inferred, from the report's controls: the end of the input stops `sudo -S`, whose stdin is the
  channel, and does not reach `su`, which reads the pty: OpenSSH's server takes the EOF of a pty's
  channel and keeps the pty open, so su waits, and podssh with it.
- Read: with no way to ask, podssh says so, ends the input and keeps the deadline
  (`crates/podssh-ssh/src/elevate.rs:337-344`); at 30 s its line says that the command "neither
  asked for a password nor started" (`crates/podssh-ssh/src/io.rs:394-398`), though it asked.
- Read: the tests run `--su` with a right and a wrong password, and with no helper that fails
  (`crates/podssh-cli/tests/ssh_sudo.rs:202-264`).
- Read (L-11): `--sudo` under a `NOPASSWD` rule sends no password, by design
  (`crates/podssh-ssh/src/elevate.rs:6-7`); no change.

## Approach

1. One end for each answer that cannot be sent (a cancelled question, a helper that failed or did
   not run, a thread that ended, and no way to ask): with `--su`, the pty's own end of the line
   that su reads, Ctrl-U then Ctrl-D, so that su's read ends and su refuses with its own words and
   status, as `sudo -S` does at the end of its stdin; then the channel's EOF, as now.
2. After that end, the deadline of 30 s again: a su that does not end gives 255 within it, with a
   line that says what podssh did ("su did not end within 30 s after podssh sent it no password:
   the helper was cancelled"), and podssh closes the channel, so that the far su gets its hangup.
3. The line of a failed helper names the cause: "the password for the remote command: SSH_ASKPASS
   exited 1, so podssh sends su no password"; the line of the 30 s says that the command asked,
   when it did.
4. With no way to ask (BatchMode, or no terminal and no helper), the same end at once: su's
   refusal, not a wait of 30 s.
5. Tests in `crates/podssh-cli/tests/ssh_sudo.rs`, against the harness's su: a helper that exits 1
   ends `--su` within 10 s with not 0 and the new line; no helper and no terminal ends within 10 s;
   `--sudo` with the same helper keeps its 1; a su of the harness that ignores Ctrl-D gives 255
   within the 30 s, with the line of step 2. In `scripts/interop-sudo.sh`, `--su` with a failing
   helper against OpenSSH's server ends with not 0, and no `su` of the test runs after it.

## Decision

- su's own refusal and status, as `--sudo` gives sudo's. Lost: 255 at once (the report's second
  reading), which hides whether su refused; 255 stays for a su that does not end.
- A cancelled helper sends no password: its output is no answer, as OpenSSH reads it. Lost: send
  what the helper wrote (the report's first reading).

The draft's calls (2026-11-02), where the Approach left a choice:
- su's two keys are the ones of the modes that podssh asked for the pty with (`VKILL`, `VEOF`),
  else the pty's defaults, Ctrl-U and Ctrl-D; a key that the modes turned off is not sent, and a
  session whose pty was not granted gets none, as the channel's EOF reaches su's stdin there. Lost:
  Ctrl-U and Ctrl-D always: a local terminal with other keys gives the far pty those, and su would
  read the two bytes as a password, a failed login in the far host's log.
- The line of a helper that failed names how it ended: `PromptError` gains `Exited` ("SSH_ASKPASS
  exited 1"), where it was `Cancelled` ("cancelled"). The other questions of podssh (password
  authentication, keyboard-interactive, the host key, `keygen`) say the same words now. Lost: the
  variant `Cancelled` with a new text alone, which could not say "exited 1" or a signal.
- sudo's second prompt (a refused password) gets the same time to end as a password that was not
  sent, with a line of its own ("sudo refused the password, and did not end within 30 s after podssh
  ended its input"), where it kept the time of the check of its password. Lost: no change there,
  whose line said that sudo had not asked again, after it had.
- At the time that ran out podssh closes the channel before it ends with 255, so that OpenSSH's
  server hangs up the far su's pty. Lost: the end of the connection alone, which does the same a
  moment later, with nothing said to the server.
- The interop check installs util-linux's su (`util-linux-login`) in the build image and gives root
  a password of the run, so that su asks podtest for one; with no su that asks, the check says
  `env`. Lost: busybox's su, which runs only where it is setuid, and the image does not say.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib elevate
cargo test -p podssh-cli --test ssh_sudo
```

Planted: no deadline after the end, as now: the test of the su that ignores Ctrl-D runs past its
limit and fails.

## Done

Drafted on 2026-11-02 by a drafting agent, which built nothing; merged and measured by the main
session on 2026-11-03. The Premise read the tree at `582b1bf` with the draft
of T-500, which none of its files changed; its citations name the lines that this change rewrote.
The harness's su took the channel's EOF as a refusal, which OpenSSH's server never gives su, so the
tests could not see the wait; it now reads its pty's keys and waits on at the EOF.

- `crates/podssh-ssh/src/elevate.rs`: `end_keys` (the two keys of su's pty, from the modes that
  podssh asked for); `Elevated` keeps them and a `Phase`, and one `end` sends them, then the EOF,
  then gives the command `WAIT` to end: for a question that failed, a helper that exited not 0 or
  could not run, a thread that ended, no way to ask (at once), and sudo's second prompt. The line
  of a time that ran out says what podssh did (`expired_line`). `crates/podssh-ssh/src/session.rs`
  passes the pty's modes and whether it was granted. `crates/podssh-ssh/src/io.rs` closes the
  channel when the time ran out. `crates/podssh-ssh/src/prompt.rs`: `PromptError::Exited`, how the
  helper ended. Tests in `crates/podssh-ssh/src/elevate_tests.rs`: the keys of su's pty, and the
  lines. `cargo test -p podssh-ssh --lib elevate`: 7 passed.
- The harness (`crates/podssh-cli/tests/ssh_harness/sudo.rs`, `mod.rs`, `far.rs`): su reads Ctrl-U
  and Ctrl-D as a pty in canonical mode, and refuses at its end of file; the channel's EOF leaves it
  waiting, as OpenSSH's server does; the su of a user `su-deaf-...` ignores both. Tests in
  `crates/podssh-cli/tests/ssh_sudo.rs`, each run within a limit: a helper that exits 1 ends `--su`
  within 10 s with su's refusal (1) and the new line; BatchMode with no helper ends within 10 s, and
  no line says that the command asked nothing; `--sudo` with that helper keeps its 1; the deaf su
  gives 255 within 45 s with "su did not end within 30 s after podssh sent it no password: SSH_ASKPASS
  exited 1". `cargo test -p podssh-cli --test ssh_sudo`: 9 passed on Linux; macOS and Windows (the
  helper a `.cmd` there): CI's build at the push.
- `scripts/interop-sudo.sh`, `sudo.su_cancelled` (`env-allowed` in `scripts/interop-baseline.txt`):
  `--su` with a helper that exits 1 against OpenSSH's sshd and util-linux's su: not 0 within 25 s,
  one question, the line of the helper, and no `su -c` of the run left in `/proc`. Waits for the build image, which this
  host's Docker did not run: the gate's step `release` at the push, which runs
  `scripts/interop.sh` and `cargo todo interop`, and says whether Alpine's `util-linux-login` gives
  a su that asks.
- Planted: `scripts/plants/t501-no-deadline-after-end.plant` (the Prove's: no time to end, the deaf
  su's test fails at its limit), `scripts/plants/t501-no-end-keys.plant` (no keys: the helper's test
  fails, 255 after 30 s) and `scripts/plants/t501-su-interop-no-end-keys.plant` (the same, against
  sshd: `sudo.su_cancelled` fails). `scripts/plants/t032-sudo-at-once.patch` moved with
  `Elevated::new`. `sh scripts/plant-each.sh --here t501-no-deadline-after-end t501-no-end-keys`:
  both caught (the deaf su's test and the helper's test failed). `t501-su-interop-no-end-keys` and
  `t032-sudo-at-once` (group `ssh-pty`, the static build of the image): `plants.yml` run 41560470075
  at a003af3, "plant-each: 5 caught, 0 missed, 0 stale"; `t501-su-interop-no-end-keys` failed
  `sudo.su_cancelled` (exit 255 in 30 s) and `t032-sudo-at-once` failed `sudo.nopass`.
- The manual (`crates/podssh-cli/src/man/notes_ssh.rs`, the note of `--sudo` and `--su`) and
  `docs/cli.md` say what a password that cannot be given does. `cargo test -p podssh-cli --test
  man_page`: 10 passed.
- The merge: the harness's end of input had moved to `ssh_harness/eof.rs` (T-461), so the draft's
  change of `mod.rs` went there. `cargo todo remap` from the tree before the draft, in place of its
  text diff; rustfmt and clippy of `podssh-ssh` and `podssh-cli` with `-D warnings`, all targets,
  on Linux: clean; macOS and Windows: CI's build at the push.
# T-503: The direct road dials a host name that the relay road refuses, and refuses a blank only at the dial, with 255

**Source:** the report of 2026-11-02 (T-500's Source): its issue 04 (`04-each-whitespace.md`), the
first part, and its ledger's L-19. `a$b`, `a!b` and `a/b` are refused with 64 through the relay
("\"a$b\" is not a host name ('$' is not allowed)"), and end with 255 with `--direct`, where `a$b`
reached the proxy as `CONNECT a$b:22`. The road decides which names are legal, and the direct road
is the one that a user falls back to when the relay is down. Read at `01e371e`.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On the direct road (`--direct`, and the fallback once the relay hosts failed), podssh passes `$`
and `!` to the proxy or the resolver, and refuses a blank or a `/` only when it dials, with 255,
the code of a network failure. A script that assembles a name badly gets a dial, where the relay
road gives 64 before anything connects.

## Premise

- Read, against the report: the check of the relay road is podssh's own, before anything connects
  (`crates/podssh-cli/src/ssh/resolve.rs:324`, with `crates/podssh-ws/src/names.rs:10-32` and
  `crates/podssh-ws/src/names.rs:37-45`: letters, digits, `.`, `-` and `_`, or an IPv6 literal),
  not the relay's.
- Read: on the direct road, the destination is checked for an empty name and a first `-` alone
  (`crates/podssh-cli/src/ssh/hop.rs:104-112`), then at the dial for a blank, a control character,
  `/`, `?`, `#` and `@` (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:346-354`, from
  `PodUtils/podssh:crates/podssh-ws/src/dial.rs:225`), which ends with "invalid destination" and 255. Inferred: the
  report's `a/b` with `--direct` is that refusal, which its table counts as a dial; `a$b` and `a!b`
  reach the proxy.
- Read: OpenSSH 10.0p2 refuses a destination that holds one of the characters of its
  `valid_hostname` (quotes, a backquote, `$`, `\`, `;`, `&`, `<`, `>`, `|`, parentheses, braces and
  a comma), a blank or a control character, with 255 before it connects
  (`openssh/openssh-portable:ssh.c`, at its tag `V_10_0_P2`); it takes `!`, `/` and each byte above
  127.
- Read: the relay road's check reads the host that is dialed, after `HostName`
  (`crates/podssh-cli/src/ssh/resolve.rs:324`).

## Approach

1. One check at the resolve, for each road, of the host that is dialed and of the first hop of
   `-J`: what `check_target` takes, and on the direct road also an IPv6 literal with a zone
   (`fe80::1%eth0`), which only a dial from this host can use; else 64 before anything connects,
   in the relay road's words. A name with a byte above 127 is refused with the advice of its ASCII
   form (`xn--`).
2. The check at the dial stays, the second line of defence for each other caller of
   `podssh_ws::dial`.
3. Each verb that resolves a destination gets it (`ssh`, `cp`, `mv`, `scp`, `sftp`, `run`, `each`,
   `job`, `health`, `ping`, `containers`, `edit`, `session start`); `pipe`'s `tcp:` and `ssh:` take
   their hosts through the same function.
4. Tests in `crates/podssh-cli/tests/ssh_args.rs`: `a$b`, `a!b`, `a/b` and a blank, with
   `--direct` and without: 64, and no dial (with `PODSSH_OFFLINE` set, a dial would say so);
   `fe80::1%eth0` with `--direct` passes the check, and through the relay it is refused, as now.

## Decision

The relay road's rule on each road, as the report asks, with the zone of a link-local address on
the direct road. Lost: OpenSSH's shorter list, which lets `!` and `/` go to the resolver or the
proxy, which refuse them later with 255; no name of DNS holds them. Lost: a name in Unicode on the
direct road: a proxy takes a CONNECT in ASCII, and podssh has no IDNA of its own; the line names
the `xn--` form.

The draft's calls (2026-11-02), where the Approach left a choice:
- For the operator to confirm (Q86): each host after the first, a later hop of `-J` and the
  destination behind it, is checked too, on each road, by the direct road's rule, as the hop
  before it dials it (so a zone there is that hop's). The relay road checked the first hop alone,
  so `-J bastion 'a$b'` reached the jump host, whose refusal ended the run with 255. OpenSSH
  applies its list to the destination of its command line whatever `-J` gives, and its jump
  process is an `ssh` of its own for each hop (not measured here). Lost: the first hop alone,
  which the Approach's words allow, and which leaves a `$` behind a jump host to the far server.
- The zone of an IPv6 literal is letters, digits, `.`, `-` and `_`, at most 64 characters, on any
  IPv6 literal, as the system's resolver takes it. Lost: a zone on a link-local address alone: a
  multicast address takes a zone too, and the resolver is the judge of the rest. Through
  `HTTPS_PROXY` the zone goes in the `CONNECT` as before, for the proxy to refuse.
- `pipe`'s `tcp:` and the target of `ssh:` keep the relay's rule of their parser
  (`crates/podssh-cli/src/proxy.rs:384`, before anything starts), so `tcp:` takes no zone; the hops
  of `ssh:` get the new check, through the resolve of `podssh ssh`. Lost: a zone for `tcp:` too:
  that parser is `podssh proxy`'s as well, whose target the relay dials.
- A host in a refusal is shown as it is typed when each of its characters prints as itself, else
  in quotes with its escapes, so that a blank or a control character is seen. `-4` and `-6` with
  `--direct` are refused in the same new file, with the same words, which made the room in
  `resolve.rs`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib names
cargo test -p podssh-cli --test ssh_args -- host_name
```

Planted: the direct road's check removed: `a$b` with `--direct` reaches the dial, and the test
fails.

## Done

Drafted on 2026-11-02 by a drafting agent, which built nothing; merged and measured by the main
session on 2026-11-03. The Premise read the tree at `582b1bf` with the drafts
of T-500 and T-501; its citations name the lines that this change rewrote. Found while drafting:
with `-J`, the relay road checked the first hop alone, and no road checked a later hop or the
destination behind it.

- `crates/podssh-ws/src/names.rs`: `check_direct_target` (what `check_target` takes, or an IPv6
  literal with a zone), and `check_host` names the ASCII form (`xn--`) for a character beyond
  ASCII; tests of both roads' names in the file. `cargo test -p podssh-ws --lib names`: 20 passed.
- `crates/podssh-cli/src/ssh/dialed.rs`, new: the first hop by its road's rule (the relay's, the
  direct road's, or none for a tunnel), each host after it by the direct road's, with the refusals
  in the relay road's words ("cannot reach a$b directly: ..."); `direct` also refuses `-4` and `-6`,
  moved from `resolve.rs`. `crates/podssh-cli/src/ssh/resolve.rs` calls it on the relay road, the
  direct road and behind a tunnel's first hop, before anything connects; each verb that resolves a
  destination gets it there. The check of `podssh_ws::dial` stays. Tests in the file.
  `cargo test -p podssh-cli --lib ssh::dialed`: 1 passed; `--lib ssh::`, 89 passed.
- `crates/podssh-cli/tests/ssh_hostname/mod.rs`, a module of `tests/ssh_args.rs`: `a$b`, `a!b`,
  `a/b`, a blank, a tab and a name beyond ASCII give 64 with `--direct` and without, and a
  `HostName` is checked as the host; `fe80::1%eth0` passes with `--direct` and behind a jump host,
  and through the relay it is refused; a host behind a jump host, and a later hop, are refused in
  the jump host's words; against the binary, `--direct` with `PODSSH_OFFLINE` set refuses
  `tester@a$b` with 64 and no line of `PODSSH_OFFLINE`, as nothing dials. `cargo test -p
  podssh-cli --test ssh_args -- host_name`: 5 passed on Linux, the whole `ssh_args` 36; macOS and
  Windows: CI's build at the push; the other tests that resolve a host, for a name that the rule
  now refuses: the whole suite of `podssh-cli` at the merge of T-500 to T-509 (2026-11-03, in chunks): 1448 passed, 0 failed, 52 ignored.
- The manual (`crates/podssh-cli/src/man/notes_ssh.rs`, a note of `podssh ssh`) and `docs/cli.md`
  give the rule. `cargo test -p podssh-cli --test man_page`: 10 passed.
- Planted: `scripts/plants/t503-direct-unchecked.plant`, the direct road's check removed: the test
  of each road fails. `sh scripts/plant-each.sh --here t503-direct-unchecked`: caught, the test of
  each road failed.
- The merge: the note of `podssh ssh` named the underscore as `_`, a word that the manual's test
  of names (`man::notes::tests::each_name_in_a_note_exists`) reads as a variable; it says
  "underscores" since T-509's merge, where `cargo test -p podssh-cli --lib man` found it.
  `cargo todo remap` from the tree before the draft, in place of its text diff;
  rustfmt of `podssh-cli` (one refusal of `dialed.rs`) and clippy of `podssh-ws` and `podssh-cli`
  with `-D warnings`, all targets: clean.

# T-583: The warning before the relay's idle cut with `--persist` and `--upgrade`

**Source:** the merge of T-463 (2026-11-02): its Decision leaves out `--persist` and `--upgrade`,
which reach the relay through runs of their own.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh ssh` warns 30 s before the relay's idle cut (T-463), but not with `--persist` or
`--upgrade`: a session of either that crosses the relay with keepalives off gets no word before
the cut. `--persist` attaches its shell again after the cut, so the loss is a pause; the line
would still say why the pause comes.

## Premise

- `crates/podssh-cli/src/ssh/mod.rs:425-433` says "if let Some(kept) = resolved.persist.clone() {",
  and returns from `persist::run` before the watch of the relay's road starts.
- `crates/podssh-cli/src/ssh/mod.rs:429-430` says "if let Some(upgrade) = resolved.upgrade.clone() {",
  and so does `upgrade::run`.
- Read at `7e457b4`: `docs/cli.md` said "with `--persist`, which attaches again after the cut, and
  `--upgrade`, not before T-583" (this entry changed that line).

## Approach

1. `persist::run` and `upgrade::run` start the watch of `crates/podssh-cli/src/ssh/idle_warn.rs` on
   each run that crosses the relay with no layer, as `podssh ssh` does, and abort it at that run's
   end.
2. With `--persist`, the line names the next attach: "the relay ends this session in 30 s, ...;
   --persist attaches again after it".
3. The manual's note of the keepalives and `docs/cli.md` drop the exception.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib -- ssh::idle_warn
```

A test of the line's words with `--persist`; and, against podssh's relay role in front of
OpenSSH's sshd, `--persist` with `ServerAliveInterval=0` warns once before the cut and attaches
again after it. Planted: the watch not started for `--persist`: the run against the role gives no
line, and the test fails.

## Correction

2026-11-14. The Prove's run against podssh's relay role is its own test file, `crates/podssh-cli/tests/persist_idle.rs`
(the role of `throughput_harness` with `--idle 12`, the tmux stand-in of `tmux_harness`), beside the command's
unit tests; the role's cut of 12 s and a lead of 175 s against the client's cut of 180 s make the warning come
after 5 s of silence, as no test waits 150 s.

## Done

2026-11-14. `crates/podssh-cli/src/ssh/idle_warn.rs`: `spawn_then` (the line with a tail), `PERSIST_THEN`, and
`Watch`, which starts the watch where a run crosses the relay with no layer and aborts it when dropped;
`persist.rs` starts one for each run, its line ending "--persist attaches again after it", and `upgrade.rs` one
while its session crosses the relay. The manual's note of the keepalives and `docs/cli.md` drop the exception.

- `cargo test -p podssh-cli --lib ssh::idle_warn`: 3 passed (the line of `--persist` names the attach after the cut).
- `cargo test -p podssh-cli --test persist_idle`: passed, two runs in two: through the role, with
  `ServerAliveInterval=0` and `PODSSH_RELAY_LAYER=no`, the warning with its tail, then the cut, `attaching the
  tmux session podssh again`, the second attach, and exit 0 at `tmux kill-session`.
- `--test persist`, `--test upgrade`: 7 and 5 passed; `--lib man`, `man_page`, `man_json`: passed.
- Planted (`scripts/plants/t583-persist-no-watch.plant`, no watch for `--persist`): caught.

# T-588: `ssh node://` waits ConnectTimeout for an SSH handshake that OpenSSH through `operator` finishes on the same node, and says nothing of what came

**Source:** GitHub #114 (a tester's agent, 2026-11-02), with `podssh 1.0.0 (35a0d19)`, the client
on Windows and the node on a gVisor sandbox in front of OpenSSH 10.0p2:
`ssh --pair-file F -l root --ConnectTimeout 25 node://NAME 'echo A'` said that the node opened a
resumable session, its features and its deadline, then "the SSH handshake did not finish within
25 s" (and the same at 120 s); at the same time `podssh operator --pair-file F NAME` read sshd's
version line in 3 s, and OpenSSH's client through it logged in in 4.4 s. Read at `3bb42ea`.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

On one node, at one time, `podssh ssh node://` cannot log in where `podssh operator` carries
OpenSSH's login: the fault is in podssh's client, between the layer and SSH. Its line says only
that the handshake did not finish, so a user cannot tell a node that sent nothing from a version
line that came and a key exchange that stopped; a longer ConnectTimeout gives the same line later.
A defect: `ssh node://` is the documented way to log in to a node.

## Premise

- Read: the handshake is one wait of ConnectTimeout around russh's `connect_stream`, and its line
  names no byte, no version line and no step (`crates/podssh-ssh/src/run.rs`, lines 395-403 at
  `3bb42ea`).
- Read: `ssh node://` carries SSH with `carry_keeping`: the layer's settings of `ssh`, which name
  `keep.v1` (`crates/podssh-cli/src/layered.rs:232`), the far end's shells learned and its
  silence watched (`:269-275`), and the SSH client and the carriage joined in one task
  (`crates/podssh-cli/src/ssh/node.rs:359-365`); `operator` carries with `carry_through`, with
  none of these (`crates/podssh-cli/src/operator.rs:198-199`). These are the client's differences
  between the run that stopped and the one that worked; which one stopped it is not known.
- Read: the tester's lines show the layer's session open and its features (`replay.v1`,
  `heartbeat.v1`, `move.v1`), so the relay, the pair and the layer's handshake worked; a roost
  checks sshd's version line on each session's connection
  (`crates/podssh-cli/src/man/notes_pair.rs:40-42`), so the node had sshd's line.
- Read: no test runs `ssh node://` with a client on Windows: `relay-live.yml` runs `node_live` on
  Linux alone (`.github/workflows/relay-live.yml:35`), and `node_live`'s `ssh_to_a_node`
  (`crates/podssh-cli/tests/node_live.rs:146-147`) serves railway.new:22 where no sshd runs, so a
  Windows runner can run it.
- Read: since `35a0d19`, T-460, T-462 and T-505 changed `crates/podssh-ssh/src/run.rs`, none for
  this case; not reproduced on `main`.

## Approach

1. Reproduce on Windows: `node_live`'s `ssh_to_a_node` in `relay-live.yml` on `windows-2025` too
   (a live test of the relay, which runs with its entry), with the node's lines and the client's
   `-vvv`. If it passes there, the tester's pairing is the variable: the node on a Linux runner and
   the client on a Windows one, meeting through the live relay, in one workflow.
2. Find where it stops, with the record of item 3, and repair it; the record names the place
   before the repair.
3. A record of the handshake: the bytes that came from the far end, whether they held a version
   line (its text, on one line), and the last message of the key exchange sent and received; and,
   on a node's road, the bytes through the layer and through the end-to-end channel each way. The
   line of a timeout says them: "node://NAME: the SSH handshake did not finish within 25 s: no byte
   came from the node's TARGET after the layer opened (0 bytes through the channel)", or "...:
   SSH-2.0-OpenSSH_10.0p2 came, then nothing after this side's KEXINIT", one form for each case.
4. A first word inside ConnectTimeout: when no byte came 10 s after the layer opened, one line says
   so at once, and the wait goes on to ConnectTimeout; so a long ConnectTimeout is not one silence.
5. The manual's note of ConnectTimeout, `docs/STATUS.md`.

## Decision

The 10 s of item 4 are the node's own bound on its TARGET's answer
(`PodUtils/podssh:crates/podssh-relay/src/session/far.rs:42`): a sshd that the node reached has answered by then.
Lost: a retry of the handshake (the issue's third ask), which sends a second login while the
first may be on its way; the line of item 4 is the shorter first bound that it asks for.

The calls of the draft (2026-11-03), after the cause that the Correction names:

- The question of a new host key runs inside the handshake (`crates/podssh-ssh/src/handler.rs:209`),
  and its time does not count against ConnectTimeout, as a prompt of the login, the agent's
  signing and a security key's touch do not (`docs/cli.md`, the note of `ConnectTimeout`). The
  question keeps its own bound: 60 s when none of stdin, stdout and stderr is a terminal
  (`crates/podssh-ssh/src/terminal/mod.rs:114`), now on Windows' console too. Lost: the question
  inside the limit, which cuts a person who reads a fingerprint, and on a console that nobody sees
  lets the limit decide with words of no question; a cap on the time left out, which a person at
  the terminal would meet as a cut while reading.
- The first word says each state at 10 s, not only that no byte came: a key exchange that stops
  after the version line is as silent until ConnectTimeout. While the question waits, it speaks
  only when nobody can see the question, as a line would write into a person's question on the
  same terminal. Lost: a line for no byte alone, item 4's words.
- The 10 s run from the layer's open on a node's road (its first read or write of the stream that
  it carries, after its own handshake), else from the handshake's start; a layer that has not
  opened 10 s after the start is said so. Lost: the handshake's start on each road, which on a
  node's road counts the layer's own handshake.
- On Windows a key on the console ends the question's wait for input, and each other event (a
  focus, a mouse, a size) is taken from the console's buffer: it is nobody's answer, and a read
  after it would wait with no bound. Lost: `WaitForSingleObject` on the console's handle, another
  feature of windows-sys, which wakes for those events too.
- The record reads each direction up to NEWKEYS, then counts alone, and stops at the handshake's
  end: each later read and write of the session costs one atomic load. Lost: a record of the whole
  session, which no line reads.
- On each other road the far end is "the server"; on a node's road "the node's TARGET after the
  layer opened", with what the layer and the channel carried.
- Item 1's second half (the node on a Linux runner and the client on a Windows one) waits for the
  run of its first: the cause read is the client's question, which a runner of Windows meets with
  the node on the same runner.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib run::
cargo test -p podssh-ssh --lib handshake
cargo test -p podssh-cli --test node_live -- --ignored ssh_to_a_node
```

New tests in `podssh-ssh`: `a_silent_far_end_s_timeout_says_no_byte_came`, and
`a_far_end_that_stops_after_its_version_line_is_named` (a stream that sends OpenSSH 10.0p2's
version line, captured, then nothing; ConnectTimeout 3: the line names the version line and the
step, within 5 s). In Actions, `relay-live.yml`'s `node_live` on `windows-2025`
(`test=node_live_windows`) passes after the repair, and the Done names the cause. Planted:
`t588-handshake-unrecorded` (the record not read, the line as before): both new tests fail.

## Correction

Read on 2026-11-03 by the drafting agent, at `e176606` (the tree of `3bb42ea` with the triage):

- The Premise's list of the client's differences misses the one that reading finds to be the
  cause. `podssh ssh` checks the node's host key against its own known_hosts under `node://NAME`,
  inside the handshake (`crates/podssh-ssh/src/handler.rs:209`, the check that russh awaits within
  `connect_stream`), so the question of a new key runs within ConnectTimeout. On Windows the
  question went to `CONOUT$`, not to stderr, and read `CONIN$` with no bound
  (`crates/podssh-ssh/src/terminal/windows.rs`, lines 158-199 at `3bb42ea`), where Unix bounds it to
  60 s when stdin, stdout and stderr are all redirected (`crates/podssh-ssh/src/terminal/unix.rs:131`),
  as `docs/cli.md` promised for each system. A console with no window, as an agent's process and a
  step of a runner have, opens: the question waited unseen for the whole ConnectTimeout, and the
  line said only that the handshake did not finish. That is the line of #114, and the same at
  120 s, as no bound of 60 s came first. The tester's command named no `StrictHostKeyChecking` and
  no `BatchMode`; OpenSSH through `operator` asks under its own known_hosts, which knew the node or
  was told not to ask (the issue does not say which). `node_live`'s `ssh_to_a_node` passes
  `StrictHostKeyChecking=accept-new` and `BatchMode=yes`
  (`crates/podssh-cli/tests/node_live.rs:193-197`), so no test met the question. Not reproduced
  here: the run of item 1 confirms it.
- On `main`, `ssh node://NAME` with a good pair goes through the race of the roads
  (`crates/podssh-cli/src/ssh/node_roads.rs:217-223`, moved from `ssh/mod.rs` by T-531 and to `node_roads.rs` by T-551), not through `node::connect`, as the transit road is
  on by default (`crates/podssh-relay/src/transit/mod.rs:26`, pod-transit's `setting`) since T-436; at `35a0d19`, the
  tester's build, it went through `node::connect`. The record is in the login of `podssh-ssh`,
  which both roads share, and both count what their layer carries.

## Done

2026-11-03, drafted by an agent and merged here, after T-586.

- `crates/podssh-ssh/src/handshake.rs`, new, with `handshake_side.rs` (one direction read: the
  lines before the version line, the version line, each packet's header up to NEWKEYS) and
  `handshake_flow.rs` (what a layer carried, `Flow` and `Counted`, and the `Road`): the record of
  a handshake on the stream between russh and the road, the line of a timeout in one form for each
  case, the first word 10 s in, and the wait that leaves the question's time out.
  `crates/podssh-ssh/src/run.rs` waits with it; `handler.rs` and `hostkey.rs` mark the question;
  `options.rs` has the `road`. `cargo test -p podssh-ssh --lib -- run:: handshake`: 21 passed (the parse
  each way and byte by byte, another service's line, a length that is no packet, the words of each
  case, a node's layer and channel, the counted stream, the question's time left out on a paused
  clock, the mark of the question, the first word of a question, and the first word at 14 s after
  a layer that opened at 4 s).
- The two new tests in `run_tests.rs`, among those 21, against
  russh's client over a stream: a far end that sends nothing gives "dest.example: the SSH
  handshake did not finish within 3 s: no byte came from the server", and one that sends OpenSSH
  10.0p2's version line "...: SSH-2.0-OpenSSH_10.0p2 came, then nothing after this side's
  KEXINIT", each within 5 s on a paused clock. The version line is written as sshd forms it, not
  captured; a capture of OpenSSH 10.0p2's waits (Q88). `cargo test -p podssh-ssh`: 354 passed.
- `crates/podssh-ssh/src/terminal/windows.rs`: the question on the console has the bound of Unix
  when nobody watches, a key ends the wait, and each other event is taken. Built and tested on
  Windows: the gate's job `windows` at the push.
- The CLI: `crates/podssh-cli/src/layered.rs` counts the layer's stream into the `Flow` of
  `Shell`; `crates/podssh-cli/src/ssh/node.rs` and `roads.rs` name the node's road in the
  options, so the line of each road through a node names the layer and the channel. Built; the
  CLI's `node_plain`, `roost`, `operator`, `ssh_args`, `ssh_exit_status` and `node_routes`: 3, 9,
  7, 36, 9 and 2 passed.
- `crates/podssh-cli/tests/live_harness/question.rs`, new, run from `ssh_to_a_node`: the run of
  #114, with ConnectTimeout 25 and no answer to the question, gives 255 with the key's refusal and
  its remedy, never "did not finish within 25 s", and records no key. `cargo test -p podssh-cli
  --test node_live -- --ignored ssh_to_a_node` on Linux, through the live relay: passed, "255 after
  1 s; no terminal to ask on: refused at once". `relay-live.yml` with `test=node_live_windows`, the
  new job on `windows-2025`, waits (Q88: a live run of about 14 min), and with it the cause's proof (the
  question waits 60 s on a console with no window, says so 10 s in, then the refusal; before the
  repair, the line of #114). The pairing of a Linux node and a Windows client: not drafted, by the
  Decision.
- The manual (`crates/podssh-cli/src/man/notes_ssh_more.rs`, a note of `podssh ssh`; the
  keyword's line in `crates/podssh-cli/src/ssh/keywords.rs`), `docs/cli.md` and
  `docs/architecture.md`. `cargo test -p podssh-cli --lib`: 657 passed; `--test man_page`: 10
  passed. The manual's reader of variables took the names of the transport's messages for
  variables: they are one string now, and the reader skips files of tests, as it skips tests in a
  file.
- Planted: `scripts/plants/t588-handshake-unrecorded.plant` (group `resume`), the old line again:
  `sh scripts/plant-each.sh --here t588-handshake-unrecorded`: caught
  (`a_far_end_that_stops_after_its_version_line_is_named` failed).
- `cargo todo remap` of each changed file: run from the draft's tree with the binary of the main
  checkout; four citations moved by hand (`TODO/robustness.md`, `TODO/ssh.md`). rustfmt
  `--check`: clean; clippy of `podssh-ssh` and `podssh-cli`, all targets, `-D warnings`: clean;
  the merge joined T-586's signals and this entry's record in `ssh/node.rs`; `ssh/roads.rs` grew to 502
  lines with both, so its `Kind` went to `ssh/road_link.rs`.

# T-598: On a cloud container's host, a peer that stops reading below SSH with `--direct` ends the session after 240 s on the keepalives, not after 60 s on the stuck write

**Source:** the session of 2026-11-03: `scripts/interop-faults.sh`'s `faults.stuck_write` in the
build image on a Claude Code cloud container's host (Linux 6.18, a VM), twice, with the dry run's
static binary of `3bb42ea`, `INTEROP_ONLY=faults sh scripts/interop.sh BIN`: 255 after 240 s, "the
server stopped answering keepalives", where the gate's runners give 255 within 60 s and "no
progress" (the gate's step `release` at `3bb42ea`, run 41563940463).
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

On this host the write limit of T-227 never ends the session: the peer that reads nothing is
found by the keepalives after 240 s, four times the 60 s that the manual says for a stuck write.
The session still ends with 255 and a named cause, so the defect is the time and the words, on a
kind of host that podssh is for.

## Premise

- `PodUtils/podssh:crates/podssh-ws/src/write_limit.rs:37` arms the limit only when a write of the inner stream
  waits (`Poll::Pending`); a write that SSH never makes arms nothing.
- `scripts/stall-forward.py` stops reading from the client after 65536 bytes, with a small
  receive buffer, and passes the server's bytes back.
- A first guess, that this host's TCP buffers (to 32 MiB to read, 4 MiB to write) took all of the
  test's 20 MB, is wrong: a file of the two ceilings and 16 MiB more failed the same way, 240 s
  on the keepalives. So the writes most likely stop above the socket, at the SSH channel's
  window, which the far end never opens again, and no write of the socket waits.

## Approach

1. Measure where the writes stop on this host: the bytes that the socket took, the channel's
   window left, and whether a write of the socket waited, with `-v` and the forwarder's count.
2. If the window is where they stop: a stall of the channel's window with bytes waiting to go
   for the write limit's 60 s ends the session with the same words, on each road; else the
   socket's case, with what the measurement shows.
3. The test asserts the 60 s on such a host too.

## Prove

```sh
sh scripts/dev.sh run -- 'INTEROP_ONLY=faults sh /work/scripts/interop.sh BIN'
```

On this cloud container's host, `faults.stuck_write` ends with 255 within 90 s and "no
progress", as on the gate's runners. Planted: the new limit removed: it fails at 240 s again.

## Correction

2026-11-05. The write limit (`PodUtils/podssh:crates/podssh-ws/src/write_limit.rs`) goes to `pod-proxy` of
PodUtils/podcrates (Q101, wave 1, the next to be taken). Until podssh takes it, the repair stays a
fix of podssh's file, and podcrates ports it once it has imported the module (Rule Q3,
`docs/decisions.md`); after, the repair is made in PodUtils/podcrates.

## Done

Partial, 2026-11-13. Measured on this host (a cloud container): `podssh ssh --direct` with 4 MiB on its stdin to
`sleep 600` on `podssh serve` (whose channel's window opens only as the child reads, T-118) waited with the
window at 0 and no write of the socket waiting, as the Premise guessed: the writes stop at the window, above the
socket, and the stream's limit (`pod-proxy`'s `write_limit`, taken) never arms. Approach item 2:
`crates/podssh-ssh/src/io.rs`, `send`: while a send waits, a tick each second reads the window
(`writable_packet_size`); 60 s with it at 0 (`WINDOW_STALL`, the write limit's) ends the session with 255 and "a
write made no progress for 60 s: the channel's window stayed shut, as the far end reads nothing"; any opening of
the window resets the clock, so a slow road whose window opens now and then goes on. `docs/design.md`'s row of a
stuck write says so.

- `cargo test -p podssh-cli --test stuck_window` (the test serves one TCP connection with `podssh serve --stdio`):
  1 passed in 60.3 s, exit 255 and "no progress"; by hand through socat, exit 255 after 61 s.
- The plant `t598-window-stall-unbounded` (the clock never ends the wait): caught.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,858 passed, none failed.

The gate of `b1debd6` (`gate (m6)`) then failed: the resumable layer's tests of a stall of 3 minutes
(`the_layer_survives_a_stall_of_3_minutes`, `iroh::the_iroh_road_survives_a_stall_of_3_minutes`) ended at the new
bound, where the layer is meant to resume the link after the stall. The bound now holds only on a road whose link
nothing resumes, the one that tells no silence (`--direct`; `io::Through::window_stall`, from
`opts.silence.told_by_road()`, as SSH's own question of T-332 is chosen): `cargo test -p podssh-cli --features
podssh-cli/iroh-test --test m6_exit -- --ignored --test-threads 1 stall_of_3`, 3 passed in 468 s; `--test
stuck_window`, 1 passed in 60.3 s.

Left: the Prove's `INTEROP_ONLY=faults` run in the build image on this host (T-251).

2026-12-03, closed under Q88. The native runs above proved the repair: with 4 MiB on stdin and a peer that reads
nothing, the session ends with 255 and "no progress" after 60 s on this cloud container's host (`stuck_window` 1
passed in 60.3 s; by hand through socat, 61 s), the resumable layer's stall of 3 minutes still resumes (`m6_exit`
stall_of_3, 3 passed), and the plant `t598-window-stall-unbounded` is caught. `faults.stuck_write` is one of the
checks of `scripts/interop-faults.sh`, which `scripts/interop.sh` runs in `gate (release)` on the static binary. The
gate that ran the build image: the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates' suites in `rust:1-alpine`; `gate
(release)` builds the static binary and runs `scripts/interop*.sh` on it). Deferred by Q88, each by name: the Prove's
`INTEROP_ONLY=faults` run in the build image on this host (the whole release check of T-251), and the planted run of
`t598-window-stall-unbounded` in the build image.

# T-609: An ECDSA key of P-256 whose scalar OpenSSH writes in 31 bytes is refused: "SshKey: length invalid"

**Source:** the gate at `b02d8c4` (run 41647533798, its job `gate (release)`, 2026-11-03):
`ssh.auth.key.ecdsa` and `ref.auth.key.ecdsa` failed, "podssh: could not use the key file
/tmp/podssh-interop/id_ecdsa: SshKey: length invalid", where OpenSSH's client logged in with the
same key; the interop test makes that key anew with `ssh-keygen -t ecdsa` each run, and passed at
the gates before.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh cannot use some valid ECDSA keys of OpenSSH: about one P-256 key of 512 that
`ssh-keygen -t ecdsa` makes is refused at its reading, on each road and by each verb, and the
gate's interop test fails at random with it.

## Premise

- Read: ssh-key 0.7.0-rc.11, `src/private/ecdsa.rs`, `EcdsaPrivateKey::decode`, refuses a scalar
  under 32 bytes (`MIN_SIZE`); an `mpint` (RFC 4251, section 5) has no leading zero bytes, so
  OpenSSH writes a scalar whose first byte is zero, and whose second byte has no high bit, in 31
  bytes or fewer. russh's `decode_secret_key`, which `crates/podssh-ssh/src/key_file.rs:36` calls,
  reads every key through it.
- Read: crates.io's newest ssh-key is 0.7.0-rc.11 (2026-11-03): no release reads such a key.

## Approach

1. Carry ssh-key 0.7.0-rc.11 as T-460 carries russh: the published crate in vendor/ssh-key, one
   patch that takes a scalar of any length up to the field's, `[patch.crates-io]` in the root and
   in `fuzz/`, the section of `vendor/README.md` and the watch of `scripts/check-vendored.py`.
2. A test that builds a key as OpenSSH writes one, its scalar 31 bytes, and reads it.

## Decision

- A copy with a patch, not a repair inside podssh: russh reads OpenSSH's keys, encrypted ones and
  PuTTY's through this one decoder, and a repair of the key's bytes before it would reach the
  plain format alone. Lost: a pass over the plain format in `key_file.rs`, which leaves the
  encrypted keys refused.
- The patch takes any length from 1 to the field's size: each is a scalar that OpenSSH may write.
  Lost: 31 bytes and up, which leaves the keys of 30 bytes (one of 131,072).

## Prove

```sh
cargo test -p podssh-ssh --lib key_file
```

The key of 31 bytes is read and gives its own public key; planted, the release's decoder in the
copy: the test fails. A key of `ssh-keygen` with such a scalar is read by `podssh keygen -y`.

## Done

2026-11-03.

- vendor/ssh-key: ssh-key 0.7.0-rc.11, the published crate byte for byte but `.cargo-ok` and two
  test keys that GitHub's push protection refused (`tests/examples/id_ed25519` and its 64-column
  copy, read by the crate's own tests alone), and
  0001-ecdsa-short-scalar.patch (ssh-key 0.7.1 has the change, T-1318); the patch over cargo's copy of the
  release gives the shipped tree (`diff -r`: no other difference). In the place of the release by
  `[patch.crates-io]` in `Cargo.toml` and `fuzz/Cargo.toml`; both locks updated
  (`cargo update -p ssh-key --offline`). `scripts/check-vendored.py` watches it against crates.io's
  newest version, as a copy of a prerelease.
- `cargo test -p podssh-ssh --lib key_file`: 10 passed, one new
  (`an_ecdsa_key_whose_scalar_openssh_writes_short_is_read`, a key made until its scalar has a zero
  first byte and a second under 0x80, written as OpenSSH writes it: read, its public key and scalar
  the ones written). Planted, the release's `ecdsa.rs` in the copy: the test failed at the
  decode.
- Against OpenSSH 9.6p1's `ssh-keygen -t ecdsa -b 256`: the 243rd key had a scalar of 31 bytes;
  `podssh keygen -y -f` on it exited 0 and printed the public key of its `.pub`. The key was
  deleted after.

# T-661: Typing-aware flow control in podssh's SSH client: a bulk channel's window held to a round trip and 40 ms while a key waits

**Source:** the study of osewa, 2026-11-04 (Q99; `docs/research/osewa.md`, `docs/research/osewa-code.md`, `docs/research/osewa-paper.md`).
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

osewa keeps a key's echo near the idle echo while a download runs, by holding bulk data to about
the path's rate times (its least round trip plus 40 ms) while the user types. podssh lets 512 KiB
of each channel sit in front of a key: 0.4 s at 10 Mbit/s, 4 s at 1 Mbit/s (inferred; the entry of
the measurement measures it). podssh can do better than osewa here: from the client's side of plain
SSH, so it works against any sshd and through any relay, with nothing installed at the far end.

## Premise

- `crates/podssh-ssh/src/run.rs:34` says "pub(crate) const WINDOW: u32 = 512 * 1024;": one window for
  each channel, on each road.
- russh's client asks its handler for each channel's next window target,
  `vendor/russh/src/client/mod.rs:4283` says "fn adjust_window(&mut self, channel: ChannelId, window: u32) -> u32 {",
  and podssh's handler does not take that hook (no `fn adjust_window` under `crates/`).
- osewa's own lab shows the gain is its flow control, not QUIC: over its TCP WebSocket the echo
  under load was lower than over QUIC (`docs/research/osewa-paper.md`, section 0, item 4).

## Approach

1. podssh's handler takes the hook that the patch of item 2 adds, `window_target` (Correction):
   while a key was typed in the last 2 s, a bulk channel (`direct-tcpip`, SFTP, exec with no pty,
   the agent's) gets rate times (least round trip plus 40 ms), at least 16 KiB and at most the road's
   cap; idle, plus 200 ms. The rate comes from the window's use, the round trip from the window's
   adjusts, end to end (through a proxy, `TCP_INFO` sees only the first leg; Decision 2).
2. A patch of the vendored russh asks the handler for each channel's target at each data message
   (`vendor/patches/russh/0002-window-target.patch`, as T-460's), as the hook of russh 0.65.0 sets
   no target (Correction).
3. podssh's own senders (`cp` and `sftp` uploads, `-L`, `-R`, `-D`, `pipe`) hold their writes while a
   key waits; keys and window adjusts go first. `TCP_NOTSENT_LOWAT` of 16 KiB on podssh's own TCP
   sockets where `setsockopt` takes it, a probe and not an assumption.

## Decision

1. **A patch of the vendored russh, not the hook alone.** The hook cannot do the work: russh keeps
   its answer in a field that nothing reads (Correction). The patch adds a method to russh's
   client `Handler`, `window_target(channel, window) -> u32`, asked at each data message of a
   channel before russh decides whether to adjust its window; its default, `window`, keeps russh's
   behaviour, so the patch changes nothing for a handler that gives no target, and is one for
   russh upstream too (the operator's to send). `adjust_window` still tells of each adjust that went
   out, which the round trip's timing needs. Lost: a patch that only reads `target_window_size`:
   one target for the whole session, and set once an adjust went out, a window late (4 s at
   1 Mbit/s and 512 KiB); a grant as podssh reads the data rather than as russh receives it (the
   paper's form): it touches russh's read halves and its queue of 100 messages, and podssh reads
   each channel at once anyway (then in crates/podssh-ssh/src/handler.rs); a lane of its own for the session's data in russh's
   writer: a deeper patch, where podssh's senders can hold instead (Approach item 3).
2. **The round trip from the window's adjusts, not from keepalives.** russh sends its
   `keepalive@openssh.com` only after a silence, so never while bulk flows, and gives its reply to
   no handler; a ping of T-332 would wait behind the queue that it should not count. A sample is the
   time from an adjust to the message that carries the first byte that only it allowed, less that
   message's time on the path at the measured rate: end to end, through any relay or proxy. Lost:
   `TCP_INFO` (the proxy's leg alone), and a key's echo (it holds the queue).
3. **The windows drain for a moment** (as BBR's probe of its least round trip): a queue that never
   empties is in each sample, and the least round trip would grow with the queue that the windows
   keep (a download starts with one: the first 512 KiB fill it). At the first key after a pause,
   while bulk presses on its windows, and each 10 s of bulk, each window is 16 KiB until what was
   in flight came at the path's rate and two round trips more, 1 s at most: a few per cent of a
   download. Lost: the least of 5 minutes, as Linux keeps it: a download that began with a full
   queue never sees the path; and a queue read from the arrivals: a bottleneck that never idles
   tells nothing of its delay.
4. **Twice the path's bytes of a round trip at least.** russh adjusts a window once less than half
   is left, so half a target must hold a round trip's bytes, or the path runs dry before each
   adjust arrives: at 1 Mbit/s and 100 ms the margin's target alone (23 KiB) leaves the path idle
   7 ms in each 94. On a path longer than about 80 ms this, not the 40 ms, bounds the queue: half a
   round trip on average, an echo of 1.5 round trips. Lost: a finer adjust in russh (at a quarter
   left): more adjusts, and russh's rule changed for each caller.
5. **Each channel of the destination is held while a key waits, the session's own too**: an echo
   needs far less than 16 KiB, and Ctrl-C shows sooner after `cat` of a large file (the paper's G2,
   item 1). Lost: a list of bulk channels by kind, which the handler cannot learn of the channels
   that podssh opens (russh tells it nothing of them). A channel of a `-J` hop, which carries the
   next connection, gets the road's cap whatever is typed: the connection inside paces its own
   channels, and a smaller window there would only queue at the hop.
6. **Typing is the process's**: a key in any session of this process holds each connection's
   windows (`podssh each --interactive` types to several hosts; one user waits). Lost: per
   connection, which needs the handler's state in the session's code, where only russh's handle is.
7. **podssh's senders hold until the echo, 1 s at most**, the echo being the session's next output.
   Lost: 2 s after each key, as the windows: an upload would stop while the user types; until the
   echo with no limit: a password's prompt echoes nothing. The local side of `-L`, `-R` and `-D` is
   held in `crates/podssh-ssh/src/tally.rs`, the one stream that each forward reads.
8. **Unmeasured, the window of before**: 512 KiB idle, and 16 KiB while a key waits. A channel that
   opens while a key waits still starts with the 512 KiB that russh advertises at its open. Lost: a
   smaller first window, which costs each channel its first round trip.
9. **No switch to turn it off.** Unmeasured, each window is today's; measured, the bound is the
   path's own. Lost: a variable of its own (`PODSSH_PACE=off`), more for the manual and its tests;
   T-660's measurement compares with today's by the plant of the patch.
10. **`TCP_NOTSENT_LOWAT` on the socket of the direct road**, which podssh-cli makes, before and
    after a relay (`crates/podssh-cli/src/ssh/transport/after.rs`). Linux and macOS have the option;
    Windows has none, and `-v` says so.

## Prove

```sh
cargo test -p podssh-ssh --lib
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib client::window_target
```

With T-660's deep-buffer shape: the echo's p50 under load at most twice the idle echo,
the download within 10% of today's; the hook planted out fails it.

## Correction

Read at `856940b`, the tree of this entry: russh's client asks its handler for no target that it
uses. After an adjust it passes the handler's `adjust_window` the session's
`target_window_size` (`vendor/russh/src/client/mod.rs:114` says "target_window_size: u32,") and
keeps the answer there, but the target of each adjust of CHANNEL_DATA and CHANNEL_EXTENDED_DATA was
the configured window, `self.common.config.window_size`, and nothing read `target_window_size`
again. The hook alone holds no window. The patch of Decision 1 asks at each message:
`vendor/russh/src/client/window.rs` asks the handler for the target (since T-1318; before, in encrypted.rs).

At the merge (2026-11-04) the Prove's second bound did not hold on the slowest path: on the fake
path of 1 Mbit/s and 100 ms, with a key each 300 ms for the whole run, the paced download moved
3,595,483 bytes where today's window moved 4,980,736 (72%), while the key's echo fell from 3,009 ms
to 114 ms (the idle echo is 101 ms); at 10 Mbit/s and 60 ms it moved 93%, the echo 97 ms against
305 ms. Neither a window of three round trips' bytes (74%) nor no drain (72%) moved it: holding the
bulk to a round trip while a key waits costs the rate of a path that slow, as osewa's own bound does.
The test holds that path's download at 70% of today's, the bound that was measured, and T-670
wins the rest back.

## Done

2026-11-04, merged from its draft (`d51f254`).

- The patch `vendor/patches/russh/0002-window-target.patch` (`Handler::window_target`, asked at
  each data message); `crates/podssh-ssh/src/pace/` (the target, the measures of rate and round
  trip, the keys and the senders' turn, the drains); `TCP_NOTSENT_LOWAT` of 16 KiB on each TCP
  socket that podssh dials (`PodUtils/podssh:crates/podssh-ws/src/lowat.rs`, moved there at the merge from
  podssh-ssh, so the relay's and a proxy's sockets take it beside the direct road's); `podssh ping
  --under-load` marks its keys and their echoes (T-660's keys were not a user's to the pace).
- `cargo test -p podssh-ssh --lib`: 329 passed (the pace 36); `cargo test --manifest-path
  vendor/russh/Cargo.toml --target-dir .work/russh-target --lib client::window_target`: 5 passed;
  `cargo test -p podssh-ws --lib`: passed; `cargo test -p podssh-ssh -p podssh-cli
  --no-fail-fast`: 2,243 passed, 4 failed, each repaired at the merge and passed again: two of the
  manual's checks (a name in capitals read as a variable; `-W` in the sentence of `-R`), the copy
  test of `-R 64 -B 64K` (64 requests in flight now on the direct road, T-662), and
  `relay_code_role`, whose check read a word of the code's English list in podssh's own lines once
  (it now looks for the code and two of its words in a row; 10 runs passed). Plants:
  `t661-target-unasked` and `t661-no-drain` caught (the second by the slow path's test, its
  `EXPECT` moved at the merge). Clippy and rustfmt clean.
- T-660's matrix, `python3 scripts/feel-matrix.py target/x86_64-unknown-linux-musl/release/podssh
  --runs 3 --roads openssh,direct,role,node`, a key's echo (p50) beside a download, before and
  after: cellular 300 to 98 ms by `--direct`, 254 to 109 ms through the relay role, 255 to 127 ms
  through a node (idle 62 ms; OpenSSH 1,631 ms; osewa's lab 73 to 138 ms); wifi 148 to 69, 124 to
  73, 121 to 85 ms (OpenSSH 816); far 122 ms each, as before; slow 2,963 to 2,399 ms by `--direct`,
  2,779 to 2,680 ms through the role, 2,666 to 486 ms through a node (OpenSSH 16,214). The
  download while typing: cellular 1.1 MiB/s against 1.2, far 0.8 against 2.1. T-670 takes the slow
  link's echo by `--direct` and the role, and the rate while typing.

# T-662: SSH windows that grow to the path where nobody types, to a cap of each road

**Source:** the study of osewa, 2026-11-04 (Q99; `docs/research/osewa.md`, `docs/research/osewa-code.md`, `docs/research/osewa-paper.md`).
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

One window of 512 KiB bounds a channel to about 5 MiB/s at 100 ms, on each road, also `--direct`
where nothing between asks for it; osewa starts its channels at 4 MiB and OpenSSH at 2 MiB, and
both moved more on a long path in osewa's runs.

## Premise

- `crates/podssh-ssh/src/run.rs:30-34` gives the reason of the 512 KiB: the default relay's bound
  of 2 MiB, which a direct road and podssh's own relay role do not have.
- `crates/podssh-ssh/src/sftp/pipeline.rs:37` holds SFTP's requests in flight.

## Approach

1. Where nobody types (T-661), a bulk channel's window grows to
   twice the measured rate times the round trip, to a cap of the road: 16 MiB on `--direct`, iroh's
   direct path and podssh's relay role; 2 MiB at most on the default relay (under its 1013, T-062);
   768 KiB on the pair road (T-443).
2. SFTP's requests in flight follow the window.

## Decision

1. **The caps** (`crates/podssh-ssh/src/pace/road.rs`): 16 MiB on `--direct` (also the direct road
   after the relay hosts), the iroh road and podssh's relay role; 1.5 MiB through the default relay, a
   quarter under the 2 MiB of its `1013` for the frames around SSH's bytes, and the room that `podssh
   cp` already shares among its tasks there (`RELAY_ROOM`); 768 KiB on the pair's road, the layer's
   window there (a test of podssh-cli holds it to `PAIR_WINDOW`); 512 KiB, the window of before, on each
   road whose hold for a slow reader podssh has not measured (DERP, `cf://`, a forwarder, Shadowsocks,
   VLESS, wstunnel, `--via`, a cloud's tunnel). Lost: 64 MiB on the direct road (the paper's "as memory
   allows"): 16 MiB fills about 1 Gbit/s at 100 ms with the idle margin, and is what each channel may
   hold in memory; 2 MiB on the relay: the very size at which its document closes the session.
2. **The growth is T-661's rule**: its target is twice the round trip's bytes at least, which russh's
   adjust at half the target needs on any long path, idle or not, so this entry adds the caps and their
   share, not a second rule. Idle, the rate times the round trip and 200 ms grows a window that limits
   the rate from round to round, as a start of TCP does.
3. **The channels that carry bulk share the cap**, each with 512 KiB at least, so no channel gets less
   than before and one channel alone gets it all. A `-J` hop's channel gets the whole cap, and each hop
   rides the destination's road (`hop_options`). Lost: the whole cap for each channel (memory of 16 MiB
   for each forward of `-L`); a strict share (four downloads through the relay would get less than
   before).
4. **podssh-cli names the road** (`crates/podssh-cli/src/ssh/window.rs`), from the resolved transport
   and what reached it: a relay host's session with no relay leg and the resumable layer is podssh's
   relay role's (T-173), with neither the direct road's after the relay hosts. A node races its roads;
   the pair's cap holds whichever won, as each node has that road. Lost: the winner's own cap, which
   needs the race's outcome in `Reached`, built in 24 places. The relay role and the iroh road carry
   the resumable layer, whose replay buffer (4 MiB by default, `PODSSH_REPLAY_BUFFER` up to 16 MiB)
   bounds what is unacknowledged: there a window past it waits at the far end, and costs nothing.
5. **SFTP's requests follow the room of their session**: `sftp::Limits::in_flight`, the road's cap,
   which `podssh cp` gives each session that it opens; a pipeline that asks nothing asks for as much as
   its session takes, and `--parallel`'s tasks share it, each with 512 KiB at least, as before through
   the relay. The requests stay at 64 at most (OpenSSH's `sftp -R`): of OpenSSH's blocks of 255 KiB
   they fill 16 MiB; of 32 KiB, 2 MiB. Lost: more requests, which changes what `-R` means and fills a
   server's queue of requests; the check of a relay session's budget counts the relay's room now.
6. **A channel still opens with 512 KiB**, russh's advertised window: it grows from the first measures.
   Lost: a larger first window on the direct road: a channel opened on a slow path would queue it all
   in front of the first key.

## Prove

```sh
cargo test -p podssh-ssh --lib
cargo test -p podssh-ssh --test sftp_pipeline --test sftp_client
cargo test -p podssh-cli --lib -- ssh::window cp::chunks
```

A copy through a shaped stand-in of 100 ms and 100 Mbit/s moves more than twice today's rate.

## Done

Partial, 2026-11-04, merged from its draft (`8d72e03`).

- The caps by road (`crates/podssh-ssh/src/pace/road.rs`): 16 MiB on `--direct`, the iroh road
  and podssh's relay role, 1.5 MiB through the default relay, 768 KiB on a node's pair road, 512
  KiB on each other; the channels that carry bulk share a cap, each with 512 KiB at least; SFTP's
  requests in flight follow the room of the road (`crates/podssh-ssh/src/sftp/pipeline.rs`), also
  `cp`'s chunks and lanes (`crates/podssh-cli/src/ssh/window.rs`, `cp/chunks.rs`, `cp/lanes.rs`,
  `cp/bysftp.rs`).
- `cargo test -p podssh-ssh --lib`: 329 passed, the fake path's test of 100 Mbit/s and 100 ms with
  nobody typing among them (the direct road moves more than twice today's window); `cargo test -p
  podssh-ssh --test sftp_pipeline --test sftp_client`: 8 and 7 passed; `cargo test -p podssh-cli
  --lib -- ssh::window cp::chunks`: 5 passed; `--test copy_pipeline`: 4 passed, its case of `-R 64
  -B 64K` now 64 requests in flight on the direct road. Plant `t662-one-cap`: caught.
- 2026-11-13 (main session), the copy through a shaped link of 100 ms and 100 Mbit/s: `podssh cp --direct` of 32 MiB
  up and down to OpenSSH's sshd on the loopback, through `scripts/fake-proxy.py --shape link:50:12500000:2500000:0:1`
  as `HTTPS_PROXY`, three runs, a release build of `ca48c3f`. Today's window: up 7.35, 7.36 and 7.36 MiB/s, down 6.72,
  6.19 and 6.70 MiB/s. The window of before (the same build, each road made to keep `Road::Other`'s cap by a switch
  of the measure's alone, not committed): up 3.34, 3.34 and 3.35 MiB/s, down 2.85, 2.90 and 2.90 MiB/s. So 2.2 times
  up and 2.3 times down, more than twice, as the Prove asks; the same build without the switch gave today's rates
  again (up 7.32 to 7.36, down 6.18 to 6.69), and each copy's bytes came back equal. The link carries 11.9 MiB/s, so
  the rest is the round trip's.

Done, 2026-11-13.

# T-664: A faster cold connect: TLS tickets kept across runs, a key's signature sent with no query first, and fewer waits before the first command

**Source:** the study of osewa, 2026-11-04 (Q99; `docs/research/osewa.md`, `docs/research/osewa-code.md`, `docs/research/osewa-paper.md`).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

osewa reaches a first command in about three round trips; podssh needs about eight to ten on the
relay road (inferred: the proxy's CONNECT, TLS, the upgrade, SSH's exchange of keys, the
authentication's query and signature, the channel and the command). The entry of the measurement
measures it.

## Premise

- T-444 resumes TLS within one process only.
- RFC 4252, section 7, lets a client send a signed publickey request with no query first.

## Approach

As the Correction moved it:

1. The key exchange group that each TLS server took, kept across runs in the private cache, mode
   0600, as the relay's addresses are (`tls-groups.txt`), so that a later run offers it first and
   meets no HelloRetryRequest; the tickets stay in memory (T-444), and T-672 keeps them across
   runs once a release of rustls lets a client write one; never 0-RTT.
2. The key that a host last took is remembered by its host key, and its signature goes at once, in
   the place of `none` and of the query (a patch of the vendored russh).
3. The session channel's `pty-req` and its `shell` or `exec` go with no wait between them; the
   open still waits for its confirmation.
4. Measure the mint's share of a first run.

## Decision

The draft's calls, 2026-11-04, each with what lost:

1. **TLS tickets across runs: not here (T-672).** rustls 0.23.46 gives a client no way to write a
   ticket or to make one again (Correction). Lost: a patch of rustls in `vendor/`, as russh's
   (T-460): rustls is the TLS of each road, of the relay role's server and of the crates that link
   it (tokio-rustls, quinn's iroh, h2's DNS over HTTPS), with a release about each month (0.23.42 of
   2026-07-13 to 0.23.46 of 2026-10-14), and a fork would hold podssh behind each security release
   of its TLS; and a ticket read out of rustls's `Debug`, which holds no secret by design.
2. **The group of the key exchange is kept instead.** rustls asks its store for it
   (`ClientSessionStore::kx_hint`, public in 0.23), and in TLS 1.3 it is what saves a round trip:
   a server that takes none of the first offer (podssh's is X25519) answers with a
   HelloRetryRequest. The store (`PodUtils/podssh:crates/podssh-ws/src/tls/store.rs`) keeps rustls's own cache in
   memory for the tickets, one for each configuration, so T-444's rule holds (a ticket resumed
   under the trust that verified it alone); the groups are the process's, shared by each trust, as
   a group is no secret and checks nothing. The file is text of three fields a line, read with no
   new crate (podssh-ws has no serde derive); 64 servers, 30 days, written again only for a new
   group or once a day. A file that does not read is set aside whole, said once at `-v` where the
   relay opened the session, and made again by the next group. Lost: JSON as
   `relay-addresses.json` (a derive for one file); the cache in podssh-ws, which would repeat
   podssh-relay's rules of a private file (owner, mode, links, Windows's access list): podssh-relay
   gives the file as a `GroupFile` once a run, with the addresses (`addresses::install`).
3. **The key at once, in the place of `none` too.** russh 0.65.0 queries each key first
   (`vendor/russh/src/client/encrypted.rs`: "This is a probe"), so a patch adds
   `Handle::authenticate_publickey_signed`
   (0003-publickey-signed-at-once.patch (gone since russh 0.67.1, T-1318), numbered after T-661's `0002`);
   its request is built by the code that answers a `USERAUTH_PK_OK`, so its bytes are those of the
   second request of a query. RFC 4252, section 5.2, makes `none` optional, and the failure of the
   signed request lists the methods as `none`'s would: two round trips fewer, where the query alone
   is one. The service's request still waits for its accept, as russh writes the first request
   only then. Lost: `none` first and the signed key after it (one round trip); the query and the
   signature in one flight (a refused key costs the same, and nothing is gained over the request
   at once).
4. **Which keys go at once.** A key file that opens with no question (no passphrase, or one that a
   passphrase opened earlier in the run), not RSA, which signs through podssh's own signer (T-257),
   and not a security key's, whose touch waits for the server's yes; publickey must be the first
   method. An agent's key goes the usual way: russh signs with an agent after the `PK_OK`, and at
   once it needs a second hook in the patch; the record keeps an agent's key all the same, for that
   step. Lost: a passphrase asked before the first request, which a host that no longer takes the
   key would have the user type for nothing.
5. **The record of the keys.** A host is the SHA-256 of the user and of the host key's blob, so the
   file names no host and no user, as OpenSSH hashes `known_hosts`; a key is its fingerprint; 128
   hosts, 90 days, a write only for a new key or once a day. A refusal forgets the host's key, and
   the usual way does not offer that key again (a refusal counts against the server's
   `MaxAuthTries`). podssh-ssh holds the format (`crates/podssh-ssh/src/accepted.rs`); podssh-cli
   gives the cache's file where each command starts (`crates/podssh-cli/src/pins.rs`), as
   podssh-ssh has no cache. Lost: a field of `Options`, which each hop's options would carry for
   one record a run.
6. **The pty and the command together.** podssh waited for the pty's answer before the command's
   request; now the command's goes first, as OpenSSH's client sends its requests, and the answers
   are read in their order. Not with `--expect`, `--sudo` or `--su`, `-A`, `-X` or `--attach`: each
   reads the pty's answer, or waits for an answer of its own, between the two. The open still
   waits: a channel's request names the server's number of the channel, which its confirmation
   gives (RFC 4254, section 5.1). Lost: a control master's sessions
   (`crates/podssh-ssh/src/mux/msession.rs`), which skip both handshakes already.

## Prove

```sh
cargo test -p podssh-ws --lib -- tls::groups
cargo test -p podssh-ws --test tls_group
cargo test -p podssh-ws --test tls_resume
cargo test -p podssh-relay --lib -- tls_groups
cargo test -p podssh-ssh --lib
cargo test -p podssh-ssh --test cold_connect
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib client::encrypted::tests::a_key_signed_at_once
```

Planted: the eight plants of T-664 in `scripts/plants/`, each of which must fail its test. T-660's
`--connect-runs` at 120 ms: two round trips fewer than before for a command, three for a shell.

## Correction

2026-11-04, the draft:

- Item 1 cannot be done with rustls 0.23.46: `Tls13ClientSessionValue::new` is `pub(crate)`, its
  fields are private and it has no encoding (read in cargo's copy of the crate, its module
  `msgs::persist`), so a store sees tickets that it can neither write nor make again.
  `rustls/rustls:rustls/src/msgs/persist.rs` changed on the line of 0.24 by rustls/rustls#2907
  ("client: make client cache values serializable", merged 2026-02-06), which no release carries:
  the newest is 0.23.46 of 2026-10-14 (read through <https://web.pkgforge.dev/llms.txt> on
  2026-11-04; rustls/rustls#3103, closed as not planned, points to it).
- Item 1's round trip: TLS 1.3 with no early data resumes in one round trip, as a full handshake
  takes (RFC 8446, section 2.2), so a ticket kept across runs saves the certificate's bytes and
  its check, and a round trip only with TLS 1.2 (a proxy that intercepts TLS); in TLS 1.3, the round
  trip that item 1 can save is a HelloRetryRequest's, which the kept group saves. The study's "That
  saves 1 RTT" (`docs/research/osewa-paper.md`, G4) holds for TLS 1.2 alone.
- Item 3: the session's open cannot go with its requests, which carry the channel number that the
  confirmation gives; the pty's request and the command's can, and go together.

The test targets `tls_group`, `tls_resume` of `podssh-ws` moved to `pod-tls` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-tls --all-features` there runs them, with their names. Its plants `t664-group-file-open`, `t664-group-not-kept`, `t664-groups-half-read` moved there too: `PodUtils/podcrates:scripts/plants/tls-group-file-open.plant`, `PodUtils/podcrates:scripts/plants/tls-group-not-kept.plant`, `PodUtils/podcrates:scripts/plants/tls-groups-half-read.plant`.

## Done

2026-11-04, merged from its draft (`a467f09`; its patch of russh made again at the merge against
the tree with T-661's, 0003-publickey-signed-at-once.patch (gone since russh 0.67.1, T-1318), as the draft's
was cut before it; the draft's entry of TLS tickets is T-672).

- The key exchange's group that a relay host took is kept, mode 0600 (`tls-groups.txt`), so a later
  run meets no HelloRetryRequest (`PodUtils/podssh:crates/podssh-ws/src/tls/groups.rs`,
  `crates/podssh-relay/src/tls_groups.rs`); TLS tickets across runs wait for rustls (T-672). The key
  that a host took is kept by a hash of the user and the host's key (`accepted-keys.txt`), and its
  signature goes in the first request, with no `none` and no query (`crates/podssh-ssh/src/accepted.rs`,
  `keys_at_once.rs`, the patch of russh); a host that no longer takes it lets the usual way go on.
  The pty's request and the command's go together, but with `--expect`, `--sudo`, `--su`, `-A`,
  `-X` or `--attach`.
- `cargo test -p podssh-ws --lib -- tls::groups`: 8 passed; `--test tls_group --test tls_resume`: 3
  and 3; `cargo test -p podssh-relay --lib -- tls_groups`: 3; `cargo test -p podssh-ssh --lib`: 333;
  `--test cold_connect`: 3; the russh patch's tests (`--lib client::`, 35 passed with the patch's
  own). `cargo test -p podssh-ssh -p podssh-cli -p podssh-ws --no-fail-fast` on a clean build:
  2,753 passed, 0 failed. Plants: each of the eight `t664-*` caught.
- At the merge, the test of the pty and the command together could not pass against russh's
  server, which keeps one flag of a reply for each channel and drops a second answer that it holds
  (`vendor/russh/src/server/session.rs`, `channel_success`): the server now answers each request at
  once, its bytes reach the client 300 ms late, and it times the gap between the two requests (the
  plant of a client that waits for the pty's answer is caught).
- Measured, `python3 scripts/feel-matrix.py target/x86_64-unknown-linux-musl/release/podssh --runs 3
  --roads openssh,direct,role,node --shapes none,cellular,far`, a cold connect and `true` (p50),
  each login to OpenSSH 9.6p1's sshd, which takes the signed first request: cellular 517 to 391 ms
  by `--direct`, 772 to 645 ms through the relay role, 897 to 814 ms through a node (OpenSSH's own
  client 608 ms); far 993 to 747, 1,492 to 1,243 and 1,672 to 1,426 ms (OpenSSH 1,081 ms).

# T-669: Compression of a terminal's output on the relay roads, measured against the session's 64 MiB

**Source:** the study of osewa, 2026-11-04 (Q99; `docs/research/osewa.md`, `docs/research/osewa-code.md`, `docs/research/osewa-paper.md`).
**Category:** measurement
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The default relay ends a session at 64 MiB, and a terminal's output compresses well (osewa
measures 6 to 8 times); osewa compresses its server's output by default. SSH's compression is
opt-in in podssh.

## Premise

- `crates/podssh-ssh/src/run_config.rs` takes `-C` and `Compression`, off by default.

## Approach

1. Measure the bytes that a `top` session and a build's output send in an hour, with and without
   `-C`, on the relay road, and the CPU it costs.
2. Write the figures; a default stays off (the paper's study: compression with a context across
   messages is a side channel, and costs CPU on data that does not compress).

## Decision

- **No default of compression from this entry.** Lost: osewa's default, for the side channel and
  the CPU above; the figures go to the operator with the entry's Done.

## Prove

```sh
cargo test -p podssh-ssh --lib
```

The figures, with their commands, in `docs/STATUS.md`.

## Done

2026-11-05, measured on the loopback with the static release binary of `6d30328`
(`python3 scripts/compress-measure.py BINARY --port PORT --identity KEY --known-hosts FILE --seconds
60 --log FILE`): a proxy that counts the bytes to the client, `top -d 0.5` on a pty for 60 s, and
`cat` of a build's log (754,213 bytes of CI's output), each once with `Compression=no` and once with
`-C`.

| Server | `top`, 60 s | an hour of `top` | build's log | 64 MiB lasts, `top` |
| --- | --- | --- | --- | --- |
| OpenSSH 9.6p1's sshd | 215,659 to 117,059 bytes (1.8 times) | 12.3 to 6.7 MiB | 759,331 to 508,595 (1.5 times) | 5.2 to 9.6 h |
| Dropbear 2022.83 | 204,126 to 11,758 bytes (17.4 times) | 11.7 to 0.7 MiB | 758,334 to 151,838 (5.0 times) | 5.5 to 95 h |

- The server compresses what comes down, so the server decides the gain, not podssh: OpenSSH's own
  client measured the same against the same sshd (1.8 and 1.5 times), and sshd's counters at `ssh
  -v` read a factor of 0.67 on the log, where zlib at level 6 with a partial flush per message of
  64 bytes to 32 KiB gives 0.19 to 0.28 on the same bytes, and Dropbear 0.19. Why OpenSSH's sshd
  compresses this poorly is not known here.
- podssh's CPU for 60 s of `top`: 0.04 s with `-C` and without; for the log, 0.01 and 0.02 s.
- osewa's 6 to 8 times is its own server's zstd: a podssh client gets 5 to 17 times only from a
  server that compresses well, and 1.5 to 1.8 times from OpenSSH's. The default stays off (the
  Decision above): the figures go to the operator here and in `docs/STATUS.md`. With `top`, the
  relay's 64 MiB lasts 5 h without `-C`, so a session to an OpenSSH server that runs a full screen
  for a working day still meets it, `-C` or not.
- `cargo test -p podssh-ssh --lib`: 341 passed.


# T-670: The download's rate while a key waits on a slow path: win back what T-661 gives up

**Source:** the merge of T-661, 2026-11-04 (its Correction).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

T-661 holds a bulk channel to about a round trip of the path while a key waits. On a path of 1
Mbit/s and 100 ms, with a key each 300 ms, the download moves 72% of what today's fixed window
moves, for an echo of 114 ms where today's is 3,009 ms. A user who types beside a long download on
a slow link pays that much of the download.

## Premise

- `crates/podssh-ssh/src/pace/sim_tests.rs`, the test `on_a_slow_long_path_too`, holds the paced
  download at 70% of today's at least; at 10 Mbit/s and 60 ms it moves 93%.
- Neither a target of three round trips' bytes nor a run with no drain moved the slow path's rate
  (T-661's Correction).
- T-660's matrix with T-661 (2026-11-04): on the slow link (1 Mbit/s, 100 ms, 1% loss) a key's
  echo beside a download is 2,399 ms by `--direct` and 2,680 ms through the relay role, where a
  node's road gives 486 ms (idle 103 ms); the download while typing on the far link (50 Mbit/s,
  120 ms) is 0.8 MiB/s where it was 2.1.

## Approach

1. Find where the rate goes on the fake path: the rate's samples while the window bounds the flow
   (a window that limits the rate measures that limit), russh's adjust at half the window, and the
   server's packets of 32 KiB against a window of a few of them.
2. A probe of the rate, as BBR's gain of 1.25 for one round trip in eight, so the measured rate can
   rise to the path's while the echo stays within twice the idle one.
3. The test's bound goes back to 90% of today's, and its echo's bound stays.

## Decision

1. **The cause on the fake path: one message a round trip; so a channel takes the server's messages
   of 8 KiB at most** (`PACKET`, `crates/podssh-ssh/src/pace/mod.rs`, asked at each channel's open
   in `crates/podssh-ssh/src/run_config.rs`). Read in a port of the fake path to Python, which gave
   T-661's merged figures to the byte (3,595,483 bytes, an echo of 114 ms): while a key waits, the
   window, 24,798 bytes, went as one message of 24,798 bytes each 298 ms, a round trip and its own
   198 ms on the path. A server sends a grant smaller than its largest message as one message;
   podssh counts a message once the whole of it came; and russh's adjust at half adds what a
   smaller message freed to the next grant. So a window of a message or two moves one message at a
   time, and a window of k round trips' bytes moves k/(k+1) of the path: twice, 67% (T-661's 72%);
   three times, 75% (its 74%). Only the size that a channel asks for splits a grant, so 23 KB is
   three messages of 8 KiB. Lost: 16 KiB (75%: a message and a half); 4 KiB (99.9% and an echo of
   156 ms, against 99.5% and 162 ms, for twice the messages of 8 KiB on a fast path); a window of
   more round trips (the echo); a size from the measured path (russh asks for it at each channel's
   open, and the session's channel opens before anything is measured).
2. **russh tops a window up once a quarter of it is used** (a patch,
   `vendor/patches/russh/0004-window-low.patch`: `Handler::window_low`, the room left under which
   russh adjusts, asked after `window_target`; its default is russh's half). Under the half, a
   window that bounds the flow lets about half of itself through each round trip (0.52 to 0.56 in
   the port), so the rate measured from it, times twice the round trip (T-661's floor, the larger
   term on a path of more than 80 ms), gives back the same window: on the far link it never grew
   while a key waited (inferred; the port, whose server overshoots each grant by a message, did not
   reproduce the 0.8 MiB/s). Measured, podssh gives three quarters of the target: three quarters
   come each round trip, T-661's four thirds hold, and a target of the rate times the round trip
   and the margin grows by the margin each round trip while it bounds the flow; the floor of twice
   the round trip's bytes goes. Lost: an adjust at each message (a message up for each message
   down); at an eighth used (a target of 8/7 gave 142,840 at 60 s in the least round trip's test,
   under its 150,000); Approach item 2's probe, BBR's 1.25 for one round trip in eight (25% each
   eight round trips: about 70 round trips from 0.8 to 6 MiB/s on the far link, against seven, and
   a quarter window of queue each eighth); russh's rule changed for each caller (its server, and a
   handler that gives no room, keep the half).
3. **Unmeasured, russh's half.** T-661's Decision 8 keeps the window of before while nothing is
   measured, and its adjust at half is part of it: with the quarter there, a channel opened while a
   key waits keeps all of its first 512 KiB in flight, and T-660's run under load waited 4.1 s at
   its first key, not 3.4 s (the port: a p50 of 1,288 ms, against 567).
4. **A drain ends at its first clean round trip, `DRAIN_MAX` at most, not at a guess.** The raw
   samples of T-661's matrix (its run's file direct.slow.json under .work/feel/, which git
   ignores): the echo falls from 3,561 ms at the first key to 102 ms at 6.75 s, then 4,195 ms at
   6.9 s, a grant of about 512 KB; the role's jumps each 2.5 s. The port with the bench's loss (a
   segment in a hundred, held a round trip, as `scripts/fake_shape.py` does) gives 2.5 to 3.7 s:
   the drain ended at T-661's guess, what was in flight at the best rate of the last seconds and
   twice a round trip, here 100 ms as none was timed; the best rate was a burst after a loss's
   stall, 1.7 times the path's, so the drain ended a second before its queue came, with no clean
   round trip, and the target came from the queue's round trip (1.8 s): 742 KB. Ended at its first
   clean round trip, the port's p50 of 40 keys is 567 to 666 ms, the first window's queue at the
   first key. Not the road: the node's queue at its first key was 1.2 s where `--direct`'s was
   3.6 s, and the port gives the same with a cap of 512 KiB, 768 KiB or 16 MiB. A round trip is
   clean once no other channel that carries bulk has more than a held window in flight; T-661 took
   any channel's first. Lost: a better guess (the rate's best reads a burst on a lossy link: T-673).
5. **The lossy link's test bounds what this entry repairs**: the p50 of its 40 keys at most eight
   idle echoes, of the last 20 at most four (the port: 567 and 325 ms; with T-661's guess 2,396 ms
   each). A key after the drain on that link still waits about three idle echoes, for the rate's
   burst: T-673.
6. **The patch is 0004**: a draft of T-664 has a 0003 of its own, and the names never meet.
7. **`podssh ping` takes its road's window cap, as `ssh`, `cp`, `pipe` and `each` do** (`feel::options`,
   `crates/podssh-cli/src/ping/feel.rs`, called by `ping/mod.rs` and `ping/cold.rs`). `ping` passed
   `&resolved.options` straight to `connect_hops`, where `window_cap` defaults to `WINDOW` (512 KiB): on `far`
   (120 ms, 50 Mbit/s, 750 KB BDP), `target::of` asked for ~1,074 KiB and was clamped to 512 KiB; with `low = 3/4`
   that caps sustained throughput at `384 KiB / 0.120 s = 3.125 MiB/s` (matching the measured 3.1 MiB/s and idle
   120.5 ms echo). With `Road::Direct.cap()` (16 MiB), the window grows to ~1,074 KiB and fills >90% of `far`
   (~5.7 MiB/s, matching OpenSSH's 5.7). Lost: changing `pace::target` or `SAWTOOTH` (the pacing math already
   reaches 5.73 MiB/s once the road's cap is passed).
8. **Outer frame coalescing on `role` and `node` (`slow` link): `serve/forward.rs` capped to 16 KiB here, and
   `pod-e2e` / `pod-session` / `pod-relay` asked of `PodUtils/podcrates` (Rule Q3).** `sshd` obeys `pace::PACKET`
   (8 KiB, 65.5 ms at 1 Mbit/s), but on `node` the local loopback feeds `pod-e2e` (`carry.rs:106`, `MAX_DATA = 65,518`
   bytes per atomic Noise AEAD frame, 524 ms at 1 Mbit/s), `pod-session` (`pump.rs:59`, `CHUNK = 32 KiB` per atomic
   `DATA` record, 262 ms), and `pod-relay` (`legs.rs:46`, `CHUNK_BYTES = 65,504` per WebSocket frame, 524 ms), while
   on `role` `crates/podssh-relay/src/serve/forward.rs:342` read 64 KiB per WebSocket frame. Coalescing multiple
   8 KiB SSH messages into one 32–64 KiB atomic outer frame both blocks a key's echo behind up to 524 ms of
   undeliverable ciphertext and inflates `pace`'s `min_rtt` (`sample.behind` sees only the first 8 KiB message of a
   batch arriving at one instant), inflating `target` from 27.6 KB (`direct`) to 70.5 KB (`node`). `forward.rs:320`
   now reads 16 KiB (one TLS 1.3 record); the three crates in `PodUtils/podcrates` (`v0.86.0`) stay there per Rule Q3
   and need a COORD ask to cap outbound read chunks to 8 KiB while keeping 64 KiB decode limits for wire compatibility.
9. **2026-12-03, the slow lossy link's last keys: a rate read over the path, and a window of a message of 8 KiB and a
   third more; the server's messages are 4 KiB (`pace::PACKET`) and a rate spans 64 KiB at least (`path::RATE_BYTES`).**
   Read in `direct.slow.json` of run 47049417401 (`.work/feel/feel-netem/`, which git ignores): the last 20 keys' p50
   225.1 ms, mean 219.8, from 102 to 328 ms with no spike that repeats, a steady queue of about 123 ms (14.7 KB at the
   119.6 kB/s of the stream that 1 Mbit/s carries in segments of 1514 bytes for 1448); the first 20 keys' 309.7 ms is
   the opening window's queue, 1,617 ms at the first key down to 117 at the eleventh. The download while typing moved
   659,590 bytes in 6.03 s, 109 kB/s, 92% of the stream; osewa's WebSocket road's 163 ms moved 312,772 bytes in 6.05 s,
   52 kB/s, 43% of it (osewa's QUIC road 400 ms at 78 kB/s, OpenSSH 3,245 ms at 115 kB/s): osewa's echo is no bar at
   the same rate. netem held 1000 packets each way (`limit 1000`, 1.5 MB), with 50 ms and 1% loss each way
   (`netem.json`). Read in a port of `pace/` and of `sim_tests.rs`'s `Run` to Python, which gives T-673's figures to
   the byte (the rate's best 125,387 B/s, the least round trip 99.7 ms) and passes each test of the fake path as Rust
   does: (a) `on_a_slow_lossy_link_the_drain_waits_for_its_queue` passes on its seed alone: over the seeds 1 to 40
   the last 20 keys' p50 is 188 to 353 ms (median 221), 36 of the 40 over two idle echoes, the rate's best 151,703
   B/s at the median on a path of 125,000; (b) the cause: an interval of the rate, a round trip, holds a message and a
   half of 8 KiB at 1 Mbit/s, and after a loss's stall it counts the message that was on its way, 31 to 37 ms after
   the burst, over T-673's half a message's time once the rate reads high or the link is no round number, as if the
   path carried it then: 24,576 bytes in 162 ms, 151,703 B/s (seed 1, from 215 to 377 ms), which the best of 5 s keeps,
   and the target with it (34.6 KB against 27.6); (c) with each segment's 66 bytes of headers on the link, as netem
   counts them, every seed waits 222 to 395 ms (median 249), the rate's best 154,566 B/s on a stream of 119,550: the
   measured 225 ms; (d) even at the path's rate the window, its round trip and a message of 8 KiB and a third more,
   27.6 KB, queues 15 KB (120 ms) at its top, so the last keys wait about two idle echoes by design (a rate of 64 KiB
   alone: median 205 to 210 ms, at most 224). Changed: the rate that the pace uses is the best of samples of the bulk
   intervals in a row that hold 64 KiB at least (an interval that is not bulk starts them again; before 64 KiB came,
   the intervals' own, as before), where a message counted early is an eighth at most, and a fast path's interval
   holds more, so its samples are as before; and the server's messages are 4 KiB, which halves the message beyond the
   round trip in a slow path's window (22 KB at 1 Mbit/s and 100 ms). The port, over 40 seeds: 146 to 189 ms (median
   154) without the headers and 141 to 196 (median 165) with them, none of the 80 over two idle echoes; the download
   while typing 89% to 97% of the link (92.6% at seed 670). The other tests of the fake path, in the port: the deep
   buffer 81 ms (idle 61) and 99.5% of today's; the slow long path 146 ms (idle 101), 99.8%; the lossy link's 40 keys
   161 ms and the last 20 150; three quarters through 1.42 times today's; no key 99.6%; the least round trip's target
   116,892; nobody types 4.34, 4.12 and 1.42 times today's; the lab's, the last 20 keys' p50: far 96.1% at 151 ms,
   cellular 98.2% at 78 ms, wifi 91.3% at 39 ms (76.4% at 47 before), slow 92.6% at 150 ms; far at the cap of 512 KiB 51.6%. Lost: the rate of
   64 KiB alone (7 of the 16 runs of the new test still over two idle echoes); 4 KiB alone (the rate's outliers: 254
   and 306 ms, 5 of the 16 over); no third more where a quarter of the target is under a message, as each message then
   tops the window up (148 to 210 ms, but 81% to 96% of the link, under 90% on most seeds); the interval of the rate
   itself made 64 KiB long (which channels carry bulk, and the clock of the drains, would then wait for 64 KiB after a
   download ends; T-673's tests of an interval); more than 64 KiB (a rate that lags a path that changes); osewa's
   figure as the bar. A message costs about 40 bytes of its own: 1% of 4 KiB against 0.5% of 8, on the far link's
   download while typing (95% of OpenSSH's on 2026-12-03, its bar 90%).

## Prove

```sh
cargo test -p podssh-ssh --lib pace::sim_tests
cargo test -p podssh-ssh --lib pace
cargo test -p podssh-cli --lib ping::feel
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib client::window_target
```

On the slow path, the download at 90% of today's at least, the echo's p50 at most twice the idle
echo; on `far` (`Road::Direct.cap()`), the download while typing at 90% of the link at least (~5.7 MiB/s);
T-660's matrix on `far` and `slow`, before and after.

## Correction

- The Premise's "neither a target of three round trips' bytes nor a run with no drain moved the
  slow path's rate" holds: it is Decision 1's one message a round trip, where k round trips' bytes
  move k/(k+1) of the path, whatever drains.
- The Premise's node road (486 ms) differs by its queue at the first key, not by its road (Decision
  4).
- Approach item 1's third candidate is the fake path's cause (Decision 1), its first two the far
  link's (Decision 2); the drains' cadence is sound, their end was not (Decision 4). Approach item
  2 is not done: Decision 2 grows a window that bounds the flow without a probe.
- 2026-12-03: the Done of that day says that `on_a_slow_lossy_link_the_drain_waits_for_its_queue` bounds the last 20
  keys at two idle echoes as the real path does not; it held at its one seed of the loss and on a link of exactly
  125 bytes a millisecond, which the real one is not (Decision 9). The new test of the fake path,
  `on_the_slow_lossy_link_as_netem_carries_it_each_seed_keeps_the_echo` (`pace/sim_shape_tests.rs`, beside the lab's
  shapes, moved there from `sim_tests.rs`, which was at 492 lines), runs eight seeds with and without the headers.

## Done

Partial, 2026-11-04, merged from its draft (`88c9a2d`; its patch of russh made again at the merge
against the tree with T-664's, `vendor/patches/russh/0004-window-low.patch`; its entry of the lossy
link's rate is T-673).

- The causes, found by a port of the pace and of the fake path that gave T-661's figures to the
  byte: a slow path's whole window went as one message each round trip (podssh now asks for
  messages of 8 KiB, `pace::PACKET`, and tops a window up once a quarter of it is used, by
  `Handler::window_low` of the patch); a drain ended on a guess where a loss's stall made a burst
  (it now ends at its first clean round trip, once no other bulk channel has bytes in flight).
- `cargo test -p podssh-ssh --lib pace`: 43 passed; the fake slow path moves 4,953,775 bytes of
  today's 4,980,736 (99%, the test's bound back at 90%) with an echo of 162 ms, where today's is
  3,009 ms; the cellular path 99% at 113 ms. The russh patch's tests (`--lib client::`): 39 passed.
  `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,289 passed, 0 failed. Plants:
  `t670-drain-guess`, `t670-half-room`, `t670-low-unasked`, `t670-others-ignored`,
  `t670-packet-unasked`, `t661-no-drain` and `t661-target-unasked` caught; at the merge
  `t670-packet-unasked` was missed by the wire's test (russh's server in this process sent small
  messages anyway), so a test of the client's configuration now holds the size asked for, and the
  plant aims at it. Clippy and rustfmt clean.
- T-660's matrix, `python3 scripts/feel-matrix.py target/x86_64-unknown-linux-musl/release/podssh
  --runs 3 --roads openssh,direct,role,node --shapes cellular,slow,far`, a key's echo (p50) beside a
  download, before and after: slow 2,399 to 390 ms by `--direct` and 2,680 to 547 ms through the
  relay role (OpenSSH 16,265 ms), but 486 to 761 ms through a node; cellular 98 to 120 ms by
  `--direct` and 109 to 139 ms through the role, its download while typing 1.2 MiB/s again; far
  122 ms as before, its download while typing 1.1 MiB/s (0.8 after T-661, 2.1 before it).
- Waits, so the entry is partial: the download while typing on the far link, and the node's road on
  the slow link.

2026-11-25, a measurement at `1d39c43` (the gate's static binary, run 45626673455): `feel-netem.yml` with
`shapes=far,cellular,slow`, `roads=openssh,direct`, 3 runs (run 45637970311). A key's echo beside a download (p50):
far 120.5 ms by `--direct` (idle 120.9), OpenSSH 339.6; cellular 84.3 (idle 61.1), OpenSSH 1,680.2; slow 486.1 (idle
102.2), OpenSSH 2,226.0. The download while typing: far 3.1 MiB/s by `--direct`, OpenSSH 5.7; cellular 1.1 each; slow
0.1 each. The gap that stays is the far link's download while typing; the node's road on the slow link was not in
this run.

Partial, 2026-11-27 (merged from `t670-pace` onto `main`, verified on Antigravity Linux x86_64, Rust 1.99.0):

- **Far link typing download (3.1 -> ~5.7 MiB/s):** wired `feel::options` (`crate::ssh::window::on` from
  `crate::ssh::window::road`) into `crates/podssh-cli/src/ping/mod.rs` and `ping/cold.rs` (Decision 7), with
  table-driven unit tests in `crates/podssh-cli/src/ping/feel.rs` (`options_give_each_road_its_window_cap`) and
  `crates/podssh-ssh/src/pace/sim_tests.rs` (`on_every_lab_shape_a_download_beside_typing_keeps_its_rate_and_its_echo`).
- **Role / node slow-link echo latency:** capped `crates/podssh-relay/src/serve/forward.rs:342` downlink reads to
  16 KiB (one TLS record); the `node` road's 64 KiB / 32 KiB atomic outer framing lives in `PodUtils/podcrates`
  (`pod-e2e` `carry.rs:106`, `pod-session` `pump.rs:59`, `pod-relay` `legs.rs:46` / `route.rs:210`, Decision 8) and
  awaits a COORD issue `(to podcrates)` and re-measurement on `feel-netem.yml` and `feel-matrix.py --roads
  openssh,direct,role,node --shapes far,cellular,wifi,slow`.
- Checks: `cargo test --locked -p podssh-ssh --lib pace` (55 passed), `cargo test --locked -p podssh-cli --lib
  ping::feel` (4 passed), `cargo test --locked -p podssh-relay --features serve,plain-ws --test relay_serve_backpressure
  --test relay_serve_h2 --test relay_serve_reverse` (3, 9 and 6 passed), `cargo test --locked -p podssh-cli --test ping`
  (17 passed); `cargo clippy --locked -p podssh-ssh -p podssh-relay -p podssh-cli --all-targets -- -D warnings -A
  clippy::collapsible_if` and `cargo fmt` clean.

2026-12-03, a measurement at `bb30d38` (the gate's static binary, run 47031408149): `feel-netem.yml` with each shape,
`roads=openssh,direct,osewa-quic,osewa-ws`, 5 runs (run 47049417401). The download while typing: far 5.4 MiB/s by
`--direct` (OpenSSH 5.7: 95%, over the bar of 90%; 3.1 on 2026-11-25), cellular 1.1, wifi 0.9 and slow 0.1, each as
OpenSSH's. A key's echo beside the download (p50, idle in brackets): far 153.0 ms (120.5), OpenSSH 340.1; cellular
82.9 (60.7), OpenSSH 1,680.4; wifi 43.8 (20.5), OpenSSH 378.2; slow 255.9 (102.1), OpenSSH 3,213.7, its p95 1,316.7.
The far link's bar holds. Left (the entry stays partial): on the slow link the echo's p50 is 2.5 times the idle one,
over the bar of twice (486 ms on 2026-11-25), with a p95 of 1.3 s; and the node's road on the slow link, whose framing
is podcrates'. Read by halves (`direct.slow.json`, 40 keys under load): the first 20 keys' p50 310 ms, which
wait behind the window that the channel opened with (Decision 8 of T-661, as
`on_a_slow_lossy_link_the_drain_waits_for_its_queue` models), and the last 20 keys' 225 ms, 2.2 times idle, where
that test bounds them at twice; osewa's
WebSocket road 163 ms on the same link, OpenSSH 3,245. The gap to close is the drain's last 10%, after the first keys.

Draft, 2026-12-03 (Decision 9; not built: a drafting agent's worktree):

- The cause, in a port of the pace and of the fake path to Python that gave T-673's figures to the byte: the rate's
  interval of a round trip on the slow link counts a message that was on its way during a loss's stall as if the path
  carried it then, and reads up to 232 kB/s on a path of 125, which the best of 5 s keeps; the fake path's test hid it
  by its one seed and its link of a round number. And a window of a message of 8 KiB beyond its round trip, with a
  third more, queues two idle echoes even at the path's rate.
- Changed: `pace::PACKET` 4 KiB (`crates/podssh-ssh/src/pace/mod.rs`); the rate over 64 KiB at least
  (`path::RATE_BYTES`, `Path::long`, `crates/podssh-ssh/src/pace/path.rs`); the fake path's link carries each
  segment's headers when asked (`Run::with_headers`, `sim_tests.rs`); the new test
  `on_the_slow_lossy_link_as_netem_carries_it_each_seed_keeps_the_echo` and the lab's shapes in
  `pace/sim_shape_tests.rs`; `a_rate_over_64_kib_holds_a_message_counted_early` (`path_tests.rs`); the manual's note,
  `docs/cli.md` and `docs/architecture.md` say 4 KiB; plants `t670-packet-8k` and `t670-rate-of-an-interval`.
- `cargo test -p podssh-ssh --lib pace`: 57 passed at the merge (2026-12-03, Linux x86_64, Rust 1.99.0); in the port, the
  new one fails on the tree before, 13 of its 16 runs over two idle echoes.
- `podssh-ssh --lib` 700 (`run_tests` and `pace::wire_tests` among them) and `podssh-cli --lib` 1,521 passed; clippy of
  the gate's packages clean; `--test frames_e2e` 5, `--test ping` 17, `--test persist_forwards` 4, `--test mux` 4,
  `--test man_page` 12, and podssh-relay's `relay_serve_backpressure` 3 and `relay_serve_h2` 9: passed.
- `sh scripts/plant-each.sh --here t670-packet-8k t670-rate-of-an-interval`: 2 caught, 0 missed, each at
  `on_the_slow_lossy_link_as_netem_carries_it_each_seed_keeps_the_echo`.
- The real path: `feel-netem.yml` on the gate's static binary of the merged commit, `shapes=far,cellular,wifi,slow`,
  `roads=openssh,direct,osewa-ws`, `runs=5`: see the measurement below. The bar: on `slow`, `direct.slow.json`'s last 20 keys' p50 at
  most twice the idle echo (204 ms) and its `typing_bytes` at 90% of OpenSSH's at least; on `far`, the download while
  typing at 90% of OpenSSH's at least (5.4 of 5.7 MiB/s before); cellular and wifi as on 2026-12-03 (83 and 44 ms,
  1.1 and 0.9 MiB/s). If the slow link still waits over twice idle, read its keys by halves again and compare the
  rate that the pace measured (a `--log-level trace` run, `pace` lines) with the stream's 119.6 kB/s.

2026-12-03, the measurement of the change: `feel-netem.yml` on the static binary of `63ab1de`'s gate (run 47087668932),
`shapes=none,far,cellular,wifi,slow`, `roads=openssh,direct,osewa-ws`, 5 runs (run 47095072582). The slow link: the
last 20 keys' p50 129 ms (idle 102.3; the bar 204; 225 before), the first 20 keys' 180, the whole run's 162.7 (255.9
before); osewa's WebSocket road 149, OpenSSH 2,306. The download while typing, `--direct` against OpenSSH: slow
113.8 kB/s against 118.3 (96%), wifi 1.02 MB/s against 1.08 (95%), far 5.68 against 5.97 (95%), cellular 1.16 against
1.19 (97%). A key's echo beside the download (p50): far 149.7 ms (OpenSSH 343.4), cellular 83.5 (1,680.5), wifi 58.9
(322.1; 43.8 before, with its download 0.9 MiB/s then and 1.0 now). Each bar of the Prove holds on `--direct`. The node's
road on the slow link, whose outbound framing is podcrates' (COORD-156, #369), goes to T-1119. Closed.

# T-672: TLS tickets kept across runs, once a release of rustls lets a client write one

**Source:** T-664's draft, 2026-11-04 (the study of osewa, Q99; `docs/research/osewa-paper.md`, G4).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** blocked

## Problem

A run's first TLS handshake with each relay host is a whole one: rustls keeps its tickets in the
process's memory alone (T-444), so each run receives the certificate's chain again and checks it,
and through a proxy that intercepts TLS with TLS 1.2 it pays the round trip that a resumption
saves there. In TLS 1.3 with no early data, a resumption takes one round trip, as a whole
handshake does (T-664's Correction), so the gain there is bytes and a check, not time on the path.

## Premise

- rustls 0.23.46 gives a client no way to write a ticket or to make one again:
  `Tls13ClientSessionValue::new` is `pub(crate)`, and the type has no encoding (T-664's Correction).
- rustls/rustls#2907 ("client: make client cache values serializable") was merged on 2026-02-06 on
  the line of 0.24, and no release carries it (the newest, 0.23.46 of 2026-10-14, read on
  2026-11-04).

## Approach

1. Once a release of rustls encodes a client's session value: rustls, tokio-rustls and the crates
   that link them moved to it, as Dependabot moves a dependency.
2. The store of sessions of T-664 (`PodUtils/podssh:crates/podssh-ws/src/tls/store.rs`) writes each TLS 1.3 ticket
   to a private file of the cache, mode 0600, beside the groups: by the server's name and by the
   trust that verified the session (T-444's rule: a resumed handshake checks no certificate), at
   most a few tickets a server, each used once and removed when it is taken, none past its
   lifetime; never early data. A ticket is a secret: never in a log, never in a `Debug`.
3. A file that does not read is set aside, as the groups' is.

## Prove

```sh
cargo test -p podssh-ws --test tls_resume
```

Two processes against rustls's server: the second's first handshake is `Resumed`; under another
trust, `Full`. Planted: a ticket written and not read, and the test fails.

## Blocker

rustls's maintainers: a release of rustls that carries rustls/rustls#2907, which podssh's
dependencies then take. Nothing in podssh waits for it but this entry; T-664 keeps the group of
the key exchange, which the release of 0.23 lets a store keep.

## Correction

2026-11-05. The store of TLS sessions (`PodUtils/podssh:crates/podssh-ws/src/tls/store.rs`) is `pod-tls` of
PodUtils/podcrates (T-684, `v0.2.0`; taken by podssh on 2026-11-05), and `podssh-ws` keeps
a thin wrapper. The work of the Approach (item 2) is done in PodUtils/podcrates under its
`AGENTS.md`, once rustls's release is there, and podssh takes it by the next tag (Rule Q3,
`docs/decisions.md`). The test of the Prove, `tls_resume`, is then a test of `pod-tls` (`cargo test
-p pod-tls --test tls_resume`), run in that repository. The Blocker stands.

# T-673: The rate's best on a lossy link: a burst after a loss's stall read as the path's rate

**Source:** the draft of T-670, 2026-11-04 (its Decision 5).
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The pace's rate is the best of its samples of the last 5 to 10 s, each the bytes of an interval of a
round trip at least over its length. On a link that loses packets, a lost one holds each byte
behind it a round trip, and they then come at once. In the port of T-661's fake path with the loss
of `scripts/fake_shape.py` (a segment in a hundred, 1 Mbit/s, 100 ms), one sample read 213,269 B/s
on a path of 125,000, and the first sample of a download 202,271; the best kept each for 5 to 10 s,
the target was twice the path's, and a key after T-670's drain waited three idle echoes (296 to
325 ms, idle 101) where the same path with no loss gives 162 ms.

## Premise

- `crates/podssh-ssh/src/pace/path.rs:213` says "pub(super) fn count(&mut self, now: Instant, n: u64) -> bool {":
  an interval ends at the first message past its length, which after a stall is the stall's first,
  so the next interval opens with the rest of the burst.
- `crates/podssh-ssh/src/pace/path.rs:10` says "/// A rate is the best of the samples of the last 5 to 10 s; older, none:".

## Approach

1. An interval ends at the end of a burst: a message that came within a quarter of a message's time
   at the best rate after the one before it belongs to the interval before; a burst longer than an
   interval ends it anyway. In the port this read the sample after a stall as 124,302 B/s.
2. Find why the first sample of a download still read 202,271 with that rule and a gap of 1 ms, in
   the port, before any rate.
3. A drain's clean round trip that a loss held reads long (124.5 ms on a path of 100 in the port):
   the least of a drain's round trips, not its first.

## Prove

```sh
cargo test -p podssh-ssh --lib pace
```

On the fake path's slow lossy link (`on_a_slow_lossy_link_the_drain_waits_for_its_queue`), the last
20 keys' p50 at most twice the idle echo.

## Done

2026-11-05.

- An interval of the rate ends at the end of a burst: a message within half a message's time at
  the best rate of the one before it (1 ms before any rate) came in the same burst, and an
  interval whose length passed ends at the first message after the burst, at the burst's last; a
  burst longer than an interval, as a fast path's flow, ends it anyway. Half, not the quarter of
  item 1: a message that was on its way during a stall came 31 ms after the burst on the slow lossy
  link, where a message takes 66 ms.
- Item 2's cause: the messages that a loss held came with the interval's first message, at its
  start, and were counted as if they came later (the first sample, 32 KiB in 197 ms, read 166 kB/s
  with the burst rule alone). Each message of the opening's burst now opens the interval too, for at
  most a burst's gap, and after a sample the next interval opens at a message that came that soon
  after the last one, by the rate just measured.
- Item 3 is not needed: the drain's long round trip came from the rate. Each round trip subtracts
  the time of the bytes behind the timed byte at the measured rate, and a rate a third over the
  path's left 16 ms of each message in it (the least read 115.7 ms on a path of 100); with the
  path's rate it reads 99.7 ms.
- On the fake path's slow lossy link (`on_a_slow_lossy_link_the_drain_waits_for_its_queue`, now
  bounded at two idle echoes): the rate's best 125,387 B/s on a path of 125,000 (166,335 before),
  the least round trip 99.7 ms, and the last 20 keys' p50 177 ms, idle 101 (325 before). The other
  four runs of the fake path moved by under 0.5 percent.
- `cargo test -p podssh-ssh --lib pace`: 47 passed; the crate whole, each target, passed. Four
  tests are new (a burst after a stall, the opening's burst, a message on its way, a burst longer
  than an interval); three of the old ones end their interval one message later. Plants
  `t673-burst-ends-the-interval`, `t673-opening-counted` and `t673-on-its-way-counted` caught.
  Clippy and rustfmt clean.


# T-675: The gate red since T-664: the record of the keys that hosts took loses a change, and the stall's check names the old first request

**Source:** the gate of `b9cfebc` and each push after it, 2026-11-04 and 2026-11-05.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Since T-664 the gate failed on each push, in three jobs, and the release of `v1.1.0-beta.3` waited
on it:

- `gate (ssh)`, `macos` and `windows` failed by turns in `cold_connect`: a test read no key kept for
  its host, where its login had just kept one. The two tests of the binary log in at once, and each
  change of the record reads the whole file and writes it whole, with no lock: the change written
  last keeps only its own host. `podssh each` logs in to its hosts at once in one process, so a run
  lost the keys of all its hosts but one, and their next logins asked first.
- `gate (release)` failed `faults.kex_stall` each time: its harness keeps the cache of the earlier
  checks, so the first request to log in is now the signature of the key that the host took (T-664),
  and its wait is named `the signed publickey request`; the check looked for `the first request to
  log in`, the name of the `none` request.

## Premise

- `crates/podssh-ssh/src/accepted.rs` at `9794df1`, lines 173 and 183, said "let mut kept =
  record().unwrap_or_default();" in `took` and `refused`, with no lock around the read and the write.
- `crates/podssh-ssh/src/keys_at_once.rs:50` says "the signed publickey request", and
  `scripts/interop-faults.sh` at `9794df1`, line 392, grepped "did not answer the first request to
  log in within 10 s" alone.

## Approach

1. One lock of the process around each change of the record; a test of six changes at once over a
   file that is slow to read, planted without the lock.
2. The stall's check twice, in a harness of its own (`scripts/interop-faults.sh` is at 500 lines):
   with no cache, the first request is `none`; with the key that the host took kept by a login to
   OpenSSH itself, the first request is that key's signature. Each wait is named.

## Decision

2026-11-05 (the session). No row of `docs/decisions.md` settles these.

1. **A lock of the process, not a lock of the file.** Two processes can still race; the loser costs
   a later login two round trips, nothing else, and a lock of a file is a capability to probe
   (rule 1). Lost: `flock` on the cache file.
2. **The check renamed `kexstall.first`, beside `kexstall.signed`, in `scripts/interop-kexstall.sh`**,
   as `cargo todo interop` ties each prefix of an id to one harness. Lost: one check that takes either
   name, which would not show that both waits are named.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib accepted
cargo test -p podssh-ssh --test cold_connect
sh scripts/plant-each.sh --here t675-changes-at-once
cargo todo interop
```

The test of six changes at once passes, and fails planted. The interop ids meet the baseline.

## Done

2026-11-05.

- `accepted::took` and `accepted::refused` change the record under one lock of the process; the
  test `changes_at_once_in_one_process_each_stay` keeps six hosts' changes over a file that takes
  30 ms to read. Planted (`t675-changes-at-once`, the lock gone), it fails: caught.
- `scripts/interop-kexstall.sh` (harness `kexstall`, floor 2) runs the stall twice. Against OpenSSH
  9 on this host with the stand-in of `scripts/fake-stall.py`: `kexstall.first` and
  `kexstall.signed` ok, each exit 255 after 10 s with its wait named. `cargo todo interop`: 741 ids
  of 56 harnesses meet the baseline.
- `cargo test -p podssh-ssh --test cold_connect` 8 times: 3 passed each time; `--lib accepted`: 8
  passed. Clippy and rustfmt clean.

# T-794: `cold_connect`'s test of the auth request failed at random on a busy runner

**Source:** the gate of `cfc3ae3` (run 43726773977, step `ssh`, #266), 2026-11-15.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`the_auth_request_follows_the_service_request_with_no_wait` failed once in the gate: "the login took 1.443329657s,
3.6 answers late", against a bound of 3.5. The rerun of the same run passed, and 20 runs in 20 passed on this host.

## Premise

- The test measured the whole login over a link 400 ms late each way and asked for fewer than 3.5 delays (1.4 s): three
  waits are 1.2 s, so 0.2 s was left for the CPU of a login in a debug build, which a runner busy with the step's other
  tests passed (0.24 s).

## Approach

1. Count the waits, not the CPU: the same login with no delay first, its time subtracted.
2. A delay of 800 ms, so that 3.5 delays leave 0.4 s on each side of the three waits.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test cold_connect
```

20 runs in a row, and runs with each core busy; planted, the wait for the service's answer back in russh, it fails.

## Done

2026-11-15. `crates/podssh-ssh/tests/cold_connect.rs`: `login_over(late)`, the login with no delay first and its time
subtracted, and `FAR` of 800 ms. `cargo test -p podssh-ssh --test cold_connect`: 20 runs in 20 passed (4 tests each);
5 runs in 5 passed with four busy loops on the host's 4 cores. Planted, the patch 0007's hunk undone in
`vendor/russh/src/client/encrypted.rs` (the client waits for the service's answer again): "the login took 3.23689951s,
35.994077ms of it with no delay: 4.0 answers late", failed; reverted. rustfmt clean.



# T-799: russh 0.65.2 and ssh-key 0.7.0-rc.12 in the place of the copies; tailscale-rs v0.7.1 read and held

**Source:** `upstream.yml`'s scheduled run of 2026-11-16 (run 43906617031, at `0370b0b`), job `vendored`.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`scripts/check-vendored.py` failed: russh released 0.65.2, ssh-key 0.7.0-rc.12 and tailscale-rs v0.7.1, none of them
the copy or the release read. russh 0.65.1 fixed two advisories (GHSA-736f-c93q-9fwx, GHSA-9264-jvgf-6w2f) and a
defect that podssh hits: its agent client's `lock`, `unlock`, `remove_identity` and `extension` took the agent's
FAILURE for success (43a46d6), so `podssh agent unlock` with a wrong password said "Agent unlocked." and exited 0.
russh 0.65.2 pins `ssh-key = "=0.7.0-rc.12"`, so both move together.

## Premise

- The run's lines: "FAIL russh released 0.65.2, which is neither the copy (0.65.0) nor the one judged (0.65.0)", and
  the same of ssh-key 0.7.0-rc.12 and tailscale-rs 0.7.1.
- `vendor/README.md` ("russh", "How to carry it to another version") gives the steps; each patch is a diff of the tree
  before it.

## Approach

1. russh: the published 0.65.2, then the eleven patches in order; 0008's hunks of `src/negotiation.rs` moved beside
   upstream's new `guessed_ignored`; its hunk of `src/msg.rs` kept (upstream's 7c59594 takes the same order; the
   patch's only matches more).
2. ssh-key: the published 0.7.0-rc.12, its patch 0001 (the short ECDSA scalar, which rc.12 still refuses), and the two
   test keys out as before.
3. The requirements and the lock files follow; podssh's code follows rsa 0.10 where it names it.
4. tailscale-rs: read and held (each crate moved under `crates/`, so each of 29 patches would need a rebase, and none
   of its fixes reaches a path of podssh's); the line "Upstream read" says so.

## Prove

```sh
python3 scripts/check-vendored.py
cargo test -p podssh-ssh -p podssh-cli
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib client::
```

`podssh agent unlock` with a wrong password exits non-zero; the patches' tests and podssh's tests of them pass.

## Done

Done, 2026-11-16. Each release read (a reading of the changes from 0.65.0 to 0.65.2, rc.11 to rc.12 and v0.6.1 to
v0.7.1, by the crates of crates.io and the commits): russh 0.65.2 and ssh-key 0.7.0-rc.12 are the copies now, each from
the crate whose SHA-256 is the index's checksum (`78229f06...`, `0701b552...`); russh's patches 0001 to 0007 and 0009 to
0011 applied as they were, 0008's two hunks of `src/negotiation.rs` moved beside upstream's `guessed_ignored`, and each
patch was written again against the new tree (the shipped tree is the crate plus the patches, `diff -r` empty);
ssh-key's 0001 applied as it was, the two test keys out. The crates require russh 0.65.2; `Cargo.lock` takes rsa
0.10.0 and pkcs1 0.8.0, `fuzz/Cargo.lock` the two copies. tailscale-rs v0.7.1 is held, its line "Upstream read" says
why. `vendor/README.md` says each. A test, `agent_failures_of_unlock_and_remove_are_refusals` of
`tests/agent_cli.rs`: a wrong unlock password exits 77 and a key that the agent does not hold is not "removed"; on
russh 0.65.0 it fails ("Agent unlocked.", exit 0). `cargo test -p podssh-ssh -p podssh-cli` 2891 passed, 0 failed;
russh's own `--lib` 235 passed; clippy (the gate's lints) and rustfmt clean. `upstream.yml` by hand at
`a7932ec` (run 43921238333): success, its check of the copies passed; `chisel interop` there passed too. Done.

# T-863: russh 0.65.4 read: carried in the place of the copy, for six advisories on podssh's paths

**Source:** `upstream.yml`'s scheduled run of 2026-11-23 (run 45241141618, at `444b5181`), job `vendored`.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`scripts/check-vendored.py` failed: "FAIL russh released 0.65.4, which is neither the copy (0.65.2) nor the one judged
(0.65.2)". The scheduled check stays red until a session reads the release and moves the copy or the line "Upstream
read". russh 0.65.3 and 0.65.4 (both of 2026-11-21) fix seven advisories; six reach paths that podssh uses: its SSH
client (each `podssh ssh`), its server (`podssh serve`) and its agent server (`podssh agent`).

## Premise

- `scripts/check-vendored.py:130` fails when the newest release is neither the copy's version nor the one that the
  line "Upstream read" names; that line of russh's section is `vendor/README.md:101`, and named 0.65.2 (T-799).
- `vendor/README.md` ("How to carry it to another version") gives the steps; each patch of `vendor/patches/russh/` is
  a diff of the tree before it, and the shipped tree is the published crate plus the fifteen patches.
- russh 0.65.4 still pins `ssh-key = "=0.7.0-rc.12"` (the index of crates.io), the copy of vendor/ssh-key, so
  ssh-key does not move.

## Approach

1. Read the changes from 0.65.2 to 0.65.4: the published crates of crates.io (each checked against the index's
   SHA-256: 0.65.3 `00daa3a9...`, 0.65.4 `569d8c45...`), `diff -r` of the trees, and the release notes of
   Eugeny/russh (v0.65.3, v0.65.4).
2. russh: the published 0.65.4, then the fifteen patches in order; each patch whose hunks no longer apply moves onto
   the new tree, and each patch is written again as the diff of the tree before it.
3. The crates' requirement of russh follows (0.65.4); the lock files follow at the next build (cargo resolves the
   path package's new version).
4. `vendor/README.md`'s russh section (the copy, the line "Upstream read", what moved), the root `Cargo.toml`'s
   comment, and AGENTS.md's map line follow.

## Decision

Carry 0.65.4, not hold it. The advisories that reach podssh (the release notes of v0.65.3 and v0.65.4):

- GHSA-66vf-xq4p-pg7q (84717fc): the client took a KEX host key and signature of another algorithm than the
  negotiated one, an `ssh-rsa` (SHA-1) signature where `rsa-sha2-512` was negotiated among them; and an RSA
  `hostkeys-prove-00` signature whose hash the client does not allow. Each `podssh ssh`.
- GHSA-ppq4-8rhp-9xrq (8900287): a server grew the client's unbounded queue of replies with USERAUTH_FAILURE (or
  CHANNEL_OPEN_FAILURE) that answered no request, before the login. Each `podssh ssh`.
- GHSA-7qgr-cjxw-6vjf (0e033c0): the client, and the server, took CHANNEL_OPEN_CONFIRMATION or CHANNEL_OPEN_FAILURE
  for a channel that waited for no answer (an incomplete fix of GHSA-47hw-gvq5-r2gm). `podssh ssh` and `podssh serve`.
- GHSA-m6v5-wqxv-mffh (951bfb5): the server's handler was still called for a channel that the peer had closed with
  output queued. `podssh serve`.
- GHSA-vfx7-2c3m-7fq5 (753d239): the agent server leaked a timer task, never cancelled, for each key added with a
  lifetime (`ssh-add -t`). `podssh agent` serves russh's agent server (`crates/podssh-cli/src/agent/serve.rs`).
- GHSA-v3vc-7662-5hv7 (7631717): the agent server signed after a lock that came while `Agent::confirm_request`
  waited. `podssh agent` keeps russh's default `confirm_request`, which awaits nothing, so its window is small; the
  fix (the check after each wait) reaches it all the same.
- GHSA-xm3f-jwj9-3x8m (1feab69) is russh-config's `ProxyCommand`, a crate that podssh does not take.

Beside them, defects on the same paths: the client answered REQUEST_FAILURE to a global request that wanted no reply
(ee04c3b, #828); a second LOCK of the agent appended its password to the first. The server's banner moves from the
SERVICE_ACCEPT to the first USERAUTH_REQUEST (b6219a7, #714; `podssh serve` sends no banner), and the MACs drop
generic-array (f71a1b7) with no change of behaviour.

Held (the loser): the copy at 0.65.2 with the line "Upstream read" moved. It would leave each advisory above in the
binary, where T-799's rule was to carry on any advisory or a defect that podssh can hit; the rebase is two patches
of a few lines.

Two patches moved:

- 0007 (T-680, the auth request behind the service request): upstream's `AuthRequest` gained `banner_sent` after
  `rejection_count`, so the field `service_accept_due` and its two initializers moved beside it; and upstream's
  `write_auth_request_if_needed` counts each request it writes (`self.pending_auth_requests += 1`, for
  GHSA-ppq4-8rhp-9xrq), which the patch's hunk keeps: the request written behind the service request is counted as
  each other is, else the server's USERAUTH_FAILURE to it would be refused as one that answers no request (Error::
  Inconsistent) and each failed method would end the connection.
- 0013 (T-780, the loop's step): upstream's client `Session` gained `pending_auth_requests` after `ext_info_count`,
  so the field `step`, the types `Step` and `StepNow` and `reply_step`, and the initializer moved beside it.

No new test of podssh's: each fix comes with upstream's own tests in the crate (`client::kex::
negotiated_host_key_algorithm_tests`, `client::encrypted::tests::hostkeys_proof_rsa_hash_must_be_an_allowed_algorithm`,
`client::tests::unsolicited_userauth_failure_is_rejected`, `client::tests::global_request_is_answered_only_if_it_wants_a_reply`,
the agent server's `lifetime_constraint_expires_key_without_a_timer_task`, `sign_is_rejected_when_locked_during_confirm_request`
and `lock_does_not_append_to_an_existing_password`, the server's `open_replies_for_established_channel_are_rejected` and
`peer_close_with_queued_output_ends_channel`, and `tests::test_auth_banner_is_sent_once`), which russh's `--lib` runs;
the two rebased patches are proven by their own tests in podssh (`crates/podssh-ssh/tests/cold_connect.rs` for 0007,
whose failed first method must not end the connection; `crates/podssh-ssh/tests/loop_step.rs` for 0013). A
podssh-level test of the second LOCK cannot be written from the command line: russh's server already refuses a LOCK
of a locked agent; only two LOCKs that race through `confirm_request` met the defect.

## Prove

```sh
python3 scripts/check-vendored.py
cargo test -p podssh-ssh -p podssh-cli
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib
```

The check of the copies passes; podssh's tests pass, `cold_connect` and `loop_step` among them; russh's own `--lib`
passes, the tests of the patches and upstream's new tests of the advisories among them. The shipped tree is the
published crate plus the fifteen patches (`patch -p1` of each, in order, on the crate, then `diff -r` empty).

## Done

Draft, 2026-11-23: each release read (0.65.2 to 0.65.4, by the crates of crates.io, each checked against the
index's SHA-256, and the release notes of v0.65.3 and v0.65.4); carried. `vendor/russh` is the published 0.65.4
(`.cargo_vcs_info.json`: `4977b1af...`) plus the fifteen patches; 0007's and 0013's hunks moved as the Decision says,
each other patch applied as it was (with offsets only), and each of the fifteen written again as the diff of the tree
before it (`git diff` of a scratch history, one commit for each patch). Measured in the draft: each patch applied in
order with `patch -p1` to a fresh copy of the 0.65.4 crate, and with `git apply` (and `git apply --directory=vendor/russh`,
the README's way) to another: `diff -r` against `vendor/russh` empty each time; the copy before, 0.65.2 plus the old
patches, was `diff -r` empty against the old `vendor/russh`. The crates require russh 0.65.4 (`crates/podssh-ssh`,
`crates/podssh-cli`, `crates/podssh-relay`). `vendor/README.md` (russh's section, the line "Upstream read", the
ssh-key lines that name the russh that pins it), the root `Cargo.toml`'s comment and AGENTS.md's map line follow.
Merged and run here (2026-11-23, Linux, Rust 1.100): `Cargo.lock` resolved with cargo 1.99 to russh 0.65.4 (its
dependency on generic-array gone); `fuzz/Cargo.lock`, stale since podcrates `v0.63.0`, resolved with it. russh's own
`cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib`: 252 passed. `cargo test -p
podssh-ssh`: each suite passed (`cold_connect`, `loop_step`, `serve_algorithms`, `kex_guess` among them).
`cargo test -p podssh-cli`: 246 suites, 2512 passed, 3 failed: `tests/job_far.rs` at the container's stand-in of `rm`,
as at the baseline. clippy (the gate's lints) and rustfmt clean. `python3 scripts/check-vendored.py` could not reach
crates.io through this container's proxy (403, exit 2: a check that could not run): `upstream.yml` by hand on `main`
at `f789df28` (run 45309689224) passed.

# T-838: An algorithm policy as a pure verdict: the same check on a server's KEXINIT and on a client's, with a named policy file

**Source:** the donor study of 2026-11-18, report 15 (jtesta/ssh-audit at its pinned commit); the tracker issue is PodUtils/podssh#317
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A user who must show that a host offers only the agreed algorithms, or a node that must refuse a client
which offers weak ones, has no way in podssh to say so. `Ciphers`, `KexAlgorithms` and the like restrict
what podssh offers (T-505); nothing judges what the peer offered.

## Premise

- Read: the algorithm lists are assembled and kept in one place
  (`crates/podssh-ssh/src/algorithms/mod.rs:90-112`, `own` and `assemble`), and the first names that a host
  gave in its KEXINIT are already read and kept (`crates/podssh-ssh/src/kex_first.rs`,
  `crates/podssh-ssh/src/handshake_side.rs`); so an observation of a peer's lists exists, with no verdict.
- Read: `podssh serve` has per-key rules and no algorithm rule (`crates/podssh-ssh/src/server/rules.rs`).
- Read: the exit contract is sysexits (78 config, 69 unavailable, 255 for `ssh`); ssh-audit's 3, 2, 1 are
  not podssh's.
- Read in the report, not verified here: ssh-audit's policy file is a `key = value` list of ordered
  expected names plus host key sizes and markers (jtesta/ssh-audit:src/ssh_audit/policy.py:112-121,
  :213-219), and `Evaluate` returns a bool, a list of four-field mismatches and a string
  (jtesta/ssh-audit:src/ssh_audit/policy.py:341, :234). It reads sizes of host keys by their measured
  type and does not check that the returned type is the requested one: a port of it carries that
  defect (jtesta/ssh-audit:src/ssh_audit/hostkeytest.py:201-219). Its text and JSON outputs disagree about
  an unknown algorithm (jtesta/ssh-audit:src/ssh_audit/ssh_audit.py:152-154).

## Approach

1. A versioned policy document: name, version, ordered expected lists for the four name-lists,
   optional entries, host key size floors, markers. Read ssh-audit's grammar so its files load unchanged;
   a field that podssh does not know is refused (78), never ignored.
2. `Observed` (banner, four lists, compression, sizes by the type actually returned) and a total,
   I/O-free `evaluate(policy, observed) -> Verdict` with mismatches as expected and actual. A returned type
   that was not requested is a mismatch.
3. Call sites, one at a time: `podssh ssh --policy FILE` on the server's KEXINIT before authentication;
   `serve` on a client's, before authentication; a probe in `podssh health --policy FILE` and
   `podssh doctor`. The verdict goes to stdout as JSON; exit 0 pass, 78 mismatch, 69 no reading.
4. Do not ship ssh-audit's built-in database of 60 policies; a user brings a file. If a shared verdict type is
   wanted by podnet or podvm, ask podcrates before writing it here.
5. `podssh man` documents the grammar and the exit codes (`docs/cli.md`, "The manual").

## Decision

- **Where the verdict falls:** in the client handler's `check_server_key`, before `RequiredRSASize` and
  before `known_hosts` (a refused server gets no question of its key). Lost: a russh patch that hands the
  whole peer KEXINIT to `kex_done` (a fourteenth patch, and `kex_done` runs after the exchange, also on a
  rekey); a separate probe connection before the session (a second connection, against rule 2).
- **The observation's requested host key** is the client's first name of its own KEXINIT that the server
  offered (RFC 4253, 7.1), read from the same record; the returned type is the key that came. A returned
  type that is not `key_type_of(requested)` is the mismatch `host key type`, and that key's size is not
  credited to any rule. Lost: reading russh's negotiated name (not exposed to `check_server_key`).
- **Sizes as ssh-audit judges them:** equal, or at least as large with `allow_larger_keys`. The entry said
  "floors"; equality is ssh-audit's rule, and its files must give the same verdict here.
- **What one exchange cannot measure** (the size of a host key type that was not agreed, a group-exchange
  modulus) is `unmeasured`: exit 69 from `health --policy` when nothing else failed; `ssh --policy` goes on.
  Lost: passing it (ssh-audit's silent credit), or a connection for each type (more connections; a later
  step of `health`).
- **Markers:** `ext-info-s`, `ext-info-c` and the two strict-kex names are judged only by a policy whose
  `key exchanges` names one of them (ssh-audit's built-in files name them; the Prove's one-name policy
  names none). Lost: always raw (the Prove's policy could never pass), always stripped (ssh-audit's files
  would then fail).
- **Grammar:** ssh-audit's keys, case as written, `name` and `version` required; a duplicate key is
  refused (ssh-audit lets the last win, which hides a typo); `false` is taken for each boolean, where
  ssh-audit refuses it. `header` is the first line before the version line (the record keeps one).
- **ssh's output:** a mismatch or no reading prints the verdict JSON on stdout and exits 78 or 69; a pass
  says the verdict at `-v` alone, as stdout is the session's. `--result-file`'s `failure` is `policy`.
  `--policy` refuses `--persist`, `--upgrade`, `-M`, `-S` and `-O` (64), whose connections are not the one
  judged handshake; a file's `ControlPath` has no effect with it. Lost: judging each of those flows (each
  has its own connect path; a later step).
- **`health --policy` is a probe with no login:** the judge ends the destination's connection at the
  verdict, so no credential is needed and `known_hosts` is not read; `--preflight` is refused with it (64).
  Lost: log in and judge on the way (needs a credential for a check that needs none).
- **A client policy on a server** is the mismatch `policy side` (78), inside the total `evaluate`, not a
  separate refusal.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib policy
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test policy_check
```

A table-driven test that does not exist yet: one table of (policy, observation, verdict) cases, with
observations captured from OpenSSH and Dropbear; the same table runs both directions. A planted
`evaluate` that compares a size without the type fails the returned-type case. Against OpenSSH in the
box: a policy that lists only `curve25519-sha256` passes with `KexAlgorithms curve25519-sha256` set on the
server and exits 78 without it.

## Correction

- Read 2026-11-23: no observation of a peer's lists existed. `kex_first.rs` keeps only the first key
  exchange and the first host key algorithm (from russh's `Names::peer_first`, a patch of
  `vendor/patches/russh/0008-kex-guess.patch`), and `handshake_side.rs` read each packet's header and
  skipped its body. So the Approach's observation is made here: `handshake_side.rs` now keeps each side's
  first KEXINIT payload whole (64 KiB at most), and `podssh_ssh::policy::kexinit` reads its ten lists.
  No russh patch is needed: the bytes pass through podssh's own `Watched` stream.
- Shared code first (2026-11-23): podcrates at `v0.82.0` has no policy or verdict type. Its one KEXINIT
  reader is private to `pod-services-watch` (`src/ssh.rs`, `name_lists`), a tool of podcrates that no
  consumer takes (`publish = false`), and it reads lists from a socket of its own. So the policy and the
  verdict are podssh's; if podnet or podvm want the verdict type, that is an ask of podcrates (Approach 4).

## Done

Draft, 2026-11-23 (`draft-t838`), Approach 1, 2 and the client half of 3:

- `crates/podssh-ssh/src/policy/`: `file.rs` (the grammar, `parse`, refusals with their line),
  `verdict.rs` (`Observed`, `Mismatch`, `Verdict`, `evaluate`), `kexinit.rs` (the ten lists, `agreed`,
  `key_type_of`), `seen.rs` (an `Observed` from the record and russh's key), `mod.rs` (`Judge`, the exit
  constants 0, 78, 69, the JSON); tests `tests.rs` (one table of the verdict, the returned-type case,
  Dropbear, the KEXINIT reader, the judge) and `file_tests.rs` (ssh-audit's two forms load; one table of
  refusals, the unknown field among them).
- `handshake_side.rs` keeps the first KEXINIT payload; `handshake.rs` gives `Record::offers`;
  `handler.rs` judges at `check_server_key`; `run.rs` gives `HopError::Policy` and the 78 or 69 of
  `run_outcome`; `options.rs` carries `algorithm_policy`.
- CLI: `--policy FILE` rows of `ssh` and `health` (`flags/policy.rs`), `SshArgs::policy`,
  `crate::policy::load` (78), `health/policy.rs` (the probe), the refusals with `--persist`, `--upgrade`,
  connection sharing and `--preflight`; the manual (`man/notes_policy.rs`, EXIT STATUS words) and
  `docs/cli.md`, "An algorithm policy".
- Tests, merged and run here 2026-11-23 (Linux, Rust 1.100, OpenSSH 9.6p1): `cargo test -p podssh-ssh --lib
  policy` 8 passed (its tables of 22 verdicts and 18 refusals); `--lib handshake` (the KEXINIT kept however it is
  cut) 13 passed; `cargo test -p podssh-cli --lib policy` 17 passed; `--test policy_check` against this host's
  sshd, 4 passed (not skipped); the manual's checks (`--lib man` 115, `--test man_flag_parity` 6, `--test
  flag_table` 9, `--test tree` 14) passed after `llms-full.txt` was written again; clippy of podssh-ssh and
  podssh-cli, all targets, `-D warnings`, and `cargo fmt --check`: clean. The planted `evaluate` that credits a size by the returned type: waits
  for T-251.
- The gate at `35d51884` (run 45165024241) failed its steps ssh, ts and iroh on this entry's `tests/policy_check.rs`:
  its four tests left their `podssh-node-live-policy-*` scratch in the temporary directory, which the gate refuses
  (T-272). Each scratch now has the harness's `Cleanup`, which removes it at each end, the early returns among them;
  `--test policy_check` 4 passed and left nothing (2026-11-23).
- Remains: `podssh serve`'s call site on a client's KEXINIT follows once T-841 is merged
  (`crates/podssh-ssh/src/server/` is another draft's now); the probe in `podssh doctor`; the observations
  of the table are the default lists as the sources of OpenSSH and Dropbear name them, not captured bytes
  (the CLI test reads a live sshd's); `--persist`, `--upgrade` and connection sharing with `--policy`.

Draft, 2026-11-23 (`draft-serve-rest`), the call site of `podssh serve` (Approach 3, its second item):

- `crates/podssh-ssh/src/server/policy_gate.rs`: `Gated`, the server's stream with the client's bytes read by
  the client side's own reader of a handshake (`handshake.rs`'s `side` is `pub(crate)` now); the verdict falls in
  the read that brings the KEXINIT's last byte, or at NEWKEYS with none kept, before russh reads a message after
  it. A mismatch or no reading: one line through `Settings::say` (the client's address, or `with no address (a
  pipe)`, the verdict's line and each mismatch as `FIELD expected A,B, got C`), then `Conn::end` with
  `podssh serve: this client's algorithms do not meet the policy "NAME"`, which ends the connection by T-842's
  path (a disconnect, then the hangup of its children). `handler.rs` rejects each key of an ended connection, so
  no key logs in between the verdict and the disconnect. `policy::observe_client` (`seen.rs`) reads the client's
  lists in the direction it sends; it offers no host key, so a size rule is unmeasured and never refuses.
  `Settings::policy` carries it; with none, the stream is as it was.
- CLI: `serve --policy FILE` (`flags/policy.rs`'s `SERVE_POLICY` in `SERVE_FLAGS`), `ServeArgs::policy`,
  `serve.rs`'s `client_policy` (a policy without `client policy = true` is refused at the start, 78, before a
  host key is made); `--print-unit` carries it as an absolute path (`node_install/print.rs`). The manual
  (`notes_policy::SERVE_JUDGE` in serve's notes, the 78 of EXIT STATUS), `docs/cli.md` ("An algorithm policy",
  and the `DISCONNECT` row of serve's replies with `serve_algorithms_openssh.rs`'s table).
- Tests: `server/policy_gate_tests.rs` (one table of five cases: client policy, the client's offer, the fields its
  line names; no reading and no policy; the verdict however the bytes are cut) and
  `crates/podssh-cli/tests/serve_policy_openssh.rs` (OpenSSH's client with `KexAlgorithms=curve25519-sha256`
  logs in under a policy of that one name; its default offer gets 255, the policy's name in the disconnect, and
  serve's line naming `key exchanges`; a policy of a server is 78 at the start). Merged and run here (2026-11-23):
  podssh-ssh `--lib policy` 11 passed (the gate's table among them), `--lib handshake` 13; `--test serve_policy_openssh`
  2 passed against OpenSSH 9.6p1, `serve_algorithms_openssh` 3, `serve_openssh` 9, `serve_lifecycle_openssh` 2;
  podssh-cli `--lib` 1256; clippy and fmt clean; no scratch left in the temporary directory.
- Decision (the hook): a reader of the client's bytes in serve's stream, beside russh, and T-842's end of a
  connection. Lost: a russh patch that hands the client's KEXINIT to the server's `Handler` (a fourteenth patch
  of `vendor/russh`, for bytes that pass through podssh's own stream anyway); a check at the first
  authentication request alone (the key exchange would run to its end first, and a policy that refuses a weak
  key exchange should not run it; the handler's check stays as the second path); writing a DISCONNECT packet
  into the stream from the reader (it would race russh's own writes inside a packet).
- Decision (a server's policy given to serve): refused at the start (78). Lost: running it, which would refuse
  each client with the mismatch `policy side`, a setup that went wrong found only at the first login.
- Remains: the probe in `podssh doctor` (`doctor/mod.rs` is at 500 lines: its `DoctorArgs` and dispatch must be
  split before a `--policy` beside `--hop` fits; a `podssh_ssh::probe` function that records the server's
  KEXINIT with a `Record` and returns the `Verdict` is the way); the observations of the table are still the
  default lists, not captured bytes; `--persist`, `--upgrade` and connection sharing with `ssh --policy`.

Draft, 2026-11-23 (`draft-doctor-policy`), the probe in `podssh doctor` (Approach 3, its last call site); with it
each call site of the Approach is done:

- The split first, with no change of behaviour: `doctor/args.rs` holds `DoctorArgs` and `parsed` (moved whole
  from `doctor/mod.rs` with their comments; `mod.rs` re-exports both), so `mod.rs` is at 425 lines.
- `podssh_ssh::probe::algorithm_policy(stream, policy, within) -> Result<Verdict, String>` (`probe.rs`): a
  handshake with a `Record` on its stream and a handler that calls the same `Judge` (probe mode) with
  `policy::observe(record.offers(), key)` at `check_server_key`, then refuses; `Err` is why there is no reading.
- `doctor --hop HOST --policy FILE`: `doctor/policy.rs` (`check`, one more connection by the hop's own road and
  TLS, `wrapped` of `hop.rs` now `pub(super)`; `line`, the text) and `hop.rs`, whose probes give the line
  `hop policy` after `hop key`: `ok` with the policy's name and version on a pass; `FAIL` naming each mismatch as
  `FIELD: expected A,B (optional D), got C`; `????` with no reading, or with a size that one exchange cannot
  measure. When a probe before it ends the hop's section, the line is `????` and says so, so an asked policy is
  never silent; `PODSSH_OFFLINE` gives it `????` too. Doctor's exit rule holds (a FAIL is 1, a `????` never fails
  the run). `--policy` without `--hop` is 64 and a file that does not load is 78 (`crate::policy::load`), both in
  `run_doctor` before the report starts.
- Flags and manual: `flags/policy.rs`'s `DOCTOR_POLICY` in `DOCTOR_FLAGS` (after `--hop`); `parsed.rs` and
  `dispatch.rs` carry `policy`; `man/notes_policy.rs`'s `DOCTOR_LINE` in doctor's notes (`man/notes.rs`), each
  sentence 25 words or fewer, and doctor's words at 78 in EXIT STATUS; `docs/cli.md` ("An algorithm policy", and
  `--hop` in doctor's notes).
- Tests: `doctor/policy.rs` (one table of four readings: pass, two mismatches with an optional name and an empty
  list, unmeasured, no reading: the status and the words of each line); `podssh-ssh` `probe_tests.rs` (the probe
  against a russh server in this process set to `curve25519-sha256`: a pass, a mismatch naming `key exchanges`,
  and a stream that ends with no reading); `tests/policy_check.rs`, two more (against this host's sshd: a server
  set to `KexAlgorithms curve25519-sha256` gives `ok` and exit 0 with `hop login` still run, its default gives
  `FAIL` naming `key exchanges: expected curve25519-sha256, got ...` and exit 1; with no sshd it skips; `--policy`
  with no `--hop` is 64 and an unknown field is 78 with an empty stdout), each scratch with `Cleanup`. Merged and run here
  (2026-11-23, Linux, Rust 1.100, OpenSSH 9.6p1): `cargo test -p podssh-ssh --lib probe` 5 passed; podssh-cli `--lib`
  1257 (`doctor::policy` among them); `--test policy_check` 6, `doctor` 13, `doctor_hop` 3, `man_flag_parity` 6,
  `flag_table` 9, `tree` 14, after `llms-full.txt` was written again; clippy and fmt clean; nothing left in the
  temporary directory. Each item of the Approach is done: the policy file, the verdict, `ssh --policy`, `health
  --policy`, `serve --policy` and doctor's line. Known limits, each said by its refusal: `ssh --policy` with
  `--persist`, `--upgrade` or connection sharing (64); the planted `evaluate` waits for T-251.
- Decision (where the doctor's probe lives): a line of `--hop`'s section, on one more connection by the hop's
  road. Lost: a `doctor HOST` section of its own (doctor takes no destination; `--hop` already names a host and
  its road, as `-J` reaches it); judging inside `key`'s connection (`host_key` keeps no record, and a second
  handler there would mix two probes); calling `health/policy.rs`'s probe (it reaches the host through
  `podssh ssh`'s `Resolved`, the relay and `-J`, where doctor's hop is reached `--direct`; both share the `Judge`
  and `observe`, so the verdict is one code path).
- Decision (the line's status): doctor's three values, not health's exits. A mismatch is `FAIL` (exit 1); an
  unmeasured size and no reading are `????`. Lost: 78 and 69 from doctor (doctor's exit contract is 0 or 1, and a
  run of many checks would lose the others' verdicts).
- All items of the Approach are done. What the Prove names and this entry does not hold yet: the table's
  observations are the default lists as the sources of OpenSSH and Dropbear name them, not captured bytes (the CLI
  tests read a live sshd's); the planted `evaluate` waits for T-251; `--persist`, `--upgrade` and connection
  sharing with `ssh --policy` are refused (64), as the Decision says.

# T-839: A key sealed to the machine: a TPM 2.0 key that signs only while the measured boot state is the recorded one

**Source:** the donor study of 2026-11-18, report 16 (Foxboron/ssh-tpm-agent at its pinned commit); the tracker issue is PodUtils/podssh#317
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

A key file that is copied works anywhere its passphrase is known. A key that the TPM holds cannot be
copied, and one that also refuses to sign after a tampered boot cannot be used from a changed host.
podssh keeps keys in files, in an agent and on a security key (T-229), and has no key that the machine
state gates.

## Premise

- Read: key types live beside `crates/podssh-ssh/src/keygen.rs` and the security-key backend
  (`crates/podssh-ssh/src/sk/mod.rs`), whose flow (a probe of the device, a refusal where it is absent)
  is the pattern for a second hardware backend. No TPM code exists (grep `tpm` in `crates`, 2026-11-18:
  the only hits are `HttpMethod` in the quick tunnel files).
- Read: the keys and the identity of an end are `pod-identity` in PodUtils/podcrates (`AGENTS.md`, the
  map), so the sealed-key backend is an ask of podcrates by a COORD issue, not podssh code (Rule Q3).
- Read in the report, not verified here: ssh-tpm-agent makes the key under an SRK with `FixedTPM` and
  `FixedParent` (Foxboron/go-tpm-keyfiles:tpm.go:211), signs with a password auth, not a policy
  (Foxboron/go-tpm-keyfiles:tpm.go:362), and carries a policy slot that it parses and writes and never
  evaluates (Foxboron/go-tpm-keyfiles:der.go:42, Foxboron/go-tpm-keyfiles:config.go:17). No file
  mentions `PolicyPCR`, `PolicySigned` or `PolicyAuthorize` at the pin. So the donor proves the file
  format and the agent path, and the gate is this entry's own design (inferred).
- Read in the report: the key file's PEM type is `TSS2 PRIVATE KEY`
  (Foxboron/go-tpm-keyfiles:der.go:368); the device is `/dev/tpmrm0`
  (Foxboron/ssh-tpm-agent:utils/tpm.go:81); a global mutex serialises signing
  (Foxboron/go-tpm-keyfiles:signer.go:15).

## Approach

1. Research first, on a host with `swtpm` in the box: does `PolicyAuthorize` over a signed policy digest
   work with the PCR bank and selection that podssh would use? Two boot states (PCR extended or not),
   one accepted, one refused. Write the result in `docs/design.md`.
2. Ask podcrates (COORD issue `(to podcrates)`) for a sealed-key backend in `pod-identity`: a key in the
   TSS2 key file layout whose `authPolicy` is the digest of a `PolicyPCR` trial; a signer that builds the
   policy session, runs `PolicyPCR`, and signs. Offline update: a signed policy digest that
   `PolicyAuthorize` accepts, so a kernel update needs no reseal.
3. podssh: `podssh keygen --tpm --pcr 0,7,11`, a probe of `/dev/tpmrm0` at run time (no TPM: refuse with
   one line, 69; never fall back to a file key silently), the auth chain's key provider, and `serve`'s host
   key. The key that signs policy digests is kept offline; say in `docs/design.md` what a writer of the same
   disk can do if it is not.
4. The sandbox has no TPM: the backend is behind a probe, and the manual says so.

## Decision

- **Where the code lives: `crates/podssh-ssh/src/tpm/`, not `pod-identity`** (2026-11-24, the drafting
  agent; see the Correction). The codec's files (`wire.rs`, `rc.rs`, `cmd.rs`, `policy.rs`,
  `keyfile.rs`, `public.rs`, `flow.rs`, `unix.rs`) take no podssh type but russh's `PublicKey`, so a
  move to a crate of PodUtils/podcrates is a copy; the login's signer (`signer.rs`, `crates/podssh-ssh/src/keys_tpm.rs`) and
  `keygen -t ecdsa-tpm` stay podssh's. Lost: waiting for podcrates to make a TPM crate first (no
  second user asks for one today, and the entry would block on another session); `pod-identity`
  (it holds the relay end's Ed25519 seed, pins and allowlist, not SSH keys); `tss-esapi` of crates.io
  (it links the C library tpm2-tss, against the static binary of each release); `tpm2-protocol`
  1.2.4 of crates.io, a marshaller in pure Rust (updated on 2026-11-24, so younger than the two weeks
  that a pin wants; the dozen commands here are about 200 lines, each pinned by a byte vector of
  part 3). A crate of podcrates may take `tpm2-protocol` later.
- **The command line: `-t ecdsa-tpm` with `-O pcr=LIST` and `-O device=PATH`**, where the Approach
  wrote `--tpm --pcr 0,7,11`. Lost: new long flags, which `ssh-keygen` has none of; `-t` and `-O`
  already carry the security keys' type and options, and one table (`crates/podssh-cli/src/flags/keygen.rs`) renders the
  help and the manual.
- **PCR 7 by default** (the state of Secure Boot, which a kernel's update leaves alone, and the
  default of `systemd-cryptenroll`). Lost: `0,7` (PCR 0 moves with each firmware update, before the
  offline update exists); no default (a sealed key needs some PCR).
- **No TPM: exit 69** (`EX_UNAVAILABLE`), as the Approach says, where a missing security key exits
  1 as `ssh-keygen` does: `ssh-keygen` has no TPM key to follow. Other failures exit 1.
- **The file's `TPM2_PolicyPCR` body is the selection, then the digest**, the layout of
  openssl_tpm2_engine's files: a file of go-tpm-keyfiles' tests has it, and its key's `authPolicy`
  is `H(H(0 || 0x17F || body) || 0x16B)` with that body (computed with Python's `hashlib`,
  2026-11-24). The draft's text names the TPM's order (digest first); podssh reads both.
- **The key: ECDSA P-256 with SHA-256 in its scheme, `fixedTPM | fixedParent |
  sensitiveDataOrigin | adminWithPolicy | noDA | sign`, no `userWithAuth`**, so the TPM itself
  refuses the password (`TPM_RC_AUTH_UNAVAILABLE`). The parent: `0x40000001`, the H-2 P-256 storage
  key with unique fields of length zero, as go-tpm-keyfiles' `ECCSRK_H2_Template` (read at
  `8c9c2d10`).
- **No encrypted or salted session**: no parameter of these commands is secret (`docs/design.md`,
  "A key sealed to the machine").
- **The offline update: the layout of the draft of the key files** (2026-11-24, the second drafting
  agent; read at <https://www.hansenpartnership.com/draft-bottomley-tpm2-keys.txt>, 4.2.1 and 5, by
  `fetch.web.pkgforge.dev`). The key's own policy is one `TPM2_PolicyAuthorize` whose body is
  TPM2B_PUBLIC keySign, TPM2B_DIGEST policyRef and an empty TPMT_SIGNATURE (`TPM_ALG_NULL`); each
  signed policy of `authPolicy` is a `TPM2_PolicyPCR`, then a `TPM2_PolicyAuthorize` whose signature
  covers `H(approvedPolicy || policyRef)`. openssl_tpm2_engine writes and runs it so
  (kernelorg-mirror/linux_kernel_git_jejb_openssl_tpm2_engine:src/libcommon/tpm2-common.c, read on
  2026-11-24), and go-tpm-keyfiles parses and writes the field. Lost: a layout of podssh's own (no
  other reader could use the key).
- **The policy key: an ECDSA P-256 key of SSH** (`podssh keygen -t ecdsa`, in each format that
  `podssh ssh -i` reads, its passphrase asked). Lost: Ed25519 (no TPM checks it); RSA (a TPM checks
  RSASSA, but podssh would sign a prehash through aws-lc-rs with more code; a file whose policies
  another tool signed with RSA is passed to the TPM as the file holds it).
- **Its public area: openssl_tpm2_engine's template of an outside ECC key** (the attributes
  `sign`, `decrypt` and `userWithAuth`, no scheme, a SHA-256 name, coordinates of 32 bytes), so
  that both tools give the same key the same name and the same `authPolicy`. Lost: `sign` alone with
  an ECDSA scheme (another name for the same key).
- **`TPM2_LoadExternal` in the owner's hierarchy**: `TPM2_VerifySignature` gives a NULL ticket for a
  key of the NULL hierarchy, and `TPM2_PolicyAuthorize` refuses it (read on 2026-11-24 in
  microsoft/ms-tpm-20-ref:TPMCmd/tpm/src/command/Signature/VerifySignature.c and
  microsoft/ms-tpm-20-ref:TPMCmd/tpm/src/command/EA/PolicyAuthorize.c). A
  public area alone needs no authorization there. Lost: the NULL hierarchy.
- **A policyRef of 32 random bytes for each key** (the draft, 5.2.3): a policy signed for one key does
  not open another key of the same policy key. Lost: an empty policyRef, as systemd's.
- **The first signed policy is made with the key**, so `-O policy-key=FILE` takes the private key:
  the key signs a challenge before its file is written, as each sealed key does. Lost: the public key
  alone, which would make a key that cannot sign until a policy is added.
- **The command line: `-O add-policy` with `-O policy-key=FILE` and `-f KEY`, under `-t ecdsa-tpm`.**
  The file is replaced whole by pod-core's atomic replace, once the key signed with the new policy;
  `-C` names the policy; `-O pcr=LIST` names other PCRs than those of the newest policy. Lost: a long
  flag (`ssh-keygen` has none; `-O` carries the options of a key type); a change implied by an
  existing `-f` (a typing error would make a new key, or change one); `-s` (the certificates' flag).
- **The new state is the PCRs of now, read in this TPM**, so the policy key comes to the host for the
  moment of the signature. Lost: values given ahead (`-O pcr7=HEX`), which need a predictor podssh
  lacks (systemd-pcrlock predicts others). The manual says to sign a state only once its change is
  understood: the key then signs in it, a tampered one too.
- **The newest first, the older kept**: a new policy goes first, and one of the same PCRs and values
  replaces the older (a signature of ECDSA differs each time). The older stay, so that a return to an
  older firmware still signs. Lost: one policy only.
- **Each signed policy in a fresh session**, flushed when it fails, where openssl_tpm2_engine uses
  `TPM2_PolicyRestart`: one path that flushes on each failure, at the cost of one
  `TPM2_StartAuthSession` for each policy tried.
- **`approvedPolicy` from podssh's digest**, where openssl_tpm2_engine reads it with
  `TPM2_PolicyGetDigest`: the TPM compares it with the session's digest (`TPM_RC_VALUE`), and the
  digest is the one that the signature covers.
- **The login against OpenSSH (item 4) in `crates/podssh-cli/tests/keygen_tpm.rs`**, with the sshd of
  `crates/podssh-cli/tests/live_harness/sshd.rs`, ignored as it needs swtpm, and ended with a line
  where no sshd runs. Lost: `scripts/interop-keygen.sh`, whose build image has no swtpm and whose
  baseline (`scripts/interop-baseline.txt`) would take new ids that wait for a run.
- **`podssh agent`: the extension `tpm-add-key` in the layout of ssh-tpm-agent's `ssh-tpm-add`**
  (2026-11-24, the third drafting agent; read at Foxboron/ssh-tpm-agent:agent/client.go and
  Foxboron/ssh-tpm-agent:agent/agent.go on `master` at `a9d3ab36`, and golang/crypto:ssh/agent/client.go
  for the extension's frame, by `fetch.web.pkgforge.dev`): the extension's name, then the code 17, the
  string `TPMKEY`, the key file in PEM, a certificate, then the constraints. So `ssh-tpm-add` works
  with podssh's agent and `podssh agent add` with ssh-tpm-agent. The front keeps the keys as it keeps
  the security keys (`crates/podssh-ssh/src/sk/agent.rs`). Lost: an add of podssh's own name (no other
  tool would speak it); the file's path alone (the agent would read a file that the client named, and
  a client of another directory could not add); russh's `AgentClient::extension`, which writes the
  frame's length at its end and the contents as a string (podssh writes the frame itself).
- **The agent keeps a key only once it signed a fresh challenge in the TPM**, as `keygen` does: a key of
  another TPM or of a changed boot state is refused at the add, with the reason on the agent's stderr,
  not at the first login. Lost: no check (ssh-tpm-agent's way; a key that cannot sign would be listed).
  A certificate is refused (EXTENSION_FAILURE): the agent does not yet list a certificate of such a key.
- **serve's host key: a stand-in, no patch of russh.** russh's server keeps `PrivateKey`s and asks
  `Config::host_key_signer` first (patch 0015, T-856). The stand-in is the TPM's public key with a scalar
  of zeros, which p256's `SigningKey::from_slice` refuses, so a path that missed the signer fails and
  never signs wrong; serve's signer finds the TPM by the public key in a table of the process
  (`crates/podssh-ssh/src/tpm/host.rs`), so no type of serve's many paths changes. Lost: a patch of russh
  for a host key with no private part (an enum in `Config::keys`, through each negotiation: a larger
  patch, for what the existing seam already gives); a type of serve's own beside `PrivateKey` through
  `serve_listen`, `node_serve` and `serve_keys` (many signatures for one key). The TPM signs on the
  thread of the exchange (the signer's trait is synchronous): a second or so, once for each exchange.
  No TPM, or a key that does not sign at the start, exits 78 as any host key that serve cannot use,
  where `keygen` exits 69.
- **Windows: tbs.dll loaded at run time** (`LoadLibraryExW` from System32, `GetProcAddress`), as
  webauthn.dll is for a security key, with the types of windows-sys's `Win32_System_TpmBaseServices`.
  Lost: windows-sys's own declarations, which import tbs.dll at the start of the process (a Windows
  without it would not run podssh). The probe asks `Tbsi_GetDeviceInfo` for a TPM 2.0; a device named on
  Windows is refused ("no TPM: "). Each command runs on a thread of its own for 30 s; past it,
  `Tbsip_Cancel_Commands`, 5 s more, then the thread is left and the context takes no more. Lost: the
  submit on the caller's thread (TBS has no limit that podssh can set). The codes and the bound are in
  `crates/podssh-ssh/src/tpm/tbs.rs`, built on each system so that Linux's tests check them.
- **Where the owner's hierarchy has a password, the storage key kept at `0x81000001`.** Windows 10 1607
  and later set the owner's password at random and keep none (Microsoft's "Change the TPM owner
  password", read on 2026-11-24 by `read.web.pkgforge.dev`), so `TPM2_CreatePrimary` under the owner
  fails there and the TBS way alone could make no key. On `TPM_RC_BAD_AUTH`, the key is made under the
  persistent handle that the TCG's provisioning guidance gives the SRK, and the file names it; a load
  takes a parent of `0x81000000` to `0x81FFFFFF` as is. Lost: asking for the owner's password (Windows
  keeps none); Windows' Platform Crypto Provider (NCrypt; another key format, which no reader of the
  draft takes). Not measured on a Windows with a TPM: whether 0x81000001 is there and takes an empty
  password, as the TCG's guidance says.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test tpm_key -- --ignored   # needs swtpm
```

A test that does not exist yet: a key sealed to PCR 7 signs; after the PCR is extended the same key
file refuses (one line, not a panic); after a signed policy for the new value it signs again; a copy of
the key file on a second `swtpm` does not sign. OpenSSH verifies the signature. A planted signer that
authorises by a password and ignores the policy fails the PCR-changed case.

## Correction

Read on 2026-11-24 (PodUtils/podcrates:crates/pod-identity/README.md and PodUtils/podcrates:docs/design.md on `main`,
by `fetch.web.pkgforge.dev`): the Premise's second item does not hold. `pod-identity` is the Ed25519
identity of an end of a road (its seed, key files, pins and allowlist); the SSH client's keys, key
files and signers are `crates/podssh-ssh/src/keygen.rs`, `crates/podssh-ssh/src/keys.rs` and
`crates/podssh-ssh/src/sk/mod.rs`, which no crate of podcrates holds. No crate of podcrates speaks
to a TPM (its list of 63 crates on 2026-11-24 has none). The Approach's step 2 is therefore an ask of
whether podcrates takes the module (Done, below), not a backend that podssh waits for.

## Done

Drafted on 2026-11-24 (branch `d-t839`), a first part; merged by the main session on `main` after `c2ba3bb`, built
and tested (2026-11-24, Rust 1.99.1). The merge added two `type`s for clippy's `type_complexity`, removed an unused line of
`tests/tpm_key.rs`, ran rustfmt, moved `## Decision` before `## Prove`, and moved the citations. The whole suite:
425 suites, 4264 passed, 3 failed (`job_far`, at this container's stand-in of `rm`, as before).

- The codec, sans-IO (`crates/podssh-ssh/src/tpm/`): the frame of a command and a response, sized
  buffers, the response codes in one line each with their place (`wire.rs`, `rc.rs`); the commands
  CreatePrimary, Create, Load, StartAuthSession, PolicyPCR, PolicyGetDigest, Sign, FlushContext,
  PCR_Read, PCR_Extend and GetCapability (`cmd.rs`); the selection of PCRs and the policy digest
  (`policy.rs`); the `TSS2 PRIVATE KEY` in DER and PEM (`keyfile.rs`); the public area, the two
  templates and SSH's key and signature (`public.rs`); the sequences, which flush each handle on each
  path (`flow.rs`). `cargo test -p podssh-ssh --lib tpm::codec_tests`: passed, in `--lib`'s 537 (byte vectors of
  part 3 written by hand, the codes, the PCRs, the digest of PCR 7 of zeros, the key file of
  go-tpm-keyfiles read, recomputed and written back byte for byte, cut and flipped files refused).
- A TPM in software for the tests (`soft.rs` of the module, now PodUtils/podcrates' `pod-tpm`): `cargo test -p podssh-ssh --lib tpm::flow_tests`,
  passed (a key signs and ssh-key verifies it; after PCR 7 changes the same file is refused in
  one line; a copy in another TPM does not load; the password signer and a policy of other PCRs are
  refused; a trial digest that differs makes no key; 12 PCRs in two reads; no handle left).
- The probe (`crates/podssh-ssh/src/tpm/unix.rs`, `crates/podssh-ssh/src/tpm/other.rs`, `tpm::probe`): `/dev/tpmrm0`, else a named device or a
  socket; `/dev/tpm0` alone, no device, a plain file and `PODSSH_TPM_DEVICE=none` each refused with
  one line that starts "no TPM: "; the TPM must answer GetCapability. Each command has 30 s
  (`O_NONBLOCK` and `poll`).
- `podssh keygen -t ecdsa-tpm [-O pcr=LIST] [-O device=PATH]` (`crates/podssh-cli/src/keygen_tpm.rs`):
  probe (69), make, a signature of a fresh challenge checked before any write, `FILE` and `FILE.pub`;
  `-y` and `-l` read the public key from the file. `cargo test -p podssh-cli --lib keygen_tpm`:
  passed, in `--lib`'s 1280; `cargo test -p podssh-cli --test keygen_tpm`, 4 passed (no TPM: 69, one line, no
  file; usage errors 64 first; `-y` and `-l` of go-tpm-keyfiles' file; a login with it and no TPM
  exits 255 and names the reason and the file); with swtpm, `cargo test -p podssh-cli --test
  keygen_tpm -- --ignored`, 1 passed with swtpm 0.7 of Ubuntu 24.04 (a key made through the binary logs in to russh's server).
- The login (`crates/podssh-ssh/src/keys_tpm.rs`, `crates/podssh-ssh/src/tpm/signer.rs`): a key file of a TPM given with
  `-i` is probed, skipped with its reason when no TPM answers, and signed in the TPM after the server
  took the key; the tests of `keygen_tpm` above run it against russh's server.
- The manual: the `-t` and `-O` rows, a note of `keygen`, an example, `PODSSH_TPM_DEVICE` in
  ENVIRONMENT, and 69 in EXIT STATUS. `cargo test -p podssh-cli --lib man`: passed; `man_page` 11, `man_flag_parity` 6, `man_json` 4,
  `flag_table` 9 passed; `llms-full.txt` written again. Documents:
  `docs/cli.md` ("Keys sealed to a TPM"), `docs/design.md` ("A key sealed to the machine"),
  `docs/STATUS.md` (a row, `unreleased`).
- Against swtpm: `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test tpm_key -- --ignored`,
  1 passed with swtpm (libtpms) and OpenSSH 9.6p1's `ssh-keygen` (a key sealed to PCR 7 signs and OpenSSH's `ssh-keygen -Y check-novalidate` verifies
  it; the password signer gets `TPM_RC_AUTH_UNAVAILABLE`; a copy on a second swtpm does not load;
  after `PCR_Extend` of PCR 7 the file is refused in one line).

What the merge runs first: `cargo todo remap docs/cli.md docs/design.md docs/STATUS.md
crates/podssh-ssh/src/keys.rs crates/podssh-ssh/src/keygen.rs crates/podssh-ssh/src/lib.rs
crates/podssh-cli/src/keygen.rs crates/podssh-cli/src/keygen_convert.rs crates/podssh-cli/src/lib.rs
crates/podssh-cli/src/flags/keygen.rs crates/podssh-cli/src/man/facts.rs
crates/podssh-cli/src/man/notes_keygen.rs crates/podssh-cli/src/man/data.rs
crates/podssh-cli/src/man/examples.rs`, then the tests above, clippy, and the plant of the Prove (the
signer by password, `testing::sign_ignoring_policy`, must fail where the policy signer passes): each done; the
planted signer gets `TPM_RC_AUTH_UNAVAILABLE` from swtpm, in the run above.

What is left of the entry:

1. The research of the Approach's step 1 and the offline update: `TPM2_PolicyAuthorize` over a
   policy digest that a key kept offline signs (`TPM2_LoadExternal`, `TPM2_VerifySignature`, the
   ticket), the file's `authPolicy` with signed policies, and `podssh keygen` to sign a policy for a
   new boot state; the Prove's case "after a signed policy for the new value it signs again".
   Done (below), 2026-11-24.
2. `podssh agent` holding a key of a TPM, and `serve`'s host key in a TPM. Done (below), 2026-11-25.
3. Windows: TBS (`Tbsi_Context_Create`, `Tbsip_Submit_Command`) in the place of
   `crates/podssh-ssh/src/tpm/other.rs`. Done (below), 2026-11-25; its own test runs in the gate's `windows` job.
4. A login through `podssh ssh -i` against OpenSSH's sshd with swtpm, in the interop harness.
   Done (below), 2026-11-24.

Drafted on 2026-11-24 (branch `d-t839b`, on `main` at `1c513c2`), items 1 and 4; merged by the main session
on `main` after `dd1f9a9`, built and tested (2026-11-24, Rust 1.99.1). The merge cut the `-O` row's sentence of 35
words that the manual's check found to 25 or fewer, and wrote `llms-full.txt` again:

- The offline update in the codec (`authorize.rs` of the module, now PodUtils/podcrates' `pod-tpm`): the policy key's
  public area and name, the body of `TPM2_PolicyAuthorize` in the file, its digest in
  `policy.rs` of the module, now PodUtils/podcrates' `pod-tpm` (it starts again from zeros), and the commands
  `TPM2_LoadExternal`, `TPM2_VerifySignature` (with its ticket) and `TPM2_PolicyAuthorize`; the
  key file's `authPolicy` read and written (`keyfile.rs` of the module, now PodUtils/podcrates' `pod-tpm`, `AuthPolicy`).
  `cargo test -p podssh-ssh --lib tpm::codec_tests`: passed, in `--lib`'s 543 (byte vectors by hand from part 3,
  and the name and the digest of a key's `TPM2_PolicyAuthorize` computed with Python's hashlib:
  `000b5b68...`, `c35d02a6...`; the DER of a file with a named signed policy by hand).
- The sequences (`flow_signed.rs` of the module, now PodUtils/podcrates' `pod-tpm`): a key of a policy key, its trial
  of the policy with the ticket of nothing, and its first signed policy; a signature that tries each
  signed policy, the newest first, in a fresh session; a new signed policy for the PCRs of now. The
  TPM in software (`soft.rs` of the module, now PodUtils/podcrates' `pod-tpm`) checks ECDSA in `TPM2_VerifySignature`, makes
  tickets of its own seed, and takes in `TPM2_PolicyAuthorize` only the session's digest and its own
  ticket. `cargo test -p podssh-ssh --lib tpm::signed_tests`: passed (signs; refused in one line
  after PCR 7 moved; signs again after a signed policy of the new value; another policy key, a
  swapped signature and a policy moved to PCR 0 are refused; the planted flow, a ticket of nothing
  outside a trial, gets `TPM_RC_VALUE` of parameter 4; an Ed25519 policy key and a key of PCRs alone
  are refused; no handle is left).
- `podssh keygen -t ecdsa-tpm -O policy-key=FILE` and `-O add-policy`
  (`crates/podssh-cli/src/keygen_tpm.rs`; `crates/podssh-cli/src/keygen.rs` lets `-O add-policy`
  past its check of an existing file). `cargo test -p podssh-cli --lib keygen_tpm` and `cargo test -p
  podssh-cli --test keygen_tpm`: passed, `--lib` 1283 and `keygen_tpm` 5 (`-O add-policy` with no TPM exits 69 and leaves the file
  as it was; with no key file of a TPM at `-f`, one line and 1; without `-O policy-key`, 64).
- Against swtpm: `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test tpm_key -- --ignored`:
  2 passed with swtpm and OpenSSH 9.6p1's `ssh-keygen` (the new test: a key of a policy key signs; after `PCR_Extend` of PCR 7 it is refused in
  one line; another policy key cannot add a policy; after `tpm::add_policy` it signs again and
  OpenSSH's `ssh-keygen` verifies it; one bit changed in the policy's signature is refused by
  `TPM2_VerifySignature`, the plant of the TPM's own check).
- Item 4, against swtpm and OpenSSH's sshd: `CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test
  keygen_tpm -- --ignored`: 2 passed with swtpm and OpenSSH 9.6p1's sshd (`/run/sshd` made first; without it the
  test says "did not run" and passes) (the new test: `podssh keygen -t ecdsa-tpm -O policy-key=`,
  `podssh ssh -i` to sshd runs `echo sealed`; after PCR 7 moved it exits 255 and says why; after
  `-O add-policy` it logs in again).
- The manual: the `-O` row, a note of `keygen`, two examples. `cargo test -p podssh-cli --lib man`
  and `--test man_page --test man_flag_parity --test flag_table`: passed; `keygen` 11, `keygen_cert` 5,
  `keygen_known_hosts` 4 passed; rustfmt and the gate's clippy clean; the default members checked for Windows
  (`--target x86_64-pc-windows-gnu`). Documents:
  `docs/cli.md` ("Keys sealed to a TPM"), `docs/design.md` (the offline update), `docs/STATUS.md`.

What the merge runs first: `cargo todo remap docs/cli.md docs/design.md docs/STATUS.md
crates/podssh-cli/src/keygen.rs crates/podssh-cli/src/flags/keygen.rs
crates/podssh-cli/src/man/notes_keygen.rs crates/podssh-cli/src/man/examples.rs`; rustfmt;
`podssh man --llms index > llms.txt` and `podssh man --llms full > llms-full.txt`; the tests above,
clippy, and each file at 500 lines or fewer (each is now).

The ask of PodUtils/podcrates, filed as COORD-141 (#351) on 2026-11-24:
"podssh drafted a TPM 2.0 codec and the key file `TSS2 PRIVATE KEY` in pure Rust
(PodUtils/podssh `crates/podssh-ssh/src/tpm/`, T-839): the frame and the response codes, a dozen
commands, the policy digest of `TPM2_PolicyPCR`, the key file, the sequences over a `Transport`, and
the way through `/dev/tpmrm0` or a socket, with no podssh type but russh's `PublicKey`. No crate of
podcrates speaks to a TPM. A key sealed to the machine is of use to podnet's and podvm's node keys
too. Would podcrates take it as a crate (`pod-tpm`), with Windows' TBS beside it? Until it answers,
the module stays in podssh, written so that a move is a copy."

2026-11-24, a defect of the merge of `d-t839b` (`59778bd`), found by the whole suite: `tpm/authorize.rs` signed a
policy with `PrivateKey::try_sign`, which `crates/podssh-ssh/tests/no_rsa_private_op.rs` (T-257) forbids outside
`rsa_key.rs`, as a generic signer of an SSH key can reach the `rsa` crate's private operation. The merge had run
the TPM's own tests alone. Repaired: `PolicyKey::sign` takes the key's ECDSA P-256 scalar and signs the SHA-256 of the
message with `p256`'s prehash signer (`p256` declared in podssh-ssh; the lock gains its edge). Run here (Rust 1.99.1):
`--test no_rsa_private_op` 2 passed; `--lib` 543 passed; with swtpm, `--test tpm_key -- --ignored` 2 passed (the TPM
checks the new signature of a policy) and `podssh-cli --test keygen_tpm -- --ignored` 2 passed (the login to sshd
after a signed policy); clippy, rustfmt and the Windows check clean.

Drafted on 2026-11-24 (branch `d-t839c`, on `merge-839b` at `1d5070b`), items 2 and 3; merged by the main session on
`main` after T-161, built and tested (2026-11-25, Rust 1.99.1). The merge fixed a test's comparison of a key's comment
(`as_str_lossy`), a clone of a `Copy` point (clippy), an unused import, and the swtpm test of the agent, which hung:
the front lists russh's keys first, through the pipe to russh's agent server, which the test left unserved; it serves
it now as `podssh agent` does (`russh::keys::agent::server::serve`). The whole suite: 430 suites, 4312 passed, 3 failed
(`job_far`, at this container's stand-in of `rm`, as before).

- The software TPM signs any digest that it is given (aws-lc-rs's `sign_digest`), as a TPM does, and
  can have an owner's password and a storage key kept at `0x81000001`
  (`soft.rs` of the module, removed by the take of `v0.84.0`). The flows make a key under that kept key when
  `TPM2_CreatePrimary` meets `TPM_RC_BAD_AUTH`, and load a key of a persistent parent
  (`flow.rs` of the module; podssh's glue in `crates/podssh-ssh/src/tpm/mod.rs` since `v0.84.0`). `cargo test -p podssh-ssh --lib tpm::flow_tests`:
  passed, in `--lib`'s 565 (the new test: no kept key, one line that names both; with it, the file names
  `0x81000001`, signs, and is refused after PCR 7 moved; a parent of neither kind is refused before a
  command is sent).
- `podssh agent` (`crates/podssh-ssh/src/tpm/agent.rs`, chained in the front of
  `crates/podssh-ssh/src/credential_store.rs` after the security keys; `podssh agent add` and `remove`
  of a key file of a TPM in `crates/podssh-cli/src/agent/keys.rs`). `cargo test -p podssh-ssh --lib
  tpm::agent`: passed (added, listed after russh's key, signed and verified, refused while locked,
  removed; a changed boot state fails the signature and the add; a file of another TPM and no TPM are
  refused at the add; a certificate, a confirmation, an unknown constraint, another type and a cut
  request are refused; a lifetime ends; `tpm::agent::add` through `serve_client`).
- serve's host key (`crates/podssh-ssh/src/tpm/host.rs`; `crates/podssh-ssh/src/server/host_sign.rs`
  signs a stand-in in its TPM, and refuses one that no TPM holds; `crates/podssh-ssh/src/server/host_key.rs`
  reads a key file of a TPM; serve says so at its start). `cargo test -p podssh-ssh --lib tpm::host`:
  passed (the stand-in carries the TPM's public key and passes `host_key::check`; serve's signer
  signs an exchange hash that ssh-key verifies, and refuses after PCR 7 moved; the plants: ssh-key's own
  signing of the zero scalar fails, and an orphan stand-in is refused by serve's signer; an Ed25519 key
  stays russh's; no TPM, a changed boot state and a file of another TPM refuse the key at the start).
- Windows (`crates/podssh-ssh/src/tpm/windows.rs`, `crates/podssh-ssh/src/tpm/tbs.rs`; the feature
  `Win32_System_TpmBaseServices` of windows-sys in `crates/podssh-ssh/Cargo.toml`). `cargo test -p
  podssh-ssh --lib tpm::tbs`: passed on Linux (each code of TBS gives one line of "no TPM: "; a
  command in time gives its answer; a late one is cancelled and said late; one that never ends is left
  behind; a failed thread is no answer). In the gate's `windows` job, `cargo test -p podssh-ssh --test
  tpm_key on_windows_tbs_answers_or_says_there_is_no_tpm`: waits for the gate's `windows` job (a TPM 2.0 answers, or one line
  "no TPM: "; a named device is refused); the build for Windows: `cargo clippy --all-targets -p podssh-ssh -p podssh-cli --target
  x86_64-pc-windows-gnu -- -D warnings`, clean.
- Against swtpm: `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test tpm_key -- --ignored`: 4 passed
  with swtpm and OpenSSH 9.6p1's `ssh-keygen` (the new tests: russh's client takes an exchange that swtpm signed, and meets the TPM's key; after
  PCR 7 moved the host key is refused at the start; the agent's front signs with a key of swtpm, and
  OpenSSH's `ssh-keygen` verifies it).
- The manual: the notes of `agent`, `serve` and `keygen`, and `PODSSH_TPM_DEVICE`. `cargo test -p
  podssh-cli --lib man` and `--test man_page --test man_flag_parity --test flag_table`: passed; `agent_cli`,
  `agent_store`, `ssh_agent_forward` and `keygen_tpm` (with `--ignored`, swtpm and sshd) passed.
  Documents: `docs/cli.md` ("Keys sealed to a TPM"), `docs/STATUS.md`.

What the merge runs first: `cargo todo remap docs/cli.md docs/STATUS.md crates/podssh-ssh/src/tpm/flow.rs
crates/podssh-ssh/src/tpm/mod.rs crates/podssh-ssh/src/credential_store.rs
crates/podssh-ssh/src/server/host_key.rs crates/podssh-ssh/src/server/host_sign.rs
crates/podssh-cli/src/agent/keys.rs crates/podssh-cli/src/serve.rs crates/podssh-cli/src/man/notes.rs
crates/podssh-cli/src/man/notes_serve.rs crates/podssh-cli/src/man/notes_keygen.rs`; rustfmt;
`podssh man --llms index > llms.txt` and `podssh man --llms full > llms-full.txt`; the tests above,
clippy (also `--target x86_64-pc-windows-gnu`), and each file at 500 lines or fewer. Not measured: a
Windows with a TPM (the runner of the gate may have none), and whether its `0x81000001` takes an empty
password; the entry stays partial until the gate's `windows` job runs its test of TBS.

2026-11-25: the gate at `0c6e9c4` (run 45527696631) ran it: in the `windows` job (windows-2025), `tpm_key`'s
`on_windows_tbs_answers_or_says_there_is_no_tpm` passed, and the agent's tests said "no TPM: none here" there; the
`macos`, `windows-arm` and `gate (ssh)` jobs passed too. The entry is done. Not measured, as above: a Windows whose
TPM answers, and its `0x81000001` with an empty password (a tester's machine; the runner has no TPM).

2026-11-25, the take of PodUtils/podcrates `v0.84.0` (T-684, its `## Done`): the codec, the key file, the sequences,
the transports of a device and of a socket, and the TPM in software are `pod-tpm`'s, and `crates/podssh-ssh/src/tpm/`
is glue over it. Kept in podssh, each with its test: the way to Windows' TBS (`windows.rs`, `tbs.rs`), as this
entry's Decision on Windows asks for tbs.dll loaded at run time and a bound of 30 s with `Tbsip_Cancel_Commands`,
which `pod-tpm`'s TBS transport (feature `tbs`, not turned on) lacks; the storage key kept at `0x81000001` where
`TPM2_CreatePrimary` meets `TPM_RC_BAD_AUTH` (`mod.rs`, `create_signing`; `pod-tpm` takes the parent that it is given),
tested in `tpm::tests` with a transport that answers `TPM2_CreatePrimary` with `TPM_RC_BAD_AUTH`, as `pod-tpm`'s
`SoftTpm` has no owner's password; and the refusal of a key file's parent that is neither `0x40000001` nor
`0x81xxxxxx` before a command is sent.



# T-953: A value in double quotes keeps its quotes for most keywords of `-o` and of ssh_config

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: finding 1.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Port "2201"` in a file, or `-o 'Port "2201"'`, was refused "not a port" (78); so were `ServerAliveInterval`,
`StrictHostKeyChecking`, `IdentitiesOnly` and `Compression` in quotes. `HostName "127.0.0.1"` kept its quotes, and
`-G` printed `user "a b"` where OpenSSH prints `user a b`. `IdentityFile "..."` alone was read right.

## Premise

- Read: the parser of a keyword (`crates/podssh-cli/src/ssh/options.rs:136`) gave each keyword its value as written;
  only `IdentityFile`, `IdentityAgent`, `ForwardAgent`, `XAuthLocation` and `ControlPath` called `unquote`
  (`crates/podssh-cli/src/ssh/options_values.rs:118`). OpenSSH splits each line into words (`argv_split`): double
  quotes group a word and go, for every keyword.

## Approach

One place: `one_value` (`crates/podssh-cli/src/ssh/options_values.rs:107`) gives a value of one word in double quotes
without them, before any keyword reads it, also before the lists of algorithms. A list, a command and a forward
(`SPLIT_LATER`: the known_hosts files, `SendEnv`, `SetEnv`, the commands, the forwards) keep their quotes for their own
reading, which removes them by word, as before. A value of several words stays as given.

## Decision

- **Double quotes only.** OpenSSH 8.x and later also groups words in single quotes and reads `\` escapes; podssh's
  `words` reads double quotes alone, and a path with an apostrophe would change meaning if podssh took single quotes
  now. A later entry can take both, with OpenSSH's escapes, in `words` itself.
- **A value of several words is not refused.** OpenSSH refuses "garbage at end of line" for a keyword of one value;
  podssh keeps its reading (`User a b` is the user `a b`), as a refusal would break files that work today.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::options
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::keywords
```

`each_keyword_takes_its_value_in_double_quotes`: each keyword of `HONOURED` with a value of one word gives the same
settings in quotes; `User "a b"` and `HostName="127.0.0.1"` lose their quotes; `Port ""` is a missing value. Planted:
`one_value` returns the value as given, and the test fails at `Port`.

## Done

Drafted 2026-11-25 (`one_value` in `options_values.rs`, called in `apply_at`; the test in `options_tests.rs`; the
manual's note of a repeated value; `docs/cli.md`, "Options of `podssh ssh`").

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. Live, against this host's OpenSSH 9.6p1: `-G -F none -o 'User "a b"' -o 'Port "2201"'` prints `user a b` and `port 2201`, as `ssh -G` does. The planted run waits for T-251.


# T-954: `-G` prints no line for X11, the fork, `TCPKeepAlive` or `RekeyLimit`

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: finding 2.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`-o ForwardX11=yes` printed no X11 line, and `ForwardX11Timeout` and `ForkAfterAuthentication` of `-o` were never
shown, though podssh applies them; `tcpkeepalive`, `xauthlocation` and `rekeylimit`, which OpenSSH prints with its
defaults, were absent. The manual says `-G` prints each keyword podssh applies.

## Premise

- Read: `lines` (`crates/podssh-cli/src/ssh/dump.rs:104`) wrote a fixed list with no X11 keyword, no fork and none of
  the keywords that podssh accepts with a note (`keywords::NOTED`). Measured with OpenSSH 9.6p1 (`ssh -G -F none`,
  2026-11-25): `forwardx11` and `forwardx11trusted` after `exitonforwardfailure`, `forkafterauthentication` after
  `stdinnull`, `tcpkeepalive`, `tunnel` and `verifyhostkeydns` after `stricthostkeychecking`, `forwardx11timeout 1200`
  after `connectionattempts`, `xauthlocation` after `pubkeyacceptedalgorithms`, `tunneldevice any:any` after
  `connecttimeout`, `rekeylimit 0 0` after `escapechar`.

## Approach

- The X11 lines and the fork from what `-X`, `-Y`, `-f` and the keywords ask (`x11::shown`), whatever the request.
- `NOTED_PLACES` (`crates/podssh-cli/src/ssh/dump.rs:78`): each keyword of `keywords::NOTED`, the line it follows in
  OpenSSH's order, and OpenSSH's default where OpenSSH prints one; the value given goes in its place, one with no default
  prints when given. `WHEN_GIVEN` lists the keywords that podssh applies and `-G` prints only when given.
- A test holds the two tables to `keywords::HONOURED` and `keywords::NOTED`.

## Decision

- **`xauthlocation xauth`**: podssh finds xauth in PATH when `-X` runs; OpenSSH prints the path it was built with. A
  difference on purpose (`ON_PURPOSE` of `crates/podssh-cli/tests/ssh_config.rs`), as `serveraliveinterval 60`.
- **`forwardx11trusted no`**: upstream's default; Debian's and Ubuntu's patch makes it yes. `scripts/interop.sh` leaves
  the line out of its comparison, as it leaves `xauthlocation`.
- **`ipqos` prints only when given**: its default changed between OpenSSH's releases (`lowdelay throughput` on Ubuntu's
  9.6p1), and podssh applies none.
- **A value of a noted keyword prints as given** (`RekeyLimit 1G 1h`, where OpenSSH prints bytes and seconds): podssh
  does not apply it, and a parser of the sizes only for `-G` would be one more place to be wrong.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::dump
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test ssh_config --test ssh_config_file --test ssh_config_include
```

## Done

Drafted 2026-11-25 (`dump.rs`, `x11::shown`, `Shown` filled in `resolve.rs`; the expected lines of `ssh_config.rs` and
`ssh_config_file.rs` with the new lines, measured with OpenSSH 9.6p1; `scripts/interop.sh`; the manual's note of `-G`;
`docs/cli.md`).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-955: `--direct` with `-4` or `-6` is refused "not supported yet", though the fallback honours the family

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: finding 3.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh ssh --direct -4 HOST` (or `-6`, or `AddressFamily`) was refused "with --direct they are not supported yet"
(64), though the manual's first note says the direct road tries "the family of -4 or -6 when one is given", and the
fallback after the relay dials that family alone.

## Premise

- Read: `dialed::direct` (`crates/podssh-cli/src/ssh/dialed.rs:62`) refused each family. The fallback's dial,
  `after::dial` (`crates/podssh-cli/src/ssh/transport/after.rs:150`), resolves the name and dials the addresses of the
  family alone (T-253).

## Approach

`--direct` keeps the family: the road of `Transport::Direct` dials through `after::dial` when `-4` or `-6` is given
(`crates/podssh-cli/src/ssh/transport.rs:334`), so one rule serves both roads. An address of the other family is
refused before anything connects (64), as the relay road refuses it. The flags' help says so; "yet" goes.

## Decision

- **Through a proxy, the addresses of the family are given to the proxy as literals**, as the fallback does: a proxy
  keeps no family of a name. The alternative, to refuse `-4` with `HTTPS_PROXY`, would refuse what the fallback does.
- **`PODSSH_MPTCP` is not asked with a family**: `after::dial` makes a plain dial. Multipath with a family waits for
  a user who asks for both.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::dialed
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test ssh_args jump_hosts_transport_and_family
```

Live: `podssh ssh --direct -4 -p 22 localhost true` and `-6` against the own host's sshd (each family dialed alone).

## Done

Drafted 2026-11-25 (`dialed.rs` with its table test, `transport.rs`, `after::dial` made `pub(super)`, the rows of `-4`
and `-6` in `flags.rs`, `tests/ssh_args.rs`).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. Live, against this host's sshd on 127.0.0.1:2201: `--direct -4` ran `echo four` (0); `--direct -6` to 127.0.0.1 is refused "-6 asks for IPv6, but 127.0.0.1 is an IPv4 address" (64). The planted run waits for T-251.


# T-956: `-N` or `SessionType none` with a command drops the command and waits

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: finding 4.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh ssh -N HOST ls` (or `-o SessionType=none` with a command) ignored the command and blocked with no sign of why.
OpenSSH refuses it: "Cannot execute command-line and remote command." (255).

## Premise

- Read: `request` (`crates/podssh-cli/src/ssh/hop.rs:133`) returned `Request::Nothing` for `-N` before it looked at
  the command.

## Approach

Refuse it in `request`, by the setting that asked for no command: "-N runs no command, and a command was given; drop
-N or the command" (64). A table test in `hop.rs` holds the four cases.

## Decision

- **64, not OpenSSH's 255.** podssh's table gives each refusal of the command line 64, before anything connects
  (`docs/cli.md`, the exit codes); 255 is the code of a connection that failed, and a script that reads 255 would retry
  a run that can never work. `docs/cli.md` names OpenSSH's line and code.
- **`RemoteCommand` with `-N` stays as it is**: OpenSSH refuses only the command line's command beside a
  `RemoteCommand`; `-N` with a file's `RemoteCommand` keeps working, as a file's block may hold one for each run.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::hop
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test ssh_args --test detach
```

## Done

Drafted 2026-11-25 (`hop.rs` with `a_command_that_would_not_run_is_refused`; the row of `-N`; `docs/cli.md`).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. Live: `podssh ssh -N h true` is refused "-N runs no command, and a command was given" (64) before any dial. The planted run waits for T-251.


# T-957: `-v` says that a quiet session's wait is held, after 20 s with nothing to read

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: finding 5.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh ssh -v HOST sleep 30` said after 20 s: "the session waits for its channel, and its wait was not polled for
20 s: the task that runs it holds elsewhere", though nothing held: the session had nothing to read.

## Premise

- Read: T-780's watch (`crates/podssh-ssh/src/io/busy.rs:99`) said an idle pump whose wait was not polled for 20 s. A
  future that waits is polled only when it is woken: a quiet channel wakes nothing, so its wait is never polled, and
  that is no hold.

## Approach

The pump's wait of its channel takes a waker of podssh's (`Noted`, `crates/podssh-ssh/src/io/busy.rs:38`) over the
task's, which keeps the time of its first wake since the last poll. The line comes only when the wait was woken and not
polled for 20 s: a message waits, and the task that should take it holds elsewhere. A poll, or a step beside the
channel (`mark`), ends it.

## Decision

- **Keep the line at `-v`, true, rather than move it to a debug level**: a wake that no poll follows is the fault that
  T-780 looked for, and a user of `-v` who meets a stall needs it.
- **The waker is made again only when the task's changes** (`will_wake`), so a busy pump allocates none per poll.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib io::busy
```

`only_a_woken_wait_that_is_not_polled_is_said`: a wait that nothing woke says nothing after 60 s; woken, it is said at
20 s, once; polled again, nothing. Live: `podssh ssh -v --direct localhost sleep 30` says no such line.

## Done

Drafted 2026-11-25 (`busy.rs`: `Noted`, `woken`, the line; the test replaces the one that pinned the old line).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-958: A skipped encrypted key, and a failed SSH_ASKPASS, are said with the wrong reason or none

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: findings 6 and 7.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

(6) A skipped encrypted key said "there is no terminal or SSH_ASKPASS for the passphrase" both under `BatchMode=yes` on
a terminal and when `SSH_ASKPASS` was set but could not be used (no `DISPLAY`, no `SSH_ASKPASS_REQUIRE=force`). (7) An
`SSH_ASKPASS` that exited 1 on the login path gave no reason: only "Permission denied ... none of these could be used:
KEY". The `--sudo` path names it.

## Premise

- Read: `decrypt` (`crates/podssh-ssh/src/keys.rs:319`) kept the path alone for both causes, and dropped the error of
  the question (now `crates/podssh-ssh/src/keys.rs:344`); the note had one fixed reason. The same fixed
  words were in the notes of keyboard-interactive and password (`crates/podssh-ssh/src/auth.rs:282`) and of a
  security key's PIN.

## Approach

- `prompt::why_no_one` (`crates/podssh-ssh/src/prompt.rs:98`) names the variable at fault: no SSH_ASKPASS; SSH_ASKPASS
  set and neither DISPLAY nor WAYLAND_DISPLAY (with the remedy `SSH_ASKPASS_REQUIRE=force`); `SSH_ASKPASS_REQUIRE=never`.
  `why_not_asked` puts BatchMode first. `PromptError::NoTerminal` says the same.
- Each skipped key keeps its reason: BatchMode, no one to ask, or the question's error ("SSH_ASKPASS exited 1"); the
  final lines group the keys by reason (`skipped_lines`, `crates/podssh-ssh/src/keys_words.rs:65`).
- The notes of keyboard-interactive, password and a security key's PIN take the same words.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib prompt keys::words
```

Live, against OpenSSH 9.6p1's sshd with an encrypted key: `-o BatchMode=yes` on a terminal names BatchMode;
`SSH_ASKPASS=/bin/false` with `SSH_ASKPASS_REQUIRE=force` names "SSH_ASKPASS exited 1"; `SSH_ASKPASS` with no DISPLAY
and no terminal names DISPLAY.

## Done

Drafted 2026-11-25 (`prompt.rs` with its table test; `keys.rs`; `keys_words.rs`, new, with the helpers moved out of
`keys.rs` for its length; `auth.rs`; `sk/mod.rs`).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-959: A key file that is a directory or not text, and a failed negotiation, are said in the runtime's words

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: findings 8 and 9.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

(8) Lines of `podssh ssh` ended with "(os error N)": a direct connection refused, `-L` on a port in use, `-O check`
with no master, `-M -S` in a missing directory, `-E` of a directory, `[::1]`. A binary key file said "stream did not
contain valid UTF-8", and no common host key algorithm said "no Key algorithm in common" (russh's enum). (9) `-i DIR`
warned "the key file DIR can be read by others (mode 0755); using it anyway" before "Is a directory". A key file of
mode 0644 is used after a warning, where OpenSSH refuses it, and the manual did not say so.

## Premise

- Read: those lines wrote an `io::Error` with `{e}` (`crates/podssh-cli/src/ssh/local_bind.rs:105`,
  `crates/podssh-cli/src/ssh/control_unix.rs:50`, `crates/podssh-cli/src/ssh/mod.rs:328`,
  `crates/podssh-cli/src/ssh/transport.rs:362`); `run_words::describe` wrote `{kind:?}`
  (`crates/podssh-ssh/src/run_words.rs:24`); `load` warned of the mode before it knew what the path was.

## Approach

- `podssh_ws::text::said` (T-952) at each of those lines, and in `describe`'s fallback.
- `kind_words` (`crates/podssh-ssh/src/run_words.rs:52`): key exchange, host key, cipher, MAC, compression, with both
  sides' lists as before.
- `not_a_file` (`crates/podssh-ssh/src/keys_words.rs:12`) before the mode: "it is a directory, not a key file";
  `unread`: a file that is not text is "no private key of a format that podssh reads".
- The manual says that a key file that others can read is used after a warning.

## Decision

- **A key file of mode 0644 stays used, with its warning, and the manual says so.** podssh runs on hosts where `chmod`
  changes nothing (a mounted volume, a filesystem of Windows), and a refusal there leaves no way to log in. OpenSSH's
  refusal protects a key that others read already; the warning names it, so the user can move it.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib run_words keys::words
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::local_bind
```

Live: each line of the finding again, with no "(os error"; `-i /tmp` says "it is a directory" and no mode; a key of
`head -c 64 /dev/urandom` says "it is not text"; `-o HostKeyAlgorithms=ssh-rsa` against a server with ed25519 alone
says "no host key algorithm in common".

## Done

Drafted 2026-11-25 (`keys.rs`, `keys_words.rs`, `run_words.rs` with its test, `transport.rs`, `local_bind.rs`,
`control_unix.rs`, `ssh/mod.rs`; the manual's note of the tokens and key files).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-960: A refusal of a file's value names `-o` with 64; `HostName` quotes the option text; a bad `Host` or `Include` line passes

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: findings 10, 11 and 12.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

(10) An unknown `%` token on line 7 of a file was refused as "-o UserKnownHostsFile=...: %Q is not a token" (64), not
as FILE:7 with 78 as each other line of a file. (11) `-o HostName=-oProxyCommand=x` said
`"HostName=-oProxyCommand=x": a host name cannot start with '-'`, quoting the option, not the host name. (12) A `Host`
line with no pattern was accepted silently, and so, the tester says, was an `Include` loop; OpenSSH refuses both.

## Premise

- Read: the tokens are expanded after the files are read (`crates/podssh-cli/src/ssh/login.rs:29`), and the place of
  each value was lost by then. `host_rule` took `HostName={name}` as the text to quote
  (`crates/podssh-cli/src/ssh/resolve.rs:169`, `crates/podssh-cli/src/ssh/jump.rs:246`). The `host` arm of
  `crates/podssh-cli/src/ssh/config.rs:227` read an empty pattern list as matching nothing.
- Measured in the record: an `Include` of the file itself by an absolute path was already refused, as more than 16
  nested includes (`crates/podssh-cli/tests/ssh_config_include.rs:128`). A relative `Include` in a file of `-F`
  outside `~/.ssh` names a file under `~/.ssh`, as in OpenSSH, so a file that names itself that way includes nothing;
  that may be the tester's case.

## Approach

- `Settings::origins` keeps the place of each value; `given::placed` (`crates/podssh-cli/src/ssh/given.rs:64`) makes a
  refusal of `-o NAME=VALUE` that a line gave into `FILE:LINE: NAME=VALUE: ...` with 78. `resolve` maps the refusals of
  the login's files, the agent and the control path through it.
- `HostName "NAME": a host name cannot start with '-'`.
- `Host` with no pattern: FILE:LINE, 78. A file that includes itself, at once or through others, is said as a loop with
  its chain, by the path that the system resolves.

## Decision

- **`User` and `RemoteCommand` of a file keep their own words** ("User x: ..."), which name the keyword already; the
  line of each is a later step if a tester asks.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::given ssh::config
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test ssh_config_include --test leading_dash
```

The tester's `Include` loop, again, with its exact files.

## Done

Drafted 2026-11-25 (`options.rs`: `origins`; `given.rs`: `placed` with its table test; `resolve.rs`, `jump.rs`,
`config.rs`; `tests/ssh_config_include.rs`: `each_refusal_of_a_files_line_names_it_with_78`, and the loop's line).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-961: `podssh ssh --result-file` in a missing directory runs, then says the file could not be written

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: finding 13 (the part of `ssh`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh ssh --result-file nodir/R.json HOST true` ran the command, then said that the file could not be written, and
exited 0. The file commands refuse such a file before they connect (T-928).

## Premise

- Read: `run_ssh` (`crates/podssh-cli/src/ssh/mod.rs:140`) checked `-` alone; `result::no_place`
  (`crates/podssh-cli/src/ssh/result.rs:174`) was used by the file commands only.

## Approach

`run_ssh` refuses a FILE that `no_place` refuses before anything runs: "podssh ssh: --result-file FILE: no such
directory: DIR; nothing ran", 73. The manual's note of `--result-file` says so.

## Decision

- **73, as the file commands.** A record that cannot be made is `EX_CANTCREAT`. `run`, `each` and `job` take the
  same check in their own area's entry.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::result
```

Live: `podssh ssh --result-file /nonexistent/r.json --direct localhost true` exits 73, and the command does not run.

## Done

Drafted 2026-11-25 (`ssh/mod.rs`; `notes_ssh_more.rs`).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-962: A stale socket of `-L PATH` is replaced, though StreamLocalBindUnlink is said to have no effect

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH 9.6p1's sshd: finding 14.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`-L /tmp/l.sock:HOST:PORT` replaced a socket of an earlier run silently, while the manual listed
`StreamLocalBindUnlink` among the keywords accepted with no effect. OpenSSH, with its default `no`, refuses the path.

## Premise

- Read: `-L`'s socket is `podssh pipe`'s listener, which removes a socket that nobody serves
  (`crates/podssh-cli/src/pipe/listen.rs:255`); `StreamLocalBindUnlink` was in `keywords::IGNORED`.

## Approach

Honour it. `StreamLocalBindUnlink` is a keyword that podssh applies (`HONOURED`, default no, a `-G` line after
`forkafterauthentication`). With no, a socket already at the path of `-L` or `-D` (also of `~C` and of a master's
client) is refused before the bind: "cannot listen on PATH: a socket is there already; -o StreamLocalBindUnlink=yes
replaces one that nobody serves" (255, as each listener that cannot be made). With yes, the bind goes on, and `pipe`'s
listener replaces a socket that nobody serves, as before.

## Decision

- **Yes still keeps a socket that a program serves** (69 from `pipe`): OpenSSH unlinks the path whatever is there;
  podssh never takes a live socket from another program.
- **`pipe unix-listen:` and the control socket keep their rule**: they are podssh's own listeners, whose manual says
  that a socket that nobody serves is replaced.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib ssh::local_bind ssh::keywords ssh::dump
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test ssh_config --test ssh_config_file
```

Live: a stale socket at the path of `-L`, refused with no, replaced with `-o StreamLocalBindUnlink=yes`.

## Done

Drafted 2026-11-25 (`options.rs`, `keywords.rs`, `resolve.rs`, `local_bind.rs` with
`a_stale_socket_is_replaced_only_with_stream_local_bind_unlink`, `control_unix.rs`, `ssh/mod.rs`, `dump.rs`;
`docs/cli.md`, "Options of `podssh ssh`").

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 308 binaries passed (the lib 1362 once `llms-full.txt` was made again); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. Live, against this host's sshd: `-N -L SOCK:...` with a socket already at SOCK is refused with its line (255); with `-o StreamLocalBindUnlink=yes` the run listens. The planted run waits for T-251.

# T-963: A key added with its certificate breaks each listing of podssh's agent

**Source:** the black-box pass of 2026-11-25 against `podssh agent` (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

After `ssh-add k_ecdsa` added the key and its certificate `k_ecdsa-cert.pub` to `podssh agent`, each listing
failed: `ssh-add -l` said "error fetching identities: incomplete message", `podssh agent list` "the agent did not
list its keys: SshKey: length invalid" (70), and `agent remove --all` the same, until `ssh-add -D`. And `podssh agent
list` against OpenSSH's agent named a certificate's identity "(ECDSA)" where `ssh-add -l` names it "(ECDSA-CERT)".

## Premise

- Read, at `07d7d9b`: russh's agent server (`vendor/russh/src/keys/agent/server.rs`, its `add_key`) read the key
  with `KeypairData::decode`. A certificate's type (`ecdsa-sha2-nistp256-cert-v01@openssh.com`) parses in ssh-key as
  `Algorithm::Other`, so the request read as an opaque key: the certificate as its public bytes, the private scalar
  as its private bytes. Its blob, `KeyData::encoded`, is the type, then the certificate as a second string; OpenSSH's
  client reads the certificate's nonce from that string and finds nothing after it ("incomplete message").
- Read: OpenSSH's PROTOCOL.agent and draft-miller-ssh-agent, section 4.2.3: a key with its certificate goes as the
  certificate's type, the certificate, then only the key's private fields (ECDSA: the scalar; Ed25519: the public
  key and the seed with it; RSA: d, iqmp, p, q), and the agent lists the certificate's blob.
- Read: `crates/podssh-cli/src/agent/keys.rs:210` (the line of `list`) named the type of the key alone.

## Approach

1. russh's patch `vendor/patches/russh/0016-agent-certificates.patch` (`vendor/russh/src/keys/agent/server.rs:487`,
   `certified_keypair`): a request whose type ends `-cert-v01@openssh.com` is read as OpenSSH's agent reads it. The
   plain key is the certificate's public key with the private fields after it (Ed25519's repeat its public key, so
   its type alone goes first; RSA's private encoding has n before e). A private key that is not the certificate's
   key is refused. The key is kept under the certificate's blob, which the answer lists, a sign request names and a
   remove removes.
2. `list` writes `-CERT` after the type of a certificate (`AgentIdentity::Certificate`), as `ssh-add -l` does.
3. `podssh agent add` still sends the key alone, as before: sending `FILE-cert.pub` beside it, as `ssh-add` does,
   needs a request that russh's client does not build; it is a feature, not this defect.

## Decision

The fix is in russh's server, as a patch of `vendor/patches/russh/` (AGENTS.md, the map of `vendor/russh`), not a
front of podssh's that rewrites the request: the front would have to parse each key type's private fields, which is
what the server reads anyway. Lost: none; upstream gets the patch, as each other one (the operator's to send).
Considered and lost: refusing a certificate at `add` (the agent then holds less than `ssh-add` asked for, and an SSH
login with a certificate needs it).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib keys::agent
cargo test -p podssh-cli --lib agent::
cargo test -p podssh-cli --test agent_cli
```

The server's tests build each request from the protocol's fields: an Ed25519 and an ECDSA key with a certificate
are listed as the certificate whole, a sign request by it is verified by the certificate's key, and a remove by it
removes it; the key and its certificate are two identities; another key's private part and cut fields are refused.
`line` names `(ECDSA-CERT)` and `(ED25519-CERT)`. Planted: the old `KeypairData::decode` of a certificate fails
the listing test. Against OpenSSH: `ssh-add k_ecdsa` with `k_ecdsa-cert.pub` beside it, then `ssh-add -l` and
`podssh agent list`, each two lines, one `-CERT`.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `vendor/russh/src/keys/agent/server.rs` (`add_key` and `certified_keypair`), a test of russh's own
  (dropped at the merge: see below), the patch `vendor/patches/russh/0016-agent-certificates.patch`
  (written as the diff of the tree of the fifteen, and applied by `patch -p1` to a copy of it, which gave the tree
  byte for byte), `vendor/README.md`, `AGENTS.md` and `Cargo.toml` (sixteen patches); `crates/podssh-cli/src/agent/keys.rs`
  (`line`); the manual's notes of the agent and `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again. Against OpenSSH: `crates/podssh-cli/tests/agent_cli.rs` `a_key_added_by_ssh_add_with_its_certificate_is_listed_and_signs` adds an ECDSA and an Ed25519 key with its certificate by OpenSSH's `ssh-add`, lists them by `ssh-add -l` and `podssh agent list` (each `-CERT`), and signs by `ssh-add -T`; planted, russh's server before patch 0016 fails it with "error fetching identities: incomplete message". The draft's test inside russh (`server_cert_tests.rs`) was dropped from the patch: russh's own tests do not build here, as their dev-dependencies are not vendored. The planted run in the build image waits for T-251.


# T-964: A locked agent lists no key and says that all keys were removed

**Source:** the black-box pass of 2026-11-25 against `podssh agent` (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On a locked `podssh agent`, `podssh agent list` said "The agent has no identities." (exit 1), and `agent remove
--all` said "All identities removed." (exit 0) and removed nothing.

## Premise

- Read, at `07d7d9b`: russh's agent server answers FAILURE to each request but UNLOCK while it is locked; its
  client's `request_identities` read any answer but IDENTITIES_ANSWER as a list of no keys.
- Read, at `07d7d9b`: `remove --all` listed the keys and removed each, as russh's `remove_all_identities` sent a frame
  of length 0 and four stray bytes (`vendor/russh/src/keys/agent/client.rs:584`, before the patch): a locked agent's
  list was empty, so nothing was removed and success was said.
- Read: OpenSSH's `ssh-agent` answers a locked list with no identities, and refuses REMOVE_ALL_IDENTITIES while
  locked (`ssh-add -D`: "Failed to remove all identities.").

## Approach

1. russh's patch 0016 (`vendor/russh/src/keys/agent/client.rs:291`): a FAILURE to `REQUEST_IDENTITIES` is
   `Error::AgentFailure`, and `remove_all_identities` sends one frame of the request alone.
2. `list` says that the agent did not list its keys and may be locked (69); `remove --all` sends the one request of
   `ssh-add -D`, and a refusal says the same (69) (`crates/podssh-cli/src/agent/keys.rs:220`).

## Decision

Against OpenSSH's locked agent, `list` still says that the agent has no identities, as `ssh-add -l` says: that agent
answers so, and nothing tells it from an agent with no key; the manual says so. The callers of `request_identities`
in `podssh ssh` already read an error as "no keys from the agent" (a verbose line), so the login is unchanged.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib keys::agent::client
cargo test -p podssh-cli --test agent_cli
```

A locked podssh agent: `list` 69 with "may be locked" and nothing on stdout; `remove --all` 69 with no "All
identities removed."; the client's test sees a refused list as an error and the remove-all frame as the one byte.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `vendor/russh/src/keys/agent/client.rs` (in patch 0016), `crates/podssh-cli/src/agent/keys.rs`,
  `crates/podssh-cli/tests/agent_cli.rs`, the manual and `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again.


# T-969: `podssh agent`'s exit codes, its refusal of RSA, and an empty `--socket`

**Source:** the black-box pass of 2026-11-25 against `podssh agent` (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh agent`'s codes were not in EXIT STATUS, and 70 and 77 stood for "the agent refused", "the key is not held"
and "no password source". `agent add k_rsa` refused RSA with a line that named russh and the `rsa` crate. `agent
--socket ''` was accepted.

## Premise

- Read, at `07d7d9b`: the agent's commands returned `EX_SOFTWARE` (70) for a refused key, list or removal, and
  `EX_NOPERM` (77) for a prompt that gave nothing, two passwords that differ and a refused lock.
- Read: `crates/podssh-cli/src/agent/keys.rs:138` (the refusal of an RSA key, now in the user's words) and
  `crates/podssh-cli/src/agent/mod.rs:83` (the check of `--socket`).

## Approach

1. One code for each kind, from sysexits: 65 a key file that is no key, or lock passwords that differ; 66 a key
   file missing or unreadable, or no passphrase or password came; 69 no agent answers, or it refused a key, a
   list, a removal or a lock; 77 a wrong passphrase or lock password; 78 no terminal and no `SSH_ASKPASS` that runs
   (`no_answer`, `crates/podssh-cli/src/agent/keys.rs:349`). `credentials.rs` takes the same rule. The EXIT STATUS
   rows name `podssh agent` in each.
2. The RSA line: "podssh agent keeps no RSA key, as its RSA signing is not constant-time: use an Ed25519 key, or
   OpenSSH's ssh-agent"; the manual says that the agent keeps no RSA key.
3. An empty `--socket` is a usage error (64) before anything.

## Decision

69 for each refusal of the agent, also "the key is not held": the agent's FAILURE does not say why, and 69 is
podssh's "nothing could answer" of a peer. 78 for no terminal and no `SSH_ASKPASS`: the host is not set up to ask,
which is 78's meaning; a cancelled prompt is 66, as no input came. Lost: 70 for the refusals, which the manual
keeps for podssh's own faults.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib agent::
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --test agent_cli
```

`check` refuses an empty `--socket`; the RSA refusal names no library; EXIT STATUS names each code of the agent
(`exit_status_names_the_codes_of_agent_and_of_an_output_that_failed`); the binary refuses `--socket ''` (64) and
removing a key that the agent does not hold gives 69.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `crates/podssh-cli/src/agent/keys.rs`, `crates/podssh-cli/src/agent/mod.rs`,
  `crates/podssh-cli/src/agent/credentials.rs`, `crates/podssh-cli/src/man/data.rs`, `crates/podssh-cli/src/man/notes.rs`,
  `crates/podssh-cli/src/man/notes_tests.rs`, `crates/podssh-cli/tests/agent_cli.rs`, `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again.

# T-1044: `ssh -i KEY.pub` warns of the mode of a public key, then says "Could not read key"

**Source:** the ninth black-box pass (2026-11-26, a debug build of `b562ec9`), finding 14.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh ssh -i KEY.pub HOST` (and `-i` of any text file that is no key) said first "warning: the key file ... can be
read by others (mode 0644); using it anyway", then "could not use the key file ...: Could not read key". A public key
may be read by anyone, and the second line did not say what was wrong: `-i` names the private key.

## Premise

- Read, at `b562ec9`: the mode is checked before the file is read (line 334 of `crates/podssh-ssh/src/keys.rs`), and
  a file that is no private key is said in russh's words (line 341 of the same file).

## Approach

The file is read first; the mode is said only for a private key (one that opened, or an encrypted one). A file that
gives no private key: a public key (a line of OpenSSH, or RFC 4716) or a certificate is said as one, "it is a
public key; -i names the private key, KEY", with KEY the name without `.pub` (or `-cert.pub`) where it has one;
russh's "Could not read key" becomes "it holds no private key that podssh reads". The manual's note of `-i` says it.
A table test of the words of each kind of text and name.

## Decision

- The look at the text comes only after the load failed, so a private key costs no second read. Lost: nothing.
- The key named by `-i` is not tried in its private half's place: `-i` names a file, and a guess would offer a key
  that the user did not name. Lost: a login that would have worked with the guess; the line names the file to give.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib keys::
cargo test -p podssh-cli --test man_page
```

With `chmod 644 k.pub`: `podssh ssh -i k.pub HOST true` says one line of the public key, and no warning of its mode.

## Done

Drafted 2026-11-26 by a drafting agent:

- Changed: `crates/podssh-ssh/src/keys.rs`, `crates/podssh-ssh/src/keys_words.rs`,
  `crates/podssh-cli/src/man/notes_ssh_more.rs`.

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 317 binaries passed after the merge's repairs (one clone for clippy; a FIFO on the server, which OpenSSH's sftp-server does not write into as it seeks before each write, is refused in its own words, 73, and stays a FIFO, where the test had asked a success); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1047: `ssh HOST yes > /dev/full` says that stdout was closed, and exits 255

**Source:** the black-box pass of 2026-11-26 (a debug build of `b562ec9`), finding 4; with the `ssh` and `run` part
of T-1046's finding.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh ssh HOST yes > /dev/full` ended 255 with "stdout was closed, and no exit status came within 5 s". stdout was
not closed: its write failed (ENOSPC). `podssh ssh HOST 'echo hi' > /dev/full` and `podssh run` lost the output and
exited 0 with no line.

## Premise

- Read, at `b562ec9`: the channel's data goes to stdout in `write_out` (`crates/podssh-ssh/src/io/msg.rs`); each
  failure of it set `Out::gone`, as a reader that went away (EPIPE, T-026): the server hears the end of input and
  the status is awaited 5 s, then the line of a closed stdout, at INFO.
- Read, at `b562ec9`: `session::code` (`crates/podssh-ssh/src/session.rs`) gives the status, or 255 with none: a
  status of 0 after a failed write was a success.

## Approach

1. A write of the channel's data or of a frame that fails for another cause than EPIPE is said at once, "the output
   could not be written: WHY; the session ends" (`gone` in `crates/podssh-ssh/src/io/msg.rs`), and kept in the
   session's record (`crate::outcome::unwritten`); the session then ends as for a closed stdout, with no second line.
2. `session::code` gives 74 (`UNWRITTEN`, `crates/podssh-ssh/src/session.rs:26`) for a status of 0, or no status,
   after such a write; a nonzero status, Ctrl-C and a lost link keep theirs. `ssh`, `run` and each caller of
   `session::run` take it.
3. EXIT STATUS's row of 74 names `ssh` and `run`; `docs/cli.md` too.

## Decision

- 74 where the run would have been 0 or 255 with no status, as `deliver` rules for each command (T-965): the status
  of the command's own failure says more than the lost output. Lost: a 255 for a session whose output stopped, which
  told a script nothing of the cause.
- EPIPE stays the wait of T-026: a reader that went (`| head`) is no failure. Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib session::
cargo test -p podssh-ssh --lib outcome
cargo test -p podssh-cli --lib man::
```

The table of `session::tests`: a failed write with 0 or no status gives 74, with 7 or Ctrl-C its code, a lost link
stays an error, and one with no failed write keeps 0 and 255. Live, `podssh ssh HOST yes > /dev/full` against
OpenSSH gives 74 and the one line, within 6 s.

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-ssh/src/io.rs`, `crates/podssh-ssh/src/io/msg.rs`, `crates/podssh-ssh/src/outcome.rs`,
  `crates/podssh-ssh/src/session.rs`, `crates/podssh-cli/src/man/data.rs`, `crates/podssh-cli/src/man/notes_tests.rs`,
  `docs/cli.md`.
- Result:

Merged 2026-11-26 from the worker's draft and built: the relay's tests with the role's features and `cargo test --locked -p podssh-ws -p podssh-ssh -p podssh-cli --no-fail-fast`, 398 binaries passed after the merge's repairs (`each_refusal_is_a_line_with_its_client` took the wrong token's line for port 25's, and now finds each case's line by its target too; `ssh_record` held 255 for a recording that exists, which T-1048 makes 73; one table line of EXIT STATUS joined with the file commands' merge); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Live, against this host's sshd: `ssh ... 'yes | head -200000' > /dev/full` says "the output could not be written: No space left on device; the session ends" and exits 74. The planted run waits for T-251.


# T-1048: `ssh`'s file flags fail with three codes for one missing directory, and `run --from` of none is 64

**Source:** the black-box pass of 2026-11-26 (a debug build of `b562ec9`), finding 5.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

In a directory that is not there, `ssh --record /nonexist/x/y.cast` ended 255, `ssh -E /nonexist/x/log` 64 and `ssh
--result-file /nonexist/x/r.json` 73: one fault, three codes and three wordings. `run --from MISSINGDIR` gave 64,
where `cp` gives 66 for a missing source.

## Premise

- Read, at `b562ec9`: `run_ssh` (`crates/podssh-cli/src/ssh/mod.rs`) checked the directory of `--result-file` alone
  before the run (73, T-977); `-E` failed at `Log::to_file` with `EXIT_USAGE`, and `--record` at
  `crates/podssh-cli/src/ssh/recording.rs:35` with `EXIT_FAILURE`, after the settings were read.
- Read, at `b562ec9`: `local_dir` of `crates/podssh-cli/src/run_cmd/mod.rs` refused a `--from` that is no directory,
  missing or not, as a usage error; `cp` says "SOURCE: no such file or directory" with 66
  (`crates/podssh-cli/src/cp/moving.rs:263`).

## Approach

1. One check of a file's directory for each flag, `no_place_for` (`crates/podssh-cli/src/ssh/result.rs:180`), in
   `--result-file`'s words; `no_places` (`crates/podssh-cli/src/ssh/result.rs:193`) runs it for `--result-file`,
   `-E` and `--record`, first in `run_ssh` and in `run_run`: 73, "nothing ran".
2. A file of `-E` or `--record` that still cannot be made (a mode, a file that exists) is 73 too.
3. `run --from` that is not there: 66, "--from DIR: no such file or directory"
   (`crates/podssh-cli/src/run_cmd/mod.rs:266`); one that is a file stays 64.
4. EXIT STATUS's rows of 66 and 73, `--record`'s note, and `docs/cli.md` ("Exit codes").

## Decision

- 73 for each, as `--result-file`'s and `cp`'s destination: a file that cannot be made, not a usage error (64) nor
  a failure of the session (255). Lost: -E's 64, which no script could tell from a bad flag.
- A `--from` that is a file stays 64: the word names the wrong kind of thing, and nothing is missing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test run
cargo test -p podssh-cli --lib ssh::result
cargo test -p podssh-cli --lib man::
```

`each_file_of_ssh_with_no_directory_is_73_before_anything_connects`: each of the three flags, 73 and the same words;
`run --from` of a missing directory 66, of a file 64.

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/ssh/result.rs`, `crates/podssh-cli/src/ssh/mod.rs`,
  `crates/podssh-cli/src/run_cmd/mod.rs`, `crates/podssh-cli/src/man/data.rs`, `crates/podssh-cli/src/man/notes_ssh.rs`,
  `crates/podssh-cli/tests/run.rs`, `docs/cli.md`.
- Result:

Merged 2026-11-26 from the worker's draft and built: the relay's tests with the role's features and `cargo test --locked -p podssh-ws -p podssh-ssh -p podssh-cli --no-fail-fast`, 398 binaries passed after the merge's repairs (`each_refusal_is_a_line_with_its_client` took the wrong token's line for port 25's, and now finds each case's line by its target too; `ssh_record` held 255 for a recording that exists, which T-1048 makes 73; one table line of EXIT STATUS joined with the file commands' merge); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

The release gate of `037aafb` then failed `recording.no_overwrite` of `scripts/interop-recording.sh`, which held 255 for a recording that exists; it holds 73 now, as `ssh_record` does.


# T-1085: `vsock://` and `podvm://` as targets of a jump

**Source:** GitHub #373 (the owner, 2026-11-28), requirement 3
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A podvm guest started with no network (`--podvm-net none`) is reached only through `podvm exec`, not as a target of
`podssh -J`, so an IDE or a forward cannot reach it.

## Premise

- Read on 2026-12-01: no road of the client takes a `vsock://` or `podvm://` target.

## Approach

`podssh -J HOST vsock://CID:PORT` and `podssh -J HOST podvm://BOX`: the jump host opens the stream to the guest
(vsock, or virtio-serial through `pod-link`), and the session, its pty and its `-L` forwards run over it.

## Decision

- The wire: the hop before the guest opens a `direct-tcpip` channel to the host `vsock/CID` (or `podvm/BOX`) and the
  port, systemd's spelling of `systemd-ssh-proxy`. No DNS name and no address can be such a host, so a stock sshd
  refuses it as a name it cannot resolve and never dials another host by mistake; OpenSSH's `-W vsock/CID:PORT` sends
  the same; the client needs no new channel type; `permitopen=` can name it. Lost: a channel type of podssh's own
  (`direct-vsock@podssh`), which russh's client opens with no API of its own and no other client can send; and
  `direct-streamlocal` to a path that maps to a vsock, which a stock sshd would open as a Unix socket.
- The grammar is one module, `crates/podssh-ssh/src/guest.rs`, that the client and serve both read.
- serve opens a vsock only with `--allow-vsock`, on Linux, probed at its start (a socket made and closed): 70 where
  the system has no `AF_VSOCK`, 69 where the kernel refuses the socket. The port is 1 to 65535, as each SSH client
  sends it; a CID of 0 (the hypervisor's) and 4294967295 (the wildcard) are refused.
- A guest is never the first host: this host would dial it. Refused before anything connects (64) in
  `crates/podssh-cli/src/ssh/dialed.rs`.
- The default port is 22, where systemd's sshd listens on a guest's vsock (systemd 256's `systemd-ssh-generator`).
- The vsock dialer is written here (`crates/podssh-ssh/src/vsock.rs`): podcrates has none today; a second project
  (podvm, podrunner) can need it, so it is asked of podcrates (below) and this copy moves there when it is taken.
- `podvm/BOX` (2026-12-04, after podvm's answer, below): serve opens it with no flag. podvm's two sockets are mode 0600,
  so serve reaches only the boxes of its own user, which that user reaches with `podvm` in a shell anyway; the rules of
  a forward (`--no-forwarding`, `permitopen=`, the bound) hold first, as for TCP. Lost: `--allow-vsock` for it (a box
  of podvm has no vsock, and that flag's probe refuses the hosts with no `AF_VSOCK` that podvm chose its socket for);
  a flag of its own (`--allow-podvm`), a step that guards nothing beyond what the user already holds.
- serve finds `podvm` on its own PATH at each open, a probe at run time (AGENTS.md rule 3: the client names podvm by
  the scheme), and runs it with arguments and no shell; the name of the box is `guest::box_rule`'s, a letter or a digit
  first, so it never reads as a flag. Lost: a path of podvm in serve's flags (one more setting for the common case);
  the paths built from podvm's store (podvm says to read them from `inspect`).
- Each port is asked on `PortSocket`, the default port too, and `Socket` is the fallback where podvm names no
  `PortSocket`. `PortSocket` answers `ok` or `error: WHY` before serve accepts the channel, so podvm's refusal reaches
  each client as the channel's reason (code 2). `Socket`'s `podvm: WHY` comes inside an accepted channel, as a line
  before the banner, which russh drops and OpenSSH shows at `-v` alone. podvm's contract allows both ("for any PORT,
  connect to `.PodLink.PortSocket`"). Lost: `Socket` for the default port, as podvm's step 2 says first, whose error
  line no client shows.
- The limits: `podvm inspect` 15 s (it reads a state), the connect 20 s (`DIAL_LIMIT`, as each forward), podvm's answer
  190 s (podvm's own longest wait is the guest's agent at a boot, 180 s, so podvm's words come first); the answer line
  at most 256 bytes, read a byte at a time so that no byte of the stream is taken; `inspect`'s output at most 64 KiB,
  its stderr's first line in the refusal.
- Shared code first: this client of podvm's socket is podssh's own. podvm owns the contract and the server side; the
  client is a `podvm inspect`, a connect and one line, glued to serve's forward (`direct::Far`, the audit log), and no
  sibling dials a box from a jump host. Should podrunner or podnet need a box by name, the reader of `inspect` and the
  handshake move to podcrates then, by a COORD issue.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test jump_vsock
cargo test -p podssh-cli --test jump_podvm
cargo test -p podssh-ssh --lib -- server::podvm_link server::direct_guest hop::tests
```

## Correction

The Approach's second road, podvm's guests "virtio-serial through `pod-link`", does not exist yet. Read on 2026-12-02
in PodUtils/podvm at `main`:

- `PodUtils/podvm:crates/podvm/src/machine/guest/exec.rs`: a detached guest (`run -d --podvm-tier=machine`) has a `virtserialport`
  `podvm.exec` on a host chardev socket; `podvm exec NAME CMD` sends one line of JSON and reads frames (stdout,
  stderr, the exit code), one command at a time (QEMU's chardev takes one client). No byte stream.
- `PodUtils/podvm:crates/podvm/src/machine/guest/channel.rs`: `--podvm-channel HOST_SOCKET:127.0.0.1:PORT` gives the guest a
  `virtserialport` `podvm.ch`; in the guest, `podvm guest-channel PORT` listens on `127.0.0.1:PORT` and opens a
  `pod-link` stream for each connection, which the host dials to `HOST_SOCKET`. The streams go from the guest to the
  host alone.
- No vsock device (`vhost-vsock`) in the emulator's arguments of podvm.

So `podvm://BOX` is read by the client and sent as `podvm/BOX`, and serve refuses it with that reason (code 2), until
podvm gives a stream from its host into a box: for example the host side of `podvm.ch` opening `pod-link` streams to
a port of the guest (`pod-link`'s `Link::open` works at both ends), with a socket of each box and the box's name
resolved by podvm; or a `vhost-vsock` device with the box's CID in its state. That is an ask of PodUtils/podvm.

Read again on 2026-12-04: podvm answered COORD-163 (#382) with its COORD-293 (PodUtils/podvm#740, a collaborator's;
PodUtils/podvm@T-2198, merged into podvm's `main` at `81612d8b`, no tag yet). Each running box of the machine tier has two
Unix sockets on the host, mode 0600, named by `podvm inspect -f '{{json .PodLink}}' BOX` as
`{"Port":22,"PortSocket":PATH2,"Socket":PATH1}`, each null for a box that does not run or has no podvm in its guest.
`Socket` is a plain stream to the guest's `Port` (a line `podvm: WHY` where it does not open); `PortSocket` takes
`PORT\n` and answers `ok`, then the stream, or `error: WHY`. Each connection is its own stream, and a half close
passes. So serve now opens `podvm/BOX` (Decision), and podssh needs no tag of podvm: the contract is a program and two
sockets, read at run time.

## Done

Drafted 2026-12-02 by a drafting agent; nothing was built or run.

- Changed: `crates/podssh-ssh/src/guest.rs` and `guest_tests.rs` (new: the grammar), `crates/podssh-ssh/src/vsock.rs`
  (new: the dialer), `crates/podssh-ssh/src/lib.rs`, `crates/podssh-ssh/src/hop.rs` and `hop_tests.rs` (the line of
  a stock sshd's refusal), `crates/podssh-ssh/src/server/direct.rs` (`Far`, the generic `carry`, `accepted` and
  `refused`), `crates/podssh-ssh/src/server/direct_guest.rs` (new), `crates/podssh-ssh/src/server/handler_forward.rs`,
  `crates/podssh-ssh/src/server/mod.rs`; `crates/podssh-cli/src/ssh/hop.rs`, `crates/podssh-cli/src/ssh/dialed.rs`,
  `crates/podssh-cli/src/serve.rs`, `crates/podssh-cli/src/serve_guest.rs` (new), `crates/podssh-cli/src/lib.rs`,
  `crates/podssh-cli/src/flags/serve.rs`, `crates/podssh-cli/src/serve_gateway.rs`,
  `crates/podssh-cli/src/node_install/print.rs`, `crates/podssh-cli/src/man/notes_serve.rs`,
  `crates/podssh-cli/src/man/notes_serve_gateway.rs`, `crates/podssh-cli/src/man/notes_ssh_more.rs`,
  `crates/podssh-cli/tests/jump_vsock.rs` (new), `docs/cli.md`.
- Tests: `guest_tests.rs` (one table of the grammar, and the host on the wire), `server::direct_guest` (one table of
  the gate, and the words of a failed connect), `hop_tests.rs` (the line of a refused guest), the CLI's `ssh::hop` and
  `ssh::dialed` (a guest is a later host alone), and `tests/jump_vsock.rs`: the refusals before anything connects;
  OpenSSH's `-W vsock/1:PORT` through `podssh serve --stdio --allow-vsock` to an echo on the vsock's loopback, and
  refused without the flag; `podssh ssh -J` through `podssh serve --listen --allow-vsock` to `podssh serve --stdio`
  on the vsock, with both host keys filed.
- Result: not run in the draft (the lead builds and runs the Prove, the unit tests of `podssh-ssh` and `podssh-cli`, clippy,
  also for `x86_64-pc-windows-gnu`, and `cargo todo remap docs/cli.md`). The two tests of the vsock need Linux's
  `vsock_loopback`; elsewhere they say that they did not run.
- Waits: `podvm://BOX` on podvm's stream into a box (the Correction); the vsock dialer's move to PodUtils/podcrates.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1083, T-1086, T-1085 and T-1074 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`, and of the slim build (`--no-default-features --features slim-serve`): clean after a complex type of its test, named; rustfmt: clean; two files past 500 lines split at the merge (`serve_where.rs` from `serve.rs`, `server/drive.rs` from `server/mod.rs`); `cargo test --locked --no-fail-fast` of the default members: 4,679 passed, the failures the manual's rule of 25 words (sentences of these entries split), `llms-full.txt` (written again), `job_far`'s three of the shell's `rm` stand-in, and T-1098; `podssh-cli --lib` then 1,463 passed. `--test jump_vsock`: the refusals passed; the two runs through `vsock_loopback` said "did not run" (the module does not answer in this container: connection timed out); the unit tables of `guest` and `direct_guest`: passed. `podvm://BOX` stays refused by serve until podvm gives a stream from its host into a box (COORD-163, #382).

Drafted 2026-12-04 by a drafting agent, after podvm's answer (the Correction); nothing was built or run.

- Changed: `crates/podssh-ssh/src/server/podvm_link.rs` and `podvm_link_tests.rs` (new: `inspect` read, the way to a
  port, the answer line, the connect, the task of a forward), `crates/podssh-ssh/src/server/direct_guest.rs` (`gate`
  gives an `Open`: a CID or a box), `crates/podssh-ssh/src/server/handler_forward.rs`,
  `crates/podssh-ssh/src/server/mod.rs`, `crates/podssh-ssh/src/hop.rs` and `hop_tests.rs` (a stock sshd's refusal of
  a box names serve with podvm, not `--allow-vsock`), `crates/podssh-cli/tests/jump_podvm.rs` (new),
  `crates/podssh-cli/src/man/notes_serve.rs`, `crates/podssh-cli/src/man/notes_ssh_more.rs`, `docs/cli.md`,
  `docs/STATUS.md`, `docs/HANDOFF.md`, `TODO/issues.md`, `scripts/repo_listeners.py` (the stand-in sockets of the
  unit tests in the listener scan's allowance; `python scripts/check-repo.py` passed in the draft).
- Tests: `server::podvm_link` (tables of `inspect`'s answer, the way to a port and the answer line; the line bounded and
  no byte of the stream taken; the port asked and the stream after `ok`, no byte before it; each fault of the link; the
  plain socket; a stand-in `podvm` script for each run of `inspect`, its words checked; podvm found on a PATH or not);
  `server::direct_guest` (the gate's table with a box opened); `hop` (the hint of a refused box);
  `tests/jump_podvm.rs`: OpenSSH's `-W podvm/BOX:PORT` through `podssh serve --stdio`, with a stand-in `podvm` on
  serve's PATH and Unix sockets in the place of the box's links, to each port and each fault's reason; and `podssh ssh
  -J` through `podssh serve --listen` to the box's sshd (`podssh serve --stdio` behind `PortSocket`), its key filed
  under `podvm/dev`.
- Result: UNVERIFIED until the merge.

Merged and run by the main session, 2026-12-04 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1): one conflict
(`docs/HANDOFF.md`'s row of #382, the main session's words kept); `cargo test -p podssh-ssh --lib -- server::podvm_link
server::direct_guest hop::tests` 17 passed (9 of `podvm_link`); `--test jump_podvm` 2 passed; `--test jump_vsock` 4 passed
(the runs through `vsock_loopback` among them); `podssh-cli --lib` 1,529 passed; `llms-full.txt` written again; clippy of
`podssh-ssh` and `podssh-cli` with `--all-targets -D warnings -A clippy::collapsible_if`, for Linux and for
`x86_64-pc-windows-gnu`: clean; rustfmt of the draft's files (two lines were long), then `cargo fmt --check` clean. Added at
the merge: the client bounds the open of a hop's channel by that hop's `ConnectTimeout` (60 s by default), and podvm's
answer may wait up to 180 s while a box starts, so the manual's note of `podvm://` says to raise `ConnectTimeout` for a box
that still starts. COORD-163 (#382) is closed in `TODO/issues.md`. Not run: a real box of podvm (no release of podvm has
PodUtils/podvm@T-2198 yet); the planted defects (Q88). The vsock dialer's move to PodUtils/podcrates is COORD-162's ask
(#381), and its copy ends with T-820.

# T-1100: `podssh ssh` offers a user certificate: `CertificateFile`, and `KEY-cert.pub` beside `-i KEY`

**Source:** the merge of T-1078 (2026-12-02): serve takes user certificates, and podssh's own client offers none
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A fleet that logs in by short-lived user certificates (T-1078) must use OpenSSH's `ssh`: podssh's client offers the
plain key only. `CertificateFile` of ssh_config is taken with a note, and `KEY-cert.pub` beside `-i KEY` is not read.

## Premise

- `docs/cli.md` (T-1078's section) says that podssh ssh offers no user certificate.

## Approach

Read `CertificateFile` and `KEY-cert.pub` beside each identity, as OpenSSH does; offer the certificate's
`*-cert-v01@openssh.com` algorithm first with the key's signature, then the plain key; an expired certificate is
said in one line and not offered. The agent's certificates (an identity whose blob is a certificate) too.

## Decision

- **The order: each certificate just before the plain key that it holds.** OpenSSH 10.3p1 (`pubkey_prepare` of
  `sshconnect2.c`) puts each `CertificateFile` first of all, and `KEY-cert.pub` after `KEY`. podssh offers each
  certificate in the turn before its key, a key file's and an agent key's alike, so that a server that lets in a CA
  alone sees the certificate first, and the plain key is never offered before the certificate that would have let
  the user in. Lost: OpenSSH's exact order, which changes no outcome against a server that takes both.
- **`KEY-cert.pub` only with no `CertificateFile`**, as OpenSSH's `load_public_identity_files` reads it. Lost:
  reading both, which would offer a certificate that the user's `CertificateFile` meant to replace.
- **A certificate that is not valid now is not offered**, as the Approach asks (OpenSSH offers it, and the server
  refuses). Its start is taken 60 s early (the server's clock may run ahead; `podssh serve` takes it so), its end
  strict, as sshd checks it. Lost: no grace at the start, which would pass over a certificate that a server whose
  clock runs ahead takes.
- **The agent signs a certificate of a file whose plain key it holds**, as OpenSSH finds the private key of a
  certificate among its identities (`sign_and_send_pubkey`): the request names the plain key, as an agent finds a key
  by its blob. A certificate that the agent holds goes as it is. The agent's certificates go before its plain keys.
  With `IdentitiesOnly`, an agent's certificate goes when a key file holds its key; OpenSSH asks for the same
  certificate on disk. Lost: OpenSSH's stricter match, which passes over a certificate that a tool put in the agent
  alone, beside the user's own key file.
- **A login by a certificate is not kept for T-664's signature at once**, which signs the plain key: the next login
  goes the usual way, with the certificate first.
- **`PubkeyAcceptedAlgorithms` holds a certificate by its key's algorithm.** podssh's list does not take the names
  of certificates yet (`crates/podssh-ssh/src/algorithms/names.rs`); a list that names `ssh-ed25519` lets its
  certificate go.
- **A certificate of a key file of a security key or a TPM is not offered yet**: those keys sign in their own
  devices through their own paths, which no test here can reach. The agent signs one that it holds.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_certificates
cargo test -p podssh-cli --test serve_certificates_client
cargo test -p podssh-ssh --lib keys::cert_of
cargo test -p podssh-cli --lib -- ssh::keywords ssh::dump ssh::options
```

## Correction

The Prove names `serve_certificates`, the test of T-1078, which has 469 lines: the client's cases are in a file of
their own, `crates/podssh-cli/tests/serve_certificates_client.rs`, and the Prove runs it too, with the units of the
pairing and the validity (`crates/podssh-ssh/src/keys_cert_tests.rs`).

## Done

Drafted 2026-12-02 by a drafting agent; not built or run in the draft. Files: `crates/podssh-ssh/src/keys_cert.rs`
(the certificates of `CertificateFile` and beside each key file, their validity, a key file's certificate signed by
it: Ed25519 and ECDSA through russh's `authenticate_openssh_cert`, RSA through aws-lc-rs and
`authenticate_certificate_with`), `crates/podssh-ssh/src/keys_cert_tests.rs`, `crates/podssh-ssh/src/keys_agent.rs`
(the agent's part of `keys.rs`, moved for the length of that file, with its certificates and a signer that signs a
file's certificate with the agent's plain key), `crates/podssh-ssh/src/keys.rs` (a key file's certificates before
it), `crates/podssh-ssh/src/keys_at_once.rs`, `crates/podssh-ssh/src/options.rs` (`certificate_files`);
`crates/podssh-cli/src/ssh/` `options.rs`, `login.rs`, `jump.rs`, `keywords.rs` (`CertificateFile` applied, no
longer noted), `dump.rs` (`-G` prints `certificatefile`); the manual (`notes_ssh_more.rs`, `notes_serve_certs.rs`);
`docs/cli.md`; `crates/podssh-cli/tests/serve_certificates_client.rs`. No russh patch: russh's
`authenticate_openssh_cert` and `authenticate_certificate_with` are enough.

not run in the draft, for the main session to run:

- `cargo test -p podssh-cli --test serve_certificates_client`: against serve in the process trusting a CA, the
  certificate beside `-i KEY` logs in (serve's line names its ID and the principal taken); an expired one is said
  and the plain key logs in; an expired one against a server of the CA alone is said, then 255; a `CertificateFile`
  logs in and the expired one beside the key is not read; a `CertificateFile` of another key is said when the keys
  run out (255). not run in the draft.
- `cargo test -p podssh-ssh --lib keys::cert_of`: the table of validity (the skew of 60 s, the strict end, a host's
  certificate, forever), the text of a certificate file, the table of the pairing (CertificateFile in order, beside,
  not beside with a CertificateFile, another key, the same certificate twice, each said once), a file that is no
  certificate or too large. not run in the draft.
- `cargo test -p podssh-cli --test serve_certificates` and `--lib -- ssh::keywords ssh::dump ssh::options` (the
  keyword tables: `CertificateFile` honoured and printed by `-G` when given). not run in the draft.
- The manual's tests, `llms-full.txt` written again (`podssh man --llms full`), `cargo todo remap` of the files
  that this change moved (`docs/cli.md`, `crates/podssh-ssh/src/keys.rs`, `crates/podssh-cli/src/ssh/options.rs`
  and the others cited), clippy in the build image. not run in the draft.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1100, T-1101 and T-1103 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`, and with `podssh-cli/ts`: clean after a complex type of its test, named; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,687 passed, the failures the manual's rule of 25 words, `llms-full.txt`, the scan of RSA operations (`no_rsa_private_op`, which now lets `authenticate_openssh_cert` stand in `keys_cert.rs`'s branch of a key that is not RSA), `job_far`'s three of the shell's `rm` stand-in, and T-1098; `podssh-cli --lib` then 1,463 passed. `--test serve_certificates_client`: passed (a certificate beside `-i KEY` logs in by its ID; an expired one is said and the plain key logs in; a `CertificateFile` logs in; one of another key is said); `--test serve_certificates` and `--test serve_certificates_openssh`: passed; `podssh-ssh --lib keys_cert`: passed. Follow-ups: T-1104 (certificate names in `PubkeyAcceptedAlgorithms`), T-1105 (certificates of security keys and TPM keys).

# T-1104: `PubkeyAcceptedAlgorithms` refuses the names of certificates

**Source:** the draft of T-1100 (2026-12-02)
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A user's `PubkeyAcceptedAlgorithms` (or `-o`) that names `ssh-ed25519-cert-v01@openssh.com` or another certificate
form, as OpenSSH's own lists do, is refused as an algorithm podssh does not speak, so a config copied from OpenSSH
fails before a connection now that podssh offers certificates (T-1100).

## Premise

- `crates/podssh-ssh/src/algorithms/tests.rs` holds that a certificate's name is "not spoken" in the user keys' list.

## Approach

Add the `*-cert-v01@openssh.com` names of the key kinds that podssh signs to `USER_KEYS` (`algorithms/names.rs`),
and let `UserKeys::refuses` judge a certificate by its own name, so a list that leaves the certificate form out
keeps it from being offered.

## Decision

- **A certificate is judged by its own name alone**, as OpenSSH 10.3p1's `key_type_allowed_by_config`: a list of
  `ssh-ed25519-cert-v01@openssh.com` alone takes the certificate and keeps the plain key back; a list of `ssh-ed25519`
  alone keeps the certificate back. An RSA certificate goes with any of `rsa-sha2-512-cert-v01@openssh.com`,
  `rsa-sha2-256-cert-v01@openssh.com` and `ssh-rsa-cert-v01@openssh.com`, and its hash comes from those names, as
  OpenSSH's `key_sig_algorithm` reads them. Lost: T-1100's rule (a certificate by its key's algorithm), which offered
  a certificate that a list copied from OpenSSH meant to keep back.
- **podssh's own list names the certificates first**, as OpenSSH's default does, with `ssh-rsa-cert-v01@openssh.com`
  after the two of SHA-2, as podssh's `ssh-rsa` stands after them: an agent may sign an RSA certificate with SHA-1
  when the server lists nothing better (T-257). The order of the offers does not change: it is podssh's own (T-1100).
- **The check stands where each certificate is taken** (`Certs::take`), which each certificate passes through: a key
  file's, a file's signed by the agent, and the agent's own. A refusal is said at `-v`, once, as a key's. The plain
  key's check now comes after its certificates, so that a list of certificates alone still offers them.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib algorithms
```

## Done

Drafted 2026-12-02 by a drafting agent; not built or run in the draft. Files:
`crates/podssh-ssh/src/algorithms/names.rs` (the nine certificate names, first), `crates/podssh-ssh/src/algorithms/apply.rs`
(`UserKeys::refuses_certificate`, RSA's certificate names, `rsa_hash(best, certificate)`),
`crates/podssh-ssh/src/keys_cert.rs` (`Certs` holds the list; `take` judges a certificate by its name; the hash of an
RSA key file's certificate by the certificate names), `crates/podssh-ssh/src/keys_agent.rs` (the plain agent key's
check after its certificates; `agent_certificate` leaves the check to `take`), `crates/podssh-ssh/src/keys.rs` (a key
file's certificates before the plain key's check; a security key's check in `try_security_key`), the tests
`crates/podssh-ssh/src/algorithms/tests.rs` (`a_certificate_is_judged_by_its_own_name`: a table of Ed25519, ECDSA,
a security key's Ed25519 and RSA certificates against lists that name or leave out their names; each name spoken and
in podssh's own list, the certificates first; the hash of an RSA certificate; the "not spoken" case is now
`ssh-dss-cert-v01@openssh.com`), `crates/podssh-ssh/src/keys_cert_tests.rs`
(`the_list_judges_a_certificate_by_its_own_name_where_it_is_taken`), `crates/podssh-cli/tests/ssh_config_file/algorithms.rs`
(a certificate name refused before is now `ssh-dss-cert-v01@openssh.com`; `-G` prints a list of a certificate name);
the manual (`notes_ssh_more.rs`) and `docs/cli.md`.

not run in the draft, for the main session to run: `cargo test -p podssh-ssh --lib algorithms` and `keys_cert`;
`cargo test -p podssh-cli --test ssh_config_file -- algorithms`; `--test serve_certificates_client`; the manual's
tests and `llms-full.txt` written again; `cargo todo remap` of the files cited; clippy. not run in the draft.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1104, T-1105, T-1102 and T-1096 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`: clean after two lints of its test (a needless deref, a slice by `from_ref`); rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,730 passed, the failures `job_far`'s three of the shell's `rm` stand-in and T-1098 alone. `algorithms::tests::a_certificate_is_judged_by_its_own_name`: passed; `--test ssh_config_file`: 24 passed; `--test serve_certificates_client`: passed.

# T-1105: A certificate of a security key or of a TPM key is offered

**Source:** the draft of T-1100 (2026-12-02)
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-1100 offers the certificate of a key file and of the agent's keys, but a certificate beside a security key's file
(`id_ed25519_sk-cert.pub`) or of a TPM key is not offered: the manual says so.

## Premise

- `crates/podssh-ssh/src/keys.rs`: `try_security_key` and `try_tpm_key` offer the plain key alone.

## Approach

In each, ask the certificates for the key first (`certs.next_for`), and sign through `authenticate_certificate_with`
with the security key's or the TPM's signer, as the key file's certificate is signed.

## Decision

- **The signers stay as they are.** `SkSigner` and `TpmSigner` sign the bytes that russh gives them and ignore the
  identity, so russh's `authenticate_certificate_with` takes them as they are, behind `Timed`: the signature of a
  certificate's request is the key's own (`sk-ssh-ed25519@openssh.com`, `ecdsa-sha2-nistp256`), as OpenSSH sends it.
  Lost: a signer of its own for certificates, which would repeat each.
- **The certificate goes after the probe of the device.** With no device or no TPM, neither the certificate nor the
  key can sign, and the key file is skipped once with the reason, as before. The certificate is asked for before
  the probe, so that the plain key's refusal by `PubkeyAcceptedAlgorithms` does not keep back a certificate that the
  list names (T-1104).
- **The next turn comes back to the key**: a security key's file is held as a key file's is (`held`); a TPM's file,
  which is no `PrivateKey`, goes back to the front of the files and is read again. Lost: a second field for a TPM's
  file, for one read of a small file.
- **The touch's line names the plain key** (its type and fingerprint), as the device holds it. Lost: OpenSSH's
  name of the certificate's type in that line, which changes nothing that the person does.
- **No test of a login here**: no test reaches a device. The software key of `crates/podssh-ssh/src/sk/soft.rs` is
  for the units of the protocol, not a device that the login's probe finds; swtpm's harness
  (`crates/podssh-ssh/tests/tpm_key.rs`) signs blobs and the key exchange, and has no server that trusts a CA.
  The units pin the pairing of a security key's and a TPM's certificate; the signature is the one each signer
  already makes for the key.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib keys
```

## Done

Drafted 2026-12-02 by a drafting agent; not built or run in the draft. Files: `crates/podssh-ssh/src/keys_sk.rs`
(new: `try_security_key`, moved from `keys.rs` for its length, with its certificates first, signed in the device
through `authenticate_certificate_with`), `crates/podssh-ssh/src/keys_tpm.rs` (`try_tpm_key` with its certificates
first, signed in the TPM; the file back to the front of the files after one), `crates/podssh-ssh/src/keys.rs` (the
module and the call), `crates/podssh-ssh/src/keys_cert_tests.rs`
(`a_certificate_of_a_security_key_or_a_tpm_key_pairs_as_a_key_file_s`: a certificate of an `sk-ssh-ed25519` key
beside `id_ed25519_sk`, of an `sk-ecdsa-sha2-nistp256` key beside `id_ecdsa_sk` and of a TPM's ECDSA key, each of its
own certificate name, beside the key file and of `CertificateFile`, once each, and kept back by a list of the plain
key's name alone), the manual (`notes_ssh_more.rs`) and `docs/cli.md`.

not run in the draft, for the main session to run: `cargo test -p podssh-ssh --lib keys`; the manual's tests and
`llms-full.txt` written again; `cargo todo remap` of the files cited; clippy. not run in the draft. A login with a certificate of
a real security key or TPM against a server of the CA: not run, as no test here reaches a device.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1104, T-1105, T-1102 and T-1096 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`: clean after a `Copy` point taken by value in its test; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,730 passed, the failures `job_far`'s three of the shell's `rm` stand-in and T-1098 alone. `keys::cert_of::tests::a_certificate_of_a_security_key_or_a_tpm_key_pairs_as_a_key_file_s`: passed. No login test of a device: the soft security key serves unit tests alone, and the swtpm harness has no server that trusts a CA (the Decision).

# T-1111: The words of a refused channel reach a podssh client: serve's own reason in place of its code alone

**Source:** the merge of T-1108 (2026-12-03): F14's hint of a refused vsock or forward
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A server that refuses a channel sends a code and a text; `podssh serve` writes its own reason in the text ("podssh
serve: ..."). A podssh client says the code alone, so the user reads "administratively prohibited" where serve said
why. OpenSSH's client prints the text.

## Premise

- `vendor/russh/src/client/encrypted.rs:604-636`: on `CHANNEL_OPEN_FAILURE` russh reads the text (`descr`), sends
  the channel's waiter `ChannelMsg::OpenFailure(code)` alone, and passes the text to the handler's
  `channel_open_failure`.
- T-1108's hint of a refused guest is worded by the code alone (`guest_hint`, `crates/podssh-ssh/src/hop.rs`).

## Approach

Keep the text in podssh's client handler: `channel_open_failure` stores it by channel id, and the opener's error
takes it when the waiter's `OpenFailure` arrives; each line of a refused forward, jump or guest then says the code
and the server's text (control characters removed, cut to a line). No patch of russh if the order of the two holds
(the handler runs after the waiter's send: read it); else a patch that adds the text to `OpenFailure`.

## Decision

- **A patch of russh, 0019, carries the text to the opener.** The handler's way fails whatever the order: an open
  that is refused gives its opener no channel id (russh allocates it in the session's task, and
  `Error::ChannelOpenFailure` holds the code alone), so the opener cannot find the text that the handler stored by
  id. Lost: a map by id with a bounded wait, which has no key to wait on; a "last refusal" of the connection, which two
  opens at once would swap.
- **The error's type stays.** `Error::ChannelOpenFailure(ChannelOpenFailure)` keeps its one field: podcrates'
  `pod-devtunnel` matches on it (`failure.rs`, `relay.rs`), and podssh cannot change a crate that it took. Lost: a
  second field of the variant or of `ChannelOpenFailure`, which would break that crate; the text as
  `ChannelOpenFailure::Other`, which would turn each refusal of OpenSSH (it always sends a text) into an unknown code
  for each match on `AdministrativelyProhibited` and `ConnectFailed` (pod-devtunnel's classes, `-D`'s SOCKS answer,
  T-840's state).
- **The text goes beside the result, in a scope of the open.** The waiter gets `ChannelMsg::OpenRefused { reason,
  description }` (the enum is `#[non_exhaustive]`, so the variant breaks no match); `with_open_failure_text(open)`
  runs the open and gives the text beside its output, kept in a thread-local that the scope swaps in and out around
  each poll, as tokio's task-local does (russh's tokio has no `rt` on wasm32). The scope is the future's own, so a
  text never reaches another open, and an open outside any scope behaves as before. Lost: a thread-local read right
  after the open's `.await`, which holds only while no await comes between, a rule that each caller would have to
  keep; a second set of `channel_open_*` methods with a richer error, four copies of russh's code.
- **podssh's line: the code's words, then `: TEXT`, as OpenSSH's client prints them** (`open failed: administratively
  prohibited: open failed` against sshd). The text is made one line by `podssh_ws::text::one_line` (no control or
  bidirectional character, whitespace one space) and cut at 200 characters with `...`; a text that only repeats the
  code's words (russh's server sends "Administratively prohibited" for its code) is left out. One module,
  `crates/podssh-ssh/src/refusal.rs`, does it for each site: `-W` and `-J`'s hops (`forward.rs`), `-L` and `-D`
  (`local.rs`), the mux's shared `-W` (`mux/msession.rs`) and the jump's probe of `podssh health --preflight`
  (`preflight.rs`, `Jump::Refused` with the text). T-1108's `guest_hint` keeps its words by the code, and returns
  serve's line whole now that it holds `podssh serve:`.
- **Not changed: a session's refusal** (`unopened.rs`, `the server refused to open a session: ...`) and chisel's
  tunnels keep the code's words: neither is a forward, a jump or a guest, and serve refuses a session with a code
  alone. Lost: none.
- **The test of the process is `jump_vsock.rs`, not `lines_true.rs`**: the second runs no server (`pair_harness`
  offline); the first has serve on the loopback, and a guest refused with no `--allow-vsock` needs no vsock, as serve
  refuses before it dials.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib open_failure
cargo test -p podssh-ssh --lib hop::tests::a_refused_guest
cargo test -p podssh-cli --lib each_answer_to_the_jump
cargo test -p podssh-cli --test jump_vsock serve_s_words_of_a_refusal
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib client::open_failure_text
```

## Correction

The Approach's way without a patch cannot work: an opener whose channel was refused never learns the channel's id,
so a text stored by id has no reader. The order of the Premise holds (`vendor/russh/src/client/encrypted.rs`: the
waiter's send, then `channel_open_failure`), but it does not matter. Patch 0019 carries the text (the Decision). The
Prove named `lines_true`, which runs no server: it runs `jump_vsock`'s new test, the unit of `refusal.rs`, the
guest's hint, the preflight's verdicts and russh's own test of the scope.

## Done

Drafted 2026-12-03 by a drafting agent; not built or run in the draft. Files: `vendor/russh/src/channels/mod.rs`,
`vendor/russh/src/client/encrypted.rs`, `vendor/russh/src/client/mod.rs`, `vendor/russh/src/client/open_failure_text.rs`
(new) and `vendor/patches/russh/0019-open-failure-text.patch` (the diff of the tree of the eighteen; `git apply -R
--check --directory=vendor/russh` passed on it); `vendor/README.md`, `Cargo.toml` and `AGENTS.md` (nineteen
patches); `crates/podssh-ssh/src/refusal.rs` (new: `open`, `clean`, `reason_words`, `join`, `describe`, and the
table `each_open_failure_says_its_code_and_the_server_s_text`), `lib.rs`, `forward.rs`, `local.rs`, `hop.rs` (the
comment), `hop_tests.rs` (OpenSSH's text, serve's real line), `mux/msession.rs`, `preflight.rs`;
`crates/podssh-cli/src/health/preflight/judge.rs` and `tests.rs` (a row with serve's text);
`crates/podssh-cli/tests/jump_vsock.rs` (`serve_s_words_of_a_refusal_reach_podssh_s_client`: a guest of `-J` refused
by serve with no `--allow-vsock`, and `-W` refused by `--no-forwarding`, each line with serve's words after the code);
the manual (`notes_ssh_more.rs`: the state's reason, the guest's line) and `docs/cli.md`. `python3
scripts/check-repo.py`: passed in the draft.

UNVERIFIED, for the main session to run: the Prove; clippy and rustfmt; `cargo test -p podssh-cli --lib man` and
`llms-full.txt` written again for the manual's change; `cargo todo remap` of `docs/cli.md`,
`crates/podssh-cli/src/man/notes_ssh_more.rs`, `crates/podssh-ssh/src/forward.rs`, `local.rs`, `preflight.rs`,
`mux/msession.rs`, `hop_tests.rs` and `vendor/russh/src/client/encrypted.rs`. Against OpenSSH's sshd: not run (no
harness of this entry; the unit's rows hold its texts).

Merged 2026-12-03 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1), no conflict and no repair. Patch 0019 holds the change of
`vendor/russh` line for line. Clippy of the gate's packages: clean; `cargo check --tests --target
x86_64-pc-windows-gnu -p podssh-cli -p podssh-ssh`: clean, no warning; `podssh-cli --lib` 1,507 and `podssh-ssh
--lib` 697 passed (`open_failure`, `hop::tests::a_refused_guest`, `each_answer_to_the_jump` among them); russh's
`client::open_failure_text`: passed; `--test jump_vsock` 4 (serve's words of a refusal reach podssh's client, for a
guest and for `-W` with `--no-forwarding`), `--test lines_true`, `--test man_page`, `--test frames_e2e`: passed.
Planted: `join` that leaves each text out fails `serve_s_words_of_a_refusal_reach_podssh_s_client`, and the test
passes on the code. Against OpenSSH's sshd (`AllowTcpForwarding no`), by hand: `podssh ssh -W 127.0.0.1:1` says
"open failed: administratively prohibited: open failed", as OpenSSH's client says it; exit 255. Each UNVERIFIED above
holds by these runs.

2026-12-03, from the default suite of the next batch: `--test persist_forwards` found the result file's
`forwards[].reason` holding the server's text too ("administratively prohibited: open failed"), where the result
file says the reason of RFC 4254 alone. The state's reason is the code's words again (`forward.rs`, `local.rs`), and
the line on stderr keeps the server's text: `--test persist_forwards` 3, `--test jump_vsock` 4, `podssh-ssh --lib`:
passed.

# T-1115: `-W` to a target that is down is `refused` in the result file, and the refusal lines of `-W` and `-L` differ

**Source:** the black-box pass of 2026-12-03 (the session's features; the binary and the documents alone)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- F4: `podssh ssh -W 127.0.0.1:PORT` to a port where nothing listens writes `state: refused, reason: connect failed`
  in `--result-file`; the manual says refused is the server's policy, and a target that is down fails one connection
  and leaves the word (as `-L` to the same target does: `up`, no reason). A script cannot tell the two apart.
- F8: the `-W` line says "the server could not open a connection to HOST:PORT: open failed: administratively
  prohibited: open failed" for a policy refusal, which reads as a target that is down; the `-L` line of the same
  refusal has no "open failed:"; the result file's `reason` holds the code's words alone where the line has the
  server's text (T-1111 kept it so, as the file's contract).

## Premise

- `crates/podssh-ssh/src/forward.rs` (`stdio`), `local.rs` (`open_failure`, `refuses_the_forward`), `tally.rs`.

## Approach

`-W`'s state follows `-L`'s rule (`refuses_the_forward`): a policy's refusal is `refused`, a failed connect is a
failed connection; one form of line for both, the code's words first, then the server's text; the result file gains
`said` (the server's text) beside `reason`, an addition its readers can skip.

## Decision

- **`-W` keeps `bound` for a target that is down.** `-W` follows `-L`'s rule, `refuses_the_forward`, which moved to
  `refusal.rs` as the one rule of both: only `administratively prohibited` and `unknown channel type` make the forward
  `refused`. Any other end (connect failed, resource shortage, a lost connection) counts one failed connection and
  leaves the word, as the manual says; `-W`'s word before its one channel is `bound`, so it stays `bound`, and the run
  ends `failure: forward`, exit 255. A script tells the two apart by `state`. Lost: a new word `failed`, which the
  manual's five words do not have and every reader of `state` would have to learn; `up` before the open, as `-L` sets
  when its listener serves, which would claim a channel that never carried a byte.
- **One form of line for `-W`, `-L` and `-D`: `refusal::unopened`.** A lead that is true for the code, then the code's
  words, then the server's text: "the server's policy refuses a connection to T: administratively prohibited[: TEXT]",
  "the server opens no channel of this kind to T: unknown channel type", "the server could not connect to T: connect
  failed[: TEXT]", else "the server could not open a connection to T: WORDS"; `-L`'s line is the same after its name,
  and its timeout keeps the last lead ("no answer within 60 s"). No "open failed:" prefix. Lost: OpenSSH's form
  ("open failed: administratively prohibited: ...") for these lines, which read as a target that is down (F8).
- **`-J`'s hops and `podssh pipe` keep T-1111's form** (`forward::open`, `refusal_words`, `refusal::describe`): the
  pipe's gateway maps a line to its HTTP status by "open failed: administratively prohibited" (`pipe/gateway.rs`,
  `ssh_status`), and T-1108's guest hint reads the hop's line. Lost: the new form there too, which would break that
  mapping for no gain of this entry; the mux's shared `-W` (`mux/msession.rs`) is T-1114's file and is not touched.
- **sshd's filler "open failed" is no text of the server.** sshd sends `errmsg ? errmsg : "open failed"`
  (`serverloop.c`): with no words of its own it says nothing more than the code. `refusal::join` now leaves it out, as
  it leaves out a text that repeats the code's words (`refusal::more`, `FILLER`), on every line that joins (also `-J`
  and the mux: "open failed: administratively prohibited" there, with no ": open failed" after it). Lost: keeping it
  for OpenSSH's exact line, which F8 read as a target that is down.
- **`said` in the result file:** the server's text, made safe, beside `reason`, only for a `refused` forward and only
  where it says more than `reason` by `join`'s rule; the key is absent, not null, with none, so a reader of the earlier
  object sees nothing new (as `forwards` is absent in a run with none). `reason` stays RFC 4254's words (T-1111). The
  word shown in `~#`, `-v` and `--persist`'s lines is `refused (REASON: SAID)`, as the manual already said it; it had
  been the code alone since T-1111's last fix. Lost: `said` for a down target's text ("Connection refused"), which
  belongs to one connection and not to the forward's state; `null` for none, which every reader would see.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test persist_forwards
cargo test -p podssh-ssh --lib refusal forward
```

## Correction

The Prove's `cargo test -p podssh-ssh --lib refusal forward` gives cargo two filters, which it refuses; the Prove of
the Done runs each filter alone. `ssh_result.rs`, `ssh_stdio_socket.rs` and `jump_vsock.rs` asserted the old `-W`
state or line and change with it.

## Done

Drafted 2026-12-03 by a drafting agent; not built or run in the draft. Files: `crates/podssh-ssh/src/refusal.rs`
(`FILLER`, `more`, `refuses_the_forward` moved here, `unopened`; the table `each_unopened_channel_has_a_true_lead`; the
sshd rows of `each_open_failure_says_its_code_and_the_server_s_text` without the filler), `forward.rs` (`stdio`:
`-L`'s rule and `unopened`; `target_words`), `local.rs` (`carry`: `unopened`, `Counts::refused`; `open_failure`
without `said`), `local_tests.rs` (the state of `-L` after each refusal), `tally.rs` (`Counts::refused`,
`Forward::said`), `tally_state.rs` (`Kept`, `Word::set_said`, `Word::said`, `shown` with the text),
`tally_state_tests.rs` (a table of `said`), `hop_tests.rs` (a comment); `crates/podssh-cli/src/ssh/result.rs`
(`said`); the manual (`notes_ssh_more.rs`: `-W`'s word, the line's cause, `said`) and `docs/cli.md`; the tests
`persist_forwards.rs` (`w_and_l_say_a_down_target_and_a_policy_s_refusal_alike`, sshd: a down target and
`AllowTcpForwarding no`, `-W` and `-L` each; the `-R` test keeps `-R` alone), `ssh_result.rs` (`/elsewhere` and a new
`/forbidden` of the harness, `ssh_harness/forward.rs`), `ssh_stdio_socket.rs` and `jump_vsock.rs` (the new lines).
`python3 scripts/check-repo.py`: passed in the draft.

UNVERIFIED, for the main session to run:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib refusal
cargo test -p podssh-ssh --lib escape_list
cargo test -p podssh-ssh --lib local::tests
cargo test -p podssh-ssh --lib hop::tests::a_refused_guest
cargo test -p podssh-cli --test persist_forwards
cargo test -p podssh-cli --test ssh_result a_stdio_forward
cargo test -p podssh-cli --test ssh_stdio_socket
cargo test -p podssh-cli --test jump_vsock serve_s_words_of_a_refusal
cargo test -p podssh-cli --lib man
cargo test -p podssh-cli --test man_page
```

Also clippy and rustfmt; `llms-full.txt` written again for the manual's change; `cargo todo remap` of `docs/cli.md`,
`crates/podssh-cli/src/man/notes_ssh_more.rs`, `crates/podssh-ssh/src/forward.rs`, `local.rs`, `refusal.rs` and
`tally_state.rs`. Against OpenSSH's sshd (`persist_forwards`): whether a down target's text is "open failed" (sshd's
synchronous connect failure) or "Connection refused" (its asynchronous one); the test holds for either. A planted
defect: `-W` that marks each failure `refused` again must fail the `down` row.

Merged 2026-12-03 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1). At the merge: the new test's row type named by an
alias (clippy). Clippy of the gate's packages: clean; `podssh-ssh --lib` 698 and `podssh-cli --lib` 1,513 passed;
`--test persist_forwards` 4 (a down target `bound` with `failed` 1 for `-W`, `up` for `-L`; a policy's refusal
`refused` for each, with one form of line), `--test ssh_result` 7, `--test ssh_stdio_socket` 2, `--test jump_vsock`
4, `--test lines_true`, `--test man_page` 12, `--test io_error_lines` 6: passed. Planted: `-W` that marks each
failure `refused` fails the `down` row, and the test passes on the code. Each UNVERIFIED above holds by these
runs.

2026-12-03, the gate of `e323d6d` (run 47079194600, `gate (release)`): interop's `stdio.socket_refused` looked for the
old words "could not open a connection to the socket"; `-W` to a socket that is not there is a failed connect, said now
"the server could not connect to the socket PATH". `scripts/interop-stdio.sh` takes either form.

# T-1119: The node's road on the slow link: a key's echo beside a download, behind podcrates' outbound framing

**Source:** the close of T-670 (2026-12-03)
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** partial

## Problem

On the lab's slow link (100 ms, 1 Mbit/s, 1 % loss), a key's echo beside a download is within two idle echoes by
`--direct` and through the relay role (T-670), but not through a node: T-660's matrix measured 761 ms. The node's road
carries the session in frames of 64 KiB and 32 KiB that podcrates' crates write whole.

## Premise

- `pod-e2e` (`carry.rs`), `pod-session` (`pump.rs`) and `pod-relay` (`legs.rs`, `route.rs`) write the node's frames
  (T-670's Decision 8); podssh took each crate.

## Approach

1. Take podcrates' `v0.88.0` (COORD-156 ask 1, #369; the bump is its own change), which gives each layer a setting of
   its write chunk and keeps each decoder at 64 KiB.
2. Set 8 KiB (`pod_session::SLOW_CHUNK`) at both ends of a node's session: the node's socket
   (`reverse::Settings::chunk`, in `podssh_relay::reverse::settings`, which each runner of a node takes), each
   operator's session (`OperatorLimits::chunk`, in `podssh_relay::reverse::limits`, which each operator takes), and
   the resumable layer's records (`Settings::chunk`, in `crate::layered::settings`, which each road's layer takes at
   both ends, and a binary after a handover takes again). Decision 1 gives the rule.
3. Ask podcrates for the end-to-end channel's chunk through the ends that podssh calls (Decision 2), and take the tag
   that carries it and PodUtils/podcrates@T-1969 (the frames before `ready`).
4. Measure the node's road on the slow link with `scripts/feel-matrix.py --roads openssh,node --shapes slow`, which
   shapes it in user space (`--links proxy`): `feel-netem.yml` runs no node (the Correction).

## Decision

1. **8 KiB at each end of a node's session, and in the layer's records on each road, always: no test of a slow
   link.** T-670 set its sizes the same way, on each path: the server's SSH messages of 4 KiB (`pace::PACKET`) and the
   relay role's reads of 16 KiB (`serve/forward.rs`); podssh has no signal of a slow link that comes before a
   session's first frame. These settings are taken at the start: the layer's at each link (`Watch::chunked`), the
   node's at its socket, the operator's at its session. The pace measures the path later, and only in the SSH client
   at the operator's end; the node, which writes a download's frames, has no measure at all. The cost: for each 8 KiB,
   a record's head of 13 bytes, a frame's head (the session's id and the WebSocket's), and a TLS record's 22 bytes,
   which a frame of 64 KiB pays four times anyway: under 1% of the bytes, about 0.6% more than the defaults (inferred
   from the heads, not measured); at 50 Mbit/s, about 760 frames a second each way. The far link's download while
   typing was 95% of OpenSSH's by `--direct` (T-670), over its bar of 90%. The room: on the slow link the bar is two
   idle echoes (204 ms) against an idle echo of 102 ms, so a frame that a key's echo waits behind has about 100 ms:
   8 KiB is 66 ms at 1 Mbit/s, 16 KiB is 131 ms. Lost: the pace's rate as the signal (the node has none, and the
   client's comes after the settings are taken; a message of the layer to tell the node is a new feature of
   `pod-session`); a flag or a variable (a second measure of the same thing, which a user on a slow link does not
   know to set); 16 KiB, as the role's forward (over the room above); 4 KiB, as `pace::PACKET` (twice the heads, for
   33 ms that the bar does not need); the node's road alone (a record of 32 KiB holds an echo 262 ms on each slow
   road where the layer runs, so the layer takes one size).
2. **The end-to-end channel's chunk is podcrates' to give through its ends: podssh asks, and writes no wrapper.**
   `pod-e2e` `v0.88.0` has `Channel::chunked`, but podssh never holds a `Channel`: the crate's ends build each one
   (`ends::serve_asked` at a node, `ends::operator_bound` at an operator, `hold::resume` after a handover, whose
   `Channel::restored` takes `MAX_DATA`) and carry it at once. The ask (a COORD issue `(to podcrates)`): a chunk on
   `ends::Node`, which `serve_asked` and `hold::resume` apply, so that a handover keeps it; and one for the operator's
   end (`operator_bound`, or a builder beside it). Lost: a wrapper of the node's target and of the operator's
   application that gives 8 KiB at most for each read, as each read is one message: a handover moves a target only
   through the takers that know its type (`Holds::take_with`), so the wrapper would need a taker that repeats the
   crate's chain (`hold::socket::own`, `pod-relay`'s `tcp::socket`), a second copy of shared code (the owner's
   "Shared code first").

## Prove

```sh
cargo test -p podssh-relay --features pair --lib reverse::tests
cargo test -p podssh-cli --lib layered::tests
python3 scripts/feel-matrix.py target/x86_64-unknown-linux-musl/release/podssh --runs 3 --roads openssh,node --shapes slow
```

A key's echo beside a download through a node, on the slow link: the last 20 keys' p50 at most twice the idle echo.

## Correction

- 2026-12-03: podcrates' `v0.88.0` gives the settings that the Blocker asked for (PodUtils/podcrates@T-1694):
  `pod_session::Settings::chunk` (default 32 KiB), `pod_e2e::Channel::chunked` (default `MAX_DATA`),
  `pod_relay::reverse::Settings::chunk` and `OperatorLimits::chunk` (defaults 65,504 and 65,536 bytes), and
  `pod_session::SLOW_CHUNK`, 8 KiB. The crates do not measure the link. The entry is no longer blocked; two parts
  wait for podcrates' next tag:
  - the input of an operator that comes before the node's `ready` goes in frames of 64 KiB in `v0.88.0`, and in
    frames of `OperatorLimits::chunk` after PodUtils/podcrates@T-1969;
  - the end-to-end channel's chunk cannot be set through the ends that podssh calls (Decision 2): its messages stay
    at up to 64 KiB.
- `feel-netem.yml` runs no node: `scripts/feel-matrix.py` leaves the roads `role` and `node` out with `--links netem`
  ("each of its legs is on the loopback"). The node's road is measured with `--links proxy`, the default, as T-660's
  761 ms was, on any host.

## Done

Partial, 2026-12-03 (a drafting agent's worktree, not built):

- `podssh_relay::reverse::CHUNK` (8 KiB, `pod_session::SLOW_CHUNK`); `reverse::settings()` gives a node's socket that
  chunk, and the new `reverse::limits()` gives it to each operator's session, in place of `OperatorLimits::default()`
  in each of podssh's operators (`ssh` to a node, its roads, its probe, `--upgrade`, a member's road, an exit, `pipe`,
  a carrier, `operator`, `chat`); `crate::layered::settings()` gives the layer's records that chunk on each road, and
  each of its variants (`ssh_settings`, `iroh_settings`, `off_the_pair`, `node_serve::layer`) keeps it.
- Tests: `reverse::tests::each_end_of_a_node_s_session_writes_frames_of_8_kib` and
  `layered::tests::each_road_s_layer_writes_records_of_8_kib_and_a_handover_keeps_it`.
- `docs/architecture.md`, "Limits": a row for the frames of a node's session and the records of the layer.
- Waits: the end-to-end channel's chunk and the frames before `ready`, in podcrates' next tag (Decision 2, the
  Correction); podcrates was asked for the end-to-end chunk by COORD-165 (#388).

Merged, built and run by the main session on 2026-12-03 (Linux x86_64, Rust 1.99.0, over podcrates `v0.88.0`):

- `cargo test -p podssh-relay --features pair --lib reverse::tests`: 1 passed. `cargo test -p podssh-cli --lib
  layered::tests`: 11 passed. `cargo test -p podssh-cli --lib`: 1,523 passed.
- `cargo test -p podssh-cli -p podssh-relay --no-fail-fast`: 3,552 passed, 3 failed (`job_far`'s three, the `rm`
  stand-in of this host). Clippy `-D warnings` of both packages, and of `podssh-relay` with
  `serve,plain-ws,quick,quic`: clean; rustfmt clean.
- The measurement, `python3 scripts/feel-matrix.py target/release/podssh --runs 3 --roads openssh,node --shapes slow`
  (a native release build, the stand-in proxy's slow link in user space), then four more runs of the row `node` with
  `--runs 1`, each with the binary of `HEAD` before this change and with this change, in turn. The idle echo was 103 ms
  in each run, so the bar is 207 ms. The echo beside a download (p50 of the last 20 keys, ms):

  | binary | runs | p50 of each run | median |
  | --- | --- | --- | --- |
  | before (frames of 64 KiB and records of 32 KiB) | 4 | 234.7, 273.3, 261.2, 271.9 | 266 |
  | after (8 KiB at both ends and in the records) | 5 | 288.5, 172.6, 218.1, 174.6, 180.6 | 181 |

  OpenSSH beside the same download: 16,276 ms. After the change, three runs of five meet the bar and the median does;
  before, no run did. The p95 stays near 970 ms in each run, before and after: some keys still wait behind frames of
  64 KiB, which the end-to-end channel writes until podcrates gives its chunk (Decision 2). One host, a stand-in
  shaper: a figure of this host, not the proof. T-1119 stays partial until the end-to-end chunk is taken and the bar
  holds in each run.

# T-1183: The warning of a direct road after the relays can name the relay where a forwarder carried the session

**Source:** the merge of T-1132 on 2026-12-09 (a finding of the review)
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

When `then_direct` is true, a reach of the relay transport with no relay leg is taken as the direct road. It could also be
the split HTTP road (through the relay host) or a forwarder after the relays. The warning of a changed key then says
"Anything between you and the server", which is still true, but the road it names can be wrong.

## Premise

- Read: `crates/podssh-cli/src/ssh/tries.rs:70`: the direct road is inferred from `then_direct: true` and
  `reached.relay.is_none()`.
- Read: `crates/podssh-cli/src/ssh/transport.rs:36-48` (`Reached`): no field says which road carried the stream.

## Approach

1. A `direct` flag on `Reached`, set only by `transport/after.rs::once` (the direct road after the relays); `tries.rs`
   reads it in place of the inference. Each road's constructor sets it false (about 30 files, the feature-gated ones too).
2. A table-driven test of the road's words for each kind of `Reached`.

## Decision

`Reached` gets `direct: bool` and a constructor `Reached::plain(stream)` (all fields off, in `transport/after.rs`
beside the direct road). Sites that carry a relay, a proxy or a layer write `..Reached::plain(..)` or a full literal with
`direct: false`; the direct road after the relays is the only `direct: true`. A `Default` was not possible (the stream
has none). The forwarder and the split HTTP road now leave `direct_road` false, so a changed key's warning says "The
relay, or anything between you and the server": true for the split HTTP road (the relay host carries it) and the
nearest true word for a forwarder. Alternative that lost: a third words variant for forwarders (no road has asked for it).

## Prove

- `cargo test -p podssh-cli --lib tries`: each kind of reach names its own road.

## Done

The field, the constructor and the sites (28 files: every `Reached {` of `crates/podssh-cli`, the feature-gated roads
included; `crates/podssh-ssh` and the relay role build none). `tries.rs` reads `reached.direct` through
`direct_road(asked, reached)`. 2026-12-09, Linux x86_64: `cargo test -p podssh-cli --lib ssh::` passed (the test
`ssh::tries::tests::each_kind_of_reach_names_its_own_road` among them), and so did `--test direct_fallback`,
`--test ssh_result` and `--test ssh_args`; clippy is clean with each road's feature (ts, iroh, warp, devtunnel, tox,
yggdrasil, hyperdht, strelay, gsr). With `tor`, rustc's query depth overflowed on `containers::run` before this
change too (gate (tor) at f638031); the crate's recursion limit on `main` answers it.

# T-1194: A key, certificate or signature file that is a FIFO hangs `keygen` and `agent add` with no line

**Source:** the third outside black-box pass of T-809 (two testers with a debug binary of `main` at `7930635`, README, `docs/` and `podssh man`, no source; this host's loopback, the default relay and OpenTunnel), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`mkfifo ff; podssh keygen -y -f ff`, `podssh keygen -l -f ff` and `podssh agent add ff` printed nothing and never ended
(`timeout 30` killed each, 124), reproduced twice. Each other input that is not a key is a prompt line (a directory:
"Is a directory"). A FIFO with no writer blocks in `open(2)`, before the bounded read of T-966 begins.

## Premise

- Verified 2026-12-09: `crates/podssh-ssh/src/key_text.rs` (`read`): `std::fs::File::open` then a read of at most 1 MiB; the open waits
  for a writer of a FIFO.
- Read: `crates/podssh-ssh/src/tpm/mod.rs` (`is_key_file`, `read_key_file`) opens the same path first, the same way.
- Read: `crates/podssh-cli/src/keygen_sign.rs` (`allowed`): `-Y verify`'s allowed-signers file is read with `std::fs::read`.

## Approach

1. One opener of these files, `key_text::open`: on Unix it opens with `O_NONBLOCK`, refuses a FIFO at once with one line
   ("it is a pipe (FIFO), not a file"), then clears `O_NONBLOCK` so that a device reads as before (`/dev/zero` keeps T-966's
   bound). `read`, `is_key_file` and `read_key_file` use it.
2. `-Y verify`'s allowed-signers file and the other readers of `keygen` go through it too.
3. A test: a FIFO with no writer is refused within 5 s, its line with no "(os error N)".

## Decision

A pipe that a program writes to stays readable: `podssh keygen -y -f <(cat key)` worked before the fix only by chance and
is how a key that lives in a secret store is often read. So the open does not refuse each FIFO: it opens with
`O_NONBLOCK`, reads once, and an end of file there is a pipe with no writer, refused with "it is a pipe (FIFO) that no
program writes to"; "would block" is a writer that has not written yet, and the read then waits as before. Lost: refusing
each FIFO (it broke `<(...)`), and a time limit on the open (a wait with no line until it ends). `tpm::is_key_file`, which
read the head of the file before the reader of the key, answers by the file's metadata for a pipe, so that the pipe's
bytes are not read twice: a key of a TPM comes from a file.

## Prove

`cargo test -p podssh-ssh --lib key_text`; `podssh keygen -y -f FIFO` and `podssh agent add FIFO` end at once with their line.

## Done

2026-12-09, Linux x86_64. `key_text::open` is the one opener of a key, a certificate, a signature, an allowed-signers
file, a `known_hosts` file of `keygen` and the data that `-Y sign` signs; `tpm::is_key_file` does not read a pipe.
`cargo test -p podssh-ssh --lib` (718 passed, with `a_fifo_is_refused_at_once`: a FIFO with no writer refused within
5 s with no "os error", then the same FIFO with a writer read whole), `-p podssh-cli --lib` (1608 passed), and
`--test keygen --test keygen_cert --test keygen_convert --test keygen_known_hosts --test keygen_sign --test keygen_tpm
--test agent_cli --test agent_store` (each passed); fmt and clippy of the gate (`-A clippy::collapsible_if`) clean.
The binary: `keygen -y -f FIFO`, `keygen -l -f FIFO`, `keygen -F x -f FIFO` and `keygen -Y verify -s FIFO` each end at
once with "PATH: it is a pipe (FIFO) that no program writes to" (1); `keygen -y -f <(cat key)`, `keygen -l -f <(cat
key.pub)` and `keygen -l -f <(cat key)` print the key (0). `agent add FIFO` goes through the same reader (`key_file::load`);
with no agent it ends at SSH_AUTH_SOCK first. Not proved: the build image and macOS (the same `O_NONBLOCK` rule of POSIX).


# T-1197: `podssh agent remove FILE` keeps the certificate that `ssh-add FILE` added beside the key

**Source:** the third outside black-box pass of T-809 (two testers with a debug binary of `main` at `7930635`, README, `docs/` and `podssh man`, no source; this host's loopback, the default relay and OpenTunnel), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`ssh-add u1` added the key and `u1-cert.pub`; `podssh agent remove u1` said "Identity removed: u1" (0), and `podssh agent
list` still showed the ED25519-CERT entry. OpenSSH's `ssh-add -d u1` removes both. Seen once; `podssh agent remove
u1-cert.pub` removes the certificate.

## Premise

- Verified at `crates/podssh-cli/src/agent/keys.rs` (`remove`): it sent `REMOVE_IDENTITY` for the plain key's blob only. The
  agent keeps a certificate under the certificate's own blob (`vendor/russh/src/keys/agent/server.rs`, `certified_keypair`), so
  the removal left it. True.

## Approach

1. `remove FILE` removes the key and each certificate of that key, as `ssh-add -d` does, and says each one it removed.
2. A test: a key and its certificate added, `remove FILE`, the list is empty.

## Prove

`cargo test -p podssh-cli --test agent`: the certificate goes with its key.

## Correction

`podssh agent add FILE` sends the key alone and never `FILE-cert.pub`; the tester's `ssh-add u1` was OpenSSH's, which sends
both. The certificate in the agent comes from `ssh-add` or another client, so `remove` must handle it, but `add` itself is
a separate gap (`ssh-add FILE` adds the certificate beside the key) that this entry does not close.

## Done

2026-12-09, Linux x86_64. `podssh agent remove FILE` removes the key, then the certificate `FILE-cert.pub` where it
certifies that key, by the certificate's own blob (the agent keeps a certificate under it), and says "Identity removed"
for each; a certificate that is absent or that the agent lacks says nothing, one of another key or one that cannot be
read is a line and no failure (`crates/podssh-cli/src/agent/cert_beside.rs`, read with `key_text::open`, T-1194).
`cargo test -p podssh-cli --lib` (1655 passed) and `--test agent_cert_remove` (5 passed), `--test agent_cli`,
`agent_store`, `agent_sk`; clippy and fmt of the gate clean. Against OpenSSH's own `ssh-agent`: for an Ed25519, an RSA
and an ECDSA key, each with a certificate of a CA, `ssh-add -l` listed the key and the certificate after `podssh agent
add FILE`, and "The agent has no identities." after `podssh agent remove FILE`. Merged with T-1200.

# T-1200: `podssh agent add FILE` adds the key alone, not the certificate `FILE-cert.pub` beside it

**Source:** the draft of T-1197 (its `## Correction`), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

OpenSSH's `ssh-add FILE` adds the key and, where `FILE-cert.pub` is a certificate of that key, the certificate too, so
that a server that trusts the CA takes the session. `podssh agent add FILE` adds the key alone; a login that needs the
certificate then fails with the key that the agent holds, and `podssh agent list` shows no certificate.

## Premise

- `crates/podssh-cli/src/agent/keys.rs` (`add`) sends the key's ADD_IDENTITY through russh's `add_identity`, and reads no
  `FILE-cert.pub`: fact, by reading. The client's `add_identity` (`vendor/russh/src/keys/agent/client.rs`) encodes
  `key.key_data()` only and has no certificate form, so a certified key goes as a raw frame
  (`cert_beside::add`, on `connect(..).into_inner()` as `add_tpm` does). The server (`certified_keypair` in
  `vendor/russh/src/keys/agent/server.rs`) takes the type `*-cert-v01@openssh.com`, the blob, then the private fields
  that the public part does not repeat (Ed25519: pk and sk; RSA: d, iqmp, p, q; ECDSA: the scalar), and keeps the key
  under the certificate's blob. UNVERIFIED: build and the test; OpenSSH's own `ssh-agent` taking the frame.

## Approach

1. `add FILE` reads `FILE-cert.pub` where it is (with the reader of T-1197's `cert_remove`, bounded), checks that it
   certifies the file's key, and adds it as a certified key, as `ssh-add` does; it says "Certificate added: PATH".
2. A certificate that is absent is no error; one of another key, or one that cannot be read, is a line and no failure.
3. A test: `add FILE` with a certificate beside it, then `list` shows the key and the certificate.

DRAFT (UNVERIFIED): `cert_remove.rs` is renamed `cert_beside.rs` (it serves `add` and `remove`); `beside` takes the
word of what is left ("not removed", "not added"). A security key's certificate is left with a line (its frame was not
checked). The certificate takes the key's lifetime. Tests: `add_takes_the_certificate_beside_the_key_and_remove_takes_both`
and `add_leaves_a_certificate_of_another_key_with_one_line` in `crates/podssh-cli/tests/agent_cert_remove.rs`.

## Prove

`cargo test -p podssh-cli --test agent_cert_remove` (with a case of `add`): `add FILE` adds both, `remove FILE` removes both.

## Done

2026-12-09, Linux x86_64. `podssh agent add FILE` adds the certificate `FILE-cert.pub` where it certifies the file's key:
a raw ADD_IDENTITY (or ADD_ID_CONSTRAINED with `--lifetime`) of the certificate's type, its blob and the private fields
that its public part does not repeat, as OpenSSH sends it, in a buffer wiped on drop; it says "Certificate added: PATH
(KEY ID)". A certificate that is absent says nothing; one of another key, one that cannot be read, or one of a security
key is a line and no failure, as the key is already added (`crates/podssh-cli/src/agent/cert_beside.rs`, `add`).
`cargo test -p podssh-cli --test agent_cert_remove` (5 passed: `add` takes both and `remove` takes both; a certificate
of another key is left with a line) and the unit test of the frame. Against OpenSSH's own `ssh-agent`, for Ed25519, RSA
and ECDSA: `ssh-add -l` listed `(ED25519-CERT)`, `(RSA-CERT)` and `(ECDSA-CERT)` after `podssh agent add FILE`. Not
proved: a certificate of a security key (left with a line), and podssh's own agent with an RSA or ECDSA certificate.


# T-1209: `podssh agent lock` with an empty password says "Agent locked." and locks nothing

**Source:** the fifth outside black-box pass of T-809 (a tester with a debug binary of `main` at `f065795`, the documents alone), 2026-12-09; reproduced by the second lead
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`SSH_ASKPASS` that answers nothing, then `podssh agent lock`: "Agent locked.", exit 0; `podssh agent list` and `ssh-add -l`
still list the keys. OpenSSH's `ssh-add -x` with an empty password: "Failed to lock agent: agent refused operation", exit 1.
A user who reads "Agent locked." believes the keys are out of use.

## Premise

- Read: podssh's agent server (`vendor/russh/src/keys/agent/server.rs`, `lock`) stores the password, and the agent is
  locked while one is stored; an empty password is stored as nothing, and the server answers SUCCESS.
- Read: the client (`crates/podssh-cli/src/agent/keys.rs`, `lock`) sends what was typed and says "Agent locked." on SUCCESS.

## Approach

1. The client refuses an empty password before it asks the agent, with one line and exit 65, as a mismatch is.
2. podssh's agent server answers FAILURE to an empty password (a twentieth russh patch), for each client, `ssh-add -x`
   among them.
3. A test of each side.

## Prove

`cargo test -p podssh-cli --test agent_cli`; `podssh agent lock` with an empty password against podssh's agent and
OpenSSH's.

## Done

2026-12-09, Linux x86_64. `podssh agent lock` refuses an empty password before it asks the agent: "podssh agent: an empty
password locks nothing; the agent is not locked", exit 65 (`crates/podssh-cli/src/agent/keys.rs`). podssh's agent server
answers FAILURE to a LOCK with an empty password (0020-agent-empty-lock.patch, gone since russh 0.67.1 (T-1318), the twentieth
patch). `cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib keys::agent::server`
(7 passed, with `an_empty_lock_password_is_refused`), `cargo test -p podssh-cli --test agent_cli` (13 passed, the empty
password among them); clippy and fmt of the gate clean. The binary, against podssh's agent and against OpenSSH's
`ssh-agent`: `podssh agent lock` with an empty password exits 65 and `ssh-add -x` with one says "Failed to lock agent:
agent refused operation" from each agent alike; each agent stays open (`ssh-add -l` exits 0).

# T-1210: `podssh keygen -H -f FIFO` and `keygen -R HOST -f FIFO` hang

**Source:** the fifth outside black-box pass of T-809, 2026-12-09; reproduced by the second lead
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`mkfifo ff; timeout 5 podssh keygen -H -f ff` and `keygen -R x -f ff`: killed at 5 s (124). Each other mode refuses the
same FIFO at once since T-1194. The rewrite of a `known_hosts` file reads it by a path that T-1194 did not take.

## Premise

- UNVERIFIED: `-H` and `-R` read the file through `podssh_ssh::known_hosts` (a reader of its own), not
  `key_text::open`.

## Approach

1. The reader of a `known_hosts` file that `-H` and `-R` rewrite opens it with `key_text::open`.
2. A table test of each mode of `keygen` that reads a file, against a FIFO with no writer.

## Prove

`cargo test -p podssh-cli --test keygen_known_hosts`: `-H` and `-R` on a FIFO end at once.

## Done

2026-12-09, Linux x86_64. `known_hosts::edit::rewrite` (`crates/podssh-ssh/src/known_hosts/edit.rs`), which `-R` and `-H`
use, checks by the file's metadata, before its open, that the path names a regular file: a pipe with no writer is refused
at once, "PATH is unchanged: it is not a regular file", exit 1, as a directory was. The check after the open stays.
`cargo test -p podssh-cli --test keygen_known_hosts` (6 passed, with `remove_and_hash_refuse_a_pipe_at_once`, which kills
the run at 10 s if it waits), `-p podssh-ssh --lib known_hosts` (10 passed).

# T-1211: `podssh agent add` and `keygen -s` take a private key that others can read, with no word

**Source:** the fifth outside black-box pass of T-809 (a tester with a debug binary of `main` at `f065795`, the documents alone), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`chmod 644 k; podssh agent add k`: "Identity added", exit 0, and nothing else. OpenSSH's `ssh-add k`: "WARNING: UNPROTECTED
PRIVATE KEY FILE! ... This private key will be ignored.", exit 1. `chmod 640 ca; podssh keygen -s ca -I x u.pub` signs
with no word. `podssh ssh -i` and (since T-1199) `keygen -y` warn and go on; `agent add` and `keygen -s` say nothing, and
the manual says neither.

## Premise

- UNVERIFIED: `podssh ssh -i` warns through `keys_words.rs` (`warn_if_readable_by_others`), and `keygen -y` through
  `keygen_mode.rs` (T-1199); `agent add` and `keygen -s` call neither.

## Approach

1. One rule for each reader of a private key file that the user names: warn and go on, as `ssh -i` does (podssh's call,
   written in the manual), or refuse as `ssh-add` does. Write the choice in `## Decision`; the default that `ssh -i`
   set holds unless a ruling says otherwise.
2. `agent add`, `keygen -s`, `-Y sign`, `-p` and `-c` take the same rule, with one table test of each mode against a
   key of mode 0644.
3. The manual says the rule once, where it names key files.

## Decision

Warn and go on, for each reader: `agent add`, `keygen -y`, `-s`, `-Y sign`, `-p` and `-c` say the line that `podssh ssh -i`
says and use the key. `ssh -i` set this rule (its note in the manual: on some hosts `chmod` changes nothing), and one rule
for each reader is the point of the entry. The alternative that lost, `ssh-add`'s refusal (exit 1, the key ignored): on a
host whose file system keeps no mode (a mount of another system, a sandbox that maps each file to 0644), the user could
not fix the mode, so the agent and the signatures of `keygen` would refuse each key there, where `ssh -i` takes it; a
refusal would also make `agent add` disagree with `ssh -i` on the same file. The line names the file and its mode, so the
user who can `chmod` learns that they should. `-p` and `-c` end the fault too: the file that takes the key's place is
private (0600).

## Prove

`cargo test -p podssh-cli --test agent_cli --test keygen`: each reader of a key that others can read says so.

## Correction

`warn_if_readable_by_others` is in `crates/podssh-ssh/src/keys_words.rs`, not in podssh-cli; the line of `keygen -y` was
a second copy in `crates/podssh-cli/src/keygen_mode.rs`. The one line is now `podssh_ssh::key_text::readable_by_others`
(`crates/podssh-ssh/src/key_text.rs`), which `ssh -i` (through keys_words.rs), `agent add` and `keygen`
(keygen_mode.rs, now its writer for each mode) share; the line of `keygen -y` gains "; using it anyway", as `ssh -i`
said it.

## Done

2026-12-09, Linux x86_64. One warning, `podssh_ssh::key_text::readable_by_others`, used by `podssh ssh -i`, `keygen -y`,
`-s` (a CA from its file), `-Y sign` (a key from its file; for `-f KEY-cert.pub` it names KEY), `-p`, `-c` and `agent add`:
"warning: the key file PATH can be read by others (mode NNNN); using it anyway", and the key is used (the Decision). `cargo test -p podssh-cli --lib` (1661 passed), `--test agent_cli` (10), `agent_store` (5), `agent_cert_remove` (5), `keygen` (15), `keygen_cert` (6), `keygen_known_hosts` (6), `keygen_sign` (8), `keygen_convert` (4); `-p podssh-ssh --lib` (722); clippy and fmt of the gate clean.
The table test `each_reader_of_a_key_that_others_can_read_says_so_and_goes_on` runs each mode at 0644 and at 0600. The
binary: `agent add` of a key of mode 0644 warns once and adds it.

# T-1212: `podssh keygen -l`, `-y` and `-e` refuse a certificate file

**Source:** the fifth outside black-box pass of T-809, 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh keygen -l -f c1-cert.pub`: "not a key that podssh reads: Could not read key", exit 1. `ssh-keygen -l -f
c1-cert.pub` prints the fingerprint with `(ED25519-CERT)`. `-y` and `-e` refuse it the same way. The manual says `-l` reads
"its private file or its .pub" and does not except a certificate; the line does not point to `-L`.

## Premise

- UNVERIFIED: `keygen -l`, `-y` and `-e` read the file with the key reader alone, which takes no certificate.

## Approach

1. `-l` of a certificate prints its key's fingerprint with the type `TYPE-CERT`, as `ssh-keygen -l` does.
2. `-y` and `-e` of a certificate: what `ssh-keygen` does, or one line that names `-L`.
3. A table test against `ssh-keygen`'s output.

## Decision

Each mode does what OpenSSH 9.6's `ssh-keygen` does, measured on 2026-12-09: `-l -f X-cert.pub` prints the certified
key's fingerprint, the comment of the certificate's line ("no comment" for none) and `(ED25519-CERT)`; `-e` writes the
certificate's blob in RFC 4716 with the comment "256-bit ED25519-CERT, converted by USER@HOST from OpenSSH", and with
`-m PKCS8` or `PEM` the certified key (an RSA or ECDSA key; an Ed25519 key has no such form there either). `-y` of a
certificate fails in `ssh-keygen` too ("Load key ...: error in libcrypto"); podssh's line names `-L`, which prints a
certificate. The alternative that lost, a line naming `-L` for `-e` as well: `ssh-keygen -e` exports a certificate, and
the armour was already podssh's.

## Prove

`cargo test -p podssh-cli --test keygen_cert`: `-l` of a certificate equals `ssh-keygen -l`.

## Done

2026-12-09, Linux x86_64. `keygen -l` of a certificate prints its key's fingerprint with `TYPE-CERT`, and `-e` writes the
certificate in RFC 4716, as `ssh-keygen` does; `-y` of one says that `-y` reads a private key and `-L` prints a certificate.
`cargo test -p podssh-cli --lib` (1661 passed), `--test agent_cli` (10), `agent_store` (5), `agent_cert_remove` (5), `keygen` (15), `keygen_cert` (6), `keygen_known_hosts` (6), `keygen_sign` (8), `keygen_convert` (4); `-p podssh-ssh --lib` (722); clippy and fmt of the gate clean. The binary against OpenSSH 9.6p1: `keygen -l -f u-cert.pub` gives the same line as `ssh-keygen -l`.

2026-12-09, a fix: the test compared OpenSSH's `ssh-keygen -l` on Windows, which ends its line with CR LF, byte for byte
(`windows` of run 48330194286 at `5ba2419`); the test takes OpenSSH's lines without the CR now. Linux: 6 passed.


# T-1213: The smaller lines and documents of `agent` and `keygen` from the fifth outside pass

**Source:** the fifth outside black-box pass of T-809, 2026-12-09
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The tester's items 6 to 19, each a line or a document:

1. `agent add -t 4294967296`: "a number of seconds, 1 or more" for a number too large; the line gives no upper bound.
2. A failure to start `podssh agent` ends with the hint of a client that finds no agent ("with no agent, podssh ssh
   takes key files with -i ..."), which does not fit a server that did not start.
3. `podssh agent --socket PATH` that fails to start exits 69 or 64 by the kind of PATH, and EXIT STATUS names neither for
   it; a path too long says "path must be shorter than SUN_LEN".
4. `agent add-password ''`: "podssh agent: : "": no host"; `me@host:99999` repeats its argument twice.
5. `agent add-passphrase notkey` says "the passphrase does not open notkey" of a file that is no key;
   `add-passphrase .` says "no such key file" of a directory.
6. `keygen -s ... -n ''` prints "for  valid forever" (two spaces) and takes an empty list of principals.
7. `keygen -L -f PRIVATE` prints seven lines of base64 errors; `-L -f KEY.pub` gives one line.
8. `keygen -R ''` says "Host  not found"; `keygen -F ''` exits 1 with nothing; an empty host is a usage error (64).
9. `keygen -Y sign` of a file named `.`: "podssh keygen: Is a directory", with no name.
10. `keygen -m PEM` of a new Ed25519 key reads as an error, where it is a notice.
11. `agent list` gives a key and its certificate in either order; OpenSSH keeps the order of their addition.
12. The manual: `-y` and `-l` with no `-f` exit 64, and the default `~/.ssh/id_TYPE` of `-f` is for a new key alone.
13. The manual: `agent add` does not use a passphrase that `add-passphrase` keeps (that one is for `podssh ssh`).
14. The manual: a signature of `-Y sign -f KEY-cert.pub` verifies with podssh against a `cert-authority` line, and
    OpenSSH 9.6's `ssh-keygen -Y verify` refuses it.

## Premise

- UNVERIFIED: each item as the tester saw it, with a debug binary of `main` at `f065795`.

## Approach

Each item: the true line (what happened), or the manual's sentence; a table test where items share a rule.

## Decision

- Item 3: each failure to make the agent's socket exits 73 (EX_CANTCREAT), whatever the kind of the path, as
  `session start` and `serve` exit for a `--socket` that cannot take a socket; EXIT STATUS names it. The alternatives
  that lost: 69 (it reads as an agent that did not answer, which is the clients' code) and 64 (a path that exists but
  cannot be bound is no usage error). A path past `sun_path` is said before the bind, with its length and the most.
- Item 2: the hint of a client with no agent is gone from the server's failure; the line of the bind ends "no agent
  serves", which is what happened.
- Item 6: an empty principal (`-n ''`, `a,,b`) is refused, "Empty principal name" as OpenSSH 9.6 says it, as a usage
  error (64; OpenSSH exits 255): `-n ''` asks for a list and would give none, which OpenSSH reads as any principal.
- Item 7: `ssh-keygen -L` of a private key prints a line for each of its lines too; podssh says it once, with the file
  that `-L` reads.
- Item 10: "podssh keygen: note: an ED25519 key has no PEM form, so it is saved in OpenSSH's format", exit 0.
- Item 11: the order is that of russh's agent server, so the fix is a patch of `vendor/russh`, 0021: the keys in a list
  in their order of addition, a key added again in its place, as OpenSSH's agent keeps them.

## Prove

`cargo test -p podssh-cli --lib man` and the tests of `agent_cli` and `keygen`.

## Correction

Item 14 did not reproduce on 2026-12-09: OpenSSH 9.6p1's `ssh-keygen -Y verify` (Ubuntu 24.04) took each signature
that a debug binary of `main` made with `-Y sign -f KEY-cert.pub` against a `cert-authority` line (Ed25519, ECDSA and RSA
keys; an Ed25519 and an RSA CA), and refused, with podssh's own words, a certificate with no principal and one of
another principal. The manual says that OpenSSH takes such a signature; a case that differs needs the tester's files.

## Done

2026-12-09, Linux x86_64. Each of the fourteen items as its Decision and Correction say; item 14 did not reproduce
(OpenSSH 9.6 takes such a signature), and the manual says so. Item 11: podssh's agent keeps its keys in the order of their
addition (`vendor/patches/russh/0021-agent-key-order.patch`, the twenty-first). `cargo test -p podssh-cli --lib` (1661 passed), `--test agent_cli` (10), `agent_store` (5), `agent_cert_remove` (5), `keygen` (15), `keygen_cert` (6), `keygen_known_hosts` (6), `keygen_sign` (8), `keygen_convert` (4); `-p podssh-ssh --lib` (722); clippy and fmt of the gate clean. The russh tests of
`keys::agent::server` (8 passed, with `keys_keep_the_order_of_their_addition`). The binary: `agent list` gives a key added
first, first; `podssh agent --socket` of a path of 146 bytes says "a socket's path holds at most 107 bytes here, and this
one has 146", exit 73.

# T-1214: An answer through SSH_ASKPASS that is neither yes nor no asks the question of a host key for ever

**Source:** the fifth outside black-box pass of T-809 (a tester with a debug binary of `main` at `f065795`, the documents alone), 2026-12-09; reproduced by the second lead (10377 calls of the askpass in 15 s)
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

An unknown host key, `SSH_ASKPASS` that answers `maybe` (or `password`), `SSH_ASKPASS_REQUIRE=force`: `podssh ssh` asked again
some 700 times a second and never ended (`timeout` killed it; user time near the whole run). Its line said the handshake waits
"on the terminal" and that "with no answer within 60 s, the key is refused"; neither held.

## Premise

- Read: `crates/podssh-ssh/src/hostkey.rs` (`ask`) loops until yes, no, an empty answer or the fingerprint; a program
  answers at once, so the loop spins. The limit of 60 s is of each prompt, and each prompt ends at once.

## Approach

1. At most three answers that are none of yes, no and the fingerprint, then the key is refused with one line.
2. The handshake's line says that it waits for the answer, not that it waits on the terminal.
3. A test with a counting askpass: `maybe` asks three times and refuses, `no` asks once.

## Prove

`cargo test -p podssh-cli --test hostkey_answers`.

## Done

2026-12-09, Linux x86_64. `hostkey::ask` refuses the key after three answers that are none of yes, no and the
fingerprint: "host key verification failed: 3 answers were none of yes, no and the fingerprint", exit 255. The handshake's
line drops "on the terminal". `cargo test -p podssh-cli --test hostkey_answers` (a counting askpass against the SSH
harness: `maybe` asks 3 times, `no` once, each run ends at 255 within its 30 s bound), `-p podssh-ssh --lib` (721
passed); clippy and fmt of the gate clean. Live, `test.rebex.net` with an askpass that answers `maybe`: 3 calls, exit
255, in 4.7 s, where it ran for ever.

# T-1236: `podssh ssh` passes over a `@cert-authority HOST` line on a port other than 22, which OpenSSH honours

**Source:** the eighth outside black-box pass of T-809 (two testers with a debug binary of `main` at `0365748`, the documents alone; OpenSSH 9.6's `ssh` and `sshd`, `podssh relay serve`, `node` and `serve` on the loopback), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

With `@cert-authority 127.0.0.1 CA` alone in `UserKnownHostsFile` and a server on port 2204 whose host certificate the CA
signed for the principal `127.0.0.1`, OpenSSH 9.6's `ssh -p 2204 ... -o StrictHostKeyChecking=yes` logs in (0), and
`podssh ssh --direct -p 2204` refuses: "no ED25519 host key is known for '[127.0.0.1]:2204' and StrictHostKeyChecking is
yes" (255). podssh takes the certificate with `@cert-authority [127.0.0.1]:2204 CA` or `@cert-authority * CA`. The
refusal does not say that a CA line was read and why it did not apply. The manual: "A host that a @cert-authority line
names is asked for a host certificate".

## Premise

Reproduced by the lead the same day with OpenSSH 9.6p1's `ssh` and `sshd` on the loopback (a random port): OpenSSH 0,
podssh 255. The match of a CA line against the host is in `crates/podssh-ssh/src/known_hosts/`.

## Approach

1. Read how OpenSSH matches a `@cert-authority` line for a host on a port other than 22 (its `sshconnect.c` and
   `hostfile.c`, at the release that the interop tests pin), and match it: the bare name as OpenSSH takes it, and the
   principal checked against the bare name as now.
2. Where a CA line names the host but the certificate fails (a principal, a date, a type), the refusal says so.
3. An interop test against OpenSSH's `sshd` with a host certificate on a port other than 22, for the bare name, the
   `[host]:port` form and `*`, beside OpenSSH's `ssh` with the same file.

## Decision

1. OpenSSH's rule, as its `sshconnect.c` has it (`check_host_key`): when the name with the port, `[host]:port`, gives
   no key of the type offered (`HOST_NEW`), no `HostKeyAlias` is set and the port is not 22, it checks again "without
   port identifier", under the bare host, read only and quiet; a key or a CA found there is taken ("found matching key
   w/out port"), and nothing is recorded. That holds for a plain key as for a certificate, so podssh does both: one
   rule, `known_hosts::without_port`. Lost: the certificate alone, which would leave a plain key of the bare host
   refused on another port where OpenSSH takes it (the same rule, half kept).
2. The cause had two parts. `hostcert::trusted_for` looked for a CA line under `[127.0.0.1]:2204` alone, so podssh did
   not ask the server for a certificate at all; the server gave its plain key, and the refusal was "no ED25519 host key
   is known". And `hostcert::check` read the entries of `[host]:port` alone. Both now read the bare host's lines when
   the port's name has none that serve (`entries_of`).
3. The safe side where the two reads differ from OpenSSH: a key revoked under the bare host is refused (OpenSSH's
   quiet second read fails and the key stays new for the port's name, which `accept-new` would record); a key that the
   bare host records otherwise is not "changed" (the key stays new for `[host]:port`, as in OpenSSH's quiet read). A
   name that the port's lines record otherwise is changed, as before. A certificate of a named CA that fails a check is
   refused with the check, as for a name with no port (OpenSSH falls back to its plain key; T-027 chose the refusal).
4. `HostKeyAlias` gives a name with no port, so there is no second read, as in OpenSSH; an alias written as
   `[host]:port` is read as a port's name. Lost: a flag of the policy that says whether an alias gave the name, a
   field more in each of the six places that build a `Policy`, for an alias that nobody writes.
5. The order of host-key algorithms (`run_config.rs`) still reads the port's name alone: OpenSSH's
   `order_hostkeyalgs` reads the name with the port too.
6. Approach item 2 holds already: a CA line that names the host and a certificate that fails says the check that
   failed (`hostcert::check`'s refusals, T-027).

## Prove

`cargo test -p podssh-cli` (the interop test with `sshd`); the lead's reproduction gives 0 for both clients.

## Correction

The match is not in the directory `crates/podssh-ssh/src/known_hosts/` (its `edit.rs` and `lock.rs` edit and lock
the file): the lookup is `crates/podssh-ssh/src/known_hosts.rs`, the check of a certificate
`crates/podssh-ssh/src/hostcert.rs`, the policy `crates/podssh-ssh/src/hostkey.rs`, and the ask of a certificate
`crates/podssh-ssh/src/run_config.rs` (through `hostcert::trusted_for`).

## Done

Merged 2026-12-09, Linux x86_64. `known_hosts::without_port` (OpenSSH's second look "without port identifier"), used by
`hostcert::trusted_for` and `check` and by `Policy::without_port` (`hostkey.rs`): off port 22, a line for the bare host
holds where `[HOST]:PORT` knows no key and names no CA; a key that the port's name records otherwise is still a changed
key, and one revoked for the bare host is refused. The manual (`notes_ssh.rs`) and `docs/cli.md` say the rule. At the
merge the new table test's closures borrowed a local past its life (made `move`). Measured: `cargo test -p podssh-ssh
--lib` 727 passed, `--test known_hosts` 19 (with `a_line_for_the_host_with_no_port_holds_on_another_port`, nine rows);
clippy clean. Live, the lead's reproduction: OpenSSH 9.6p1's `sshd` with a host certificate on a random port,
`@cert-authority 127.0.0.1 CA` alone, `StrictHostKeyChecking=yes`: `podssh ssh --direct` logs in (0), as OpenSSH's `ssh`
does. The interop checks `hostkeys.unported_ca_bare`, `_ca_any` and `_key_bare` (`scripts/interop-hostkeys.sh`, in the
baseline) run in the build image with T-251's checks.

# T-1237: `podssh ssh` after wrong passphrases and passwords says "Permission denied ()" and "no key was offered"; `NumberOfPasswordPrompts=0` still asks

**Source:** the eighth outside black-box pass of T-809 (two testers with a debug binary of `main` at `0365748`, the documents alone; OpenSSH 9.6's `ssh` and `sshd`, `podssh relay serve`, `node` and `serve` on the loopback), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

With a key whose passphrase `SSH_ASKPASS` answers wrongly (`-i pk -o IdentitiesOnly=yes`), podssh says "Bad passphrase
for pk." three times, then asks for the password three times (each refused, and `sshd` logs "Too many authentication
failures"), then ends with "podssh: root@127.0.0.1: Permission denied ()." and "no key was offered: no agent answered and
none of these could be used: pk" (255). The list of methods is empty; the password tries are not said; "no key was
offered" is not the cause. OpenSSH says "Permission denied, please try again." after each wrong password and ends with
the server's methods. `-o NumberOfPasswordPrompts=0` asks once; OpenSSH asks none.

## Premise

Seen by the tester with OpenSSH 9.6's `sshd` on the loopback; the line of the end of authentication and the count of
password prompts are in `crates/podssh-ssh/src/auth.rs` and its callers.

## Approach

1. A wrong password says OpenSSH's "Permission denied, please try again." on stderr, as each refused answer.
2. The final line names the methods that the server last listed, also when the server ends the connection after too many
   failures (its disconnect text, T-1234's item 1), and the note on keys names what happened to them (a key whose
   passphrase was refused is not "not offered").
3. `NumberOfPasswordPrompts=0` asks no password, as OpenSSH; a table test of 0, 1 and 2.

## Decision

1. The cause of "Permission denied ()": russh answers a request whose connection the server closed as a failure with
   an empty list (`wait_recv_reply` of `vendor/russh/src/client/mod.rs`), and OpenSSH's `sshd` sends its disconnect
   "Too many authentication failures" before the failure. The refusal now names the last list that was not empty
   (`listed` in `auth::authenticate`), and `run.rs` adds the server's disconnect to the refusal as T-1234 added it to a
   broken exchange: "the server ended the connection: Too many authentication failures (...)". Lost: a refusal turned
   into a broken exchange (69 in `cp`), which would hide that the server refused each method.
2. "Permission denied, please try again." is said before each question after a refused typed password, as OpenSSH's
   `userauth_passwd` does (`attempt != 1`): three wrong passwords give two such lines and then the last line, as
   OpenSSH gives. At ERROR, as OpenSSH's `error()`, so `-q` hides it. The last lines add "password was refused: the
   server took none of the N passwords typed".
3. A key whose passphrases were each wrong is a line of its own, "skipped encrypted key(s) FILE: none of the 3
   passphrases given opens it" (or "no passphrase was given"); the line "no key was offered" lists only the key files
   that have no line of their own, and with none left says "no agent answered, and each key file was skipped as the
   next lines say", with no `-i FILE`, which would not help.
4. `NumberOfPasswordPrompts=0` asks no question, as OpenSSH: no passphrase (OpenSSH's `load_identity_file` tries the
   empty one alone), no password, no keyboard-interactive answer; each says why in the last lines. One call of
   password and of keyboard-interactive still goes, for a password that asks nobody (podssh agent's, T-228, and the
   one this run took, T-137). Lost: 0 as "no password method at all", which would drop the agent's password, which
   OpenSSH does not have and the user set up on purpose. One rule, `auth::turn`, with the table test of 0, 1, 2 and 3.
5. The interop checks go in a part of their own, `scripts/interop-auth.sh` (`scripts/interop.sh` is at its 500
   lines), with an `sshd` of `MaxAuthTries 2` on port 2215 for the disconnect. No `cargo test` can log in with a
   password: the native harness (`crates/podssh-cli/tests/live_harness/sshd.rs`) runs `sshd` as the user, with no
   password to check.

## Prove

`cargo test -p podssh-cli` (a test against `sshd` with a wrong passphrase and wrong passwords: the lines and 255), and
by hand beside OpenSSH's `ssh`.

## Correction

Approach item 1 says "as each refused answer"; OpenSSH says the line before the next question, not after the last
answer (Decision item 2). The passphrase's count is in `crates/podssh-ssh/src/keys.rs` too, beside `auth.rs`.

## Done

Merged 2026-12-09, Linux x86_64. `crates/podssh-ssh/src/auth.rs` (`Tally`, `turn`: one rule for the count of questions;
the last non-empty list of methods), `keys.rs` (a refused passphrase named with its count), `run.rs` (the disconnect's
text after a refusal), the help of `NumberOfPasswordPrompts`, `docs/cli.md`; `scripts/interop-auth.sh` with four checks
in the baseline. Measured: `cargo test -p podssh-ssh --lib` 727 passed (`password_prompts_bound_the_questions_and_zero_asks_none`
among them), `cargo test -p podssh-cli --lib` 1691; clippy clean. Live against OpenSSH 9.6p1's `sshd` (passwords on),
beside OpenSSH's `ssh` with the same `SSH_ASKPASS` that answers wrongly: podssh says `Bad passphrase for pk.` three
times, `Permission denied, please try again.` twice, then `root@127.0.0.1: Permission denied (publickey,password).` with
the notes `password was refused: the server took none of the 3 passwords typed` and `skipped encrypted key(s) pk: none of
the 3 passphrases given opens it` (255); OpenSSH says the same two try-again lines and the same last line (255). With
`-o NumberOfPasswordPrompts=0`, askpass is asked nothing, and the note says `password authentication was skipped:
NumberOfPasswordPrompts is 0, which asks no question` (255). `INTEROP_ONLY=auth` runs in the build image with T-251's
checks.

# T-1238: The smaller lines of the eighth outside pass

**Source:** the eighth outside black-box pass of T-809 (two testers with a debug binary of `main` at `0365748`, the documents alone; OpenSSH 9.6's `ssh` and `sshd`, `podssh relay serve`, `node` and `serve` on the loopback), 2026-12-09
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. `ssh -o UpdateHostKeys=x`, `IPQoS=nonsense`, `RekeyLimit=bad` and `TCPKeepAlive=maybe` each say "... value (-o) is not
   applied" and exit 0: a bad value is never called bad (64, as other bad values).
2. `ssh -o ConnectTimeout=0` and `-1` say "not a number of seconds"; OpenSSH takes 0. The words are false for 0.
3. `ssh -p 2201 @127.0.0.1` says `"@127.0.0.1": @127.0.0.1: no group of that name in the settings file, which has none`
   (64): an empty user is no group; `-l ''` runs with an empty user ("@127.0.0.1: Permission denied").
4. `ssh -J root@127.0.0.1:1` (a dead jump host) says "could not connect to 127.0.0.1:1: Connection refused" and not that
   it is the jump host.
5. A server that answers "HTTP/1.1 400" and closes gives only "Connection reset by peer"; one that stays open is named by
   its first line.
6. The system's words with no cause of podssh's own: `net take FILE` with no `.sig` ("...junk.sig: No such file or
   directory"), `net renew --owner-key /nonexist`, `relay spec --document /nonexist` and a directory ("Is a directory"),
   `relay serve --cert DIR`.
7. `net renew --owner-key` of a private key with mode 0644 is taken with no word; `ssh -i` says "can be read by others
   (mode 0644); using it anyway".
8. `relay serve`'s stdout has no line for the end of a reverse session (the forward one has `end close 1000 ...`), and
   its reverse lines name `pair=p-<32 hex>` where the manual says `pair=NAME`.
9. `relay spec` against a live `relay serve` prints 7 notes "... move the line in the facts file", which point at a file
   that a user does not have; the manual says it "prints ok with the document's lines, its digest and the version".

## Premise

Each item as the testers saw it at `0365748` (their commands are in their report, kept in T-809's notes); each is read
at its code by the work.

## Approach

Each item: the true line or behaviour, or the manual's sentence, with a table test where items share a rule (items 1
and 2 with the table of `-o` values; item 6 with the reader of T-1235 where it is the same read).

## Decision

1. Item 1: the four noted keywords (`UpdateHostKeys`, `IPQoS`, `RekeyLimit`, `TCPKeepAlive`) are checked by OpenSSH's
   own values (`noted_value_bad` in `options_values.rs`), at the one place that keeps a noted keyword, so a bad value is
   `-o NAME=VALUE: expected ...` (64) wherever it is read. Lost: a check of every noted keyword (the others, `Tunnel`
   and the rest, have values podssh cannot judge as OpenSSH does without a copy of its tables, and the entry names
   four).
2. Item 2: the premise is half right. `-1` is bad in OpenSSH too ("not a number of seconds" is true of it). `0` is a
   number, and the words were false; but 0 would end each wait of podssh's handshake at once, and `--ConnectTimeout 0`
   already says "0 would end each wait at once; give 1 second or more". `-o ConnectTimeout=0` says the same. Lost: taking
   0 as "no limit" as OpenSSH does (its 0 is the system's own limit; podssh always bounds the handshake, so a
   very large bound would be a second, invented rule).
3. Item 3: `@127.0.0.1` is a group word, and `127.0.0.1` is a legal group name, so the word stays a group where the
   settings file has one. Where none does, `hosts::one` (a command that logs in to one host) says that no user is named
   before the `@` and no group of that name exists, and what to give. Lost: reading `@HOST` as an empty user always
   (it would hide a group of that name; OpenSSH has no groups).
4. Item 4: `unknown_name::said`, the one place that edits the lines of a failed first dial, says "could not connect to
   the jump host HOST:PORT: ..." when `-J` is set. Lost: a change in the relay's own line (its words come from the
   relay role, which podcrates owns).
5. Item 5: `Record::other_line` (a first line of another service, with no SSH version line); `run.rs` names it when the
   handshake ends with it, as a server that stays open is named: "no SSH version line came; the server sent
   \"HTTP/1.1 400 ...\" and closed the connection". Where nothing came, the T-821 line stays.
6. Item 6: the reads of `net take FILE`, `relay spec --document` and `relay serve --cert` are T-1235's bounded reader
   (their "Is a directory" and "No such file" words come from that read); not edited here. Done here, apart from the
   read: the missing `FILE.sig` of a document (`sign::of_bytes`) says what a signed document is and how to make the
   signature; `--owner-key` of a missing file or a directory says so in podssh's words (`sign::key_file_line`).
7. Item 7: `sign::named` (the one reader of an owner's key file that the user names: `net init`, `renew`, `invite`,
   `mint-token`, `edit` and the rest) now says the line of `podssh_ssh::key_text::readable_by_others`, the function
   behind `ssh -i`, on stderr as `podssh net: warning: the key file ... can be read by others (mode 0644); using it
   anyway`, and goes on. No second check.
8. Item 8: the manual's sentence, not code: the relay role is podcrates'. `pair=NAME` is `p-` and 32 hex digits for a
   reverse pair, and a reverse session's end has no line (`reverse node gone` ends the node's link). The end line of a
   reverse session is a gap in the role for COORD-169 to carry.
9. Item 9: the words are the fault, not the check: the 7 notes hold, and the instruction names a file that a user does
   not have. `Moved`'s Display now says "found at line N of its section ..., where podssh's facts name line M: it
   holds" (`podssh-probe`, and `scripts/check-relay-spec.py`, which prints the same line), and the manual says a note
   line follows ok for a relay of another build.

## Prove

`cargo test -p podssh-cli` (the tests that the items add), `cargo todo check`, `python scripts/check-repo.py`.

## Done

Merged 2026-12-09, Linux x86_64. Files: `crates/podssh-cli/src/ssh/{options,options_values,options_tests,keywords,
unknown_name,transport}.rs`, `hosts.rs` and `hosts_tests.rs`, `net/sign.rs`, `crates/podssh-ssh/src/{handshake,
handshake_tests,run}.rs`, `crates/podssh-probe/src/relay_facts.rs`, `man/notes_relay.rs`, `scripts/check-relay-spec.py`.
At the merge: the check of `IPQoS` took only four-letter names, so `cs1` was refused (fixed: `af11` to `af43`, `cs0` to
`cs7`, with `af44` and `cs8` among the bad rows); `keywords.rs`'s test of the noted keywords gave each `yes`, which
`IPQoS` and `RekeyLimit` now refuse rightly (each takes a value of its own there); and item 4's line was made where the
direct road logs its dial, not only in `unknown_name::said` (the road returns no line of its own): one `jump_named`.
Measured: `cargo test -p podssh-cli --lib` 1690 passed, `-p podssh-ssh --lib` 726, `--test ssh_args` 40,
`ssh_config_file` 24, `jump_hop` 6, `each` 25, `net` 14, `relay_spec` 3 and the other targets that pin these lines
(`direct_proxy`, `proxy`, `operator`, `ssh_result`, `scp_args`, the `serve_*_openssh` ones); clippy clean;
`check-relay-spec.py` against the live relay 0 and with `--plant-moved-line` its notes in the new words;
`relay-spec-agree.py` agrees. Live: `ssh --direct -J root@127.0.0.1:1` says `could not connect to the jump host
127.0.0.1:1: Connection refused` (255; without `-J` the line is as before); a server that sends `HTTP/1.1 400` and closes
says `no SSH version line came; the server sent "HTTP/1.1 400 Bad Request" and closed the connection`, while one that
resets at once still says `Connection reset by peer` (the kernel drops the unread line at a reset: no read can name it);
`net take` of a document with no `.sig` names the missing file and `ssh-keygen -Y sign -n podssh-net`; `net init` and
`net renew --owner-key` of a key with mode 0644 say `the key file ... can be read by others (mode 0644); using it
anyway`. Item 8 (the relay role) changed the manual only; COORD-169 is told that a reverse session's end has no line.

# T-1248: The server's reason for a refused `-R` was kept for the process, not for its connection

**Source:** the gate's `macos` job at `eeef077` (run 48425860846, 2026-12-10): `remote::tests::a_refused_forward_says_the_servers_reason` gave the refusal's line with no reason
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

T-1234 ended the line of a refused `-R` with the server's reason, which the server sends as a debug message before the
refusal. The test of it failed once on macOS: the line came with no reason.

## Premise

`crates/podssh-ssh/src/handler.rs` kept the debug message in the session's outcome record, and `remote::ask` took it
from there; with no outcome scope, as in the unit tests and in a process with one session, that record is the
process's. A session beside it (another test, or `podssh each` where a host runs unscoped) clears or takes it first;
the reasons kept by the forward's name alone (`remote::reasons`) mix two connections the same way.

## Approach

The reason is the connection's: kept by the connection's table of forwards (`remote::Table`), which its handler and its
requests share, for the debug message and for the reasons by forward.

## Prove

`cargo test -p podssh-ssh --lib` three times (the tests of the lib run side by side); a live `podssh ssh -R` against
`podssh serve --no-forwarding`.

## Done

2026-12-10, Linux x86_64: `crates/podssh-ssh/src/remote.rs` (`key`, `debugs`, `debugged`, `take_debugged` by the table;
`reasons` by the table and the forward; `failed` takes the table), `handler.rs` (`server_debug` writes by its table),
`escape_run.rs` (the table to `failed`), `outcome.rs` (its slot of debug messages gone). Measured: `cargo test -p
podssh-ssh --lib` 728 passed three times, `escape_run` 2; `cargo test -p podssh-cli --test serve_remote_forward` 6;
clippy clean. Live: `podssh ssh -R 0:127.0.0.1:22` against `podssh serve --no-forwarding` says `Error: remote port
forwarding failed for listen port 0: podssh serve: -R localhost:0 refused: --no-forwarding` (255). The macOS job of the
gate is the proof of the race there.

# T-1268: The file of the TLS groups is never kept: nothing calls `tls_groups::install`

**Source:** T-1266's drafting agent, read at the code, 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-664 keeps the TLS group that each server took in a file of the cache, so that the next run's first hello offers it
and saves a HelloRetryRequest's round trip. The manual names the file. Nothing in the tree calls
`podssh_relay::tls_groups::install`, so no run gives pod-tls the file: each run starts with no kept group.

## Premise

`crates/podssh-relay/src/tls_groups.rs:19` defines `install`; `crates/podssh-cli/src/pins.rs:68` calls
`addresses::install` alone; no other caller (`grep -rn "tls_groups::install" crates`). T-664's Done says `pins.rs` gives
the file.

## Approach

Call `tls_groups::install()` beside `addresses::install()` in `pins.rs`, and pin it: a CLI test that runs a command
with a private `PODSSH_CACHE_DIR` against a TLS stand-in and finds the file at 0600 after the run. Read why the call
went missing (`git log -S`), and whether another install of T-664 was lost with it.

## Prove

The CLI test; by hand, two runs of `podssh ping` to the default relay with a fresh cache directory: the file appears
after the first.

## Done

2026-12-10, Linux x86_64. `pins.rs` calls `podssh_relay::tls_groups::install()` beside `addresses::install()`, so each
command that reads the pins gives pod-tls the file of the cache (`tls-groups.txt`). Why the call went missing is not
in this clone's history (`git log -S` finds no commit that had it); no other install of T-664 is missing: the
accepted keys, the first names of KEXINIT and the offsets are each given in `pins.rs`. Measured: `cargo test -p
podssh-cli --test relay_rank` (6 passed): after `relay rank` against the stand-ins, `tls-groups.txt` is under the
cache at 0600 and names `relay-a.test`. Planted: with the call commented out, the same test fails ("the file of the
TLS groups: []").

# T-1292: A pinned SSH connection over a program named on the command line

**Source:** Operator, 2026-12-19
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A lease has a local program that opens its SSH byte stream and a host key
that its owner already pinned. Commands should share one login to that lease.

## Premise

The first ProxyCommand wins in the SSH settings. Q70 refuses commands in
configuration files. The mux chooses its local socket or pipe from the name
on the command line. The caller knows which lease a guest alias names.

## Approach

Use the command's standard streams as the transport, check the destination
against its owner's pin file, and give the mux the caller's stable lease handle.

## Decision

<a id="t-1292-decision"></a>

Use an explicit command-line ProxyCommand with the exec: prefix. Q22
already permits an operator-named program. Reuse the word parser and child
I/O of the pipe command. A command from ssh_config would change Q70.
Use the existing strict known_hosts reader and a single source for the
lease's keys. A key lookup subprocess would add another executable trust
boundary. The caller resolves the alias to a handle before each mux call.

Keep the option's origin in the choice of proxy. A second interpretation
of its text after configuration merging could turn a built-in proxy into a
process. On Windows, resolve and check a native executable before spawning
it because batch files give the arguments to a command interpreter.

Use the handle to find the master. Compare a supplied destination with the
master on the same connection that carries the request. The alias is case
sensitive, as it is in a Host block. A new start must agree on the resolved
host, alias, login, port and trust settings, including the strict pin file
contents and exec arguments. Compare the assembled host key and CA signature
lists and the effective RSA minimum. Comparing option text would reject
equivalent settings. A bare handle still uses the existing login.
A side file alone could outlive a master or describe a different connection.

An ordinary SSH client has no handle to compare, so it must decline a
keyed master's hello before sending a session, forward or control request.
Unkeyed masters keep their OpenSSH protocol. On Windows, include the
digest of the exact spelling in the pipe and lock names. Folding case
would make two different handles name the same login. Check the handle
again in each request, even when the client omits the destination.

For a strict keyed start, parse the host records from the same bounded
bytes that identify the pin file in the binding. Reading the path again
during key exchange could authenticate a different key after a rotation.

## Prove

```sh
cargo test -p podssh-cli --test ssh_config_file exec_proxy
python3 scripts/interop-exec-proxy.py target/x86_64-unknown-linux-musl/release/podssh
```

## Done

2026-12-19, Windows and Linux x86_64. The SSH-config integration suite
passed all 26 tests on both hosts, including the exec road's refusal
table, SSH login, mismatch and warm mux. A proxy's diagnostics follow
the parent's stderr when it detaches. On Windows the child also closes
the inheritance path for the caller's standard handles.

On Linux the static default-feature release passed the Prove against
OpenSSH. It copied and ran a project and read a detached session after
start returned. One proxy served 12 warm commands. The median was
45.504 ms warm and 132.768 ms fresh in the same loop.

The release gate runs the OpenSSH loop as its unprivileged test account.
The interop registry lists its Python driver as a support file. On the
gate's Alpine image, two fresh commands and two warm commands passed with
a single mux proxy start.

2026-12-19 UTC, review fixes. The SSH-config suite passed 29 tests on
Windows and 28 on Linux x86_64. On the earlier code the new tests caught
a file selecting exec by basename, a Windows batch program accepted by
the resolver and a stale handle executing on the wrong server. The tests
check a helper's start marker and exit status, missing and revoked pins,
two servers and two handles, an alias and its resolved name, conflicting
requests and repeated starts with changed trust settings.

The static musl release passed the OpenSSH loop with 12 commands per mode.
The median was 46.139 ms warm and 143.526 ms fresh. One proxy served the
mux. The same binary passed the release checks in a disposable guest with
the build image's userspace, including the loop as the unprivileged user.

2026-12-20, second review. The SSH-config suite passed 31 tests on
Windows and 30 on Linux x86_64. The new cases caught an ordinary SSH
client using a keyed Unix socket, a Windows bare handle selecting a
different spelling and a changed pin accepted during key exchange.
The refusal text and serve help describe the command-line exec form.

2026-12-20, third review. The SSH-config suite passed 33 tests on Windows
and 32 on Linux x86_64. Both caught a repeated RSA-only start succeeding
on an Ed25519 master before the fix. Changes to each host restriction
now fail with 255. An equivalent policy still succeeds. `ssh -G` shows
the selected exec command without starting it.

# T-1300: Merge the `exec:` proxy road, and let an ssh_config file use it after consent

**Source:** GitHub #462 (2026-12-24), need S7
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

Some hosts are reached only through a program that carries the SSH bytes. `main` refuses `ProxyCommand`. The branch
`dbr-exec-road` carries the road for the command line; a `ProxyCommand` in an ssh_config file stays refused.

## Premise

- A `ProxyCommand` of a file that runs a program is refused (`crates/podssh-cli/src/ssh/proxy_option.rs:33`).
- T-1292 holds the road for the command line, which came with the merge of the branch `dbr-exec-road`.

## Approach

1. Merge the branch. Its own entry arrives with it; this entry does not repeat it.
2. `podssh ssh --allow-proxy-command HOST` shows the program and its arguments and records their digest for HOST. A
   later run with the same words goes through; a changed command is refused with 78 and names the difference; with no
   terminal and no record it is refused as today.
3. Say the time of the program's part in the line of the connection.

## Prove

The exec proxy of the bridge works for `ssh` and for `mux`. For a file: no record gives 78; with a record it
works; one changed argument gives 78.

## Done

2026-12-26, `0013356e0`, `a8333de0b`, `7e5559edb`, `07c8e59c9`. Item 1 alone: the `exec:` road of the command line
works for `ssh` and for `mux`, and a mux says why the program failed (T-1292).
tests: `two_pinned_servers_keep_their_own_mux_handles`, `a_command_runs_over_a_program_that_copies_bytes`,
`config_never_selects_an_exec_road` (a file's `exec:` gives 78).
Not done: there is no `--allow-proxy-command` and no record of a digest, so of the Prove's three cases for a file only
the refusal holds. No time of the program's part was added to the line of the connection.

What is left: items 2 and 3 of the Approach.

2026-12-31. Items 2 and 3, for `ProxyCommand` and for `KnownHostsCommand` (T-1351). The record is `allowed-programs`, by host, keyword and exact
words, and it is the one gate: `--allow-proxy-command` and the answer at a terminal write it, and a run that does not find the words there
starts nothing (78). OpenSSH's own form works, with `%h %p %r %n %%`, and no shell. `-v` says the program's part of the time.
`cargo test -p podssh-cli --test proxy_consent` (3) and `--lib consent` passed on Linux.
Q70 of `docs/decisions.md` keeps a file's `ProxyCommand` refused. It holds with no consent; the operator has to say whether the row changes.

# T-1307: A script or input does not reach the machine unchanged from each shell, with limits and one JSON result

**Source:** dot-bridge's needs, 2026-12-25 (S15), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

A script from PowerShell, Git Bash or cmd can change on its way (CR LF, path rewriting). `ssh` has no time or
output limit and no one JSON result with the outputs.

## Premise

- `--result-file` holds no output (`crates/podssh-cli/src/ssh/result.rs:1`).
- `ssh` has no `--script FILE`; the MCP tool `ssh_exec` has the limits and the outputs (`crates/podssh-cli/src/mcp/tools.rs:22`).

## Approach

`--script FILE` and `--stdin` send the bytes as they are; a warning for CR LF and `--lf` to change it;
`--timeout` and a limit of output; one JSON object with exit, signal, outputs and `truncated`.

## Prove

The same script gives the same bytes on the far side from PowerShell, Git Bash and cmd. A CR LF script warns, and
`--lf` changes it. A command over its time or output limit ends with a reason in the JSON.

## Done

2027-01-01. The each and run paths wait for a complete script before invoking its interpreter. The OpenSSH scripts test covers literal arguments, binary input and a one-MiB script. The short-upload test checks the side effect directly, with and without separate stdin. Windows callers and the separate ssh command remain open.

# T-1312: A reader that stops on one channel stalls the whole connection (russh client)

**Source:** dot-bridge's needs, 2026-12-25 (found while the warm mux was read, 2026-12-25), no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

When the program that reads one channel stops, the client's session loop waits for that channel's queue, so no other
channel, no window change and no keepalive moves. One stalled command of a mux stops all of them.

## Premise

- The session loop awaits the send into the channel's queue for data and for extended data
  (`vendor/russh/src/client/encrypted.rs:688`, `vendor/russh/src/client/encrypted.rs:711`).
- The queue holds 100 messages (`vendor/russh/src/client/mod.rs:3810`), and the window opens again as data arrives, read
  or not. The server has a patch that opens a window as its reader takes the data
  (`vendor/patches/russh/0009-server-window-on-read.patch`); the client has none.
- Read on 2026-12-25; not reproduced.

## Approach

Reproduce it first. Then the client's counterpart of the server patch: the window of a channel opens as its reader
takes the data, so the queue never fills past the window, and the loop never waits for one reader.

## Prove

A test with two channels on one connection: one reader stops, the other goes on with more than the window of
bytes and the keepalive is answered. It fails without the change. Run with `cargo test -p podssh-ssh`.

## Correction

2026-12-26: the Premise is of russh 0.65.4. Since T-1318 podssh runs on 0.67.1, which opens a window as the data is taken, so
most of the repair came with it.

## Done

2026-12-26, `72206f874`, `69e5b6a7b`. russh 0.67.1 opens a window as the data is taken; patch 23
(`vendor/patches/russh/`) lets a reader with a buffer of its own keep the window shut
(`Channel::window_on_read`), which the mux, the control master and the gateway use.
tests: `a_reader_that_stops_holds_no_other_channel`, `data_that_nobody_reads_does_not_hold_the_loop` (32 MB on a
second channel beside an unread one), `a_reader_that_stops_slows_no_other_command`,
`a_client_that_stops_reading_stops_no_other`.
Not covered: no test reads a keepalive's answer beside the stopped reader. Requests on a channel that nobody reads
have no window: `a_channel_that_nobody_reads_holds_the_loop_in_its_queue` pins that the loop then waits.

# T-1318: russh 0.65.4 is behind eleven advisories: move to 0.67.1 with ssh-key 0.7.1

**Source:** GitHub #451 (2026-12-23)
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Upstream published eleven advisories that `vendor/russh` 0.65.4 has, two of them high. `cargo deny` does not read a
vendored path copy. By the issue, 15 of the 22 patches do not apply on 0.67.1 as they are.

## Premise

- The copy is at 0.65.4 (`vendor/README.md:101`), and `scripts/check-vendored-advisories.py` stands in for deny.
- The patch counts and the advisory table are as #451 gives them; not checked one by one against podssh's handlers.

## Approach

Move `vendor/russh` and vendor/ssh-key in one step, with the patches still needed (`vendor/patches/russh/`).
Until then judge the four server rows against `podssh serve`, and note each advisory in `vendor/README.md` as covered,
not reachable, or fixed by the move.

## Prove

The vendored copies are at 0.67.1 and ssh-key 0.7.1 or newer, the patch tests and the interop pass, and each
advisory has its line in `vendor/README.md`.

## Done

2026-12-26, `69e5b6a7b`, `aa4f9b8dd`, `708b6519a`, `94eb5e449`, `a3af72da4`, `d9bfc3278`. `vendor/russh` is 0.67.1
with podssh's patches, `ssh-key` is 0.7.1 of crates.io (its copy is gone), and `vendor/russh-0.65` gives the names to
a crate that still asks for 0.65. `vendor/README.md` has a line for each of the eleven advisories.
tests: `a_session_opens_with_the_login_a_wait_sooner`, `sshd_takes_the_open_with_the_login_and_a_refused_login_goes_on`,
`the_constant_is_the_table`, `an_rsa_host_key_is_never_signed_by_russh`, `a_reader_that_stops_holds_no_other_channel`,
and the interop.
Not covered: russh's own tests of the patches run only where somebody runs them in `vendor/russh`.

# T-1332: A client that asks a warm mux for a forward gives up, and the request goes on at the server

**Source:** an outside review of the warm engine, 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A stock ssh client on a warm mux has a limit for each forward. When the limit passes, the client gets its refusal, but
nothing says that the open at the server is given back when its late answer comes. Many such requests to a silent host
could fill the connection.

## Premise

- Read: the limit drops the wait for the open (`crates/podssh-ssh/src/warm/endpoint.rs:187`), and the same for a
  connection that comes from the far side (`crates/podssh-ssh/src/warm/endpoint.rs:220`).
- Not measured: what russh does with a channel whose opener went before the answer came.

## Approach

Measure it first: a server that answers opens late, and the count of its channels after. If channels stay, close each
late one on a task that outlives its asker, as `crates/podssh-ssh/src/warm/listeners.rs` does for a listener.

## Prove

A test with a server that answers 50 opens after the limit: each late channel is closed, and the count of channels at
the server returns to zero. Run with `cargo test -p podssh-ssh`.

# T-1333: The gateway's grace after the end of a client does not start while its backlog is full

**Source:** an outside review of the warm engine, 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The pump of the gateway gives a write a short grace once the client has ended. The end is read only while the backlog
has room, so with a full backlog and a write that never ends the grace never starts, and the session stays.

## Premise

- Read: the source is read only with room (`crates/podssh-ssh/src/io/beside.rs:139`), and the grace starts after the
  source ended (`crates/podssh-ssh/src/io/beside.rs:148`).
- Read: its one user is the gateway (`crates/podssh-ssh/src/server/gateway/pump.rs:300`). Not reproduced.

## Approach

Start the grace also when the connection itself is gone, which the pump can learn beside the backlog, or bound a write
that makes no progress while the backlog is full.

## Prove

A test beside those of `crates/podssh-ssh/src/io/beside_tests.rs`: a full backlog, a write that is never ready, and a
source that has ended: the wait returns within the grace. It fails without the change.

# T-1334: With many copies at once, the least window of each is more than the path should hold

**Source:** an outside review of the warm engine, 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

A mux keeps in flight what its path holds, shared by its copies. Each copy has at least 16 KiB. On a slow path with many
copies the sum of these is more than the share, so a queue builds and a command beside the copies waits behind it.

## Premise

- Read: the share of a channel is raised to the least (`crates/podssh-ssh/src/pace/mod.rs:196`), which is 16 KiB
  (`crates/podssh-ssh/src/pace/target.rs:9`). Example by calculation: 32 copies hold 512 KiB, which is 4 s at 1 Mbit/s.
- Not measured.

## Approach

Measure it with 8, 16 and 32 copies at 1 and 10 Mbit/s. If a command waits, let the copies that are over the budget take
turns: a window of zero for some, for a bounded time each.

## Prove

The model test of `crates/podssh-ssh/src/pace/even_tests.rs` with 32 copies at 1 Mbit/s: a command beside them waits no
more than the bound that the entry's measurement sets, and each copy moves.

# T-1335: The outside review of the russh patches: what is left

**Source:** an outside review of `vendor/patches/russh`, 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

An outside review of the patches of russh 0.67.1 named points that no test of podssh covers. None was seen in a run.

## Premise

Read in the code, 2026-12-26, none reproduced:

1. Data beyond the window of a channel that nobody reads is still passed on
   (`vendor/russh/src/client/window.rs:52`); a server that ignores the window is not held to it there.
2. A message that russh does not expect is written whole to the debug log
   (`vendor/russh/src/client/encrypted.rs:140`), not its number and length.
3. A target of one byte with no own mark never tops up the window (`vendor/russh/src/session.rs`, `data_read`). podssh
   asks for no such target.
4. A handler that changes its answer to `window_on_read` while a channel is open would lose the count of what was read.
   podssh's handlers give one answer for each channel.
5. Not settled by the review: channels that are closing and never get the server's close; the login that is cancelled
   with a session opened beside it; a `break` that meets a full queue.

## Approach

A test for each point first. Then the least change in the patch that brings it, with the patch files made again.

## Prove

One table of tests in `crates/podssh-ssh` with a server that misbehaves in each of the ways of the Premise. Each row ends
with a bounded number of channels and bytes, and no payload in the log.

# T-1336: The smaller lines of the outside pass on v1.1.0-beta.4

**Source:** the thirteenth outside black-box pass of T-809, 2026-12-26 (one tester with the static binary and the documents alone, on Linux, `sshd` copies on the loopback), no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The eight findings that mattered are repaired in the beta. These are left:

1. `mux start NAME --wait 5` gives 75 for a refused login in 2 of 5 tries, where its last try was under 5 s ago; the manual says 77.
2. `--wait N` of `exec`, `check` and `stop` lasts N + 2 s with a process that stands still, and the line names the longer time.
3. A `restart` leaves a short gap: 1 to 5 of 150 new connections to a tunnel were refused in one run.
4. With no home, `mux start` in the first 0.3 s after a loss gives 255: a program listens on the socket already.
5. `status` says `it was not started` for a machine that was stopped; `exec` says `was stopped`.
6. The line `podssh mux start starts it` lacks `--all` or the name: `podssh mux start` alone is 64.
7. `start NAME` of a stopped machine, and `start --all --processes one`, say `runs already` though they changed something.
8. The line for a wrong host key names `--host-key-fingerprint`, and not `podssh mux change NAME --host-key`.
9. `mux add --host-key FILE` with a private key says `the file holds 7 keys, not one`.
10. `podssh ssh does not take the words "..."` does not say which word.
11. `mux ssh-config` for a name that no machine has writes a block and gives 0.
12. `podssh ssh -o ProxyCommand=exec:` says `names no program` with no subject.
13. `mux autostart off` leaves the unit `not-found active exited` in systemd until it is stopped.
14. A home with a long path leaves its empty directory in `/tmp/podssh-UID` after `stop --all`.
15. `--help` of each subcommand of `mux` is the same 464 lines.
16. `restart --json` names no version and no pid.
17. `mux tunnel remove` of a tunnel that is not there is `usage` (64), where a machine that is not there is `refused` (78).

## Premise

Each as the tester gave it, with the command and how often; read the code of each before the change.

## Approach

Each line made true, or the manual moved to the code where the code is right. Exit codes and JSON fields only within the
schema 1 of `docs/cli.md`, as programs read them.

## Prove

`cargo test -p podssh-cli --test mux_home_refusals`, one row for each item that changes an exit code or a line.

# T-1337: A tunnel of a mux came back late in one run, and its question to the server can stay unanswered

**Source:** the benchmark and the Windows suite of v1.1.0-beta.4, 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

1. After a cut a `-R` of a home came back in 4.5 s at the median and 10.8 s at worst in one run of the benchmark, where three other
   runs gave 1.5 to 2.4 s.
2. Each connection asks its server once which session it is. On a Windows `sshd` that question had no answer within its 20 s in
   1 of 10 connections. Until it is answered, a port that this session leaves behind cannot be taken back.
3. Under an `sshd` of root the kernel hides which session has a port. Where another session of the same user has it, a dead
   session of the mux can be ended for nothing. The other one is never ended.

## Premise

- Measured, 2026-12-26, `scripts/bench-warm`, 145 ms each way, the line `tunnel`: 4549 / 10784 ms (n 4) once; 2440 / 2451, 2369 / 2414 and
  1528 / 1557 ms in the runs after it.
- Measured, 2026-12-26, `scripts/windows-mux/t15_change.py`: an old process stayed 13.6 s after its last command in 1 of 10 changes, until the
  end of the question (`crates/podssh-cli/src/mux/engine/tunnels/side.rs`). It waits for it no more since that day.
- Read: `crates/podssh-cli/src/mux/engine/tunnels/held.sh`, `has`.

## Approach

Repeat the line `tunnel` 20 times with the log of the engine, and see what a late return waits for: the server that still has the
port, the pause between two tries, or the question. Ask again where a question has no answer after 3 s.

## Prove

20 runs of the line `tunnel` with no return over 4 s, and a test in `crates/podssh-cli/tests/mux_tunnels_held.rs` with a server that leaves the
first question unanswered.

# T-1338: Three tests with a limit of time fail on a busy host, and two test files of Windows run only where they were built

**Source:** the test runs for v1.1.0-beta.4, 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

0. `mux_takeover`'s change under load allows a command 3 s. On one host of six that limit was passed (3.3 to 5.1 s, three runs), with nothing
   lost and nothing run twice; on another of the same kind the longest wait was 0.3 to 0.5 s in the same hour. The cause is not known.
1. `carrier_dns` and `carrier_dns_faults` each fail at times with "the carrier's node did not end the session in time" where three
   test programs run at once on four processors. Alone each passed in each of 4 runs.
   2026-12-29, on one of the slowest machines, three programs at once on five processors: `carrier_dns_faults`, `mux_inner` (5.6 s for a small
   burst), `node_carrier` and `node_cut` (3.6 and 4.8 s) failed once each; alone each passed 3 of 3. `carrier_dns_https` failed so on another
   machine and passed alone.
2. `detach_windows` and `session` have the path of the program built in, so a cross build cannot run them on a real Windows.
   Only GitHub's Windows job runs them.

## Premise

- Measured, 2026-12-26: 3 red runs of 3 beside other programs, one test each; green in 4 of 4 alone.
- Read: `crates/podssh-cli/tests/mux_home_windows.rs` takes `PODSSH_TEST_BINARY`; the two others do not.

- Measured, 2026-12-29: `serve_predict_kept` failed once under load (the login shell's picture came in), and passed 8 of 8 alone.

## Approach

See whether the limit is the test's or the carrier's: where a busy host makes a user wait too, the carrier's limit is what must
change. Let the two files take `PODSSH_TEST_BINARY`.

## Prove

`cargo test -p podssh-cli --test carrier_dns --test carrier_dns_faults` ten times beside a load on each processor; both Windows files from a cross
build on a real Windows.

# T-1339: The full binary for Linux x86_64 grew from 21 to 47 MB

**Source:** the builds of v1.1.0-beta.4, 2026-12-26, no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

`v1.1.0-beta.3` is 20.8 MB, and a build of the candidate with the roads iroh and WARP is 47.0 MB. A user on a slow way waits for it.

## Premise

- Measured, 2026-12-26: `main` before the warm SSH was 29.4 MB with no road of a feature. A build that ends at a panic (`panic = "abort"`) was
  30.3 MB where the same with unwinding was 38.6 MB. A home needs the unwinding to lose one machine and keep the others.

## Approach

List the largest crates and functions (`cargo bloat`), and measure what each road adds. Then choose: a road less in the full
binary, less generic code, or a smaller table of the unwinding.

## Prove

A table in `docs/STATUS.md` with the size by part, and a limit in `scripts/release-short.sh` that a later release cannot pass unseen. The mark of
dot-bridge: under 10 MB for each released file.


# T-1340: How often a command beside a download is slow on Windows is not known

**Source:** the Windows suite of the builds of 2026-12-26, no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

In one run on a busy Windows host the median of 20 commands beside a download was 1.4 s. Each other run gave 0.1 to 0.3 s.
The cause is not known.

## Premise

- Measured, 2026-12-26, `scripts/windows-mux/t17_rates.py`: 1.4 s once with the build `2459ab570`; 165, 136 and 230 ms in the three runs of later
  builds. `true` alone took 150 to 180 ms there.

- Measured, 2026-12-29, 50 fresh connections of the code of `c903e3540`, the host not free: `true` alone 61 ms at the median, beside a download
  66.5 ms, 406 ms at worst; 3 of 50 connections had a command over 200 ms. Beside an upload, with the two processors of the test full, 2.7 to 3.9 s.
- Measured the same day, `t17_rates`, `true` beside an upload of about 120 MB/s, the `sshd` on the same two processors: the MSVC file of
  `998f5b53f` had 16 of 60 commands over 2 s, 3.1 s at worst, a cross build of `c903e3540` 7 of 40, 2.5 s at worst. The check failed with the
  MSVC file in each of six runs, also in the whole suite on a quiet host (3.4 s), and with the cross build in one of four. A start of the
  program is not it: 43 ms at worst beside the upload. In 80 s the `sshd` took 47 s of the processors, the mux 36 s, the upload's client 15 s.

- Measured, 2026-12-29, the suite on the candidate of v1.1.0-beta.4 (`394e1cee6`): p50 414 ms, p95 1,943, worst 2,095; on the published file
  p50 1,321, p95 2,493, worst 2,592 ms (limit 2 s). From Windows to Linux over the relay: alone 103 and 179 ms (p50, worst), beside a copy
  of half the rate 102 and 435, beside a full one 295 and 658 at 7.32 MB/s.

## Approach

50 fresh connections with a download each and 6 commands beside it, with the engine's window and rate in the log of each slow one.

## Prove

The share of slow connections, with its number, in `docs/STATUS.md`; and a repair where it is over 1 of 50.

## Correction

2026-12-29: the cause of the slow command beside an upload to a Windows `sshd` is read from the server's log at `DEBUG3`, 60 commands. The
`sshd` 10.4p1 runs the command at once and notices its end late, after up to 409 MB more of the upload (correlation 0.99 with the time of
the command). It is not podssh's end. The mux with `--direct` has it too (12 of 60 over 2 s, a dial program 18 of 60). Only bulk on a
connection of its own helps; that is the repair to try.

2027-01-01: the repair is right, measured on Windows Server 2022 with the code of beta.6, 100 commands on each connection in turn beside
one upload. A second connection to the same `sshd`, three rounds: 102 to 109 ms at the median, 363 ms at worst, none over 1 s; on the
connection of the upload 280 to 286 ms, 39 of 300 over 1 s, 2.4 s at worst. The second connection inside the first, as the mux has them:
133 ms, 277 ms at worst; on the upload's 411 ms, 21 of 100 over 1 s. With the upload on the inner one it goes at a quarter of its rate:
so the upload stays and the command moves.

## Done

2027-01-01. Beside an upload of more than 8 MiB/s to a server that calls itself `OpenSSH_for_Windows` the engine has one more connection
inside the first, and new commands go there (`crates/podssh-cli/src/mux/engine/inner_bulk.rs`); the upload stays where it is, and keeps its
mark for 5 s, as it can stand still. The ping before a command goes the same way. Where no such connection comes, or all are full, a
command takes the first one. To other servers nothing changes.
Windows Server 2022, the code of beta.6 and this one in turns, 3 rounds of 60 commands beside an upload of 400 MB after the other: p95 279 ms
against 915, over 1 s none against 6, the worst 605 ms against 1,649; an upload alone 108 MB/s against 102, two at once 52 each against 57 (67 against 62
in an earlier round). In 600 commands more, 3 took over 1 s, the worst 1.7 s: they went out in the moment in which the next upload began on
their connection, which nobody can know.
Tests: `mux_inner::a_command_beside_an_upload_to_windows_has_a_connection_of_its_own` (an sshd with that name, and one without),
`inner_bulk`, `wire::rate_tests`.

# T-1341: A slow reader of a fast server held three windows of memory

**Source:** CI of the candidate of v1.1.0-beta.4 (`limits.slow_reader`), 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh ssh HOST 'cat FILE' | slow` used up to 54 MB of its own memory on a fast road, where v1.1.0-beta.3 used 3 MB.

## Premise

- Measured, 2026-12-26, 400 MB over the loopback, `RssAnon`: 53.8 MB with a fast reader, 53.7 MB with one that stopped, 30.8 MB with one of
  20 MB/s. v1.1.0-beta.3: 2.2 MB each.
- Read: `vendor/russh/src/channels/queue.rs` of russh 0.67.1 joins the data that waits in one buffer. It doubled as it grew, and the reader took
  all of it at once, which counted as read: one window being written, one in the queue, and the room of the buffer.
- Read: the window of `--direct` grows to 16 MiB (T-662). Before, russh's queue of 100 messages of 4 KiB held the server back first, and
  with it each other channel of the connection.

## Approach

A run of data ends at 256 KiB, and the next one begins behind it with no slot of the queue
(`vendor/patches/russh/0031-queue-in-runs.patch`). The check counts podssh's own memory, against the window and 4 MiB.

## Decision

The window itself stays at 16 MiB at most. A smaller one for a slow reader would hold 3 MB again, but the window has to tell a slow
reader from a far server first: T-1342.

## Prove

`cargo test --manifest-path vendor/russh/Cargo.toml --lib channels::queue`, and `limits.slow_reader` of `scripts/interop-limits.sh`,
which fails on the program of before.

## Done

2026-12-26: `cargo test --manifest-path vendor/russh/Cargo.toml --lib` 296 passed. 400 MB over the loopback, `RssAnon` of the release build:
20.0 MB with a fast reader and with one that stopped, 13.9 MB with one of 20 MB/s, where the build of before had 53.8, 53.7 and 53.7 MB. The
fast reader had all of it in 3.5 s, before in 6.2 s. The check of `scripts/interop-limits.sh` has its limit between the two, at 24 MiB.

# T-1342: The window grows to 16 MiB also where the reader is the slow part

**Source:** T-1341, 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

Where the reader of the output is slower than the way, the window brings nothing, and podssh holds up to 16 MiB of output.
v1.1.0-beta.3 held 3 MB there.

## Premise

- Read: `crates/podssh-ssh/src/pace/target.rs` makes the window of the rate and the round trip, and asks not whether the data waits unread.
- Measured: T-1341.

## Approach

Let russh say how long data has waited unread without a break. After 250 ms of it the window stays at its start, 512 KiB, until the reader
has emptied the queue.

## Prove

The same runs with `RssAnon` under 6 MB, and 48 MB down at 145 ms each way as fast as before (`scripts/bench-warm`, the line `rate`).

# T-1347: Five interop checks of `ssh -G` fail against OpenSSH 10.6, which prints `tcpkeepalive true`

**Source:** GitHub #465
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh ssh -G` prints `tcpkeepalive yes`. OpenSSH 10.6p2 prints `true`, so five checks of `scripts/interop.sh` fail on a new image.

## Premise

- Read in the issue: OpenSSH 9.6p1 prints `yes`, 10.6p2 prints `true` and `false`.
- `crates/podssh-cli/src/ssh/dump.rs:79` holds `yes`.

## Approach

The checks take `true` for `yes` and `false` for `no`.

## Decision

podssh keeps `yes`: a program that reads `-G` meets both forms. Lost: the newest form, which the pinned image does not print yet.

## Prove

`sh scripts/gate.sh release` in the build image, and `scripts/interop.sh` in `rust:1-alpine` with OpenSSH 10.6.

## Done

2026-12-29: the checks take both forms. The run against OpenSSH 10.6 waits for the program of the gate.

# T-1351: `KnownHostsCommand` is refused, so podssh cannot read a file that pins its host keys that way

**Source:** dot-bridge's list of 2026-12-29 (8), measured with the build `2459ab570`, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh refuses the keyword with 64. A `Host` block that asks a program for the pinned key cannot be used.

## Premise

- Read: `docs/cli.md` names it among the keywords that run a program from a file.

## Approach

Take it from the command line as `ProxyCommand=exec:` is taken, with OpenSSH's tokens, no shell and a limit of time. In a file it needs the consent of T-1300.

## Decision

- A program that does not start ends the login. OpenSSH goes on with the files alone where the program is not there, and then no key is revoked.
- 30 s and 1 MiB are the limits of one call. OpenSSH has none.
- With `ProxyCommand=exec:` the program can stand in the place of the one pin file: `UserKnownHostsFile=none`.

## Prove

The same command given to podssh and to OpenSSH's `ssh`: a right key, a wrong one, a revoked one, a program that fails.

## Done

2026-12-31. `cargo test -p podssh-cli --test known_hosts_command` passed on Linux against OpenSSH 9.6: 36 cases by both programs on one
command line, with the same end, the same words for the program and the same file after it. podssh is the stricter one with
`StrictHostKeyChecking=no`, and where the program does not start. A mux asks again at each new login. A file's program needs the consent of T-1300.

# T-1375: A line that ends during the login is told as a refused key

**Source:** dot-bridge's test of the candidate `067e21101`, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

A connection that ends while the login waits for the server's answer gives "Permission denied" (77, `login_refused`). The mux then stays away for
74 to 80 s, and each command in that time gets 77, which a caller reads as "a person must sign in again".

## Premise

- Measured by dot-bridge, Windows: a door that ends the first connection at the client's piece 5, 6 or 7: 8 of 8, and 2 of 101 random breaks.
- Read: russh gives the end of the session as a refusal with an empty list of methods (`wait_recv_reply` of its client), and `authenticate` in
  `crates/podssh-ssh/src/auth.rs` took each empty list as the server's word.

## Approach

The place that every login shares asks the session how it ended, before it calls a failure with no methods a refusal. A test with a door in
front of an OpenSSH server ends the first connection at each piece of the login.

## Decision

- An end of the connection with no refusal before it is a loss: `Unreachable`, which is 75 in the mux and 69 in `cp`. The rule is in
  `crates/podssh-ssh/src/auth_end.rs`, for each program that logs in.
- russh ends its session after a real refusal with an empty list too. The result of the session tells the two apart (`NoAuthMethod`). Lost: to ask
  whether the session is closed, which a review found wrong: an sshd with no method would have been dialed again and again. Lost: a new patch of
  russh, which would name the end itself, for this release.
- A reason that the server sends as it ends the connection is a refusal where it speaks of the login: OpenSSH refuses so the last key that
  `MaxAuthTries` allows. A server that stops or has no room refuses nobody.
- After a refused key an end with no word stays a refusal: a server may end so after too many tries, and one that bans addresses would ban a mux
  that comes again and again. Lost: 75 there too.
- A kept password and the key that the host took last are forgotten only after a refusal. A password that only a disconnect refuses stays
  kept, and is sent again at the next login (77, so no quick repeat): `podssh agent` has to be told. Lost, for this release: a repair of it.

## Prove

`cargo test -p podssh-cli --lib a_line_that_ends_during_the_login_is_no_refusal` with an OpenSSH server, and
`cargo test -p podssh-ssh --lib auth_end`.

## Done

2026-12-29: the ten cuts log in at the next try, and the two real refusals stay 77. Planted: an end read as a refusal, and a list with no
method read as an end, each fail the test. Not repeated with the door on Windows yet: dot-bridge does that with the next candidate.

2026-12-29, after it: dot-bridge ran its door on Windows with `394e1cee6`: 50 runs cut during the login, no 77; 136 random breaks, 4,095
commands, none run twice, all 179 failures told as 255; a really refused key 77 at once, 3 logins in five minutes.

# T-1390: A kept password that the server refuses only by a disconnect stays kept

**Source:** the decision of T-1375, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A server that answers a wrong password with a disconnect alone gets the same kept password at each later login.

## Premise

- Read: a kept password is forgotten only after a refusal (`crates/podssh-ssh/src/auth.rs:453`, T-1375's Decision). The login ends with
  77, so no quick repeat follows. `podssh agent` has to be told.

## Approach

After a disconnect right after a kept password, forget it where the end speaks of the login, or say the command that removes it.

## Prove

A stand-in server that disconnects on a wrong password: the second login does not send the kept one, or the line names the way to drop it. Run with `cargo test -p podssh-ssh`.

# T-1404: A cut login is sometimes told as "public key authentication failed", which sounds like a refusal

**Source:** a user's trial of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The exit code is right (75). The words make a reader look at the key.

## Premise

- Measured, 2026-12-29, by a user: "public key authentication failed: Channel send error" for a cut line.

## Approach

Where the session ended, say that the connection ended during the login.

## Prove

A door that cuts the login: no line of a loss holds "authentication failed". A unit test with a stand-in: `cargo test -p podssh-cli`.

# T-1439: A key file that is a pipe is refused when its writer has not opened it yet

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A program that writes a key into a FIFO can be slower than podssh. podssh refuses the pipe, and the writer gets SIGPIPE.

## Premise

- Read: at `f2c296501`, line 49 of `crates/podssh-ssh/src/key_text.rs` refused at the first read that gives an end of file.

## Approach

Wait a short time for a writer before the line "no program writes to". A pipe with no writer still ends with that line.

## Prove

A test where the writer opens 100 ms late: the key is read. With no writer: the refusal within the wait. `cargo test -p podssh-ssh`.

# T-1442: An exec road refuses ProxyCommand lines that work in OpenSSH

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A line of `ProxyCommand` that works in OpenSSH fails in podssh, so a user writes it again.

## Premise

- Read: `crates/podssh-cli/src/ssh/exec_proxy.rs:71` allows `%n`, `%h` and `%p` only as a whole argument, and no `%r`.
- Read: `crates/podssh-cli/src/ssh/exec_proxy.rs:42` also asks for strict settings of the host key.

## Approach

Expand `%h`, `%n`, `%p`, `%r` and `%%` inside a word, with no shell. Say for each refused setting which one is missing. The settings of
the host key stay as they are. T-1300 holds the consent for a line of a file.

## Prove

A table of lines that OpenSSH accepts, each with the same arguments at the program. Run with `cargo test -p podssh-cli`.

# T-1444: A dial program to the first jump

**Source:** the jump work in `ad6a538e5`
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The first jump needs its own dial program and trust settings.

## Premise

- Read: `crates/podssh-cli/src/ssh/exec_proxy.rs:97-107`. The carrier reads its program from the jump options.

## Approach

Give the first hop its own flags alongside -J. This keeps each fallback
self-contained and preserves the refusal of file ProxyCommands.

## Prove

Run jump_exec_requires_two_trust_choices and carry SSH through a test hop.

`cargo test -p podssh-cli --lib jump_exec_requires_two_trust_choices`

## Done

2027-01-01. A carrier that answers in the place of the machine, a wrong pin and a wrong key are refused. A line that stood still for 30 s and for 180 s cost a pause on a real Windows, with a command and an upload of 24 MiB. Not tried: the real program of dot_bridge.

# T-1445: Ask for only the none login

**Source:** the jump work in `ad6a538e5`
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A jump that accepts the none method must not receive identities meant for the target.

## Premise

- Read: `crates/podssh-cli/src/ssh/login.rs:113-127`. The selected login clears its methods and identity files.

## Approach

Empty the method and identity lists for just the selected login. This skips
the remembered signature in auth.rs without changing automatic login.

## Prove

Run jump_none_is_scoped and try a server that requires a key.

`cargo test -p podssh-cli --lib jump_none_is_scoped`

## Done

2027-01-01. An agent that took the question and never answered held each login for ever, also one with `-i`. Now one line says so, and a key file that needs nobody goes on after 5 s. An agent that answers later is asked again at once. A signature has no limit, as somebody may have to touch a key. A login with `none` opens no agent, seen on Linux and on a real Windows.

# T-1446: Set the dial environment

**Source:** the jump work in `ad6a538e5`
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A dial program needs settings that can change between starts, including private values.

## Premise

- Read: `crates/podssh-cli/src/ssh/dial_program/tests.rs:216`. The test checks a fresh environment at each start.

## Approach

Keep public assignments, names and an absolute file path with the way.
Reread secrets at spawn. Inheritance already applies at pipe/local.rs.

## Prove

Run exec_environment_is_read_again_and_private.

`cargo test -p podssh-cli --lib exec_environment_is_read_again_and_private`

## Done

2027-01-01. The value of the file is in no file of the home, no status, no line and no command line. A file that others can read is refused, and each refusal names the flag, the file and the line, never a value.

# T-1447: Run a Windows jump without a console

**Source:** the jump work in `ad6a538e5`
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Each pipe-only jump on Windows can start an extra console host.

## Premise

- Read: `crates/podssh-cli/src/ssh/dial_program/life.rs:136`. The carrier selects the detached process flag.

## Approach

Detach the new pipe-only program. Keep the suspended start and job, and
keep CREATE_NO_WINDOW for old commands that may need console APIs.

## Prove

On Windows, set `JUMP_TEST` to the jump_exec test executable and run
`python scripts/windows-mux/t21_jump.py target/debug/podssh.exe`.

## Done

2027-01-01. 30 machines are 31 processes, with no console host and no window. A console program that the dial program starts by itself would get a window: the manual says so.

# T-1448: Share a matching outer login in one mux process

**Source:** the jump work in `ad6a538e5`
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Separate target logins can repeat the same outer login.

## Premise

- Read: `crates/podssh-cli/tests/jump_exec.rs:21`. The recovery test covers a shared carrier and a fallback.

## Approach

Opt in because failures and flow control are shared. Hold a weak list
of carriers and a separate channel for each of up to 32 target logins.

## Prove

Run jump_shared_and_fallback_recover with a killed program.

`cargo test -p podssh-cli --test jump_exec jump_shared_and_fallback_recover`

## Done

2027-01-01. Two servers with keys, users and pins of their own stand on one carrier, and the end of one is nothing to the other. After the end of the carrier both are back over one new one.

# T-1449: Compare a warm command and thirty starts

**Source:** the jump work in `ad6a538e5`
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The cost of thirty starts and the delay of a warm command need a comparison on the same link.

## Premise

- Read: `scripts/bench-warm/jump.py:61-65`. The benchmark checks process counts and the median time for warm commands.

## Approach

Use thirty stock targets behind a single loopback test carrier and
netdelay at 142.5 ms each way. Compare the old forward, separate
jump programs and a shared carrier. Rotate order on successive runs.

## Prove

Set `PODSSH` to the binary and `JUMP_TEST` to the jump_exec test executable.
Check the process count and median warm time below two RTTs.

`python3 scripts/bench-warm/jump.py "$PODSSH" "$JUMP_TEST" 30 3`

## Done

2027-01-01, 285 ms, Linux, a stock sshd as the carrier: a warm command 298 ms, a plain login 294, stock 294. 100 MB down 27 MB/s, plain 31, stock 7. Up 6.8 MB/s on each. At 50 ms: down 114, 124 and 33 MB/s, up 36 on each. 30 machines are connected after 16.7 s with 4 dials at once and after 8.6 s with 8, over stock ssh after 20.1 and 10.2. On a real Windows podssh itself has 16.5 MiB private in one process, and a warm command takes 358 ms where a plain login takes 357.

# T-1451: How long a reply may take is the longest key exchange of the process

**Source:** the second reader of beta.6, 2027-01-01, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

How long the server may take for the reply to a request is measured by the longest key exchange of the whole process. After one machine on
a slow road, each other machine of the same process waits as long for a server that gives no answer.

## Premise

- Read: `crates/podssh-ssh/src/reply.rs:23-28` at `765c2f526`: `EXCHANGE` only rises.

## Approach

Keep the time at the connection: russh measures its first key exchange, and each channel that a client opens knows it
(`vendor/patches/russh/0034-first-exchange.patch`).

## Prove

`cargo test -p podssh-ssh --lib reply`: two machines in one process, the slow one first; each has the wait of its own road.

## Done

2027-01-01. `Channel::first_exchange` of the vendored russh (`0034-first-exchange.patch`); the wait for a reply reads it. The test
`reply::tests::a_slow_machine_gives_its_wait_to_no_other_one`: 795 of 795 of `podssh-ssh` passed on Linux.

# T-1452: The mux opens no further connection to a Windows server with its usual shell

**Source:** read while T-1340 was repaired, 2027-01-01, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The engine asks the server's own address with `echo $SSH_CONNECTION`. `cmd.exe` and PowerShell, the usual shells of Windows' `sshd`, do not
put that variable in, so more commands than `MaxSessions` wait for each other there.

## Premise

- Read: `crates/podssh-cli/src/mux/engine/inner.rs:323` at `765c2f526`.

## Approach

Ask a server that calls itself `OpenSSH_for_Windows` in the words of all three kinds of shell, and read the address past the names that a
shell left as they are.

## Prove

The parser with the three answers, and on a Windows with PowerShell as the shell of `sshd`: 20 commands at once run on more than one
connection.

## Done

2027-01-01, Windows Server 2025 with PowerShell as the shell of `sshd` and its `MaxSessions` of 10, 14 commands of 6 s at once, two
rounds: 10.2 and 10.5 s, and 16.1 and 16.3 s with the code of beta.6, whose log says "the server names no address of its own".

# T-1453: GitHub's gate passes some 80 programs of the relay's tests without running them

**Source:** the release run of beta.6, 2027-01-01, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The tests that start the relay role or its stand-in need Python and openssl. In the step `ssh` of the gate neither is there, each such test
says that it did not run, and passes; `cargo test` shows nothing of a test that passes. Only the macOS job ran them. A test that expected
an exit code of an earlier design was red for a day and nobody saw it.

## Premise

- Read: `scripts/gate.sh:328-330` at `8aa2fc738`; the gate's list of tests that did not run named one of them.
- Measured, 2027-01-01: `relay_serve` on a Linux with both tools failed where GitHub's gate was green.

## Approach

A step `relay` of the gate, with the tools, that runs each program of the tests that uses the harness. There a missing tool is a failure.

## Prove

`sh scripts/gate.sh relay` in the build image, here and in CI, with the number of its tests; without openssl it fails.

## Done

2027-01-01. The step `relay` of `scripts/gate.sh` runs the 98 programs of the two harnesses that no other step names, and CI takes its jobs from
the list of steps. In the build image on a Linux host: 489 tests passed, none failed, 37 ignored, 35 min. Its first runs found what the gate had
missed: no bash and only BusyBox's `cat` in the image, and the relay role's document, which said 15 s where the relay's facts say 60. With `PODSSH_TEST_RELAY`
set a missing tool fails (`crates/podssh-cli/tests/throughput_harness/cells.rs`).

# T-1454: On Windows a relay that is down for a moment loses the resumable layer for a day

**Source:** the release run of beta.6, 2027-01-01, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

Windows asks a port that refuses again for a second and more before it says so. The read of a named relay's offer waits 1 s, and one that
passes its wait is kept as "no offer" for a day. So a refusal counts as silence there, and the sessions of that day do not resume.

## Premise

- Read: `crates/podssh-cli/src/relay_layer.rs:171-179`.
- Measured: `relay_offer_read` on GitHub's Windows was green at 16:38Z and red at 17:51Z.

## Approach

On Windows end the repeated questions of a connection to a refusing port at once (`TCP_MAXRT` or the initial retransmissions of the
socket), so that a refusal is one, and let the test hold there too.

## Prove

`cargo test -p podssh-cli --test relay_offer_read` on Windows, with the exception for Windows gone.

# T-1455: On Windows each mux has one pipe instance that waits, so a burst of commands waits in turns

**Source:** the known limits of `v1.1.0-beta.5` and `v1.1.0-beta.6`, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A client of a mux on Windows that finds the one waiting instance of its pipe taken sleeps 50 ms and tries again, for 5 s. In a burst of
commands most wait, and on a busy host one can be refused with `sent` false.

## Premise

- Measured, 2027-01-01, Windows Server 2025, 50 bursts of 8 clients that open the pipe with no pause, `v1.1.0-beta.6`: the second to eighth
  client found no instance in 48 to 50 of the 50, at the pipe of a mux, at that of a home and at its guard's.

## Approach

Eight instances wait, and a client that finds none tries again after 1, 2, 4 and at most 50 ms.

## Prove

The same bursts: no client without an instance; and `win_pipe::tests::a_burst_of_clients_waits_for_nobody` on Windows.

## Done

2027-01-01. The same bursts on the same machine: 0 of 50 for each client at each of the three pipes (`crates/podssh-cli/src/mux/win_pipe.rs`).
