This file holds the work for `podssh serve`: the SSH server in the process for
a host whose only egress is the relay (milestone M5, `docs/ROADMAP.md:179-209`),
and the server features in the backlog. T-107 puts the server's core in
crates/podssh-ssh/src/server/, and each later entry builds on it. T-222 finds the
shell that T-108 runs.

# T-107: `podssh serve`: the russh server, its host key in a state file, and authorized keys

**Source:** `docs/ROADMAP.md:184-189` (M5), `docs/design.md:658-662`; GitHub #20
(Nemo-010, 2026-10-08: bssh-server and tty7 as references).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh gets out of a cage, but not into one: no SSH server runs there, and
the siblings needed a patched dropbear and shims. This entry gives the server
core: the handshake, a host key that does not change, and key authentication.

## Premise

- Measured on `3ee70dc`: `timeout 20 target/debug/podssh.exe serve </dev/null`
  prints "unknown subcommand 'serve'" and exits 64.
- Read: no source in `crates/` uses `russh::server`. russh 0.64.1 builds its
  server module on each target except wasm, with no feature
  (`Eugeny/russh:russh/src/lib_inner.rs`, lines 69-70 at `22c3b88`), so
  `crates/podssh-ssh/Cargo.toml:15` has it. `run_stream` serves one
  connection over any stream, as `crates/podssh-ssh/src/run.rs:41-46` does.
  To reuse: `crates/podssh-ssh/src/keygen.rs:78-174` (a key, mode 0600, never
  over a file), `crates/podssh-ssh/src/known_hosts.rs:280-285` (a key line),
  `crates/podssh-relay/src/cache/dirs.rs:136-241` (the directories).

## Approach

1. Add crates/podssh-ssh/src/server/ (see Decision), files under 500 lines,
   with one entry point that takes a stream. Invariant: it never listens.
   Each request handler answers: russh's defaults send no reply, and a client
   waits (podssh: 30 s, `crates/podssh-ssh/src/session.rs:19-26`).
2. russh settings: `publickey` only (the default also offers `password`);
   the 512 KiB window of `crates/podssh-ssh/src/run.rs:30-34`; no inactivity
   cut (russh: 600 s); a keepalive every 60 s (`docs/relay.md:777`).
3. Host key: `--host-key FILE`, else a file in the first usable directory of
   the cache chain, made with `keygen::generate` and `keygen::write_pair`.
   Invariant: never overwritten; the loser of a `create_new` race reads the
   winner's key. Print the fingerprint; warn when the directory is temporary.
4. Authorized keys: `--authorized-key KEY` and `--authorized-keys FILE`, else
   `$HOME/.ssh/authorized_keys`. Lines with options wait for T-114. No usable
   key: exit 78. Invariant: no setting accepts each key. `auth_publickey`
   compares `key_data()`; the login name selects nothing.
5. The verb: rows in `crates/podssh-cli/src/flags.rs:405-488` and
   `crates/podssh-cli/src/positionals.rs:8-351`, an arm beside
   `crates/podssh-cli/src/dispatch.rs:406-408`, the manual, `docs/cli.md`,
   `docs/STATUS.md`. The first source is `--stdio`, as `sshd -i`: OpenSSH
   then tests serve in the gate through `ProxyCommand`, with no listener.
   `podssh serve NAME` follows on the node runner of T-079. Windows: exit 70.

## Decision

Recommendation: the server goes in crates/podssh-ssh/src/server/, and only
the command line in crates/podssh-cli/src/serve.rs. `docs/design.md:28-30`
gives `podssh-ssh` the "russh client and server"; the crate links aws-lc
already (`crates/podssh-ssh/Cargo.toml:10-15`), holds the helpers to reuse,
and is read by the variable test (`crates/podssh-cli/src/man/facts/tests.rs:16-21`).
A new crate lost: it repeats the russh dependency and its C exception, and
makes the helpers public. `podssh-cli` lost: it is the command line.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_auth
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_stdio
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test flag_table --test man_flag_parity --test man_json
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
sh scripts/plant-each.sh --here t107-accept-each-key
sh scripts/dev.sh check
HOME=/nonexistent timeout 20 "$BIN" serve --stdio </dev/null; test $? -eq 78
```

crates/podssh-ssh/tests/serve_auth.rs reads key lines (good, bad, options);
eight starts at once keep one host key, of mode 0600; russh's client over
a pipe logs in with the listed key, is refused with another, and gets an
answer, a refusal, to exec and to direct-tcpip. crates/podssh-cli/tests/serve_stdio.rs:
OpenSSH's `ssh -N` with `ProxyCommand='podssh serve --stdio ...'` stays up
with an authorized key, and gets `Permission denied (publickey)` with
another; a restart keeps the host key (a strict client takes it), and a
command is refused at once (`exec request failed`, 255); on Linux each
thread of the server holds no capability after the start; with no key the
start exits 78 and makes no host key. The plant `t107-accept-each-key` (an
`auth_publickey` that accepts each key) fails the test of the server core.
With no key, the static binary (`$BIN`) exits 78.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-09. Step 6 of the Approach: at its start `podssh serve` calls the shared drop of T-698
(`crate::harden::give_up(&[])`, `crates/podssh-cli/src/harden.rs`), the keep-list empty: `--stdio`
before the runtime starts its threads, `--listen` after its bind. It refuses the start with exit 78
where a capability was held and a step failed. The Prove gains one check: after the start, under
both entry points and as root, each thread of `/proc/self/task` reports no capability. T-698's
shared module is done (2026-11-12); the call and its check are this entry's step 6, so nothing waits
on T-698.

2026-11-13. The Premise, read again at `f6c8ba7`:

- russh is 0.65.0, not 0.64.1, and the tree builds it from `vendor/russh` with podssh's patches,
  through `[patch.crates-io]` of the workspace (`Cargo.toml:239`). Its server module is still built
  on each target but wasm (`vendor/russh/src/lib_inner.rs:67-68`). `auth_publickey` now takes a
  `VerifiedPublicKey` (the key and the algorithm of its signature), and `auth_publickey_offered` a
  `PublicKeyOffer` (`vendor/russh/src/server/mod.rs:246-293`); a request handler that does not answer
  still sends no reply (`vendor/russh/src/server/mod.rs:833-838`), and a channel request that russh does
  not know is refused by russh itself (`vendor/russh/src/server/encrypted.rs:2080-2084`).
- "No source in `crates/` uses `russh::server`" holds for the code of the binary; the stand-ins of
  the tests do (`crates/podssh-cli/tests/pinggy_stand_in/mod.rs:26`,
  `crates/podssh-relay/tests/devtunnel.rs:19`).
- The lines moved: `keygen::generate` is at `crates/podssh-ssh/src/keygen.rs:80`. The verbs'
  table, `crates/podssh-cli/src/flags.rs`, was one file of 500 lines, so `Availability` and
  `VERB_OWNER` moved to `crates/podssh-cli/src/flags/availability.rs` beside it.
- `keygen::write_pair` does not keep Approach item 3's invariant: it writes `FILE.pub` too, and a
  second start that reads between its create and its write reads half a key. The host key is made
  with `podssh_relay::cache::create_private` (`PodUtils/podssh:crates/podssh-relay/src/cache/own.rs`, line 97 at `d434da877`; `pod_core::files` since T-820): a whole
  private file through a hard link, never over one that is there, so of two starts one makes it and
  the other reads it. `podssh-ssh` does not depend on `podssh-relay`, so the caller passes the
  functions (`StateFiles`), as it passes `KeyFiles` to keygen. No `.pub` file is written: the
  fingerprint goes to stderr at each start.
- Approach item 5's script of the interop tests (`interop-serve.sh`, never written) is a test of the CLI crate instead,
  `crates/podssh-cli/tests/serve_stdio.rs`, as the other runs of OpenSSH's client against podssh
  are (`crates/podssh-cli/tests/node_carrier.rs:228-233`): the gate's tests run it where the
  image has OpenSSH, and it says that it did not run where a host has none. The Prove names it.
- Approach item 5's `podssh serve NAME` on the node runner of T-079, which is done, is not in this
  draft: `--stdio` alone. The form `serve NAME` stays an open step of this entry, after the merge
  of this draft.
- The Correction of 2026-11-09 names a `--listen` entry point: that is T-124's flag, so this entry
  makes the drop at the start of `--stdio` alone, before a file is read and before the runtime makes
  its threads; T-124 makes it after its bind.

## Done

Not done. Drafted 2026-11-13 on the branch `draft-t107` (no build, no test run): the server core in
crates/podssh-ssh/src/server/ (`mod.rs`, `authorized.rs`, `host_key.rs`, `handler.rs`), the verb in
crates/podssh-cli/src/serve.rs with its flags (crates/podssh-cli/src/flags/serve.rs), its arms in the
parser and the dispatch, its notes and the file of its host key in the manual
(crates/podssh-cli/src/man/notes_serve.rs), `docs/cli.md` ("`podssh serve`"), a row of
`docs/STATUS.md`, the tests of the Prove and the plant `t107-accept-each-key`. Results:

Merged, built and run by the main session the same day:

- `cargo test -p podssh-ssh --test serve_auth`: 7 passed.
- `cargo test -p podssh-cli --test serve_stdio` (OpenSSH's client, `/usr/bin/ssh`): 3 passed.
- `cargo test -p podssh-cli --lib serve`: 72 passed (the filter takes more than serve's own); `--lib harden`: 14.
- The tests of the tables and the manual: `flag_table` 9, `man_flag_parity` 6, `man_json` 4 passed; the CLI's
  `--lib` 1,152 passed.
- The plant `t107-accept-each-key` (`sh scripts/plant-each.sh --here`): caught,
  `the_listed_key_logs_in_and_another_is_refused ... FAILED`.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,694 passed, 0 failed. Clippy (`--all-targets -D
  warnings`): three findings of the draft repaired (`std::slice::from_ref`, `expect_err`); rustfmt clean. The build
  image waits (T-251).
- `HOME=/nonexistent target/debug/podssh serve --stdio </dev/null`: exit 78, the line naming the keys it read;
  `serve` with no `--stdio`: 64.
- A defect of the draft, repaired at the merge: the first line was the relay role's tail of its own line, "podssh
  serve: , the capabilities of its start dropped after the bind, ... a user of its own with the file capability
  cap_net_bind_service binds the port", for a verb that binds nothing. `harden::give_up_at` takes the moment of
  the drop (`Moment::AtStart`), whose words say "dropped at the start, before any file is read" and "run it as a
  user of its own"; the test `the_words_of_a_drop_at_the_start_name_no_listener` holds them. A failed drop's refusal
  still says "after the bind" and "the role": `apply` does not know the moment, and that refusal comes only where a
  drop fails.

Left then: `podssh serve NAME` on a node's road (Approach item 5), done on 2026-11-14 (below); the merge runs
`cargo todo remap` on each cited file that the draft changed.

2026-11-13, with the draft of T-108 (branch `draft-t108`): a command runs since T-108, so the two
checks of this entry that a command is refused changed with it. In crates/podssh-ssh/tests/serve_auth.rs
the test `exec_and_direct_tcpip_are_refused_with_an_answer` is now
`a_subsystem_and_direct_tcpip_are_refused_with_an_answer` (SFTP waits for T-112); in
crates/podssh-cli/tests/serve_stdio.rs the strict client's `true` now exits 0 with no `exec request
failed`, and the helpers that it shares with T-108's test moved to crates/podssh-cli/tests/serve_kit/mod.rs.
The plant `t107-accept-each-key` has its context moved to the handler as T-108 left it.

2026-11-14, Approach item 5: `podssh serve NAME` (`crates/podssh-cli/src/node_serve.rs`). The verb takes NAME,
the label of a pair, beside `--stdio` (both are 64); it reads the keys, the settings and the host key as for
`--stdio`, then runs the node of the pair on the relay's road with a handler whose `open` gives one end of a pipe
and starts `serve_under` on the other, so no TARGET is dialled and nothing listens. `node.rs` hooks it in three
places (no TARGET parsed, the first line `serving podssh serve, in this process`, no Piping Server road beside
it), and its runner of pipes, `with_handler`, moved to the new file. The manual's note of serve, the verb's
line, NAME's help, and `docs/cli.md` say so.

- `cargo test -p podssh-cli --test serve_node`: 2 passed (and the harness's own), against the stand-in relay
  (Python and openssl): `podssh ssh node://USER@lab 'echo SERVED-$((40+2)); exit 3'` gives `SERVED-42` and 3,
  the test's own SSH server takes no connection, and another key is refused (255, `Permission denied`);
  `--stdio` with NAME is 64.
- Live, through the live relay (2026-11-14, from a cloud session): `podssh relay pair t1074234e6`, `podssh serve
  t1074234e6 --authorized-key KEY --shell /bin/bash`, then `podssh ssh --pair-file op.json node://root@t1074234e6
  'echo HELLO-$(whoami); exit 3'`: `HELLO-root` and 3; `podssh cp` of 20 MiB up and down through it, equal SHA-256
  at both ends, 1.7 MiB/s; the node stopped at SIGINT, the pair revoked.
- Planted (`scripts/plants/t107-serve-name-dials.plant`, the node leaves out serve's handler): caught.
- `podssh-cli --lib`: 1,172 passed; `flag_table`, `man_flag_parity`, `man_json`, `man_page`, `serve_stdio`,
  `roost`, `channel_cli`, `serve_tty`: passed. Clippy as the gate runs it: clean; rustfmt: clean.

Left: the run in the build image (T-251).

2026-12-03, closed under Q88 (the operator's ruling of 2026-11-03: an entry is done when its native tests pass and the
gate is green). The native runs above proved the server core, the host key, the key lines, `--stdio` against OpenSSH's
client, `serve NAME` through the stand-in relay and through the live relay, the drop of capabilities and exit 78 with
no key (`serve_auth` 7, `serve_stdio` 3, `serve_node` 2; the plants `t107-accept-each-key` and `t107-serve-name-dials`
caught). The gate that ran the build image: the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates' suites in `rust:1-alpine`;
`gate (release)` builds the static binary and runs `scripts/interop*.sh` on it). Deferred by Q88, each by name: the
run of the Prove's static binary (`$BIN`, exit 78 with no key) in the build image (a part of the release check of
T-251; the same check passed on the debug binary), and the planted run of `t107-accept-each-key` in the build image.

# T-108: `podssh serve`: exec, a shell and the environment, as the sandbox's user

**Source:** `docs/ROADMAP.md:184-189` ("It supplies exec"),
`docs/target-environment.md:37-44`; GitHub #20 (Nemo-010, 2026-10-08).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

After T-107 a client can log in, but each session channel is refused. A user
expects a command and a shell to work as with sshd: the exit status, stdout
and stderr apart, and an environment that a cage can give.

## Premise

- Read: russh calls `exec_request`, `shell_request` and `env_request`, and
  the handler must answer each (`Eugeny/russh:russh/src/server/mod.rs`,
  lines 601-667). russh also gives each data message to the kept `Channel`,
  and waits when 100 wait unread (`Eugeny/russh:russh/src/server/encrypted.rs`,
  lines 1350-1356): an unread channel stops the whole connection.
- Read: the client side to match is `crates/podssh-ssh/src/io/msg.rs:11-98`;
  `crates/podssh-ssh/src/signals.rs:70-79` maps names to numbers only;
  `tokio` with `process` is a dependency (`crates/podssh-ssh/Cargo.toml:17`).

## Approach

1. `channel_open_session` accepts; each request gets success or failure.
   Read each kept `Channel` on its own task (stdin, EOF, `signal`).
2. The program: the shell that T-222 finds at the session start. With none,
   the request fails, and T-222's line goes to the channel's stderr. exec
   runs `SHELL -c COMMAND`; a shell runs as a login shell (argv[0] `-sh`).
3. The child: pipes for stdin, stdout and stderr; a new session (`setsid` in
   `pre_exec`); the working directory `HOME` when it exists, else `/`.
4. Environment: see Decision. `env` requests: only names that match
   `--accept-env PATTERN` (default `LANG`, `LC_*`), with the wildcard of
   `crates/podssh-ssh/src/known_hosts.rs:324-347`. Never `LD_*`, `PATH`,
   `HOME`, `SHELL`, `ENV`, `BASH_ENV` or `IFS`, whatever the pattern.
5. Output: stdout as data and stderr as extended data 1, through each
   channel's writer (T-118). After the child exits, read its pipes to their
   end within a stated limit: a background job can hold a pipe open.
6. The end: `exit-status`, or `exit-signal` with the SSH name and the core
   flag, then EOF and close. Invariant: one of the two always comes before
   the close (T-026 is the client side). Add the number-to-name direction
   to `crates/podssh-ssh/src/signals.rs:70-79`: one table, both ways.
7. A `signal` request (RFC 4254, section 6.9): `kill(-pgid, number)`. Same
   commit: `docs/cli.md` (the environment rules), the serve notes,
   `docs/STATUS.md`.

## Decision

Recommendation: the child gets serve's own environment minus podssh's
credentials (`PODSSH_RELAY_TOKEN`, the node's tokens), plus `USER`,
`LOGNAME`, `HOME`, `SHELL`, `TERM` and the accepted `env` requests. A cage's
environment holds what no login database gives again: `HTTPS_PROXY`, `PATH`.
A fresh environment, as sshd builds one, lost: the shell would have no proxy.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_exec --test serve_auth
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib -- server:: signals::
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_openssh --test serve_stdio
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test flag_table --test man_flag_parity --test man_json
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
sh scripts/plant-each.sh --here t108-whole-environment
sh scripts/dev.sh check
```

crates/podssh-ssh/tests/serve_exec.rs, with russh's client over a pipe, checks the order of the end
(each byte, then `exit-status` or `exit-signal`, then EOF, then close), stdout and stderr apart,
the statuses 3, 0, 1 and 127, a command killed by TERM and one ended by a `signal` request, 1 MB
through `cat`, the environment filter (`LANG` taken, `LD_PRELOAD` and `TZ` refused by default, `*`
still refusing `LD_LIBRARY_PATH` and `BASH_ENV`), a pty refused with the command run without one, a
login shell's argv[0], and a job in the background that holds the pipes but not the end. Against
OpenSSH's `ssh` with `podssh serve --stdio` as its ProxyCommand, crates/podssh-cli/tests/serve_openssh.rs
(the gate's tests, where the image has OpenSSH; "did not run" where a host has none): exit statuses 3, 0, 1
and 127; a command killed by TERM (OpenSSH's 255); stdout and stderr apart; 5,000,000 bytes up and
back whole; `SetEnv LANG=C.UTF-8` arrives, `SetEnv LD_PRELOAD=x` does not. With `PODSSH_RELAY_TOKEN`
set for serve, the child's `env` lacks it; the plant `t108-whole-environment`, a serve that passes
its whole environment, fails that check.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. The Premise, read again at `4c98f8b`:

- russh is 0.65.0, built from `vendor/russh` (T-107's Correction). `env_request`, `shell_request` and
  `exec_request` are at `vendor/russh/src/server/mod.rs:805-877`, and still answer nothing by
  default. Each data message goes to the kept `Channel` at `vendor/russh/src/server/encrypted.rs:1713-1731`,
  into a queue of `channel_buffer_size` (`vendor/russh/src/server/mod.rs:152`, 100). Each channel
  request goes to that queue too before the handler sees it, `env` among them
  (`vendor/russh/src/server/encrypted.rs:1947-1958`): so a channel that nothing reads stalls the
  connection with no data at all, after 100 `env` requests, and the task that reads a channel
  starts at its open, not at its `exec` (Approach item 1).
- russh's server adjusts a channel's window when the data arrives, not when it is read
  (`vendor/russh/src/server/encrypted.rs:1621-1631`): no window of a channel apart holds a client
  back. The bytes for a child's stdin wait in a queue of 128 messages (about 4 MiB) of their own,
  written by a task of their own, which drains the rest after a broken pipe; past that queue the
  connection waits. The window of each channel apart is T-118's.
- `exit-signal` is not a method of russh's `ChannelWriteHalf`; the connection's `Handle` sends it
  (`vendor/russh/src/server/session.rs:452-473`) through the same queue as the channel's writers,
  so the order of Approach item 6 holds. `Sig` has no `PartialEq`, and its own `name` and
  `from_name` are private (`vendor/russh/src/lib_inner.rs:351-387`): `crates/podssh-ssh/src/signals.rs:26-64`
  becomes one table read both ways (`number` and `from_number`); a number with no name is sent as
  OpenSSH's `SIG@openssh.com`.
- The Decision's `TERM`: with no pty there is none, as under sshd; T-110 sets it from `pty-req`.
- podssh's credentials by name: `PODSSH_RELAY_TOKEN`, `PODSSH_CF_ACCESS_TOKEN`,
  `PODSSH_CF_ACCESS_CLIENT_ID` and `PODSSH_CF_ACCESS_CLIENT_SECRET`, and each `PODSSH_` name with
  `TOKEN`, `SECRET`, `PASSWORD` or `PASSPHRASE` that does not end in `_FILE` (a path is no secret).
  `USER` and `LOGNAME` join the names that no pattern lets in, as the login's own.
- The Prove's scripts/interop-serve.sh is a test of the CLI crate, crates/podssh-cli/tests/serve_openssh.rs,
  as T-107's Correction made serve_stdio.rs of it; the Prove names it.
- Approach item 5's "within a stated limit": after the child ends, each pipe is read until 2 s
  pass with no byte, 30 s at most in all. OpenSSH's sshd waits for the job instead.

## Done

Not done. Drafted 2026-11-13 on the branch `draft-t108` (no build, no test run), with T-222: the
session channel in crates/podssh-ssh/src/server/ (`channel.rs`: the task that reads each channel from
its open, the stdin queue, the `signal` request; `child.rs`: the program on three pipes with
`setsid`, the pumps and the end; `env.rs`: the filter and the child's environment), the requests in
`handler.rs`, `Settings` and `serve_with` in `mod.rs`, `signals::from_number`; `--accept-env` and
`--no-shell` in crates/podssh-cli/src/flags/serve.rs and `serve.rs`; the manual (crates/podssh-cli/src/man/notes_serve.rs,
the exit code 78), `docs/cli.md` ("`podssh serve`"), a row of `docs/STATUS.md`, the tests of the Prove
and the plant `t108-whole-environment`. Merged, built and run by the main session the same day:

- `cargo test -p podssh-ssh --test serve_exec --test serve_auth`: 11 and 7 passed, after two repairs.
  `a_shell_that_does_not_run_is_named_on_stderr_and_fails_the_request` waited for a close that never came: a
  channel whose program did not start now gets its line, the failure, EOF and close (a second program on a channel
  that runs one is still refused alone). `stdin_comes_back_whole` stopped after 80 KiB every time: the test joined
  russh's client and the server by a pipe of 64 KiB, where the two russh loops stop each other; through 4 MiB it
  passes, OpenSSH moved 5,000,000 bytes each way through the server, and the stop is T-772.
- `cargo test -p podssh-ssh --lib server::`: 8 passed; `signals::`: 2.
- `cargo test -p podssh-cli --test serve_openssh --test serve_stdio` (OpenSSH 9.6's client): 7 and 3 passed. Repaired:
  the test of a pty expected OpenSSH to run the command after the refusal of a pty forced by `-tt`, but OpenSSH makes
  that refusal fatal (its `client_status_confirm` closes the channel; exit 255 after "PTY allocation request
  failed"): `a_forced_pty_is_refused_with_an_answer` holds that, and `serve_exec`'s
  `a_pty_request_is_refused_and_the_command_runs_without_one` the run without a pty.
- The tables and the manual: `flag_table` 9, `man_flag_parity` 6, `man_json` 4, `--lib man::` 60 passed, after the
  note's words: `-sh`, the patterns `PODSSH_*` and `*_FILE` and `SHELL=/x` read as names, so the note says them in
  words, and `BASH_ENV` has its line in ENVIRONMENT beside SHELL (the code names `ENV` and `BASH_ENV` outright, as
  the check of each documented variable reads them).
- The plant `t108-whole-environment`: caught; `t107-accept-each-key`, made again: caught.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,741 passed, 0 failed. Clippy and rustfmt clean. The
  build on Windows: the gate's job `windows`.

The record's part of it is done (2026-11-14: `cargo todo check` and `cargo todo counts` agree; each citation was moved with its file since). Left: the run in the
build image (T-251).

2026-12-03, closed under Q88. The native runs above proved the session channel, the order of the end (bytes, exit
status or signal, EOF, close), the environment filter and the child's environment without podssh's credentials,
against russh's client and OpenSSH 9.6 (`serve_exec` 11, `serve_openssh` 7, `serve_auth` 7; the plant
`t108-whole-environment` caught). The gate that ran the build image: the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates'
suites in `rust:1-alpine`; `gate (release)` builds the static binary and runs `scripts/interop*.sh` on it). Deferred
by Q88, each by name: the planted run of `t108-whole-environment` in the build image, and the whole release check of
T-251.

# T-109: `podssh serve`: direct-tcpip into the cage

**Source:** `docs/ROADMAP.md:184-189` ("direct-tcpip into the cage").
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

An operator often needs a TCP service inside the cage: a database, a
development server, the next SSH hop. Without `direct-tcpip`, `ssh -W` and
`-J` through `podssh serve` fail with "administratively prohibited", which
tells the user nothing.

## Premise

- Read: russh refuses a channel type that has no handler: the dropped reply
  handle sends `AdministrativelyProhibited`
  (`Eugeny/russh:russh/src/lib_inner.rs`, lines 570-620). A refusal can carry
  a reason with `ChannelOpenFailure::Other`.
- Read: the dialer to reuse: `crates/podssh-ws/src/dial.rs`, lines 196-242 at `927eb24` (a time
  limit; `HTTPS_PROXY` when it is set) and
  `PodUtils/podssh:crates/podssh-ws/src/dial.rs:105-112` (loopback never through a proxy).
  The client copies a forward with half-close in
  `crates/podssh-ssh/src/forward.rs:77-157`.
- Read: in the measured sandbox, `connect()` to loopback failed with `EACCES`
  (`docs/target-environment.md:22`). Such a refusal must reach the client
  with its reason.

## Approach

1. Implement `channel_open_direct_tcpip`: dial with
   `podssh_ws::dial::dial(host, port, &ProxyChoice::FromEnvironment, limit)`.
   Do not add a second dialer.
2. On success, accept, then copy between `channel.into_stream()` and the TCP
   stream in both directions. An EOF in one direction keeps the other open,
   as `crates/podssh-ssh/src/forward.rs:77-157` does.
3. On failure, reject with code 2 (connect failed) and the dial error in
   words: the errno, or the proxy's status and reason.
4. Limits: 20 s for the dial; a stated maximum of open forwards for each
   connection, with `ResourceShortage` past it.
5. `--no-forwarding` refuses each forward (for one key: T-114). Add it to
   `crates/podssh-cli/src/flags.rs` and the manual.

Pitfalls: `direct-streamlocal@openssh.com` (AF_UNIX) stays refused here; T-040
is the client side. A host name that `check_name` refuses
(`PodUtils/podssh:crates/podssh-ws/src/dial.rs:345-354`) gets that reason, not a generic one.

## Decision

Recommendation, followed by the draft of 2026-11-13: a forward dials any host and port that the
client asks for, as OpenSSH's sshd does by default (`AllowTcpForwarding yes`, `PermitOpen any`), and
`--no-forwarding` refuses each one. Whoever holds an authorized key is the cage's owner, and with
`exec` could dial the same target with any tool of the cage; the limits of one key (`permitopen=`,
`no-port-forwarding`, `restrict`) are T-114's, and the check sits in one function
(`server::direct::check`) for it to extend. No ruling of `docs/decisions.md` limits what a server in
the cage may dial: rule 2 of `AGENTS.md` is about podssh's own way out, and this dial is the payload
that the user asked for on each channel, as the relay role's dials of its clients' targets are
(`crates/podssh-relay/src/serve/sshd.rs:11-16`). The dial is podssh's own
(`crates/podssh-ws/src/dial.rs:112-114`), so it takes the cage's proxy where one is set, and the
loopback and `NO_PROXY` go directly.

Lost: the loopback alone (a cage's services are often on another host of its network, a database
or the next hop of `-J`, and a key with `exec` passes such a limit anyway); the relay role's policy
of targets, which refuses the loopback (its clients are not its owner, and the loopback is where a
cage's own services are); a list of targets on the command line (`--permit-open`), which T-114's
`permitopen=` gives for each key, and which no user has asked for.

Bounds: 20 s for each dial (the Approach), and 256 forwards open at once on one connection, past
which one more is refused with `ResourceShortage`: a browser through `-L` opens tens of connections
at once, and 256 keeps each descriptor of a cage from one client.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_forward --test serve_auth
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::direct
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_forward_openssh --test serve_openssh --test serve_stdio
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test flag_table --test man_flag_parity --test man_json
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
sh scripts/plant-each.sh --here t109-reason-dropped
sh scripts/dev.sh check
```

crates/podssh-ssh/tests/serve_forward.rs, with russh's client over a pipe: a forward to an echo
listener of the test carries 1,000,000 bytes both ways, equal, and the target sees the client's EOF
as a half-close; a target that ends first gives its bytes, then EOF, the other way stays open for
the client's bytes, and the close follows the client's EOF; a dial to a port where nothing listens
is refused with code 2 and words that name the target and the system's reason; a port of 0 or past
65535 and a name that is no host name are refused with code 2 and why; `--no-forwarding` refuses
with code 1 and names the flag; past the bound of open forwards, `ResourceShortage`, and the place
comes back when a forward ends. Against OpenSSH's client with `podssh serve --stdio` as its
ProxyCommand, crates/podssh-cli/tests/serve_forward_openssh.rs (the gate's tests, where the image has
OpenSSH; "did not run" where a host has none): `ssh -W 127.0.0.1:PORT` to an echo carries 1,000,000
bytes each way, equal, and exits 0; `-W` to a closed port exits 255 with `connect failed: podssh
serve: ... Connection refused`; `--no-forwarding` gives `administratively prohibited` and its name,
and a command still runs; `-N -L` carries 200,000 bytes through OpenSSH's own listener; `-J` reaches a
second `podssh serve --stdio` behind a listener of the test and exits 5 with its `exit 5`. The plant
`t109-reason-dropped` (a failed dial refused with russh's fixed `Connect failed`) fails the test of
the refused dial.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. The Premise, read again at `1b5008e`:

- russh is 0.65.0 from `vendor/russh` (T-107's Correction). A `ChannelOpenHandle` that is dropped
  still refuses with `AdministrativelyProhibited` (`vendor/russh/src/lib_inner.rs:614-623`), and
  `ChannelOpenFailure::Other { code, reason }` sends its own code and words
  (`vendor/russh/src/lib_inner.rs:431-451`; the reply at `vendor/russh/src/server/session.rs:1153-1185`):
  so a refusal of code 2 with the dial's words is `Other { code: 2, .. }`, as `ConnectFailed` carries
  the fixed words "Connect failed". russh's client maps code 2 back to `ConnectFailed` and gives the
  words to its handler's `channel_open_failure` alone (`vendor/russh/src/client/encrypted.rs:604-636`),
  after it woke the opener: the test waits for them there.
- The dialer is no longer in `crates/podssh-ws/src/dial.rs` at the cited lines: `dial` is a thin call
  of `pod-proxy`'s `Dialer` (`crates/podssh-ws/src/dial.rs:112-114`, `PodUtils/podcrates:crates/pod-proxy/src/dial.rs`),
  which reads the proxy variables at each dial, sends a loopback target directly
  (`crates/podssh-ws/src/dial.rs:79-87`, `Rules::loopback_direct` of pod-proxy) and checks the name
  first. `check_name` is `pod-proxy`'s (`PodUtils/podcrates:crates/pod-proxy/src/host.rs`), re-exported
  at `crates/podssh-ws/src/dial.rs:22`; its refusal is a `DialError::InvalidTarget`, whose words
  ("invalid destination: ... is not a host name") reach the client as any dial's do. A dial's words
  are `DialError`'s own: "could not connect to HOST:PORT: Connection refused (os error 111)", the
  proxy's "refused CONNECT HOST:PORT: STATUS REASON", or "timed out after 20s".
- `crates/podssh-ssh/src/forward.rs:77-157` is the client's `-W` on stdin and stdout, not a copy
  with half-close to reuse: the server's copy is its own (`crates/podssh-ssh/src/server/direct.rs`),
  as it must tell the client's EOF from its close, which russh's channel stream reads alike; it ends
  the TCP connection when the client closes the channel, as `agent_forward::splice` ends its socket.
- Approach item 5's `crates/podssh-cli/src/flags.rs` is `crates/podssh-cli/src/flags/serve.rs` since
  T-107. `podssh serve` has no relay or node road (T-107's Done), so `--stdio` is the one way in.
- The Prove's scripts/interop-serve.sh is a test of the CLI crate, crates/podssh-cli/tests/serve_forward_openssh.rs,
  as T-107 and T-108 made theirs. It has no Dropbear and no OpenSSH sshd on fixed ports to reach,
  so `-W` reads an echo listener of the test, and `-J` reaches a second `podssh serve --stdio` behind a
  listener of the test, with OpenSSH's client at both hops; the Prove names it.
- T-108 left a test that waited for this entry: crates/podssh-ssh/tests/serve_auth.rs's
  `a_subsystem_and_direct_tcpip_are_refused_with_an_answer` is now `a_subsystem_is_refused_with_an_answer`,
  the subsystem still refused (T-112), and direct-tcpip's answers are `serve_forward`'s. The plant
  `t107-accept-each-key` has its hunk moved to the handler's new lines.
- russh's server adjusts a channel's window when the data arrives (T-108's Correction): the bytes
  for a target that reads slowly wait in the channel's queue of 100 messages, then the whole
  connection waits, as for a child's stdin; the window of each channel apart is T-118's.

## Done

Not done. Drafted 2026-11-13 on the branch `draft-t109` (no build, no test run): the forward in
crates/podssh-ssh/src/server/direct.rs (the check of the policy and the port, the bound on open
forwards, the dial on a task of its own with `podssh_ws::dial::dial` and 20 s, the refusal of code 2
with the dial's words, the copy both ways with half-close), `channel_open_direct_tcpip` in the
handler, `no_forwarding` and `max_forwards` in `Settings`; `--no-forwarding` in
crates/podssh-cli/src/flags/serve.rs and `serve.rs`; the manual's note (crates/podssh-cli/src/man/notes_serve.rs),
`docs/cli.md` ("Forwards into the cage"), a row of `docs/STATUS.md`, the tests of the Prove, the plant
`t109-reason-dropped`, and the change of T-108's test in serve_auth.rs (Correction). Results:

Merged, built and run by the main session the same day:

- `cargo test -p podssh-ssh --test serve_forward --test serve_auth`: 6 and 7 passed.
- `cargo test -p podssh-ssh --lib server::direct`: 4 passed.
- `cargo test -p podssh-cli --test serve_forward_openssh --test serve_openssh --test serve_stdio` (OpenSSH 9.6's
  client: `-W`, `-N -L`, `-J` to a second serve, the refusals): 5, 7 and 3 passed.
- The tables and the manual: `flag_table` 9, `man_flag_parity` 6, `man_json` 4, `--lib man::` 60 passed.
- The plant `t109-reason-dropped`: caught; `t107-accept-each-key` and `t108-whole-environment`, their hunks moved:
  caught.
- Clippy: `fetch_update` of the forward's count is `try_update` on Rust 1.99; then clean, and rustfmt clean.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,756 passed, 0 failed.

The record's part of it is done (2026-11-14: `cargo todo check` and `cargo todo counts` agree; each citation was moved with its file since). Left: the run in the build image (T-251).

2026-12-03, closed under Q88. The native runs above proved the forward into the cage: the policy and the port check,
the bound on open forwards, the refusal with the dial's words, and the copy with half-close, against russh's client
and OpenSSH 9.6's `-W`, `-L` and `-J` (`serve_forward` 6, `serve_forward_openssh` 5; the plant `t109-reason-dropped`
caught). The gate that ran the build image: the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates' suites in `rust:1-alpine`;
`gate (release)` builds the static binary and runs `scripts/interop*.sh` on it). Deferred by Q88, each by name: the
planted run of `t109-reason-dropped` in the build image, and the whole release check of T-251.

# T-110: `podssh serve`: a real pty when `/dev/ptmx` exists

**Source:** `docs/ROADMAP.md:190-195`, `docs/design.md:663-667`,
`docs/terminal.md:92-102`; GitHub #20 (bound every PTY wait).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

An interactive shell, `vi`, `less` and Ctrl-C need a pty on the server side.
Without one, `ssh -t` to a node gets a shell with no prompt and no job
control. Many hosts that run `podssh serve` have `/dev/ptmx`; serve must use
it there.

## Premise

- Read: russh gives `pty_request` the terminal name, the size and the modes,
  and gives `window_change_request` each new size; both expect an answer
  (`Eugeny/russh:russh/src/server/mod.rs`, lines 531-541 and 717-726).
- Read: the client sends its termios as RFC 4254 modes
  (`crates/podssh-ssh/src/terminal/unix.rs` lines 86-163 at `32bf8af`). That table is the one to
  read in reverse on the server; a second table would drift.
- Read: doctor already opens a pty to test the host
  (`crates/podssh-cli/src/doctor/unix.rs` lines 95-154 at `32bf8af`). The client continues
  without a pty when the server refuses (`crates/podssh-ssh/src/session.rs:97-112`).
- Read: the measured sandbox has no `/dev/ptmx` and no `/dev/pts`
  (`docs/target-environment.md:26`); there, T-111 applies.

## Approach

1. Move the pty code of `crates/podssh-cli/src/doctor/unix.rs` (lines 95-154 at `32bf8af`) into
   the server module, with `O_CLOEXEC`, and let doctor call it. Try
   `/dev/ptmx`, then `/dev/pts/ptmx`, at each `pty-req`; never keep the
   result for the next session. Failure: T-111, or failure until T-111 exists.
2. Apply the request's modes to the slave: move the table of
   `crates/podssh-ssh/src/terminal/unix.rs` (lines 86-163 at `32bf8af`) to a shared module and
   read it both ways. Skip a mode that the kernel refuses.
3. Size: `TIOCSWINSZ` on the master from `pty-req` and each `window-change`.
   A zero size becomes 80x24 (`docs/terminal.md:95-96`).
4. The child: `setsid`, `ioctl(TIOCSCTTY)`, the slave on descriptors 0 to 2,
   then exec, in `pre_exec`. The parent closes its copy of the slave, or the
   master never sees the end. `TERM` from the request (empty:
   `xterm-256color`, as `crates/podssh-ssh/src/terminal/mod.rs:135-140`);
   `SSH_TTY` names the slave.
5. I/O: the master is read without blocking through tokio's `AsyncFd`; output
   goes through the channel's writer (T-118). `EIO` after the child is gone
   is the end of the output, not an error.
6. The end: wait for the child, read the master to its end within a time
   limit (GitHub #20), then `exit-status` or `exit-signal`, EOF and close. A
   lost connection closes the master, and the kernel hangs up the session.
7. Unix only: on Windows a `pty-req` gets failure. Same commit: the serve
   notes, `docs/terminal.md` (the server side), `docs/STATUS.md`.

## Decision

The probe is the open of a master at each `pty-req`, and nothing else: a pair that opens is the pty
granted. Lost: a probe once at serve's start (a cage gains or loses its device while serve runs, and
the Approach asks for no cache), and a check of `/dev/ptmx`'s existence alone (a device that exists can
refuse its open, `EACCES` under a seccomp or a mount without it, or give no slave).

`Settings::ptmx`, the list of masters to try, is the test's way to see the refusal on a host that has a
pty; the command line has no flag for it. Lost: a flag `--no-pty` (no user has asked; T-114's
`no-pty` of a key is the place for it), and an environment variable (the manual's tables would gain
one that only a test reads).

On a pty, the client's EOF ends the writing alone and the master stays open, as OpenSSH's sshd keeps
the pty open at a channel's EOF; a pty has no half-close, and a `^D` sent in the client's place would
change what the program reads. A mode that the kernel refuses: the whole set is tried first, then each
mode alone, and each one refused is passed over, as the Approach asks.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_pty --test serve_exec
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib -- server:: terminal::modes
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_openssh --test serve_stdio
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- doctor:: man
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test flag_table --test man_flag_parity --test man_json
sh scripts/plant-each.sh --here t110-no-window-size
sh scripts/dev.sh check
```

crates/podssh-ssh/tests/serve_pty.rs, with russh's client over a pipe, where a pty opens on the
host ("did not run" where none does): a `pty-req` granted, then `exec`; `tty` names a slave under
`/dev`, `SSH_TTY` the same, `TERM` the request's; `stty size` gives the asked 30 by 100, 24 by 80
for a zero size, and 40 by 120 after a `window-change`; a second `pty-req` on one channel is refused;
the request's modes (ECHO off, VERASE 8, VINTR 3) read back from `stty -a`; Ctrl-C written to the
pty ends `sleep 25` by SIGINT within 20 s; stdout and stderr come as one stream, with the pty's CR
LF; 20,000 lines come whole before `exit-status`, EOF and close, after the client's EOF.
crates/podssh-ssh/tests/serve_exec.rs keeps the refusal on any host: a master that is missing
(`Settings::ptmx`) refuses the pty, and the command runs on pipes. The unit tests: the table of the
modes read both ways (`terminal::modes`), the probe and the size and modes on a real pair
(`server::pty`), `TERM` and `SSH_TTY` over serve's own (`server::env`). Against OpenSSH's client with
`podssh serve --stdio` as its ProxyCommand, crates/podssh-cli/tests/serve_openssh.rs: where a pty
opens, `ssh -tt` gets a terminal, 80x24 (OpenSSH sends a zero size with no local terminal), the
client's `TERM`, and Ctrl-C ends `sleep 25`; where none opens, the refusal and 255. The plant
`t110-no-window-size` (no `TIOCSWINSZ` at the request) fails the size check. In the build image
(T-251): `scripts/interop-pty.py` with a mode for `podssh serve --stdio` (resize, `vi`, `less`, `top`,
`~.`) and the `-tt` cases of `scripts/interop.sh:422-450` against serve.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. The Premise, read again at `32bf8af`:

- russh is 0.65.0 from `vendor/russh` (T-107's Correction): `pty_request` and
  `window_change_request` are at `vendor/russh/src/server/mod.rs:735-747` and
  `vendor/russh/src/server/mod.rs:921-931`, and both still answer nothing by default. A
  `window-change` asks for no reply, so the handler sends none.
- The client's table of modes was at `crates/podssh-ssh/src/terminal/unix.rs` lines 86-163 at
  `32bf8af`; it is now `crates/podssh-ssh/src/terminal/modes.rs` (Approach item 2), one table that the
  client encodes its termios with and the server applies to the slave, and the client's
  `pty_modes_of` calls it. The doctor's probe was at `crates/podssh-cli/src/doctor/unix.rs` lines
  95-154 at `32bf8af`; it is now `podssh_ssh::server::pty` (`crates/podssh-ssh/src/server/pty.rs:62-123`),
  and the doctor's line `pty` calls it with the same words. The probe opens each master by path
  (`/dev/ptmx`, then `/dev/pts/ptmx`) where doctor called `posix_openpt`, which opens `/dev/ptmx` alone.
- The client's answer to a refused pty moved: since T-664 it may read the answer after the session's
  request (`crates/podssh-ssh/src/session.rs:103-112`); it still runs without a pty after a refusal.
- `TERM`'s default is `crates/podssh-ssh/src/terminal/mod.rs:135-140` now.
- Approach item 1's "Failure: T-111, or failure until T-111 exists": until T-111 the refusal stays, as
  T-108 made it; this entry does not do T-111.
- The Prove's crates/podssh-ssh/tests/serve_pty.rs drives a real pty through the server with russh's
  client (as T-108's serve_exec.rs does), and OpenSSH's `-tt` runs in crates/podssh-cli/tests/serve_openssh.rs,
  where the test of T-108 that held the refusal now holds the grant where a pty opens; the refusal
  through OpenSSH runs where none opens, and on each host in serve_exec.rs with a missing master.
  `scripts/interop-pty.py`'s mode for serve (`vi`, `less`, `top`, `~.`) needs the build image (T-251).

## Done

Not done. Drafted 2026-11-13 on the branch `draft-t110` (no build, no test run): the probe and the
pty in crates/podssh-ssh/src/server/pty.rs (the masters tried by path, the slave, the size with a zero
one as 80x24, the modes through the shared table with each refused mode passed over, `TERM`'s
default); the child on the pty in crates/podssh-ssh/src/server/pty_child.rs (`Granted`, the slave on
descriptors 0 to 2 with `setsid` and `TIOCSCTTY`, the master read and written through tokio's
`AsyncFd`, `EIO` as the end); the table of modes in crates/podssh-ssh/src/terminal/modes.rs, read both
ways, with the client's `pty_modes_of` on it; `child.rs` split into the command, the spawn on pipes
and `Running::finish`, which both spawns share; the channel's input as any writer (`channel.rs`);
`pty_request` and `window_change_request` in the handler; `Settings::ptmx`; `env::with_tty`;
`podssh doctor`'s line `pty` on the same probe; the manual's note (crates/podssh-cli/src/man/notes_serve.rs),
`docs/cli.md` ("A pty (T-110)"), `docs/terminal.md` (the server side of `pty-req`), a row of
`docs/STATUS.md`, the tests of the Prove and the plant `t110-no-window-size`. Results:

Merged, built and run by the main session the same day:

- `cargo test -p podssh-ssh --test serve_pty --test serve_exec`: 6 and 11 passed, three runs, once
  `ctrl_c_on_the_pty_interrupts_the_command` presses Ctrl-C again each second until the channel closes: under the
  suite's load the first Ctrl-C landed while bash had forked the sleep and not yet exec'd it, when the child still
  runs bash's handler, and bash waited the 25 s of the sleep before it ended by INT (a race of the test's shell; run
  alone it passed in 0.05 s).
- `cargo test -p podssh-ssh --lib`: 377 passed.
- `cargo test -p podssh-cli --test serve_openssh --test serve_stdio --test serve_forward_openssh` (OpenSSH 9.6's
  client, a pty granted here): 9, 3 and 5 passed.
- `cargo test -p podssh-cli --lib -- doctor:: man`: passed once `SSH_TTY`, which serve sets now, has its line in
  ENVIRONMENT, beside TERM; that row took `facts.rs` past 500 lines, so the rows of the terminal, the pager, the
  editor and the shell are `crates/podssh-cli/src/man/facts/terminal.rs`. `flag_table`, `man_flag_parity`,
  `man_json`, `man_page`: passed.
- The plant `t110-no-window-size`: caught (`a_pty_is_granted_and_the_command_sees_a_terminal`).
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,773 passed, 0 failed. Clippy clean; rustfmt reflowed
  `channel.rs` and `terminal/modes.rs`. The build on Windows: the gate's job `windows`.

The record's part of it is done (2026-11-14: `cargo todo check` and `cargo todo counts` agree; each citation was moved with its file since). Left: the run in the build image (T-251): `scripts/interop-pty.py` against serve and the `-tt` cases of
`scripts/interop.sh`.

Drafted 2026-12-03 for that run (no build, no run in the draft): `scripts/interop-servepty.py`, a harness of its own
(prefix `servepty`, 28 checks, a floor of 28 in `scripts/interop-baseline.txt`), because the ids of one file of the
baseline share one prefix and `scripts/interop-pty.py` is near its 500 lines. It starts `podssh serve --listen
127.0.0.1:0` with a throwaway host key, the test key as its one `--authorized-key` and `--shell /bin/sh`, and reads
the port from serve's line. Then OpenSSH's `ssh -tt` and podssh's `podssh ssh --direct -t`, each from a local pty,
get the checks of `interop-pty.py`: a shell, 40x100 at `stty size`, a resize to 50x120, Ctrl-C, `vi`, `less`, `top`,
exit 7, the local terminal restored, and `~.` (255, the terminal restored). Then the `-tt` cases of
`scripts/interop.sh:422-450` through pipes, with each client: `tty` names a slave under `/dev`, Ctrl-C ends `sleep
30` (exit 9), `vi` saves a file. Last, SIGTERM ends serve within 10 s. Each wait has a time limit; the harness's
bound (`SERVEPTY_LIMIT`, 600 s) sends TERM, and the driver then stops serve and its ptys and removes its directory.
`scripts/interop-servepty.sh` (a support file) runs it as the part `servepty` of `scripts/interop.sh`. The plant
`t110-no-window-change` (serve takes a `window-change` and leaves the pty's size) must fail
`servepty.openssh.resize` and `servepty.podssh.resize`. `docs/development.md` (the gate's item 7) names the harness.

Merged, built and run by the main session on 2026-12-03 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1's client, a pty
granted on the host):

- `python3 scripts/interop-servepty.py target/debug/podssh KEY WORKDIR`, the driver alone with a throwaway ed25519
  key (`ssh-keygen -q -t ed25519 -N ''`): 28 ok, 0 FAIL, exit 0.
- `cargo todo interop` (the ids of the scripts against the baseline): "841 ids of 65 harnesses meet
  scripts/interop-baseline.txt", exit 0.
- The plant `t110-no-window-change`, applied by hand to the tree, rebuilt and the driver run again: exactly
  `servepty.openssh.resize` and `servepty.podssh.resize` failed (rows 24, columns 80 at `stty -a`), 26 ok, exit 1;
  then reverted.
- Left (the build image, which Q88 defers): `INTEROP_ONLY=servepty sh scripts/interop.sh target/debug/podssh` (the
  script installs its tools with `apk`) and `sh scripts/plant-each.sh t110-no-window-change`.

# T-111: `podssh serve` with no `/dev/ptmx`: the line discipline, and Ctrl-C to the child's process group

**Source:** `docs/ROADMAP.md:190-195`, `docs/design.md:663-667`,
`docs/decisions.md:125`; GitHub #20 (fux line-discipline notes).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

The measured cage has no `/dev/ptmx` (`docs/target-environment.md:26`). There
a shell on pipes gives no echo, no editing and no prompt, and Ctrl-C reaches
nothing. Only the server side can turn Ctrl-C into a signal for the child's
process group (`docs/design.md:663-667`). Without it, a user cannot stop a
command, and the session must end.

## Premise

- Read: `PodUtils/podssh:crates/podssh-terminal` holds podbox's echo, editing and history
  rules (`docs/terminal.md:178-216`), and reports Ctrl-C and Ctrl-\ as
  `Event::Signal` (`PodUtils/podssh:crates/podssh-terminal/src/echo.rs:421-423`). No command
  uses it, and it has the defects T-125 to T-129, which come first.
- Read, at `cb94460`: the crate refuses to add `\r` before `\n`
  (`PodUtils/podssh:crates/podssh-terminal/src/echo.rs` lines 31-37,
  `PodUtils/podssh:crates/podssh-terminal/src/passthrough.rs:56-74`). Here the child writes
  to a pipe and the client's terminal is raw: the case where a lone `\n`
  must become `\r\n` (`docs/terminal.md:271-274`).
- Read: a signal to the group also stops a shell that does not catch it
  (`PodUtils/podssh:crates/podssh-terminal/src/session.rs:36-46`). Not measured yet: which
  shell mode survives.

## Approach

1. Selection: when the pty probe of T-110 fails, or with `--pty line`
   (values `auto`, `line`, `no`), answer the `pty-req` with success and run
   the session through `podssh-terminal` in serve (the server facts of
   T-125). Add the C-free crate to `crates/podssh-ssh/Cargo.toml`.
2. The child: pipes, its own session (`setsid`), so its group id is its pid.
   Start the shell so that SIGINT to the group stops the foreground command
   and not the shell. Measure `sh -i` with an empty `PS1` (an interactive
   shell catches SIGINT; its children get the default) with BusyBox `sh`,
   `dash` and `bash`. The discipline prints the prompt.
3. Keys from the channel go to `Session::on_local_bytes`: `ToRemote` to the
   child's stdin, `ToLocal` to the channel, `Signal(Int)` and `Signal(Quit)`
   to `kill(-pgid, SIGINT)` and `kill(-pgid, SIGQUIT)`, `Eof` closes stdin.
4. The child's output: a lone `\n` becomes `\r\n`; output during an edit
   redraws the line (T-129). The width comes from `pty-req` and
   `window-change` (T-126).
5. A full-screen program cannot run without a tty. When a submitted line
   starts with `vi`, `less`, `top` or `nano`, write one line on stderr
   ("needs a pty; this host has no /dev/ptmx"), then run it. T-248 studies
   how serve gives such programs a tty.
6. A `signal` request goes to the same group (T-108). Same commit:
   `docs/terminal.md`, the serve notes, `docs/STATUS.md`.

## Decision

- **The shell survives Ctrl-C by a trap, not by `-i`.** pod-term's cooked mode assumes a shell that prints no
  prompt (the discipline draws `$ `), as podvm's server runs it; an interactive shell (`sh -i`) prints its own
  prompt on its stderr and reads rc files that may set one. So the login shell runs non-interactive on its
  pipes, and serve's first line to it is `trap : INT QUIT`: a caught signal is the default again in the
  shell's children, so SIGINT to the group ends the command and the shell goes on (measured on dash and
  bash). Lost: `sh -i` with an empty `PS1` (a prompt of each shell's own, and rc files), and SIGINT to the
  foreground command alone (a pipe has no foreground group to read).
- **`--pty auto|line|no`**, default `auto`: the real pty, a devpts instance (T-775), then the line discipline;
  `line` for a test on a host that has a pty; `no` the refusal of T-110. As for T-775, a test's own `ptmx`
  leaves the fallback off unless the test asks for it, so that the refusal stays testable.
- **The child's stdin is fed by a task of its own** (128 lines), so a child that reads nothing holds no key
  of the client and no output.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_line
sh scripts/dev.sh check
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

The test file crates/podssh-ssh/tests/serve_line.rs uses `--pty line`: Ctrl-C
ends `sleep 30` within 5 s, the next line runs, and output lines end in CR
LF. The gate runs the same through OpenSSH's `ssh -tt`, in the shape of
`scripts/interop.sh:431-440`: `AFTER-5` and exit 9 within 15 s. In the box
(no `/dev/ptmx`), a new step drives `podssh serve --stdio` with
`podman exec -i` from OpenSSH on the host. A planted serve that signals the
shell's pid and not its group fails the 15 s check.

## Correction

2026-10-09 (T-129): the crate now writes the child's output in the cooked
mode itself: each `\n` becomes `\r\n`, and output during an edit is written
around the line (`Session::on_remote_bytes`). So the second Premise no
longer holds, and step 4 is the crate's: serve passes the child's output to
`Session::on_remote_bytes`, and adds no `\r`. Each byte for the client
goes that way, the child's stderr and the line of step 5 included, or the
discipline's count of the screen is wrong.

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-05. `podssh-terminal` left this tree: its code is `pod-term` of PodUtils/podcrates, taken by
the git tag `v0.1.0` (T-684; `crates/podssh-cli` depends on it). Each `podssh-terminal` of this
entry reads `pod-term`, and a path under `PodUtils/podssh:crates/podssh-terminal/` is
`PodUtils/podcrates:crates/pod-term/` now, with its own line numbers. The echo discipline,
`Event::Signal`, the passthrough and the ring of T-221 are there. Rule Q3 holds: a change of the
terminal code is done in PodUtils/podcrates (or asked as an issue there), and podssh takes it by the
next tag. Approach item 1 reads: serve takes `pod-term` as a dependency of `podssh-ssh` (the "C-free
crate" is no rule now), and the Prove's tests of the discipline itself run in PodUtils/podcrates
(`cargo test -p pod-term`); `serve_line` stays podssh's.

## Done

Partial, 2026-11-13. `crates/podssh-ssh/src/server/line.rs`: a pty request that no pty serves (with `--pty
auto`, or always with `--pty line`) is granted as a `LineGrant` (the request's `TERM`, size and `IUTF8`);
the program then runs on pipes in a session of its own, with no `SSH_TTY`, and one task is its discipline:
pod-term's `Session` in the cooked mode reads the client's bytes (an in-memory pipe that the channel's
reader writes, so T-118's window holds), the child's stdout and stderr (each pumped into a pipe of its
own), the window changes, and the pause that closes a key left open (`IDLE`); its `ToLocal` go to the
channel as one stream, `ToRemote` to the child's stdin, `Signal` to the group as SIGINT or SIGQUIT, `Eof`
closes stdin. A login shell gets `trap : INT QUIT` first, and the prompt. A submitted line that starts a
program that draws on a tty gets a note through the discipline, then runs. `Settings::pty` (`PtyMode`) and
`podssh serve --pty`; `pod-term` is a dependency of `podssh-ssh` (Unix) at the tag of every podcrates crate;
the manual (`notes_serve.rs`, the flag's row) and `docs/cli.md` say so.

- `cargo test -p podssh-ssh --test serve_line`: 4 passed, three runs in three: the prompt, the echo, the
  output's lines in CR LF (no lone LF), `exit 9` as status 9; Ctrl-C ends `sleep 30` and the shell goes on
  (`AFTER-130`) on `/bin/sh` (dash), `/bin/dash` and `/bin/bash`, 1.2 to 2.1 ms after the key; a note for
  `less`; a command with `TERM` and no tty.
- `cargo test -p podssh-cli --test serve_line_openssh` (OpenSSH 9.6p1's `ssh -tt`, serve its ProxyCommand,
  the keys one after another as typed): `AFTER-130` and exit 9 in 4.1 s, within the Prove's 15 s.
- The plant `t111-signal-to-the-shell` (SIGINT to the shell's pid, not its group): caught.
- `cargo test -p podssh-cli --lib man`: 100 passed; `--test man_page --test man_flag_parity --test
  man_json`: passed. Clippy as the gate runs it on gnu and musl: clean; `cargo check --target
  x86_64-pc-windows-gnu`: clean; rustfmt: clean.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,856 passed, none failed.

The box's step, 2026-11-13: `BOX_RUN=line sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh`
(the binary of `scripts/box/build-podssh.sh`), exit 0: the box keeps running after its probe, and
`scripts/box/line-session.sh` on the host runs OpenSSH 9.6p1's `ssh -tt` into `podssh serve --stdio` in the box
through `podman exec -i`; with no `/dev/ptmx` and `unshare` refused there, serve took the line discipline by
itself (`--pty auto`), with the box's busybox `sh`: `AFTER-130` after Ctrl-C, and exit 9, in 12 s (11 s of them
the script's own pauses), within the Prove's 15 s.

The gate of `dfebaf0` (Linux, `gate (ssh)`) failed once in `the_prompt_the_echo_and_a_line_s_output_in_cr_lf`: the
shell's two `echo`s came in two reads, and the discipline drew the prompt again between them, so the test's one
needle `one\r\ntwo\r\n` never matched; it looks for each line on its own now. 5 runs in 5 passed.

Left: the Prove's `sh scripts/dev.sh check` (the build image, T-251; CI's gate runs the same at each push).

2026-12-03, closed under Q88. The native runs above proved the line discipline where no pty opens: the echo, the lines
in CR LF, Ctrl-C to the child's group with the shell going on, and the note for a program that draws on a tty, against
russh's client, OpenSSH 9.6's `ssh -tt` and the Podman box with no `/dev/ptmx` (`serve_line` 4, `serve_line_openssh`
passed, `BOX_RUN=line` exit 0; the plant `t111-signal-to-the-shell` caught). The gate that ran the build image:
the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates' suites in `rust:1-alpine`; `gate (release)` builds the static binary
and runs `scripts/interop*.sh` on it). Deferred by Q88, each by name: the planted run of `t111-signal-to-the-shell` in
the build image, and the whole release check of T-251.

# T-112: An SFTP server in `podssh serve`

**Source:** `docs/ROADMAP.md:196`, `docs/design.md:668-672`; GitHub #20
(tty7 issue #1126: bound every SFTP wait); GitHub #21 (bssh pipelined SFTP).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A cage has no `sftp-server`, `scp` or `rsync`, so files cannot move in or out
with standard tools. OpenSSH's `sftp`, and `scp` in its SFTP mode (the
default since OpenSSH 9.0), need an SFTP subsystem on the server.
`podssh cp` needs one too (T-134).

## Premise

- Read: no SFTP code exists, and `Cargo.lock` has no `russh-sftp`.
  `docs/ROADMAP.md:196` names `russh-sftp` for the client and the server.
- Read: russh gives a channel as a byte stream (`Channel::into_stream`), and
  `subsystem_request` must answer (`Eugeny/russh:russh/src/server/mod.rs`,
  lines 686-696 at `22c3b88`).
- Read: the client reaches an SFTP subsystem already: `-s sftp` gets
  `SSH_FXP_VERSION` from OpenSSH's `sftp-server` (`scripts/interop.sh:365-373`).
- Read in the report of GitHub #20, not verified here: tty7 issue #1126 is an
  SFTP wait that did not end; GitHub #15 is the same class in podssh.

## Approach

1. Add `russh-sftp` to `crates/podssh-ssh/Cargo.toml`, with a pinned version
   and a permissive license (podssh is 0BSD). Record the size cost in
   `docs/STATUS.md`.
2. `subsystem_request("sftp")`: success, then run the SFTP server on
   `channel.into_stream()`. Each other name gets failure.
3. A file-system handler in crates/podssh-ssh/src/server/sftp/: relative
   paths start at `HOME`, as OpenSSH's `sftp-server` does. Support open,
   read, write, close, stat, lstat, fstat, setstat, opendir, readdir,
   remove, mkdir, rmdir, rename, realpath, readlink and symlink, and the
   extensions `posix-rename@openssh.com` and `fsync@openssh.com` for T-134.
4. Invariants: each file-system call runs on a blocking thread with a time
   limit; past it, the reply is a failure with the reason, and the handle
   closes (a FIFO or a dead mount must not stop the session). At most 256
   handles and 256 KiB for each read; the memory of a session is bounded.
5. A cage has no chroot (`docs/target-environment.md:19`): the server reaches
   what the process user reaches. Say so in the manual.
6. `scp -O` (the old protocol) runs `scp -t` by exec and needs an `scp`
   program in the cage. Say that it fails with 127 there.

## Decision

Recommendations, followed by the draft of 2026-11-13; no ruling of `docs/decisions.md` touches them.

- **The wire is russh-sftp's packets, the loop is podssh's.** The server decodes and encodes with
  russh-sftp 3.0.1's `Packet` (the crate of the client, T-133), and reads the stream, answers and ends
  in its own loop (`crates/podssh-ssh/src/server/sftp/mod.rs`). Lost: the crate's own server loop
  (`russh_sftp::server::run`), which spawns a task of its own, goes on reading after a read that failed
  with anything but an end of file (a loop of warnings with no end), never closes the channel, and
  answers a packet past its limit with no way to find the next one; a codec of podssh's own, which would
  be a second copy of the client's.
- **Each call on the file system runs on a thread of the session's own, within 20 s.** A call past its
  limit is left on its thread, the reply says so, the handle that it used is closed, and the next call
  runs on a new thread; a session that left 8 ends, so that a client cannot make threads without
  bound. Lost: tokio's blocking pool, whose runtime waits at its end for each blocking task, so that a
  FIFO with no writer would hold serve's exit; a thread for each call, which costs a thread for each
  read of a large copy. 20 s is under the 30 s that podssh's client waits for a reply that carries no
  data (`crates/podssh-ssh/src/sftp/mod.rs`, `METADATA_WAIT`), so that the client reads the reason, not
  its own time limit; a test gives a shorter one (`Settings::sftp_limit`).
- **The extensions are `posix-rename@openssh.com` and `fsync@openssh.com`, which the Approach names,
  and `limits@openssh.com`.** The third costs a reply of 32 bytes and lets each client read and write
  255 KiB at a time instead of the 32 KiB that it takes without it (OpenSSH's `sftp` and podssh's own).
  Lost for now: `statvfs@openssh.com`, `hardlink@openssh.com`, `copy-data` and `expand-path@openssh.com`,
  which no client of the Prove needs; a client that asks gets "unsupported" with the name.
  `users-groups-by-id@openssh.com` and the owners' names in a listing need the passwd database, which
  serve never reads (`docs/cli.md`, the shell of `podssh serve`): a listing names owners by number.
- **Version 3's rename never goes over a name that exists**, as the draft says: an lstat of the new name,
  then rename(2). Lost: `sftp-server`'s link and unlink for a regular file, as a hard link fails on some
  file systems and in some cages, and its fallback has the same window between the check and the rename.
- **`--no-shell` leaves SFTP served.** The flag says that serve runs no command and no shell, and SFTP
  runs no program; the limits of one key (`restrict`, a forced command) are T-114's. Lost: a refusal of
  SFTP under `--no-shell`, which no user asked for and which would leave a cage that runs no shell with
  no way to move a file.
- **Requests are answered one at a time, in their order**, as `sftp-server` answers them; a client's
  requests in flight wait in the channel's queue. Windows refuses the subsystem with a line, as
  `podssh serve` serves on a Unix host only.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::sftp
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_sftp --test serve_auth --test serve_exec
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_sftp_openssh --test serve_openssh --test serve_stdio
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test flag_table --test man_flag_parity --test man_json
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
sh scripts/plant-each.sh --here t112-write-drops-last-byte
sh scripts/dev.sh check
```

The unit tests of `crates/podssh-ssh/src/server/sftp/` write and read the packets as bytes over a
pipe: the version reply (3, with the three extensions, to a client that asks for 6); a request before
the version request, and a second one, end the session; an unknown type and a packet that does not
parse are answered with their id (unsupported, bad message) and the session goes on; a length past
256 KiB ends it; a missing file is "no such file" with its name and the system's words; a relative path
and `realpath` of `.`, of an empty path and of a file to be made start at HOME; a read of 1 MiB is cut
to 255 KiB and a read at the end is EOF; 256 handles, then a failure that names the bound, and a close
makes room; a FIFO with no writer fails within its limit and an lstat of it follows; symlink takes the
target first; rename keeps an existing name and `posix-rename@openssh.com` replaces it; `limits` names
the four bounds; and a session of podssh's own client (a megabyte up and back, fsync, mkdir, rename,
a listing of `.`, `..` and the file, setstat, remove, rmdir); the worker leaves a stuck call and serves
the next on a new thread. crates/podssh-ssh/tests/serve_sftp.rs runs podssh's client over russh's
client and a pipe of 4 MiB to `serve_with` (T-772): 5,000,000 bytes up, on disk under HOME and back with
equal SHA-256 digests; mkdir with its mode, posix-rename, a link, a listing with its `ls -l` line,
setstat of the times, remove and rmdir; the codes of a missing name (2), a directory that is not empty
(4) and, not as root, a file of mode 000 (3); the bound of handles; a FIFO within a limit of 1 s, and
the session goes on. serve_auth.rs's `a_subsystem_is_refused_with_an_answer` asks for another name than
`sftp`. Against OpenSSH, crates/podssh-cli/tests/serve_sftp_openssh.rs ("did not run" where a host has no
`sftp` or `scp`): `sftp -b` with `podssh serve --stdio` as its ProxyCommand puts and gets 5,000,000
bytes with equal digests, then mkdir, rename, `ls -l` (the server's line), rm and rmdir, and nothing is
left under serve's HOME; `rmdir absent` exits 1 with "No such file"; `scp` up and down with equal
digests. The plant `t112-write-drops-last-byte` (a write that drops its last byte and answers OK) fails
the test of the whole file.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. The Premise, read again at `32bf8af`:

- `Cargo.lock` has russh-sftp 3.0.1 since T-133 (`crates/podssh-ssh/Cargo.toml:40`), and podssh has
  an SFTP client (`crates/podssh-ssh/src/sftp/mod.rs`). So Approach item 1 adds no crate: the server
  takes the client's russh-sftp for its packets, and `bytes` (at the version that the tree builds for
  russh-sftp and russh) becomes a direct dependency for the codec's buffer type; the size cost is
  measured on the release binary.
- russh is 0.65.0 from `vendor/russh` (T-107's Correction): `subsystem_request` is at
  `vendor/russh/src/server/mod.rs:890-897`, and its default sends no reply, so the handler answers
  each name (success for `sftp`, failure for each other).
- russh-sftp's `Channel::into_stream` (Approach item 2) does not fit serve: each session channel is
  split at its open, and a task reads it from then on (T-108, `crates/podssh-ssh/src/server/channel.rs`).
  The task gives its data to a writer that a program or the SFTP server takes: a child's stdin, or one
  end of a pipe in the process whose other end the server reads; the replies go out through the
  channel's writing half, and the server sends EOF and close when the client's EOF ends its input.
- The client side (`scripts/interop.sh:364-373`) holds as read: `-s sftp` gets `SSH_FXP_VERSION`
  from OpenSSH's `sftp-server`.
- russh-sftp reads each path as text: a request whose path is not UTF-8 is a bad message, and a name
  in a listing that is not UTF-8 has U+FFFD in place of each bad byte, as the client's module says.
- The Prove's scripts/interop-serve.sh is a test of the CLI crate, crates/podssh-cli/tests/serve_sftp_openssh.rs,
  as T-107 to T-109 made theirs; `scp -O` (Approach item 6) is in the manual's note, not in a test, as
  the test host has `scp` and the cage's 127 needs a cage without one.

## Done

Not done. Drafted 2026-11-13 on the branch `draft-t112` (no build, no test run): the server in
crates/podssh-ssh/src/server/sftp/ (the loop and its bounds in mod.rs, the answers and the handles in
answer.rs, the file-system calls in fs.rs, the session's thread in worker.rs, the unit tests in
tests.rs); `subsystem_request` in the handler; the reading task's writer made general
(`crates/podssh-ssh/src/server/channel.rs`); `sftp_limit` in `Settings`; `bytes` in
crates/podssh-ssh/Cargo.toml and `Cargo.lock`; the manual's note (crates/podssh-cli/src/man/notes_serve.rs),
`docs/cli.md` ("SFTP (T-112)"), a row of `docs/STATUS.md`, the tests of the Prove, the plant
`t112-write-drops-last-byte`, and serve_auth.rs's test of a refused subsystem moved to another name.
Results:

Merged, built and run by the main session the same day, beside T-110's pty (drafted from the same base; both
generalised the channel's input, kept as T-110's `Input` with `give_input` for SFTP), with three repairs:

- `cargo test -p podssh-ssh --lib server::`: 34 passed, once the unit tests read a reply's id themselves:
  russh-sftp's `Packet::get_request_id` reads requests alone and gives 0 for each reply, so each test that asked
  for its id failed though the server's replies carried it.
- `cargo test -p podssh-ssh --test serve_sftp --test serve_auth --test serve_exec --test serve_pty`: 5, 7, 11 and 6
  passed. Repaired: `the_open_handles_are_bounded` took only the server's refusal of the 257th handle, but podssh's
  own client reads the bound of `limits@openssh.com` and refuses it first; either refusal is the bound held.
- `cargo test -p podssh-cli --test serve_sftp_openssh` (OpenSSH 9.6's `sftp -b` and `scp`): 3 passed, after a
  defect of the server: it closed the sftp channel with no `exit-status`, so OpenSSH's ssh said `Exit status -1`
  and scp exited 1 after a whole copy. The session now sends 0 at a clean end and 1 at an end on an error, as
  sftp-server's exit does under sshd. `serve_openssh`, `serve_stdio`, `serve_forward_openssh`: 9, 3 and 5 passed.
- The tables and the manual: `flag_table` 9, `man_flag_parity` 6, `man_json` 4, `man_page` 11, `--lib man` 100.
- The plant `t112-write-drops-last-byte`: caught; `t110-no-window-size` and `t107-accept-each-key`: caught.
- Clippy: `Worker::limit` unused (removed) and a mode of 0 written `0o0`; then clean, and rustfmt clean.
- The size of the release binary: not measured here (no release build); russh-sftp was in the binary already
  (T-133), so the server adds its own code alone.

Left after the merge: `cargo todo remap` on each cited file that the draft changed
(`crates/podssh-ssh/src/server/handler.rs`, `crates/podssh-ssh/src/server/mod.rs`,
`crates/podssh-ssh/src/server/channel.rs`, `crates/podssh-ssh/Cargo.toml`, `docs/cli.md`,
`docs/STATUS.md`) and `cargo todo counts`; the run in the build image (T-251).

2026-11-13, after the gate of `f335255` failed on three jobs: the server's `sftp` module was built on
Windows (its Unix calls; now `#[cfg(unix)]`, as the handler's refusal there already was), `libc::time_t`
is deprecated on musl (the time now cast to the field's own type), and the tests of the server left
their scratch directories in the temporary directory (each now removed as its test's thread ends).
`cargo check --target x86_64-pc-windows-gnu -p podssh-ssh -p podssh-cli --all-targets`: clean; clippy on
`x86_64-unknown-linux-musl` as the gate runs it: clean; `cargo test -p podssh-ssh --test serve_sftp`
and `--lib -- sftp`: 5 and 30 passed, no `podssh-*` left in `/tmp`.

2026-12-03, closed under Q88. The native runs above proved the SFTP server: the loop and its bounds, the answers and
the handles, the file-system calls, and the exit status of the session, against russh-sftp and OpenSSH 9.6's `sftp -b`
and `scp` (`serve_sftp` 5, `serve_sftp_openssh` 3, `--lib server::` 34 passed; the plant `t112-write-drops-last-byte`
caught). The gate that ran the build image: the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates' suites in `rust:1-alpine`;
`gate (release)` builds the static binary and runs `scripts/interop*.sh` on it). Deferred by Q88, each by name: the
planted run of `t112-write-drops-last-byte` in the build image, and the whole release check of T-251.

# T-113: M5 exit: a usable shell and 200 MiB each way from a sealed sandbox

**Source:** `docs/ROADMAP.md:205-209` (the exit criteria of M5).
**Category:** measurement
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

M5 ends with a measurement on a real host, not with passing unit tests. The
criterion: from a sealed sandbox (no ptmx, no passwd, no bind), an operator
gets a shell where `vi`, `less` and Ctrl-C work, and copies 200 MiB in and
out with matching digests.

## Premise

- Read: `podssh serve` runs in the sandbox as a node (T-107 on the runner of
  T-079), and the operator connects through the relay (T-084).
- Read: `vi`, `less` and `top` need a real pty (`docs/terminal.md:257-261`).
  The measured sandboxes have no `/dev/ptmx` (`docs/target-environment.md:26`,
  `docs/STATUS.md:545`). With no pty device, no podssh code can give the child
  a tty: shims are excluded (`docs/decisions.md:124`).
- Read: one relay session carries 64 MiB, both directions together
  (`docs/relay.md:816`; measured: `docs/STATUS.md:553`). 200 MiB each way
  needs the new sessions of T-137.
- Read: the box matches the sandbox, except the `EACCES` on loopback
  `connect()` (`scripts/test_in_box.sh:67-74`).

## Approach

1. Preconditions: T-107 to T-112, T-117, T-118, T-222, T-248 (with the work
   that it names) and T-133 to T-138 are done.
2. In the box first: a new step in `scripts/test_in_box.sh` starts
   `podssh serve NAME` in the box, and the host connects as the operator
   through the live relay.
3. The shell: `vi`, `less` and Ctrl-C work through the tty that T-248 gives
   where `/dev/ptmx` is missing (see Decision). Ctrl-C stops `sleep 30`, and
   the session continues.
4. The copy: 200 MiB of random data in, then out, with `podssh cp`. Compare
   SHA-256 at both ends, and count the relay sessions used.
5. Then the operator's real sandbox, with the same steps (the procedure of
   T-001).
6. Record each result with its date and command in `docs/STATUS.md`.

## Decision

Ruling of the operator (Q11, 2026-10-08): the exit criterion stays as it is,
with `vi`, `less` and Ctrl-C in a sealed sandbox. T-248 decides how a tty
exists where `/dev/ptmx` is missing, and this entry measures with the route
that T-248 chooses.

## Prove

```sh
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
grep -n 'podssh serve' docs/STATUS.md
```

The box run exits 0 when each serve step passes: `vi`, `less`, Ctrl-C, the
session that continues, and two 200 MiB copies with equal digests. The grep
shows the rows recorded for the box and for the real sandbox, with their
dates.

## Blocker

The operator's agents, in the operator's real sandbox (step 5; T-001's way): `sh scripts/m5-in-sandbox.sh
PODSSH` there, with a binary of `main` at or after the commit of this entry, and its output in their report.
No session of podssh reaches that sandbox. The script runs both ends there, each byte through its proxy to the
live relay, and prints one line for each step; the box and this cloud container passed it (Correction,
2026-11-14).

## Correction

The premise that no podssh code can give the child a tty where `/dev/ptmx` is
missing is too strong. The operator allows two routes, each after a probe at
run time (Q11, 2026-10-08), and T-248 studies them. The ban on `LD_PRELOAD`
stays (`docs/decisions.md:124`).

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-14. The blocker ended with the take of podcrates `v0.41.0` and T-776's route 2a. It said: The Prove's `vi` and `less` need a tty in the box, which has no `/dev/ptmx` and refuses `unshare` (T-778), as the real sandboxes do: only route 2 of T-248 gives one there (T-776, T-777), and those wait for PodUtils/podcrates to give `pod-term` a line discipline that follows a termios (COORD-055, #232; podcrates' entry 539, in work). Once podssh takes that tag and T-776 is done, this entry opens again.

2026-11-14. Steps 1 to 4 and 6 are done; step 5 waits for the operator (Blocker). The preconditions hold:
T-107's `podssh serve NAME` (done on this date, beside its run in the build image), T-776's tty that serve
answers where no pty opens (done), and T-133 to T-138. `scripts/test_in_box.sh` has the step `BOX_RUN=m5`: the
box makes the pair m5 and runs `podssh serve m5 --pty notify --shell /bin/sh --authorized-key KEY` as its
node, through the box's proxy and the live relay, and this host is the operator
(`scripts/box/m5-session.sh`); the pair is revoked at the end. `scripts/m5-in-sandbox.sh` runs both ends in
one host, for the real sandbox.

- `BOX_RUN=m5 sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh` (the binary of
  `scripts/box/build-podssh.sh`), exit 0, in the box that matches the sandbox (no `/dev/ptmx`, `unshare`
  refused, no bind, no DNS, uid 0 with no name): `podssh ssh -tt node://box@m5` with the keys typed one after
  another gave `TTY-YES-24x80`, `AFTER-130` (Ctrl-C ended `sleep 30`, the shell went on), busybox vi and less on
  `/etc/os-release` with their screens (`VI-DONE-0`, `LESS-DONE-0`), and exit 9, in 37 s; `podssh cp` of 200 MiB
  up in 54 s (3.2 MiB/s) and down in 41 s, SHA-256 equal in the box and here; the pair stopped. Its first run
  failed vi alone: the script sent ESC and `:q!` in one write, which busybox vi reads as one escape sequence;
  ESC goes alone now, as a person types it.
- `sh scripts/m5-in-sandbox.sh target/x86_64-unknown-linux-musl/release/podssh` in this cloud container (T-311):
  each step passed (the shell, vi, less, Ctrl-C, exit 9; 200 MiB up in 50 s and down in 44 s, SHA-256 equal).
  Its first run failed the copy after 796 s, with its logs gone: T-779.

2026-12-03. Under Q88 (`docs/decisions.md`) T-107, T-108, T-109, T-111, T-112, T-117, T-118 and T-222, preconditions
of Approach item 1, are now done: each waited only for a check that Q88 defers (the run in the build image and the
planted runs). T-110 is still partial: its `scripts/interop-pty.py` mode for serve is not written. The Blocker is
unchanged: step 5 waits for the operator's real sandbox.

# T-114: `podssh serve`: access rules for each key and command

**Source:** GitHub #21 (agent-ssh-cli: command allow and deny lists);
GitHub #18 (sandhole: forwarding restrictions; iroh-ssh issue #47: a
hardened service); GitHub #19 (slingshot: a key for each client).
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

After T-107, each authorized key gets everything: a shell, each command, each
forward and a pty. An operator who gives a CI job or an agent one key cannot
limit it to one command or one port. T-107 skips each key line with options,
so a key with limits cannot be used at all.

## Premise

- Read: T-107 skips option lines, so that no key is used without its limits.
  OpenSSH's `authorized_keys` options are the format that users know
  (sshd(8), section "AUTHORIZED_KEYS FILE FORMAT").
- Read: the patterns of `from=` are those of `known_hosts`, which
  `crates/podssh-ssh/src/known_hosts.rs:288-311` matches (negation included).
- Read: on the reverse road, serve does not know the client's address: the
  stream comes from the relay (`docs/relay.md:894-918`).
- Read in the reports of GitHub #21 and #18, not verified here: agent-ssh-cli
  checks regex lists before exec; sandhole limits local forwarding.

## Approach

1. Parse the options field: options separated by commas, quoted values with
   `\"`. Invariant: a line with an unknown or malformed option is skipped
   with a log line; it is never used without the option.
2. Support `restrict`, `command="..."` (forced; `SSH_ORIGINAL_COMMAND` holds
   the client's command), `no-pty` and `pty`, `no-port-forwarding` and
   `port-forwarding`, `permitopen="host:port"` (T-109), `from="patterns"`,
   and `expiry-time="YYYYMMDD[HHMM[SS]]"`. Accept `no-agent-forwarding` and
   `no-X11-forwarding` with no change: serve offers neither.
3. `from=` with no client address (the reverse road) never matches, so the
   key is refused there. It matches on a listener (T-124).
4. Refuse by name `environment=`, `tunnel=`, `principals=`, `cert-authority`
   and `permitlisten=` (see Decision).
5. Apply the rules where each request is answered (T-108 to T-112). Log a
   refusal with the fingerprint and the rule.
6. Same commit: `docs/cli.md` (the supported options), the serve notes.

## Decision

Recommendation: OpenSSH's options, not podssh's own regex lists. A regex list
of commands is easy to pass with shell syntax (`cmd; other`), while
`command=` with a wrapper is the known pattern, and users have such files.
`environment=` and `permitlisten=` stay refused until a need is recorded: the
first sets variables that T-108 filters, and the second needs a listener.

2026-11-13, made with the draft:

- **`from=` on a stream with no address.** serve takes the client's address from its stdin alone,
  where stdin is a TCP socket (`getpeername`, as `sshd -i` under an inetd takes it); on a pipe, which
  a ProxyCommand and the relay give, it has none, and no `from=` matches: the key is refused, and
  serve's stderr says why. A pattern is matched as sshd's `match_host_and_ip` with `UseDNS no` (its
  default): an address with `*` and `?`, a CIDR block, `!` that refuses whatever else matched; a host
  name matches nothing, as serve looks up no name. Lost: `SSH_CONNECTION` of serve's environment
  (whoever starts serve sets it: no fact about the client); `from=` that always matches where no
  address is known (fails open: the key gets in from anywhere); refusing the line at the read (it
  would also refuse the key where a socket gives an address, and T-124's listener will).
- **A forced command and the `sftp` subsystem**, as sshd's `do_exec`: the forced command runs in
  place of the subsystem too, with `SSH_ORIGINAL_COMMAND=internal-sftp` (sshd sets the subsystem's
  command; serve's SFTP server is in the process, as `internal-sftp` is). A forced `internal-sftp`
  serves SFTP and refuses a command or a shell ("this key is for SFTP alone", as sshd's
  `SUBSYSTEM_INT_SFTP_ERROR`); with arguments (`-R`, `-d`) it refuses SFTP too, as serve's SFTP
  server takes none and would serve more than the line allows. Lost: ignoring the arguments (fails
  open), running nothing for the subsystem (sshd runs the command).
- **`SSH_ORIGINAL_COMMAND` belongs to the forced command alone**: a client's `env` request for it is
  refused whatever `--accept-env` says, and serve's own (serve under another sshd's forced command)
  never reaches a child. A wrapper decides by that variable; a client that sets it would choose the
  wrapper's branch.
- **The flags of a security key.** serve does not read the flags of a security key's signature
  (russh verifies through ssh-key, whose `make_sk_signed_data` in src/signature.rs of ssh-key
  signs over them and checks none). So `touch-required` and `verify-required` ask for a check that
  serve does not make, and refuse the line; `no-touch-required` asks for less, and changes nothing.
- **Where a refusal is said.** A request that a rule refuses: on the channel (its stderr line, or
  the reason of a refused forward with code 1) and on serve's stderr with the key's fingerprint and
  the option. A key that lines name and refuse at login: on serve's stderr alone, with the line and
  the option; the client hears `Permission denied (publickey)`, as from sshd. Lost: a banner with the
  reason, which would tell each client that tries a key whether that key is listed.
- **`--authorized-key` takes a line with options** as a file does; one that serve cannot use is a
  usage error (64) there, as the command line is the operator's own typing, while a file's line is
  passed over and said. A refused line never refuses the start: the start needs one key that is used.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_options --test serve_auth --test serve_exec --test serve_forward --test serve_pty --test serve_sftp
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_options_openssh --test serve_openssh --test serve_forward_openssh --test serve_stdio
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_page --test man_flag_parity --test man_json
sh scripts/plant-each.sh --here t114-forced-command-ignored
sh scripts/plant-each.sh --here t114-restrict-keeps-pty
sh scripts/dev.sh check
```

The test file crates/podssh-ssh/tests/serve_options.rs parses the option
examples of sshd(8) and skips malformed lines. In the gate, OpenSSH through
`podssh serve --stdio`: `command="echo forced"` runs `echo forced` for each
request and sets `SSH_ORIGINAL_COMMAND`; `no-pty` gives `ssh -tt` no pty;
`permitopen="127.0.0.1:2201"` lets `-W 127.0.0.1:2201` through and refuses
`-W 127.0.0.1:2203`; `restrict` refuses a pty and a forward; a past
`expiry-time` refuses the key. A planted parser that ignores `restrict` fails
the pty check.

## Start condition

T-107 to T-112 are done: `podssh serve` exists, with its authorized keys and its answer to each
request. The operator holds them (Q32, `docs/decisions.md`), so this entry waits as they wait.

## Correction

2026-11-05. The Start condition's "the operator holds them (Q32)" no longer holds: Q92 (2026-11-03,
`docs/decisions.md`) released the holds, and T-107 to T-112 go by their priority
(`TODO/PROGRESS.md`, "The holds are released"). The Start condition is the list of entries alone.

2026-11-13. The Premise and the Approach, read again at `97d6fac`:

- T-107 to T-112 are partial, not done: each is merged with its native tests passed, and waits for
  the build image (T-251) or a later step. The server that this entry needs exists
  (crates/podssh-ssh/src/server/), so the draft starts on it.
- Premise item 1 holds: `crates/podssh-ssh/src/server/authorized.rs` counted each line with options
  and used none of them ("T-114 reads them").
- Premise item 2 holds at `crates/podssh-ssh/src/known_hosts.rs:288-311`, but `from=` does not reuse
  `matches`: that function matches host names with no CIDR block (a `from=` pattern may be one) and
  reads hashed names (a `from=` list has none). The draft matches with the same `wildcard` and a
  block of its own (`crates/podssh-ssh/src/server/rules.rs`).
- Premise item 3's citation of `docs/relay.md` moved: those lines now hold the rank of the hosts and
  the open questions. Its fact holds: on the reverse road the stream comes from the relay, and with
  `--stdio` it is a pipe, which has no peer address either. Approach item 3 reads: no address, no
  match; an address where stdin is a TCP socket (Decision), as well as T-124's listener.
- Approach item 1's "skipped with a log line": at the start, each line that is not used is said on
  serve's stderr with its number and why (the option named), as T-107 says a line that is no key.
- Approach item 2 adds `no-user-rc` and `no-touch-required` to the options taken with no change, and
  item 4 adds `touch-required` and `verify-required` to those refused by name (Decision). sshd(8)
  also documents them, and a line that has one must not be refused as unknown nor used without it.
- The Prove: the parser's tests, sshd(8)'s examples among them, are unit tests of the library
  (`server::options`, `crates/podssh-ssh/src/server/options_tests.rs`), as they test private parts;
  crates/podssh-ssh/tests/serve_options.rs is russh's client against the effects. "In the gate,
  OpenSSH" is the CLI crate's test crates/podssh-cli/tests/serve_options_openssh.rs, as T-107 to T-112
  made theirs, run where the host has OpenSSH's client. Two plants: a forced command ignored (the
  property that a wrapper of `command=` relies on) and a `restrict` that leaves the pty on (the
  Prove's own).

## Done

Not done. Drafted 2026-11-13 on the branch `draft-t114` (no build, no test run): the parser of the
options in crates/podssh-ssh/src/server/options.rs (OpenSSH's `sshauthopt_parse`, its quoting and its
order; each unknown or unhonoured option refuses the line, named) with its unit tests in
crates/podssh-ssh/src/server/options_tests.rs; the rules in crates/podssh-ssh/src/server/rules.rs
(`expiry-time=`, `from=` with CIDR blocks and negation, `no-pty`, `no-port-forwarding`,
`permitopen=`, the plan of a forced command and of `internal-sftp`); `authorized.rs` keeps each line
with its rules, and the first line of a key that lets it in holds; the handler takes the rules at the
login and applies them at each pty, forward, exec, shell and sftp request, each refusal said on the
channel and on serve's stderr (`Settings::say`); `SSH_ORIGINAL_COMMAND` in `env.rs`; the client's
address of a TCP socket on stdin in `crates/podssh-cli/src/serve.rs`; the manual's note and the row of
`SSH_ORIGINAL_COMMAND` in ENVIRONMENT; `docs/cli.md` ("The options of a key line"); a row of
`docs/STATUS.md`; the tests of the Prove; the plants `t114-forced-command-ignored` and
`t114-restrict-keeps-pty`. Results:

Merged, built and run by the main session the same day:

- `cargo test -p podssh-ssh --lib server::`: 48 passed.
- `cargo test -p podssh-ssh --test serve_options --test serve_auth --test serve_exec --test serve_forward --test
  serve_pty --test serve_sftp`: 7, 11, 6, 8, 6 and 5 passed.
- `cargo test -p podssh-cli --test serve_options_openssh --test serve_openssh --test serve_forward_openssh --test
  serve_stdio --test serve_sftp_openssh` (OpenSSH 9.6's client): 5, 9, 5, 3 and 3 passed.
- `cargo test -p podssh-cli --lib serve`: 74 passed; the manual's (`--lib man` 99, `man_page` 11, `man_flag_parity`
  6, `man_json` 4, `flag_table` 9): passed.
- The plants `t114-forced-command-ignored` and `t114-restrict-keeps-pty`: caught; `t107-accept-each-key` (its hunk
  moved to `Served::admit`) and `t109-reason-dropped`: caught.
- Clippy and rustfmt: clean.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,827 passed, 0 failed.

Found, not repaired here: serve does not check the user-presence flag of a security key's signature, which sshd
checks by default (Decision): T-774. Since T-774's draft, `touch-required` and `verify-required` no longer refuse
their line: serve checks the flags at login, as sshd does (T-774's Decision).

The record's part of it is done (2026-11-14: `cargo todo check` and `cargo todo counts` agree; each citation was moved with its file since). Left: the
run in the build image (T-251).

2026-12-03, closed under Q88. The native runs above proved the options of a key line (the parser, `expiry-time`,
`from`, `no-pty`, `no-port-forwarding`, `permitopen`, a forced command, `internal-sftp`, `SSH_ORIGINAL_COMMAND`)
against russh's client and OpenSSH 9.6 (`serve_options` 7, `serve_options_openssh` 5, `--lib server::` 48; the plants
`t114-forced-command-ignored` and `t114-restrict-keeps-pty` caught). The gate that ran the build image:
the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates' suites in `rust:1-alpine`; `gate (release)` builds the static binary
and runs `scripts/interop*.sh` on it). Deferred by Q88, each by name: the planted runs of the two `t114` plants in the
build image, and the whole release check of T-251.

# T-115: `podssh serve`: a TOTP second factor

**Source:** GitHub #18 (VLOD-ZDOV/quic-ssh `src/totp.rs`: TOTP with no PAM).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A key file that leaks gives full access to a node. Some operators want a
second factor, as sshd with PAM gives, but a cage has no PAM. A time-based
one-time code (TOTP) needs only a shared secret and a clock.

## Premise

- Read: russh supports a second method after the first: a key accepted with
  partial success, then `auth_keyboard_interactive`
  (`Eugeny/russh:russh/src/server/mod.rs`, lines 175-208 and 309-318).
- Read: podssh's client answers keyboard-interactive after a partial success
  (`crates/podssh-ssh/src/auth.rs:159-174`,
  `crates/podssh-ssh/src/auth.rs:313-403`), through the terminal or
  `SSH_ASKPASS`.
- Read: HMAC and SHA-1 are dependencies already
  (`crates/podssh-ssh/Cargo.toml:20-21`).
- Read in the report of GitHub #18, not verified here: quic-ssh has TOTP in
  `VLOD-ZDOV/quic-ssh:src/totp.rs`.

## Approach

1. `--totp FILE`: the secret (base32) in a file of mode 0600. serve refuses
   to start when others can read the file. Never print the secret.
2. `--totp-new FILE` writes a new secret (`create_new`, mode 0600) and prints
   only the path; the user loads the file into an authenticator. Invariant:
   no secret in output, logs or argv.
3. Authentication: a good key gives partial success with
   `keyboard-interactive` next; one prompt "One-time code: " with no echo;
   RFC 6238 (HMAC-SHA-1, 30 s, 6 digits), one step of clock skew each way.
4. Refuse a code that was used in its step (a replay). Count the failures of
   each key, and wait longer after each one.
5. Same commit: the flags in `crates/podssh-cli/src/flags.rs`, the manual,
   `docs/cli.md`.

## Decision

2026-11-24, made with the draft (no build):

- **The state is a file beside the secret, `FILE.used`**, read and replaced whole under the lock of
  FILE (`pod_core::lock`, `pod_core::files::replace`), because `podssh serve --stdio` is a process for
  each connection: a replay guard in memory would let the second login take the first one's code, which
  the Prove's own check refutes. It keeps the last step taken (a code of that step or before is refused,
  RFC 6238 section 5.2) and each key's failures. Lost: the state in the secret's file, as
  google-authenticator's PAM module keeps it (each login would rewrite the secret); a state in memory
  (it holds for `serve NAME` alone); the cache directory (a second secret file would share it). The
  start reads and writes it once, so a directory where it cannot be written refuses the start (78),
  not each login.
- **A state that does not read refuses each code**, and says to remove it: taking it as empty would
  let a code be taken twice. Removing it lets a code of the last minute in once more, which the words
  say.
- **The wait after failures holds across connections**: a key that failed waits 1 s, then twice as
  long after each failure, at most 60 s, and no code of it is judged meanwhile (it is refused with the
  wait), as each connection of `--stdio` is a new process and a wait in one would not stop another.
  Failures an hour old are forgotten, at most 64 keys are kept. Three wrong codes on one connection send
  the client back to its keys (a failure with no partial success), as russh counts no refusal that
  carries a partial success. Lost: a sleep before the reply (connections in parallel each sleep and
  each guess), a lockout of the key (a stranger with the key could lock its owner out for good).
- **The answer of a key that passes**: `Auth::Reject` with partial success and the method set
  `keyboard-interactive`, as russh's server has no other form of a partial success; russh dispatches
  each method whatever the set says, so the handler holds the key that passed (`Pending`), bound to
  its login name as RFC 4252 binds it, and a `keyboard-interactive` with nothing pending goes back to
  the keys.
- **A name of `--share` logs in with no code**: its right is the name, which any key may use (T-837);
  a code of the owner's would add nothing for a watcher, who has none.
- **80 bits at least**, not RFC 4226's 128: many apps make secrets of 80 bits, and an operator who
  loads one must not be refused; `--totp-new` makes 160, as RFC 4226 recommends.
- **The code is podssh's own** (`server/totp/code.rs`, HMAC-SHA-1 with the `hmac` and `sha1` that the
  crate has, base32 of RFC 4648): no crate of podcrates has a one-time code, and none of the siblings
  needs one; a second project that does is an ask of podcrates then.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::totp
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_totp
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_totp_openssh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve_totp
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_page --test man_flag_parity --test man_json
sh scripts/dev.sh check
```

The test file crates/podssh-ssh/tests/serve_totp.rs checks the SHA-1 vectors
of RFC 6238 appendix B, the skew window and the replay refusal. In the gate,
OpenSSH's client gets the code from `SSH_ASKPASS` that runs
`oathtool --totp -b` (an Alpine package), so the code does not come from
podssh: the login works, a second use of the same code is refused, and a
wrong code is refused. A planted check that ignores the step fails the
replay test.

## Start condition

T-107 to T-112 are done: `podssh serve` exists, with its authorized keys and its answer to each
request. The operator holds them (Q32, `docs/decisions.md`), so this entry waits as they wait.

## Correction

2026-11-05. The Start condition's "the operator holds them (Q32)" no longer holds: Q92 (2026-11-03,
`docs/decisions.md`) released the holds, and T-107 to T-112 go by their priority
(`TODO/PROGRESS.md`, "The holds are released"). The Start condition is the list of entries alone.

2026-11-24. The Premise and the Approach, read again at `e9db680f`:

- T-107 to T-112 are partial (merged, each waiting for the build image), not done; the server exists
  (`crates/podssh-ssh/src/server/`), so the draft starts on it, as T-114's did.
- Premise item 1 holds in russh 0.65.4 (`vendor/russh/src/server/mod.rs:211-235`, `Auth::Reject` with
  `partial_success` and `Auth::Partial`; `auth_keyboard_interactive` at
  `vendor/russh/src/server/mod.rs:480-487`), with one fact the entry did not say: russh does not check that a method is in the set it sent
  (`vendor/russh/src/server/encrypted.rs:1178-1207`), so the handler keeps which key passed (Decision).
- Premise item 2 moved: podssh's client answers keyboard-interactive after a partial success at
  `crates/podssh-ssh/src/auth.rs:159-174` and `crates/podssh-ssh/src/auth.rs:313-403`, as cited; it holds.
- Premise item 3 holds at `crates/podssh-ssh/Cargo.toml:20-23` (`hmac` and `sha1`).
- Approach item 2's "prints only the path" holds; the file is the secret's one line in base32, which an
  app takes, and `--totp-new` runs alone (64 with `--stdio`, NAME or `--totp`).
- Approach item 4 is the state file of the Decision: the replay guard and the waits must hold across
  the serve processes of `--stdio`, one for each connection.
- The Prove adds the unit tests of the code and of the state (`server::totp`: RFC 6238's and RFC 4226's
  vectors, the window, the replay, the waits, two values of one file), and the CLI's
  (`serve_totp_openssh.rs`, OpenSSH's client with `SSH_ASKPASS` running `oathtool --totp -b`, which a
  host without it skips, saying so). The planted check that ignores the step is caught by
  `a_code_is_never_taken_twice` and by the second login of the OpenSSH test.

## Done

Not done. Drafted 2026-11-24 on the branch `d-serve-auth` (no build, no test run): the code in
`crates/podssh-ssh/src/server/totp/code.rs`, the state and its judge in `totp/state.rs`, the secret's
file, its lock and its state file in `totp/mod.rs`; the partial success and keyboard-interactive in
`crates/podssh-ssh/src/server/handler/auth.rs` (each code refused said on serve's stderr and in the
audit log of T-116, never the code); `--totp` and `--totp-new` in `crates/podssh-cli/src/flags/serve.rs`,
`serve.rs`, `serve_totp.rs` and the unit's words (`node_install/print.rs`); the manual's note
(`man/notes_serve_totp.rs`); `docs/cli.md` ("A one-time code after the key"); a row of `docs/STATUS.md`.
Results:

- `cargo test -p podssh-ssh --lib server::totp`: passed (in `cargo test -p podssh-ssh --lib`: 509 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `cargo test -p podssh-ssh --test serve_totp`: 2 passed (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `cargo test -p podssh-cli --test serve_totp_openssh` (OpenSSH's client, `oathtool`): 1 passed with OpenSSH 9.6p1 and oathtool, 7.2 s (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1; the whole suite's run said "did not run" until `oathtool` was installed).
- `cargo test -p podssh-cli --lib serve_totp`, `--lib man`, `man_page`, `man_flag_parity`, `man_json`:
  passed (in `cargo test -p podssh-cli --lib`: 1279 passed; `man_page` 11, `man_flag_parity` 6, `man_json` 4, `flag_table` 9, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- Clippy and rustfmt: clean (`cargo fmt -- --check`, and `cargo clippy --locked --all-targets` of the gate's packages with `-D warnings -A clippy::collapsible_if`, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The planted check that ignores the step: waits for T-251.

# T-116: `podssh serve`: an audit log

**Source:** GitHub #25 (ImKKingshuk/USBoverSSH `usboverssh/src/audit.rs`).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The owner of a node cannot see who logged in, with which key, and what each
session did. sshd writes this to the system log, but a cage often has no
syslog and no `/var`. A record must not leak secrets or session data.

## Premise

- Read: podssh's log goes to stderr or to a file
  (`crates/podssh-ssh/src/log.rs:52-75`), as lines with no structure.
- Read: `serde_json` is a workspace dependency (`Cargo.toml:132`), but not a
  dependency of `podssh-ssh` yet.
- Read in the report of GitHub #25, not verified here: USBoverSSH writes an
  audit log of connection events.

## Approach

1. `--audit-log FILE`: one JSON object for each line, appended, mode 0600;
   off by default. Fields: the time (UTC, RFC 3339), the event, the session
   number, the key fingerprint, the request (shell, exec, subsystem, forward
   target), the exit status or signal, the bytes each way, the duration.
2. Events: authentication accepted and refused (fingerprint, method), a
   session start and end, a forward opened or refused, serve's start and
   stop.
3. Invariants: never key material, tokens, environment values or session
   data. The command line of an exec is written only with `--audit-commands`,
   because a command line can hold a password.
4. A failed write (a full disk) is reported once on stderr, and never stops
   a session.
5. Same commit: the flags, the manual, `docs/cli.md`.

**The donor study (2026-11-18, PodUtils/podssh#317), report 06.** (jkobierczynski/FeroSSH at 5f24229). The audit log of step 1 shows an edit only if it is chained. FeroSSH seals a log every 10 s with the SHA-256 of what came before, writes the seals to a `.chain` file beside it, and links each finished log in a `log-index.chain` (jkobierczynski/FeroSSH:crates/term/src/chain.rs:21, crates/term/src/chain.rs:325). Take it as an option (`--audit-chain`, off by default): a seal each N lines or each 10 s, the index in the same directory, `podssh serve --audit-verify FILE` to recompute it. `sha2` is already a dependency; no new one. Limits to say in the manual, from the donor's own code: the chain detects an edit, it does not stop one, and the index must be copied off the machine to mean anything (crates/term/src/chain.rs:21); a cut at a seal boundary that also removes the newest chain lines passes as "not ended" (crates/term/src/chain.rs:271); two logs that finish together can compute the same predecessor, so the index append takes a lock (crates/app/src/win.rs:1924 reads, then appends, with none). Same chain for `podssh play` recordings and `--detach` records as a later entry once this one works. The donor's other half, a signer that signs only a login or an SSHSIG blob that parses (jkobierczynski/FeroSSH:crates/auth/src/userauth.rs:88), would be an ask of podcrates for `pod-identity`; it narrows an agent that a forwarded `-A` gives away, and it is not filed because no podssh report needs it. Its AppContainer worker is no option: rule 3 of `AGENTS.md` allows no helper process.

**The donor study (2026-11-18, PodUtils/podssh#317), report 24.** (ssh-mitm/ssh-mitm at its pinned commit). Let the record say what it does not see. Write, before login, a first line or file that carries a coverage map: for each class (`auth`, `channel`, `exec`, `pty.in`, `pty.out`, `sftp.meta`, `sftp.content`, `forward.meta`, `forward.payload`) one of `recorded`, `metadata`, `lossy`, `not_visible`, `declined`, `truncated`. `pty.in` and `sftp.content` default to `declined` (the donor's own input log holds passwords, ssh-mitm/ssh-mitm:doc/audit_guide/sessions.rst:101), which agrees with step 3 here. Chain the lines: each carries the SHA-256 of the line before it, the first that of the manifest, and a last `session.close` line with the final counts; a missing last line reads as `unfinished`, since a chain detects edits and not truncation. A small `podssh serve audit verify FILE` recomputes the chain and refuses an event for a class that is `declined` or `not_visible`. The cast of `podssh play` may be linked, not hashed in. Add to the Prove the verifier's test with one planted edited line and one cut tail.

## Decision

2026-11-24, made with the draft (no build):

- **One chain for each line, always on**, in the place of FeroSSH's seal each 10 s behind a flag
  (`--audit-chain`, report 06). A line's `fields.prev` is the SHA-256 of the line before it, so an
  edit shows at the next line, and a seal costs one hash of a short line. Lost: seals each N lines
  (an edit between seals shows only at the seal, and a cut after the last seal shows nothing more);
  a flag (one more way to run with no check); the index of finished logs (`log-index.chain`): the
  log is one file that each run appends to, so there is no set of finished logs to link. The same
  chain for `podssh play` recordings and `--detach` records stays the later entry that report 06
  names.
- **Several processes, one file.** `podssh serve --stdio` is one process for each connection, as
  `sshd -i`, so two can append at once: each append takes the file's lock (`pod_core::lock`, at most
  2 s), reads the last line from the file (at most 64 KiB of its end), and writes the new line in one
  write. A run's id is 64 random bits, as a pid is not unique across PID namespaces. Lost: a chain
  kept in the process (two processes would fork it), a file for each run (an operator would have to
  find and order them).
- **PodUtils' log schema** (`schemas/log.v1.schema.json` of PodUtils/podcrates: `schema`, `time`,
  `level`, `event`, `fields`), with `prev`, the run and the connection inside `fields`, as the schema
  allows no other key. Lost: a format of podssh's own, which no tool of PodUtils reads.
- **A thread of its own** writes the lines, so that no session waits on another process's lock, and
  a failed write is said once (the first), then each later line is tried again. Lost: a write in the
  handler (a lock held by another process would hold the session), a write on tokio's blocking
  threads (the order of the lines is then not the order of the events).
- **The coverage map** of report 24 is the `coverage` of each `serve.start`: `exec` is `metadata`
  unless `--audit-commands`, and `pty.in`, `pty.out`, `sftp.meta`, `sftp.content` and
  `forward.payload` are `declined`, so `--audit-verify` refuses a line that holds a command line in a
  run whose map declined it (the planted log of each command line fails there too). `not_visible`,
  `lossy` and `truncated` are not used: serve sees each class, and records none in part.
- **No login name with `--share`.** A name of the table is the right to the shell (T-837); a client
  that types an old one would leave it in the file. Without `--share` the name is kept, bounded,
  as sshd logs it.
- **Exit codes of `--audit-verify`**: 0 when the chain holds, 65 (`EX_DATAERR`) when it does not, 66
  (`EX_NOINPUT`) when the file does not read, 64 with a flag of a server. A run with no `serve.stop`
  is named and is no failure: the server may still run.
- **Shared code.** `pod_core::lock` (the lock), `pod_core::files::closed` (the mode check),
  `pod_core::clock::rfc3339` (the time) and the schema's constant are taken from podcrates; the chain
  is podssh's until a second project needs it (the later entry for `play` and `--detach` is podssh's
  too). Then it is an ask of podcrates.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_audit
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_audit_openssh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve_audit
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_page --test man_flag_parity --test man_json
sh scripts/dev.sh check
```

The test file crates/podssh-ssh/tests/serve_audit.rs reads each line as JSON
and checks the fields of each event. In the gate, a session through
`podssh serve --stdio --audit-log FILE` runs `echo SECRET-MARKER`: the file
has the login and the exit status, and `grep -c SECRET-MARKER` on it prints 0.
With `--audit-commands` it prints 1. A planted log of each command line by
default fails the first count. A file that cannot be written does not stop
the session.

## Start condition

T-107 to T-112 are done: `podssh serve` exists, with its authorized keys and its answer to each
request. The operator holds them (Q32, `docs/decisions.md`), so this entry waits as they wait.

## Correction

2026-11-05. The Start condition's "the operator holds them (Q32)" no longer holds: Q92 (2026-11-03,
`docs/decisions.md`) released the holds, and T-107 to T-112 go by their priority
(`TODO/PROGRESS.md`, "The holds are released"). The Start condition is the list of entries alone.

2026-11-24. The Premise and the Approach, read again at `e9db680f`:

- T-107 to T-112 are partial (merged, each waiting for the build image), not done; the server that this
  entry needs exists (`crates/podssh-ssh/src/server/`), as T-114 found, so the draft starts on it.
- Premise item 1 holds: `crates/podssh-ssh/src/log.rs:52-75` writes lines with no structure, to stderr
  or to a file. serve's own lines go through `Settings::say` to its stderr.
- Premise item 2 no longer holds: `serde_json` is a dependency of `podssh-ssh` since T-838
  (`crates/podssh-ssh/Cargo.toml`, the policy's JSON). Nothing is added.
- Approach item 1's "session number": the run's id (random) and the connection's number in it, with
  the channel's number, as two serve processes may append to one file. Its "the request" is the
  request's kind and, for a subsystem, its name; a forward's target is its own field.
- Approach item 2 adds `serve.session.refused` (a request that a key's rule or a failed start
  refused), and splits a forward into open, refused and closed, as the forward's bytes are known
  at its close.
- The donor study's options are taken as the Decision says: the chain always on, the coverage map in
  each run's first line, and `--audit-verify FILE` (not a subcommand `serve audit verify`: `serve`
  takes flags alone).
- The Prove adds the parts' own tests (`server::audit`, the chain against each kind of edit, and
  `server::handler::record`), and OpenSSH's client through `podssh serve --stdio` in
  `crates/podssh-cli/tests/serve_audit_openssh.rs`, as T-114 made its test of OpenSSH. The planted log
  of each command line by default is caught twice: by the count of the marker, and by
  `--audit-verify`'s refusal of a command line that the run's map declined.

## Done

Not done. Drafted 2026-11-24 on the branch `d-serve-auth` (no build, no test run): the sink, its thread
and its lock in `crates/podssh-ssh/src/server/audit/mod.rs`; the chain and its check in `audit/chain.rs`;
the lines of a connection, a session and a forward in `audit/marks.rs`, with each channel's counts
(`Tally`, kept in `channel.rs`, counted by `child.rs`'s writers, SFTP's and a forward's); the logins
moved out of `handler.rs` to `handler/auth.rs`, each with its line; the session's line in
`handler/record.rs`; `--audit-log`, `--audit-commands` and `--audit-verify` in
`crates/podssh-cli/src/flags/serve.rs`, `serve.rs`, `serve_audit.rs` and the unit's words
(`node_install/print.rs`); the manual's note (`man/notes_serve_audit.rs`); `docs/cli.md` ("The audit
log", "The chain of the audit log"); a row of `docs/STATUS.md`. Results:

- `cargo test -p podssh-ssh --test serve_audit`: 3 passed (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `cargo test -p podssh-ssh --lib server::`: passed (in `cargo test -p podssh-ssh --lib`: 509 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `cargo test -p podssh-cli --test serve_audit_openssh` (OpenSSH's client): 2 passed with OpenSSH 9.6p1 (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `cargo test -p podssh-cli --lib serve_audit`, `--lib man`, `man_page`, `man_flag_parity`, `man_json`:
  passed (in `cargo test -p podssh-cli --lib`: 1279 passed; `man_page` 11, `man_flag_parity` 6, `man_json` 4, `flag_table` 9, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- Clippy and rustfmt: clean (`cargo fmt -- --check`, and `cargo clippy --locked --all-targets` of the gate's packages with `-D warnings -A clippy::collapsible_if`, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The planted log of each command line by default: waits for T-251.

# T-117: `podssh serve`: a clean stop, and SIGHUP reads the settings again

**Source:** GitHub #20 and GitHub #19 (gold-silver-copper/fux: a clean server
lifecycle); GitHub #22 (Petyok/SSHub: hot reload).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A node that stops must not leave shells behind, and must not cut sessions
with no word. An operator who adds a key must not have to restart the node:
a restart ends each session on it (`docs/design.md:770-773`).

## Premise

- Read: the client ends its session properly on SIGTERM and SIGHUP
  (`crates/podssh-ssh/src/terminal/termination.rs:26-93`). The server has no such handling.
- Read: russh can end a connection with a reason: `Handle::disconnect`
  (`Eugeny/russh:russh/src/server/session.rs`, line 457 at `22c3b88`).
- Read: in `--stdio` mode one process serves one connection. The node mode
  (`podssh serve NAME`, after T-079) serves many, so a reload matters there.

## Approach

1. SIGTERM and SIGINT: take no new session (the node leaves the relay
   cleanly, T-079). Send each connection a disconnect with the reason
   "podssh serve is stopping", and SIGHUP to each child's process group.
   Wait 5 s at most, then SIGKILL. Exit 0.
2. SIGHUP: read the authorized keys and the settings files again. New
   connections use the new set; open sessions continue. A file that does not
   parse keeps the old set and logs one line. Invariant: a reload never gives
   access that the new files do not give, and never drops a session.
3. A second SIGTERM during the stop sends SIGKILL at once.
4. Same commit: the exit codes and messages in the serve section of the
   manual, `docs/cli.md`.

## Decision

2026-11-13, made with the draft (see Correction for what the Approach reads as in `--stdio`):

- **A channel that closes while its child runs hangs the child up** (SIGHUP, then SIGCONT), as a
  stop does, with no kill after it. OpenSSH's sshd leaves a child on pipes running when its client
  goes; a cage has nobody to clean up after a client that is gone, and T-118's Approach item 3 asks
  for the hangup on the client's end. `nohup` still keeps a job that asks for it. Lost: sshd's way,
  which leaves `sleep 100` behind each killed `ssh`; a kill after a grace, which would kill a
  `nohup` job too.
- **A reload reads each line as the start does** (T-114's `Authorized`, rules per line): a line that is
  not used, no key or options that serve cannot all honour, is passed over and said, and each other
  line keeps its rules. A file that is gone or cannot be read, or a set with no key, keeps the set
  before, with one line: a reload must not lock each new login out. A session that logged in keeps
  the rules it logged in with: its handler holds them from its login. The invariant "a reload never
  gives access that the new files do not give" holds for each line that is read: the set in use is
  that of one reading of the files. Lost: refusing the whole reload at a bad line (the draft before
  T-114 did so), which would drop the rules of each good line of the file with the bad one, and differ
  from the start's reading; an empty set, which locks each new login out.
- **The disconnect waits 1 s at most, on a task of its own.** russh takes a `Handle` message only
  while no channel holds data past its window (Premise of T-118), so a client that reads nothing
  would hold the reason back; the stop does not wait on it, and the hangup goes at once.
- **SIGINT is SIGTERM**, as the Approach has it, and a second of either kills at once.
- **The stop sits beside T-114's rules.** Once stopping, the handler's `rules()` gives the refusal
  `podssh serve is stopping` in the place of a key's rules, so each request that T-114 checks (exec,
  shell, subsystem, pty, direct-tcpip) is refused with that reason; a new session channel is refused
  at its open.
- **The keys are one set shared by each connection** (`podssh_ssh::server::Keys`), and the stop one
  `Control` shared by each connection, so that the node form and T-124's listener take both as
  they are.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_lifecycle
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::stop
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve_keys
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_lifecycle_openssh --test serve_openssh --test serve_stdio --test serve_options_openssh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_exec --test serve_pty --test serve_auth --test serve_forward --test serve_sftp --test serve_options
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_page --test man_flag_parity --test man_json
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
sh scripts/plant-each.sh --here t117-stop-without-hangup
sh scripts/dev.sh check
```

The test file crates/podssh-ssh/tests/serve_lifecycle.rs serves several streams
in memory from one server: a reload adds a key for a new stream and
keeps the first session, and a set with no key replaces nothing; a stop sends the
reason, hangs up two children before the grace and ends serve with `Ok`; a child that
ignores SIGHUP is killed after the grace, and at once on a second stop; a closed channel
hangs up its child. The unit tests of crates/podssh-cli/src/serve_keys.rs read the files: a new key
taken, a removed one dropped, a line that is not used passed over and said, a missing file keeping the set before with one line,
a key of the command line kept. Against OpenSSH's client
(crates/podssh-cli/tests/serve_lifecycle_openssh.rs, where the host has one), `sleep 100` runs through
`podssh serve --stdio`; a SIGHUP keeps it; a SIGTERM to serve ends the client within 5 s with the
reason, serve exits 0, and the child is gone. The plant `t117-stop-without-hangup` (no SIGHUP to a
group, at the stop or at a close) fails the in-memory test of the stop, as the child then lives
until the kill after the grace.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. The draft rebased onto `a5b4204` (T-114 on main): `Keys` holds T-114's `Authorized`
and answers `admit`; the reload reads as the start does (Decision); the pty's glue of the handler moved
to crates/podssh-ssh/src/server/pty_grant.rs, so that `handler.rs` stays under 500 lines with the stop.

2026-11-13. The Premise, read again at `97d6fac`:

- The client's handling holds: `crates/podssh-ssh/src/terminal/termination.rs:26-93` ends a
  session on SIGTERM and SIGHUP. The server had none: a SIGTERM killed `podssh serve` by its default,
  and each child on pipes ran on (`sleep 100` after its client was gone).
- russh is 0.65.0 from `vendor/russh` (T-107's Correction); `Handle::disconnect` is in
  `vendor/russh/src/server/session.rs`, and it goes through the session's bounded queue, which the
  session reads only while no channel holds data past its window (the Premise of T-118): the stop
  sends it on a task of its own with 1 s (Decision).
- "The node mode (`podssh serve NAME`, after T-079) serves many": that form is not built (T-107's
  Done, left), and `podssh serve` serves one connection on stdin and stdout; a listener is T-124's.
  So in `--stdio` the Approach reads: item 1's "take no new session" refuses a session channel and a
  forward opened after the stop, and there is no relay to leave; item 2's reload is seen by a login
  that comes after it (a connection that has not logged in yet), and the server core keeps one set of
  keys and one stop for each of its connections (`Keys`, `Control`), so the node form and T-124 take
  them; the test of two streams from one server runs in memory, as the Prove has it.
- Item 2's "the settings files": serve reads no settings file; its settings are its command line.
  A reload reads the authorized keys files, each `--authorized-keys`, or `~/.ssh/authorized_keys`
  when no flag names a key; `--authorized-key` is the command line's and stays.
- The Prove's `pgrep -f 'sleep 100'` would find any other `sleep 100` of the host: the test has the
  command write its own pid first, and reads `/proc` for it (a zombie counts as gone); "in the gate"
  is the CLI crate's test crates/podssh-cli/tests/serve_lifecycle_openssh.rs, as T-107 to T-112 made theirs,
  run where the host has OpenSSH's client.

## Done

Not done. Drafted 2026-11-13 on the branch `draft-t117` (no build, no test run): the stop and the
shared keys in crates/podssh-ssh/src/server/stop.rs (`Keys`, `Control`, `Stage`, the groups of the
children, `wind_down`: the disconnect, the hangup, the grace of 5 s, the kill); `serve_under` in
`crates/podssh-ssh/src/server/mod.rs` (`serve_with` calls it); the handler reads the keys at each
attempt and takes no session or forward once stopping; each channel's group in the stop's list
(`channel.rs`); a child whose channel closes is hung up and reaped (`child.rs`); the keys' sources,
the reload and the signals in crates/podssh-cli/src/serve_keys.rs, called by `serve.rs`; the manual's
notes (crates/podssh-cli/src/man/notes_serve.rs), `docs/cli.md` ("The stop, and SIGHUP"), a row of
`docs/STATUS.md`, the tests of the Prove, `openssh_proxy` and `serve_command` in
crates/podssh-cli/tests/serve_kit/mod.rs, and the plant `t117-stop-without-hangup`. Results:

Merged, built and run by the main session the same day (its rebase on T-114 by the drafting agent), with two
repairs:

- `cargo test -p podssh-ssh --test serve_lifecycle --test serve_options --test serve_auth --test serve_exec --test
  serve_pty --test serve_sftp --test serve_forward`: 5, 7, 11, 6, 8, 6 and 5 passed.
- `cargo test -p podssh-cli --lib serve` (`serve_keys` among them): 77 passed.
- The manual: the SIGHUP paragraph of `notes_serve.rs` had lost its closing quote in the rebase, so the crate did
  not build; restored. `--lib man` 100, `man_page` 11, `man_flag_parity` 6, `man_json` 4, `flag_table` 9: passed.
- `cargo test -p podssh-cli --test serve_lifecycle_openssh` (OpenSSH 9.6): passed twice, after two repairs of its
  ProxyCommand wrapper. A command of `&` in sh gets /dev/null as its stdin before its own redirections (POSIX, no
  job control), so `serve <&0 &` read /dev/null and the session ended at once ("the SSH connection failed:
  Disconnected"); the client's pipe now goes by descriptor 3. And OpenSSH sends its ProxyCommand SIGHUP as it
  ends, which killed the wrapper's shell before it wrote serve's status; the shell now ignores SIGHUP once serve
  runs. `serve_options_openssh`, `serve_openssh`, `serve_stdio`, `serve_sftp_openssh`, `serve_forward_openssh`: 5,
  9, 3, 3 and 5 passed.
- Seen at the merge: where serve is itself the ProxyCommand, OpenSSH's SIGHUP at the end of the session reaches
  serve, which reads its keys again and says so on stderr as the connection ends; harmless, as nothing follows.
- The plant `t117-stop-without-hangup`: caught; `t114-forced-command-ignored` and `t107-accept-each-key`: caught.
- Clippy: clean; rustfmt reflowed `pty_grant.rs`.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,839 passed, 0 failed.

Left after the merge: `cargo todo remap` on each cited file that the draft changed
(`crates/podssh-ssh/src/server/handler.rs`, `crates/podssh-ssh/src/server/mod.rs`,
`crates/podssh-ssh/src/server/channel.rs`, `crates/podssh-ssh/src/server/child.rs`,
`crates/podssh-cli/src/man/notes_serve.rs`,
`crates/podssh-cli/src/serve.rs`, `docs/cli.md`, `docs/STATUS.md`) and `cargo todo counts` (the status
moved by hand in the entry and the index); the run in the build image (T-251).

2026-12-03, closed under Q88. The native runs above proved the clean stop (the disconnect, the hangup, the grace of 5
s, the kill) and SIGHUP's new read of the keys, against russh's client and OpenSSH 9.6 (`serve_lifecycle` 5,
`serve_lifecycle_openssh` passed twice, `serve_keys` among the 77 of `--lib serve`; the plant
`t117-stop-without-hangup` caught). The gate that ran the build image: the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates'
suites in `rust:1-alpine`; `gate (release)` builds the static binary and runs `scripts/interop*.sh` on it). Deferred
by Q88, each by name: the planted run of `t117-stop-without-hangup` in the build image, and the whole release check of
T-251.

# T-118: `podssh serve`: a slow client cannot stall a pty or fill the memory

**Source:** GitHub #20 (gold-silver-copper/fux `tests/pressure.rs`: bound the
queue; detach on a failed write).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A program in the cage can write faster than the relay and the client read
(`yes`, a large `cat`). If serve reads the pty or the pipe faster than it
sends, its memory grows until the cage stops it. A client that stops reading
must slow the child down, and a client that is gone must end the session.

## Premise

- Read: russh keeps data past the peer's window in a list for each channel
  (`Eugeny/russh:russh/src/session.rs`, lines 591-612). While any channel has
  such data, the session loop takes no message from `Handle`
  (`Eugeny/russh:russh/src/server/session.rs`, lines 676-700 and 791): one
  slow channel then stops the other channels of that connection.
- Read: a channel's writer waits for that channel's own window
  (`Eugeny/russh:russh/src/channels/io/tx.rs`, lines 82-105).
- Read: russh opens the window again when half of it has arrived, whether or
  not the program read it (`Eugeny/russh:russh/src/session.rs`, lines
  305-330). A child that does not read its stdin is held only by the channel
  buffer of 100 messages (T-108).
- Read: the comment on the SSH window said that the relay drops a frame
  past 1 MiB with 1011 (`crates/podssh-ssh/src/run.rs` lines 25-29 at
  `80f20bf`); `docs/relay.md:829-841` says that it closes with 1013 at
  2 MiB. T-024 corrected the comment; T-062 measures whether the relay's
  check operates.

## Approach

1. Output (the pty, stdout, stderr): write only through each channel's
   writer (`make_writer`, `make_writer_ext(Some(1))`); never `Session::data`
   in a loop. Read the child again only after the last chunk was written.
   Invariant: for each channel, serve holds one read buffer (32 KiB) past
   the window.
2. A stalled client then stops the reads, the pty or pipe buffer fills, and
   the kernel blocks the child's write. That is the flow control.
3. A failed write (the client is gone) ends the channel: close the master or
   the pipes, and send SIGHUP to the child's group.
4. Input: copy each channel into the child on its own task, with a stated
   cap. Measure whether a child that never reads stalls the other channels
   of its connection; if it does, write an entry for it with the russh lines,
   and close only that channel past the cap.
5. State the bounds in the serve notes and in `docs/STATUS.md`.

## Decision

2026-11-13, made with the draft. Approach item 4's measure is answered by reading (Correction): a
child that never reads stalls each channel of its connection. In the place of an entry and a close
of that channel past a cap, **a patch of russh opens a channel's window as its reader takes the
bytes** (`vendor/patches/russh/0009-server-window-on-read.patch`): `server::Handler::window_on_read`
tells russh to count a channel's data and adjust nothing, and `Handle::grant_window` opens the window
by the bytes that serve wrote to the child, the pty, the SFTP server or the target, or dropped. serve
answers true for each channel that it takes (sessions and forwards).

- Lost: closing the channel past a cap. A child that reads slowly but reads (`cat > file` on a slow
  disk, a shell busy while the user pastes, an SFTP upload to a slow mount) would lose its channel and
  its data, and the connection would still wait while the cap fills. SSH's window is the protocol's
  own flow control for this case; sshd adjusts its window as its child takes the bytes.
- Lost: an entry left for russh with no change here. The repository patches russh where podssh needs
  it (vendor/README.md), and this patch is small: two methods of the session's `Encrypted`, one of the
  handler, one of the `Handle`, one message.
- The grant goes on russh's queue of the session's own replies (`priority_sender`), not its bounded
  queue of data, which russh does not read while a channel's output waits for the client's window: so
  a client that stalls one channel's output never holds another channel's window.
- The window stays podssh's own (512 KiB, `crate::run::WINDOW`): the bytes that wait in serve for one
  channel are at most that, and an upload to one child runs at most one window each round trip. sshd's
  2 MiB would give more speed on a long path for four times the memory of each channel; measuring the
  rate is left to the merge (the 5,000,000 bytes of `serve_openssh.rs`, timed before and after).
- A failed write of output (Approach item 3) ends its pump; the hangup of the child's group is the one
  that T-117 sends when the channel closes or the connection ends (T-117's Decision), so a killed
  client ends `yes` by SIGHUP as well as by its broken pipe.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_pressure
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_pressure_openssh --test serve_lifecycle_openssh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_exec --test serve_pty --test serve_sftp --test serve_forward --test serve_auth --test serve_lifecycle
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_openssh --test serve_sftp_openssh --test serve_forward_openssh --test serve_stdio
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_page --test man_flag_parity --test man_json
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
sh scripts/plant-each.sh --here t118-window-on-arrival t118-read-ahead
sh scripts/dev.sh check
```

The test file crates/podssh-ssh/tests/serve_pressure.rs runs `yes` on pipes and on a pty
with a client that reads nothing for 20 s: the resident memory of the test's process (`VmRSS`
in `/proc/self/status`, the client's buffers with serve's, from before the command starts, the client
holding 8 messages of a channel) grows by less than 8 MiB, the session then
continues, and a closed channel ends `yes` within 5 s. A child that reads none of the client's 32 MiB
holds no other channel: a command beside it on the same connection runs to its end within 10 s.
Against OpenSSH's client (crates/podssh-cli/tests/serve_pressure_openssh.rs, Linux, where the host has one),
`yes` runs through `podssh serve --stdio` with a reader that stops for 20 s: serve's own memory (its
`/proc/PID/status`) grows by less than 8 MiB, the output goes on, and a killed client ends `yes` and
serve within 5 s. The plant `t118-window-on-arrival` (russh's own window, opened on arrival) fails the
test of the channel beside; the plant `t118-read-ahead` (a buffer of 1 GiB between a child's stdout and
its channel) fails the memory bound. The tests of T-107 to T-112 and T-117 run again over the new
window, and the 5,000,000 bytes each way of `serve_openssh.rs` with it.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. The draft rebased onto `a5b4204` with T-117's (T-114 on main): the window on read holds
for each channel that a key's rules let open; a forward that the rules refuse never gets one.

2026-11-13. The Premise, read again at the draft's tree (russh 0.65.0 from `vendor/russh`, T-107's
Correction):

- Data past a peer's window still waits in each channel's `pending_data`
  (`vendor/russh/src/lib_inner.rs:517`), and the server's loop takes no message from a `Handle` while
  any channel holds some (`vendor/russh/src/server/session.rs:716` and `vendor/russh/src/server/session.rs:840`).
  But serve's output never puts data there: each output goes through a channel's writer, which waits
  for that channel's window (`vendor/russh/src/channels/io/tx.rs:82`, `poll_writable`), and T-108
  already wrote it so: `pump` (`crates/podssh-ssh/src/server/child.rs:297`) reads 32 KiB, and reads
  again only after `write_all` (`crates/podssh-ssh/src/server/child.rs:331`). Approach items 1 and 2
  were done by T-108 and T-110; this entry proves them. A `Handle::data` loop is held too: russh's
  loop stops taking from the `Handle` while data waits, so the Prove's planted `Session::data` loop
  would grow no memory and pass. The plant of the memory bound is a read-ahead instead: a buffer of
  1 GiB between the child's stdout and its channel (`t118-read-ahead`).
- The server opens a window on arrival (`vendor/russh/src/session.rs:369`, `adjust_window_size`, which
  its data path calls), and gives each data message to the kept `Channel` with a send that waits
  (`vendor/russh/src/server/encrypted.rs:1727`). So Approach item 4 is measured by reading: a child
  that reads nothing fills the pipe (64 KiB), serve's queue of its stdin (128 messages, T-108), and
  russh's queue of the channel (100), then russh's loop waits in that send, inside its handling of a
  packet, and serves no other channel of the connection. The Decision repairs it in russh rather than
  closing the channel.
- Approach item 3: a write of output that fails ends its pump, and the dropped pipe ends a writer
  with EPIPE; the pty's master closes with its channel. The hangup of the group is T-117's
  (its Decision): sent when the channel closes or the connection ends.
- The relay's comment (`crates/podssh-ssh/src/run.rs:30-34`) holds as T-024 corrected it; the window
  of serve's channels is that `WINDOW`.
- "In the gate" is the CLI crate's test crates/podssh-cli/tests/serve_pressure_openssh.rs, as T-107 to
  T-112 made theirs, run where the host has OpenSSH's client; it reads serve's memory in its own
  `/proc/PID/status` (serve runs in the background of a shell that writes its pid). The in-memory
  test reads the test's own process, so it counts the client's buffers with serve's: it gives the
  client 8 messages of a channel, and measures from before the command starts.

## Done

Partial: merged 2026-11-13 from the draft of the branch `draft-t117`: the patch of russh
`vendor/patches/russh/0009-server-window-on-read.patch`, applied to `vendor/russh`
(`server::Handler::window_on_read`, `Handle::grant_window`, `Msg::GrantWindow`, `Encrypted::take_window`
and `Encrypted::grant_window`) with its row in `vendor/README.md` and the count in `AGENTS.md`; the
handler's `window_on_read` (true); the grants of each channel's reader in
`crates/podssh-ssh/src/server/channel.rs` (`Window`, the feeder, the bytes dropped or never read)
and of each forward in `crates/podssh-ssh/src/server/direct.rs`; the manual's note
(crates/podssh-cli/src/man/notes_serve.rs), `docs/cli.md` ("A slow client, a slow child"), a row of
`docs/STATUS.md`, the tests of the Prove, the helpers of serve's pid and memory in
crates/podssh-cli/tests/serve_kit/mod.rs (T-117's test moved onto them), the plants
`t118-window-on-arrival` and `t118-read-ahead`, and the plant `t109-reason-dropped` with its context
moved to the forward's new lines. Results:

- `cargo test -p podssh-ssh --test serve_pressure`: 3 passed (47.3 s).
- `cargo test -p podssh-cli --test serve_pressure_openssh --test serve_lifecycle_openssh` against
  OpenSSH 9.6p1's client: 1 passed (20.2 s) and 1 passed.
- The tests of T-107 to T-112 and T-117 over the new window: `cargo test -p podssh-ssh --test
  serve_lifecycle --test serve_options --test serve_auth --test serve_exec --test serve_pty --test
  serve_sftp --test serve_forward`, each passed; against OpenSSH, `serve_openssh` 9, `serve_options_openssh`
  5, `serve_sftp_openssh` 3, `serve_forward_openssh` 5 and `serve_stdio` 3 passed.
- The rate of the 5,000,000 bytes of `serve_openssh.rs`, three runs each: 0.28 to 0.34 s with the
  window on read, 0.28 to 0.32 s with the window on arrival (the plant `t118-window-on-arrival` applied):
  no cost that this test sees.
- `cargo test -p podssh-ssh --lib`: 412 passed; `cargo test -p podssh-cli --lib -- serve man`: 173
  passed; `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,843 passed, none failed.
- The plants `t118-window-on-arrival` and `t118-read-ahead` caught (`sh scripts/plant-each.sh --here`),
  and `t117-stop-without-hangup` and `t114-forced-command-ignored` still caught after the merge.
- The build of `vendor/russh` with the patch; rustfmt clean; clippy as the gate runs it (`-D warnings
  -A clippy::collapsible_if`) clean on both crates after one needless `mut` of the test was dropped.

The citations of the changed files were moved by `cargo todo remap` at the merge. Left: the Prove's
`sh scripts/dev.sh check`, the run in the build image (T-251); CI's gate runs the same at each push.

2026-11-13, after the gate of `d4966a3` (Linux, `gate (ssh)`): `yes_on_a_pty_with_a_client_that_reads_nothing_holds_the_memory`
asked for 1 MiB within 2 s after the stall, and that runner's debug build gave 383,937 bytes: a rate, not the
property. The test now reads until 1 MiB, more than two windows, within 30 s, and says the time it took.
`cargo test -p podssh-ssh --test serve_pressure`: 3 passed.

2026-12-03, closed under Q88. The native runs above proved that a slow client cannot stall a pty or fill the memory:
the window opens as the child reads (the patch `0009-server-window-on-read.patch` of `vendor/russh`), against russh's
client and OpenSSH 9.6 (`serve_pressure` 3, `serve_pressure_openssh` 1; the tests of T-107 to T-117 passed over the
new window; the plants `t118-window-on-arrival` and `t118-read-ahead` caught). The gate that ran the build image:
the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates' suites in `rust:1-alpine`; `gate (release)` builds the static binary
and runs `scripts/interop*.sh` on it). Deferred by Q88, each by name: the planted runs of the two `t118` plants in the
build image, and the whole release check of T-251.

# T-119: `podssh serve`: the MOTD and `~/.hushlogin`

**Source:** GitHub #19 (menhera-org/ssh-obi: the MOTD before the login shell,
and `~/.hushlogin`).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

sshd shows the message of the day before an interactive login shell, and
skips it when `~/.hushlogin` exists. Users expect the same from a node: for
example, a notice that the host is a sandbox that expires.

## Premise

- Read: T-108 starts a login shell, and nothing prints before it.
- Read: a cage may have no `/etc/motd` and no `/var`
  (`docs/target-environment.md:16-29`); serve reads only what exists.
- Read: podssh already makes server text safe for a terminal:
  `crates/podssh-ssh/src/handler.rs:221-224` uses `podssh_ws::text::multi_line`.
- Read in the report of GitHub #19, not verified here: ssh-obi prints the
  MOTD before the login shell and honours `~/.hushlogin`.

## Approach

1. For a shell request with a pty (or the line discipline of T-111), print
   the file of `--motd FILE`, else `/etc/motd` when it can be read, before
   the shell starts. Never for exec or a subsystem.
2. Skip it when `$HOME/.hushlogin` exists (the home from `HOME`).
3. Limits: 64 KiB at most; control characters other than tab and newline
   are removed with `podssh_ws::text::multi_line`.
4. Same commit: the flag in `crates/podssh-cli/src/flags.rs`, the manual.

## Decision

2026-11-24 (draft). Each tty of serve takes the text: a pty, the line discipline of T-111, and the
tty that serve answers (T-776, T-777). It is written on the screen side, before the child's first
byte: on a pty the output's pump reads it ahead of the master (`AsyncReadExt::chain`); on the line
discipline it is drawn before the first prompt; on the answered tty it is written before the
discipline's task starts. Lost: writing it to the pty's slave before the child starts, which would
wait on the slave's buffer (a few KiB) while nothing reads the master yet, so a file of 64 KiB could
hold the session; and sending it through the channel from the handler, whose queue to the
connection holds 10 messages while the connection waits on the handler.

`podssh_ssh::server::Settings::motd` is None by default (no text), and the CLI gives it `--motd FILE`
or `/etc/motd`. Lost: `/etc/motd` as the library's default, which would put the host's text in each
test of a login shell on a host that has one.

A `--motd FILE` that cannot be read at the start refuses the start (78), as a missing
`--authorized-keys FILE` does; later, a login goes on without it and serve's stderr says why. The
default file is missed in silence: a cage has none. Lost: a line at each login for a missing
`/etc/motd`, which would be noise in each cage.

A file that is not a regular file is refused before a byte is read; it is opened with `O_NONBLOCK`
so that a FIFO cannot hold the open. A file with no last newline gets one, so that the prompt starts
a row of its own (sshd prints the file as it is). The text is read as UTF-8 with U+FFFD for a byte
that is not, and a character that the cap cut in two is dropped.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_motd
sh scripts/dev.sh check
```

The test file crates/podssh-ssh/tests/serve_motd.rs checks the cap and the
removed control characters. In the gate, with a `--motd` file, an interactive
`ssh -tt` session shows it before the first prompt; an exec session does not;
with `$HOME/.hushlogin`, the shell does not. A planted serve that prints it
for exec fails the second check.

## Start condition

T-107 to T-112 are done: `podssh serve` exists, with its authorized keys and its answer to each
request. The operator holds them (Q32, `docs/decisions.md`), so this entry waits as they wait.

## Correction

2026-11-05. The Start condition's "the operator holds them (Q32)" no longer holds: Q92 (2026-11-03,
`docs/decisions.md`) released the holds, and T-107 to T-112 go by their priority
(`TODO/PROGRESS.md`, "The holds are released"). The Start condition is the list of entries alone.

2026-11-24 (draft). The Premise's citation of `crates/podssh-ssh/src/handler.rs:221-224` has moved:
`podssh_ws::text::multi_line` is at `crates/podssh-ssh/src/handler.rs:233` (`auth_banner`). The
Approach's "the line discipline of T-111" is one of three ttys of serve now: the tty that serve
answers (T-776, T-777) takes the text too (Decision). The flag's row is in
`crates/podssh-cli/src/flags/serve.rs`, which `flags.rs` includes.

## Done

Drafted 2026-11-24 on the branch `d-serve-start`; merged, built and tested by the main session (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).

- `crates/podssh-ssh/src/server/motd.rs`: the read (64 KiB, a regular file alone, no wait on a
  FIFO), the bytes for the terminal (`multi_line`, CR LF, a last newline), `~/.hushlogin`, and the
  check of the start. `crates/podssh-ssh/src/server/start.rs`: what a login shell's start adds,
  read on the blocking thread of the search for the shell (`program.rs`), kept on the channel
  (`channel.rs`, `Open::extras`) and taken by `pty_child.rs`, `line.rs` and `notify/mod.rs`.
- The CLI: `--motd FILE` (`flags/serve.rs`, `serve.rs`, and `--print-unit`'s words in
  `node_install/print.rs`), checked at the start (78). The manual: a note of `serve`
  (`man/notes_serve.rs`) and a row of FILES (`/etc/motd`, `~/.hushlogin`). `docs/cli.md`, "The
  message of the day (T-119, GitHub #19)". `docs/STATUS.md`: a row.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_motd`: 6 passed (6 tests: the
  table of the terminal's bytes, the cap, a FIFO and a directory, `.hushlogin`, the line discipline
  with a shell, a command and `.hushlogin`, and a pty where one opens).
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man`: passed (in `cargo test -p podssh-cli --lib`: 1279 passed; `man_page` 11, `man_flag_parity` 6, `man_json` 4, `flag_table` 9, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1) (the note and the row of
  FILES).
- Waits for T-251: the gate's `ssh -tt` through `podssh serve --stdio --motd FILE`, an exec with
  none, `~/.hushlogin`, and the plant that prints it for exec.
- `cargo todo remap docs/cli.md` after the merge: the bullet moved the lines after it.

# T-120: `podssh serve`: shell integration marks, when asked

**Source:** GitHub #20 (l0ng-ai/tty7
`l0ng-ai/tty7:crates/tty7-core/src/daemon/shell_integration.rs`).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Terminals use OSC 133 marks (prompt, command, output, exit status) and OSC 7
(the working directory) to jump between commands and to open a new tab in
the same directory. Over a node, the shell sends no marks unless its start
files add them, and many cage images have none.

## Premise

- Read: in the line discipline mode (T-111), serve prints the prompt and
  sees each submitted line (`PodUtils/podssh:crates/podssh-terminal/src/echo.rs:324-341`),
  so it knows where each mark goes.
- Read: with a real pty (T-110), only the shell knows; it needs hooks in its
  start files.
- Read in the report of GitHub #20, not verified here: tty7 adds shell
  integration when a pane starts.

## Approach

1. `--shell-integration`, off by default.
2. Line discipline mode: write `OSC 133;A` before the prompt, `B` after it,
   `C` when a line is submitted, and `D` when the next prompt comes. With no
   help from the shell, the exit status is not known: write `D` with none.
3. Real pty: start `bash` with `--rcfile` set to a temporary file that reads
   `~/.bashrc` and adds the hooks; start `zsh` with `ZDOTDIR` set to a
   temporary directory that reads the user's files. Other shells get no
   marks. Invariant: never write the user's own start files.
4. Remove the temporary files when the session ends.
5. Same commit: the flag, the manual, `docs/terminal.md`.

## Decision

2026-11-24 (draft). Rule Q3: `pod-term` is podcrates', so the marks of the line discipline are
written in podssh, around the discipline's events (`server/line.rs`, `server/marks.rs`), and no
change of `pod-term` is asked. The discipline draws the next prompt with the echo of each line
(`pod-term` `src/echo.rs:337-354`, `submit`, at the tag `v0.82.1`), so that echo becomes the line's
`C`, `D`, `A`, the prompt and `B`: the order that the Approach names, at the only moment serve knows.
The output then comes after the marks, above the redrawn prompt. Lost: holding `D` and the next
prompt's marks until the output stops, which serve cannot see (the shell runs non-interactive and
says nothing); and feeding the shell a line of its own after each line to learn the status, which
would change `$?` and break a construct over several lines. A redraw (Ctrl-C, a line erased) is not
marked. No OSC 7 on the line discipline: serve does not read the shell's directory.

bash with `--rcfile` (see Correction) runs as `bash --rcfile FILE -i`, not a login shell, and the
file reads a login's files first. Lost: keeping the login shell and passing the hooks by
`PROMPT_COMMAND` in the environment, which a user's file that sets `PROMPT_COMMAND` cleans away
without a word; the cost of the choice is `shopt login_shell` and `logout`, said in the manual. A
`DEBUG` trap of the user's own is kept, and the output then has no start mark.

A tty that serve answers (T-776, T-777) takes the start files as a pty does: the shell sees a tty.
The files are made by `mkdtemp` (mode 0700) in the child's `TMPDIR`, else `/tmp`: a pid is no unique
name across PID namespaces, and `TMPDIR` lets a test see that they go. A failure to make them, and a
shell that is neither bash nor zsh, start the shell without marks, with one line on serve's stderr:
no session fails for the marks. The user's `ZDOTDIR` goes into serve's `.zshenv` as a quoted line,
not into a variable of podssh's own.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_marks
sh scripts/dev.sh check
```

The test file crates/podssh-ssh/tests/serve_marks.rs checks the bytes of the
marks in the line discipline mode. In the gate, `ssh -tt` through
`podssh serve --stdio --shell-integration` to `bash` shows `ESC ] 133;A` and
`ESC ] 7;file://` in the output, and the SHA-256 of `~/.bashrc` is the same
before and after. Without the flag, no mark appears. A planted run that
appends to `~/.bashrc` fails the digest check.

## Start condition

T-107 to T-112 are done: `podssh serve` exists, with its authorized keys and its answer to each
request. The operator holds them (Q32, `docs/decisions.md`), so this entry waits as they wait.

## Correction

2026-11-05. `podssh-terminal` left this tree: its code is `pod-term` of PodUtils/podcrates, taken by
the git tag `v0.1.0` (T-684; `crates/podssh-cli` depends on it). Each `podssh-terminal` of this
entry reads `pod-term`, and a path under `PodUtils/podssh:crates/podssh-terminal/` is
`PodUtils/podcrates:crates/pod-term/` now, with its own line numbers. The echo discipline,
`Event::Signal`, the passthrough and the ring of T-221 are there. Rule Q3 holds: a change of the
terminal code is done in PodUtils/podcrates (or asked as an issue there), and podssh takes it by the
next tag. The Premise's line of `echo.rs` that shows where a mark goes is `pod-term`'s
`src/echo.rs`.

2026-11-05. The Start condition's "the operator holds them (Q32)" no longer holds: Q92 (2026-11-03,
`docs/decisions.md`) released the holds, and T-107 to T-112 go by their priority
(`TODO/PROGRESS.md`, "The holds are released"). The Start condition is the list of entries alone.

2026-11-24 (draft). bash reads `--rcfile` only when it is interactive and not a login shell (bash(1),
INVOCATION), and serve starts a login shell (`-bash`): with `--rcfile` alone, a login bash would read
`/etc/profile` and `~/.bash_profile` and never the file. So bash runs as `bash --rcfile FILE -i`
with no dash, and the file reads the files of a login in a login bash's order (`/etc/profile`, then
the first of `~/.bash_profile`, `~/.bash_login`, `~/.profile`) before the hooks; the user's
`~/.bashrc` is read where those files read it, as at a login. zsh needs no change of the Approach:
its `ZDOTDIR` is read for each later start file, so serve's `.zshenv` gives the user's back first.

## Done

Drafted 2026-11-24 on the branch `d-serve-start`; merged, built and tested by the main session (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).

- `crates/podssh-ssh/src/server/marks.rs`: the marks' bytes, the marked echo of a submitted line, the
  start files of bash (`marks/bash-rc.sh`) and zsh (`marks/zshenv.sh`, after a line that gives
  `ZDOTDIR` back) in a `mkdtemp` directory, removed on drop. `start.rs` decides them for a login
  shell on a tty; `pty_child.rs` and `notify/mod.rs` start the shell with them and drop them at the
  session's end; `line.rs` marks the first prompt and each submitted line.
- The CLI: `--shell-integration` (`flags/serve.rs`, `serve.rs`, `--print-unit`'s words). The manual: a
  note of `serve`. `docs/terminal.md`, "Shell integration marks of `podssh serve` (T-120)";
  `docs/cli.md`, a bullet; `docs/STATUS.md`, a row.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_marks`: 6 passed (the marks' bytes,
  the files of bash and zsh, the line discipline with and without the flag, bash and zsh on a pty
  where this host has them, another shell and no flag).
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::line`: passed (in `cargo test -p podssh-ssh --lib`: 509 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1) (only the echo of a
  submitted line is marked).
- Waits for T-251: the gate's `ssh -tt` through `podssh serve --stdio --shell-integration` to bash
  (`ESC ] 133;A`, `ESC ] 7;file://`, the SHA-256 of `~/.bashrc` the same), no mark without the
  flag, and the plant that appends to `~/.bashrc`.
- `cargo todo remap docs/cli.md docs/terminal.md` after the merge.

# T-121: Install `podssh serve` or `podssh node` as a service with no privileges

**Source:** GitHub #20 (l0ng-ai/tty7: a one-time install with no privileges);
GitHub #18 (adonm/zuko `zuko install`; rustonbsd/iroh-ssh: a Linux and
Windows service).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A node that must outlive a logout or a reboot needs a service. The usual ways
(`systemctl enable`, a Windows service) need root or an administrator. A user
with no privileges needs a way that the host allows, found by a probe.

## Premise

- Read: podssh never assumes a tool or a privilege; it starts a program only
  when a probe found it (`AGENTS.md:416-469`).
- Read: a credential never goes on argv or into output (`AGENTS.md:359-364`).
  The command line of a unit file is argv, so it must hold no token.
- Read in the reports of GitHub #20 and #18, not verified here: tty7, zuko
  and iroh-ssh install services, and iroh-ssh adds a firewall rule (which
  needs privileges).

## Approach

1. `--install` and `--uninstall` for `serve` and `node`; settle the names in
   `crates/podssh-cli/src/flags.rs`.
2. Probe in order: `systemctl --user` answers (then a user unit in
   `~/.config/systemd/user/`, and `systemctl --user enable --now`); a
   `crontab` program (an `@reboot` line); else print the command to run at
   login, and exit 69. Windows: `schtasks` with a task at logon, which needs
   no administrator; never a Windows service.
3. The unit or task runs the binary at its absolute path with the node name.
   The tokens stay in the 0600 state file of T-078. Invariant: no credential
   in the unit file, the crontab or the task's command line.
4. A user unit stops at logout unless lingering is on. Say so, and never run
   `loginctl` for the user.
5. `--uninstall` removes exactly what `--install` wrote, and nothing else.
6. Same commit: the manual, `docs/cli.md`.

## Decision

- `podssh serve` has no command yet (the operator holds it, Q32): the flags
  go on `node` now, in `crates/podssh-cli/src/node_install/`, and `serve`
  takes the same module when it comes.
- A service starts with none of the shell's variables, and a node behind a
  proxy reaches no relay without them: the node's go into `node-NAME.env`, a
  private file beside the pair, which `--env-file` reads before anything
  else. Lost: `Environment=` lines in the unit, a file that others read,
  with a proxy's password in it; systemd's `EnvironmentFile=`, systemd's
  alone, with its own quoting, and nothing for cron or a task; no
  variables, which leaves a node behind a proxy dead at each boot.
- No token of the environment is carried: `PODSSH_RELAY_TOKEN` and the
  secrets of Cloudflare Access (whose file, `PODSSH_CF_ACCESS_TOKEN_FILE`,
  is). The node's credentials are its pair's, in its own file. A proxy's
  password is carried, in the private file: a proxy that asks for one is
  not reached without it.
- podssh's own variables are carried by their prefix, but for the secrets
  and `PODSSH_OFFLINE`. Lost: a list of names, which a new variable would
  miss.
- systemd: `daemon-reload`, `enable`, then `restart`. Lost: `enable --now`,
  which leaves a running node on its old words when `--install` runs
  again. `RestartPreventExitStatus=64 77 78`: no restart changes a refused
  flag, pair or setting.
- cron: the `@reboot` line runs at the next boot, and the node is not
  started now: podssh leaves no process of its own behind. The table goes
  to `crontab` through a private file of the cache, as it holds the user's
  other lines.
- Windows: a task made from XML (UTF-16), with a logon trigger and a
  principal that name `USERDOMAIN\USERNAME`, `InteractiveToken` and
  `LeastPrivilege`: a user with no privilege may make a task at logon for
  itself alone. Lost: `schtasks /SC ONLOGON`, which reports say a user with
  no privilege is refused; the Startup folder, a console window at each
  logon; a Windows service, which needs an administrator.
- `--uninstall` removes the files that `--install` wrote, not the
  directories that it made.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_install
```

The test file crates/podssh-cli/tests/serve_install.rs writes the unit, the
crontab line and the task XML into a temporary home with fake probe answers.
Each holds the absolute path and the name, and none holds the token that the
test puts in the environment. `--uninstall` leaves the home as it was. A
planted unit with the token on its command line fails. A run on a host with
systemd is recorded in `docs/STATUS.md`.

## Done

2026-10-30. `podssh node NAME TARGET --install` makes the node a service of
its user by the first way that a probe finds, and `--uninstall` removes what
it wrote (`crates/podssh-cli/src/node_install/`); `--env-file FILE` reads the
node's variables from a private file before anything else. The unit, the
line and the task run the binary by its absolute path with the node's
TARGET and flags and `--env-file`, and hold no token. `podssh serve` takes
the same module when it comes (Decision).

- Linux, 2026-10-30: `cargo test -p podssh-cli --test serve_install`, 5
  passed (fake `systemctl` and `crontab` on PATH, made of shell builtins:
  the unit and the line hold the binary's absolute path, NAME and
  `--env-file`, and no token of the pair or of the environment; the private
  `node-NAME.env` holds the proxy with its password and no token; the
  user's other lines of the crontab stay, and a second `--install` leaves
  one line; with neither program, the command to run at login and 69; the
  refusals; `--env-file` read first, a file that others can read and a
  token in it refused); `--lib node_install::`, 5 (each quoting, the unit,
  the crontab's lines, the task's XML, the variables); the lib 362, `node`
  11, `node_plain` 3, `node_routes` 2, `flag_table` 8, `man_page` 10;
  clippy and rustfmt clean.
- Planted: a token in the unit; the test failed at its check of tokens;
  restored, it passed.
- A host with systemd, 2026-10-30: the workflow `service live` (run
  41066805844, a GitHub runner, ubuntu-24.04) made a pair on the live relay,
  and `--install` gave "a user unit of systemd, ...podssh-node-svc-....service,
  enabled and started" and "lingering is on for runner"; no token of the
  pair was in the unit or its file of variables; systemd had the unit
  active, the node's journal said "online: the relay takes this pair's
  sessions", and `relay status` "online, 0 sessions"; `--uninstall` said
  "removed the user unit ... (stopped and disabled)" and "removed the file
  of its variables", and nothing was left.
- Not measured: the task of Windows (its XML is tested on each system, and
  `schtasks` runs in no test), and a crontab of a real cron at boot.
- 2026-10-30, later: the release build for Windows on ARM (T-218, run
  41074530703) warned that six items of `node_install/text.rs` are never
  used there: the unit's mark and writer, and the crontab's, which only Unix
  reaches. Each now allows dead code on Windows, as the task's XML does on
  Unix. Linux: clippy with `-D warnings`, `--lib node_install` 5 passed; the
  next Windows builds of CI show the warnings gone.

# T-122: `podssh serve`: each pty child in its own transient scope when systemd is there

**Source:** GitHub #20 and GitHub #19 (menhera-org/ssh-obi `src/systemd.rs`:
no systemd assumption).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

On a host with systemd, the children of a service live in the service's
cgroup. A stop of the `podssh serve` unit (T-121) then stops each user's shell
too, and their memory counts against serve. sshd moves each session to its
own scope; serve does nothing like it.

## Premise

- Read: podssh must not assume systemd, and starts a program only when a probe
  found it (`AGENTS.md:416-469`, `docs/target-environment.md:116-118`).
- Read: T-110 and T-111 start each child with `setsid`, in serve's cgroup.
- Read in the report of GitHub #19, not verified here: ssh-obi moves its pty
  children into a transient scope when systemd is there, and works without
  it.

## Approach

1. Probe once at the start of serve: `systemd-run` on `PATH`, and
   `systemctl --user is-system-running` answers within 2 s.
2. When both pass, start each pty child through
   `systemd-run --user --scope --unit=podssh-serve-<session> -- SHELL ...`.
   The scope keeps the child's process tree; `setsid` and the controlling
   tty work as before.
3. When the probe fails, start the child directly, as now, with one log line
   at the start. Invariant: no session fails because systemd is absent or
   slow.
4. A failure of `systemd-run` for one session falls back to a direct start,
   with one log line.
5. Same commit: the serve notes, `docs/STATUS.md`.

## Decision

2026-11-24 (draft). The child is moved by the user's manager's `StartTransientUnit` with its pid,
through `busctl`, while it is held between its fork and its exec (see Correction), not started
through `systemd-run --user --scope -- SHELL`. Lost: `systemd-run`, because it execs the shell
itself. A failure of it after a passing probe (a manager that refuses to move a process of a system
unit's cgroup, a unit that exists) would print its words on the user's pty and end the session with
status 1, which breaks Approach item 4: serve could not tell it from the shell's own end. And it
cannot set argv\[0\], so a login shell would lose its dash. Lost too: moving the child after it
started, with no hold, which leaves each process that the shell starts in its first milliseconds (a
login's start files) in serve's cgroup.

The hold: two pipes made with `O_CLOEXEC`; the child writes its pid on one and reads the other
between its fork and its exec; a thread of serve's, started before the spawn (which returns only at
the exec), reads the pid within 2 s, calls `busctl` within 2 s, waits up to 1 s for
`/proc/PID/cgroup` to name the scope, and writes the byte that lets the child go, from a drop guard
so that every path writes it. serve keeps its own ends open until the spawn returns, so the child's
write never meets a closed pipe (its SIGPIPE would kill it), and the child closes serve's ends first.
The handler waits in the spawn for at most those 5 s, which is the bound of a slow manager.

Each child on a kernel pty takes a scope, a command with `-t` too ("each pty child"). A tty that
serve answers (T-776) and the line discipline (T-111) keep their children in serve's cgroup: their
children are not on a pty, and the hold beside the seccomp filter's own hand-over is left for a
later entry if it is wanted. The probe runs on Linux alone, and is said once at the start where it
fails; on another system there is no probe and no line, as systemd is not there to miss. With
`--no-shell` nothing runs on a pty, and there is no probe.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_scope
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

The test file crates/podssh-ssh/tests/serve_scope.rs checks the command line
that is built, and the fallback when the probe fails. The box has no systemd,
so its serve steps show that sessions work and the log names the fallback. On
a host with systemd, `systemctl --user list-units 'podssh-serve-*'` lists the
scope of an open session; that run is recorded in `docs/STATUS.md`.

## Start condition

T-107 to T-112 are done: `podssh serve` exists, with its authorized keys and its answer to each
request. The operator holds them (Q32, `docs/decisions.md`), so this entry waits as they wait.

## Correction

2026-11-05. The Start condition's "the operator holds them (Q32)" no longer holds: Q92 (2026-11-03,
`docs/decisions.md`) released the holds, and T-107 to T-112 go by their priority
(`TODO/PROGRESS.md`, "The holds are released"). The Start condition is the list of entries alone.

2026-11-24 (draft). The Approach's probe of `systemd-run` on `PATH` becomes `busctl` (with
`systemctl`, and `/run/systemd/system` as sd_booted checks it): the move is asked by `busctl`
(Decision). Its item 2 (`systemd-run --user --scope --unit=podssh-serve-<session> -- SHELL`)
becomes a hold of the child between its fork and its exec while `busctl --user call
org.freedesktop.systemd1 ... StartTransientUnit` moves its pid into `podssh-serve-PID-N.scope`;
the scope keeps the child's process tree, and `setsid` and the controlling tty work as before, as
item 2 asks. The Premise's `AGENTS.md:416-469` is section 5's rules 1 to 3 (probe at run time, one
connection, no helper but a program that a probe found); `busctl` is such a program.

## Done

Drafted 2026-11-24 on the branch `d-serve-start`; merged, built and tested by the main session (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).

- `crates/podssh-ssh/src/server/scope.rs`: the probe (`probe`, `probe_with`), the unit's name, the
  arguments of `busctl`, the reading of `/proc/PID/cgroup`, and (Linux) the hold of the child with
  its thread. `start.rs` gives the tool to each child on a pty; `pty_child.rs` arms the hold around
  the spawn and says a move that failed. `Settings::scope` (None by default).
- The CLI: the probe at the start of `podssh serve` on Linux, and its one line where it fails
  (`serve.rs`). The manual: a note of `serve`. `docs/cli.md`, a bullet; `docs/STATUS.md`, a row.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_scope`: 5 passed, this container having no user manager (the call's
  arguments, the cgroup file, the probe's nine cases, a move that fails and one that hangs leaving
  the session where serve is within the bound with one line, and a child in its scope on a host whose
  user manager answers).
- `sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh`: waits for T-251 (the box
  has no systemd: its serve steps work, and the start says `each session stays in serve's own
  cgroup`).
- On a host with systemd, `systemctl --user list-units 'podssh-serve-*'` during a session:
  waits for a host with a user manager (this container has none), to record in `docs/STATUS.md`.
- `cargo todo remap docs/cli.md` after the merge.

# T-123: `podssh serve` accepts `tcpip-forward` from a standard `ssh -R`

**Source:** GitHub #18 (EpicEric/sandhole: reverse proxying through a stock
`ssh -R`, with no other software on the client).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A user who runs `ssh -R 8080:localhost:3000 node` expects a port of the node
to reach the user's local service. In a cage, `podssh serve` cannot do it in
the usual way: the server must listen, and the cage refuses `bind`. Today the
default of russh refuses each `tcpip-forward` with no reason.

## Premise

- Read: the default `tcpip_forward` of russh answers false
  (`Eugeny/russh:russh/src/server/mod.rs`, lines 771-779).
- Read: the cage refuses `bind` (`docs/target-environment.md:25`; the box:
  `scripts/box/probe.sh:109-117`). The operator's ruling on Q1 (2026-10-08)
  allows a listener only when the user asks and a probe allows the bind.
- Read: `docs/design.md:1484-1486` allows a listener on the far side. The relay
  is a listener that podssh does not run: a node name takes operator
  sessions (`docs/relay.md:894-918`).
- Read in the report of GitHub #18, not verified here: sandhole publishes
  services through a stock `ssh -R`.

## Approach

1. No bind in the cage. Answer `tcpip-forward` with a new pair at the relay
   (T-078). Each operator session on that name opens a `forwarded-tcpip`
   channel to the client, toward the address and port of the request.
   Invariant: serve binds no socket for `-R`.
2. Answer success, with a port number for a request of port 0. Give the relay
   name in serve's log, and on stderr of the client's session when one is
   open. Measure what OpenSSH shows of an `SSH_MSG_DEBUG` with
   `always_display` set.
3. `cancel-tcpip-forward` stops the pair (`POST /v1/stop`, T-078). The tokens
   of the pair never go to output.
4. A real listener on the node only when serve's user turns it on and the
   bind probe of T-124 passes (loopback by default); else the pair of step 1.
5. Limits: a stated number of forwards for each connection; each forward
   ends with its connection.
6. Same commit: `docs/cli.md`, the serve notes.

**The donor study (2026-11-18, PodUtils/podssh#317), report 11.** (antoniomika/sish at its pinned commit): sish's forward handler is the model for the rows that step 1 and step 5 hold. Rules to take: (a) the request chooses a row kind (port 80 or 443: a name; 443 with an `sni-proxy` option: a TLS pass-through; another port: a raw route; antoniomika/sish:sshmuxer/requests.go:174-205); (b) a duplicate key joins a row only when the route matches and balancing is on, else the forward is refused or given a random name (antoniomika/sish:sshmuxer/httphandler.go:22-39); (c) one idempotent teardown for `cancel-tcpip-forward`, a closed connection and a failed bind, under one lock, and the row leaves only when its last backend leaves (antoniomika/sish:sshmuxer/requests.go:77, :365-378, :499-504); (d) an unauthenticated connection has a timer (antoniomika/sish:sshmuxer/sshmuxer.go:298), which is T-631. The sniffing of the first bytes (TLS by `0x16 0x03`, SSH by `SSH-`, HTTP by a method and a space, under the accept deadline) belongs to the shared listener of T-631 and T-644, not here; sish dedicates a port to each and needs only the TLS peek (antoniomika/sish:httpmuxer/https.go:40, :127). A certificate on demand for a name that a row holds is T-433's and `podssh funnel`'s question, not this entry's. Unverified in podssh: that `russh` gives the forward's bind name unchanged to `tcpip_forward`.

**The donor study (2026-11-18, PodUtils/podssh#317), report 12.** (rapiz1/rathole at its pinned commit, now rathole-org/rathole). podssh already has the proof that rathole's handshake gives (`pod-session`'s 16-byte id and nonces), so do not copy the handshake. Two rules are worth taking for the `-R` registry of step 1. First, a lane is bound to a generation of its forward: a reload or a new `tcpip-forward` for the same bind bumps the generation, a lane of an older one is closed, and the listener is kept when the bind is unchanged, so that in-flight flows survive (rathole-org/rathole:src/server.rs:228-235, :369-379). Second, a forward that names a service that does not exist is refused before any proof is read (rathole-org/rathole:src/server.rs:301-307). A change of `podssh share` (T-433) takes no lane away today (a share is read for each session); say in `docs/mesh.md` whether a removed share ends its open lanes, and test it. Where the registry needs the service digest in `pod-session`'s OPEN, that is an ask of podcrates by a COORD issue, not a change here. Rathole declares balancing out of scope (rathole-org/rathole:docs/out-of-scope.md:3), which agrees with report 11's rule that a duplicate joins only on the same owner.

**The donor study (2026-11-18, PodUtils/podssh#317), report 23.** (pgrok/pgrok at its pinned commit). If a node ever routes HTTP by name to a `-R` forward, take three rules of pgrok: the forward's listener is on `127.0.0.1` only, never `0.0.0.0`, so the port is not a second, unauthenticated entrance; the name is kept in the per-forward record, not in a field of the connection, so a connection with several forwards cannot orphan one (pgrok/pgrok:internal/sshd/, the registry of a Host to a forward); and the Host is lowercased and cut of its port once, on both sides of the lookup. The name belongs to the authenticated key; the SSH user name, which stock OpenSSH always sends, can be a label under that key (`ssh -R 0:localhost:3000 staging@node` binds "staging" for the key), so no client of podssh's own is needed. The ingress listener only looks up the Host and proxies, and is fronted by T-631's deadline and cap. Step 1 (no bind in the cage) is unchanged: the registry maps a name to the relay pair, not to a socket. The relay role (T-720) already names nodes, so the name registry is asked of it, not written beside it.

## Decision

2026-11-24 (a drafting agent).

- The seam: `podssh_ssh::server::remote_forward::Publish`, a trait of `Settings::remote`, publishes
  each forward and is given an `Opener` that opens a `forwarded-tcpip` channel toward the request's
  address and port for each session that comes. The server keeps the table of a connection's forwards
  (`Forwards` in the handler) and refuses before any publish (`--no-forwarding`, the key's
  `no-port-forwarding` or `restrict`, a port past 65535, an address that is no name, more than
  `MAX_REMOTE_FORWARDS` = 8, the same address and port twice). One teardown, `Stop`, runs once when
  a forward leaves its table: by `cancel-tcpip-forward`, or by the connection's end (report 11, rule
  c). Lost: the relay's pair made in `podssh-ssh`, which does not depend on `podssh-relay`'s pairs
  and would bind the server to one road; a listener on the node, which step 4 keeps for later.
- No publisher, which is serve's default today, refuses each request with a line of serve's log, as
  russh's default refused it with none.
- A publish runs inside russh's session loop (`vendor/russh/src/server/encrypted.rs:2091-2099`
  awaits `tcpip_forward` before the next message), so the CLI's publisher must bound its time; the
  relay's pair request has the bounds of the relay client.
- Kept out: `permitlisten=` stays a line unused (`crates/podssh-ssh/src/server/options.rs:66`), as
  serve would not honour it while it binds nothing; a name per key (report 23) waits for the relay
  role's names (T-720).

2026-11-24 (a drafting agent, the CLI's publisher).

- One pair for each forward, made at the first host of `relay_settings::relays` (`PODSSH_RELAY`,
  else the default), as step 1 says, over `pod-relay`'s `pair::create`, `reverse::run` and
  `pair::stop` (taken; no copy). Lost: one pair for serve with a route of its node for each forward
  (T-089), which would hold one socket for all, but a cancel could not stop a pair (step 3), a route
  travels only in the end-to-end channel, and the one connect token would reach each forward of
  each client.
- Rule 2 (`AGENTS.md`): each forward is a session that the client asked for; its connections go
  one after another (the pair, the node's socket, the stop), through `HTTPS_PROXY`, as `podssh node
  --temporary` (T-167) makes them, and nothing binds. No new exception is written. If the operator
  reads rule 2 as one connection for serve's whole process, the 8 forwards of a connection are 8
  sockets: a question for `TODO/PROGRESS.md`, not raised here.
- The way in for an operator: the pair is stored under a label of its own, `rPORT-XXXXXX` (24
  random bits, drawn again where a stored pair holds it), so that `podssh operator LABEL` on serve's
  host takes it as any stored pair; no token is printed. Lost: printing the operator's part (a
  token in output); an operator file beside serve (a second place of a credential, and a path to
  choose); a fixed label `rPORT` (two serves, or a crash, would meet a stored pair of another).
- Each session runs `Layered` over `E2e`, as `podssh node`'s default does, with a key for this
  forward alone (ephemeral; its fingerprint in serve's log) and the door of the connect token
  (`channel::admit_of(None)`). Lost: `--plain` with no channel (an operator then needs `--no-e2e`,
  and a service that waits for its client, as HTTP does, would stall the operator's wait for the
  first byte); a key file in the cache for each forward (files left behind for one-off names).
- Port 0: the publisher chooses a port from 49152 to 65535; the server keeps the choice in the
  `Opener` (an `Arc<AtomicU32>` that the publish's answer sets), as OpenSSH's client matches a
  `forwarded-tcpip` by the port that it was told (below). The merged
  side named port 0 in each channel of such a forward: a defect, repaired here, and its test now
  opens a channel of the port-0 forward. A port chosen that the connection holds already is refused,
  the new forward stopped.
- The publish bounds itself at 20 s (the pair, then the line `online` of its node), as russh reads
  the next message after it; each early return drops the forward's stop, so the task stops what it
  made. The node, the pair's stop and the forget of the stored copy are one task's, in that order.
  serve's end (`--stdio`, `--listen`, NAME) waits for those tasks, 12 s at most, before its runtime
  goes (`serve_forward::end_all`); without it a `--stdio` serve would end before `POST /v1/stop`.
- The client's line: `SSH_MSG_DEBUG` with `always_display` at once, and the stderr of the next
  session that runs a program (queued, 8 at most, each shown once). Read on 2026-11-24 at the
  `master` of openssh/openssh-portable: `openssh/openssh-portable:packet.c:1923-1932` reads the
  debug message's flag and drops it, and logs the text by `debug("Remote: %.900s")`, so it shows at
  `-v` alone; `openssh/openssh-portable:ssh.c:2274` runs `ssh_init_forwarding` before
  `openssh/openssh-portable:ssh.c:2322` opens the session, so a session rarely exists when a
  forward is answered, hence the queue; and `openssh/openssh-portable:ssh.c:1969-1979` prints
  `Allocated port N` and moves the forward's permission to that port, by which `forwarded-tcpip`
  is matched. Under `--stdio` as a ProxyCommand, serve's stderr is
  the client's terminal already. Lost: a line on a session's stderr at the moment of the publish
  (none is open then); `always_display` alone (OpenSSH ignores it).
- Step 4 (a listener on the node behind T-124's bind) is not in this draft: it needs a flag of its
  own, its rows in the flag table, the manual and the parity tests; the entry stays partial for it.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_remote_forward
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_remote_forward
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_remote_forward -- --ignored
```

The first runs the mapping from a request to a pair and a channel, against a
stand-in relay in memory. The second runs OpenSSH's `ssh -R 0:127.0.0.1:PORT`
through `podssh serve --stdio` and the stand-in relay of the reverse road, then
`podssh operator LABEL` reads the banner of the client's service; the third
does the same through the live relay (the Correction of 2026-11-24 moved both
from `podssh-ssh`, as they need the binary). A planted serve that binds a
socket fails a check that counts the listening sockets of serve.


## Start condition

T-107 to T-112 are done: `podssh serve` exists, with its authorized keys and its answer to each
request. The operator holds them (Q32, `docs/decisions.md`), so this entry waits as they wait.

## Correction

2026-11-05. The Start condition's "the operator holds them (Q32)" no longer holds: Q92 (2026-11-03,
`docs/decisions.md`) released the holds, and T-107 to T-112 go by their priority
(`TODO/PROGRESS.md`, "The holds are released"). The Start condition is the list of entries alone.

2026-11-24 (a drafting agent), read at `e9db680f`: russh's default `tcpip_forward` answers false in
the vendored copy at `vendor/russh/src/server/mod.rs:989-997` (the Premise's lines 771-779 are of
the release on GitHub). The report's open question holds: russh gives the request's address to
`tcpip_forward` unchanged, and sends the port that the handler sets for a request of port 0
(`vendor/russh/src/server/encrypted.rs:2091-2110`). `docs/target-environment.md:25` and
`scripts/box/probe.sh:109-117` were not read again.

2026-11-24 (a drafting agent, the CLI's publisher). The Prove's second command cannot run in
`podssh-ssh`: OpenSSH through `podssh serve --stdio` and `podssh operator` need the binary. The
stand-in relay's run and the live one are `podssh-cli`'s
`crates/podssh-cli/tests/serve_remote_forward.rs` (the live one ignored), with the count of serve's
listening sockets from its descriptors and its TCP tables in /proc, where /proc gives them. The
merged server's side named port 0 in each `forwarded-tcpip` of a port-0 forward, which OpenSSH
matches by the allocated port: repaired (the Decision above).

## Done

Partial (WIP, drafted 2026-11-24; merged, built and tested by the main session, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1):

- The server's side: `crates/podssh-ssh/src/server/remote_forward.rs` (`Publish`, `Publisher`,
  `Opener`, `Published`, `Stop`, the table `Forwards` and its refusals), the handler's
  `tcpip_forward` and `cancel_tcpip_forward` (`crates/podssh-ssh/src/server/handler.rs`; its
  direct-tcpip body moved to `handler_forward.rs` so the file stays at 500 lines), and
  `Settings::remote` (None in `podssh serve`, so each `-R` is refused with a line; the draft below
  gives it the relay's publisher).
- Tests: `remote_forward_tests.rs` (each refusal before a publish, one table; a teardown runs once by
  a cancel or by the connection's end) and `crates/podssh-ssh/tests/serve_remote_forward.rs` (the
  Prove's first command: against a stand-in in memory, port 0 told the published port, a session's
  channel names its request and carries bytes both ways, the same forward twice refused, a cancel and
  the connection's end each stop once; no publisher and `--no-forwarding` refuse with nothing
  published). `cargo test -p podssh-ssh --test serve_remote_forward`: 2 passed;
  `cargo test -p podssh-ssh --lib server::remote_forward`: passed (in `cargo test -p podssh-ssh --lib`: 509 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The manual says that a client's `-R` is refused, and why (`notes_serve.rs`; the draft below
  replaces that sentence).

Drafted 2026-11-24 on the branch `d-t123`; merged by the main session with Q108's flag, built and tested on `main`
after the take of podcrates `v0.83.0` (2026-11-24, Rust 1.99.1). The merge put the publisher behind `--publish-remote` (off by
default, Q108): without it each `-R` is refused with the line "serve binds no socket for -R; serve --publish-remote
publishes it at the relay", as before T-123, and `serve_algorithms_openssh.rs` is as it was. A new test,
`without_publish_remote_a_forward_is_refused_and_no_pair_is_made`, holds that. The merge also cut three sentences of
the manual to 25 words, and named the debug message without the protocol's name of the message, which the manual's
check read as a variable:

- The CLI's publisher, steps 1 and 3: `crates/podssh-cli/src/serve_forward.rs` (a pair for each
  forward by `pod-relay`'s `pair::create`, stored under `rPORT-XXXXXX`; its node by
  `reverse::run` with `Layered` over `E2e` and a key of the forward alone; `ToClient`, whose
  `Handler::open` calls the `Opener` within 8 s; the publish bounded at 20 s, answered at the
  node's `online`; the `Stop` ends the node, then `POST /v1/stop` within 10 s, then forgets the
  stored copy, or names `podssh relay revoke LABEL` where the relay did not answer; `end_all`, which
  `serve --stdio`, `serve_listen::run` and `node::run_node` wait on before their runtime goes).
  `serve.rs` sets `Settings::remote` to it.
- The server's side: the `Opener`'s port is the one published (port 0 named 0 before: repaired);
  a published port that the connection holds, or 0, or past 65535, is refused and stopped;
  `Published::reach`, the operator's way in for the client's line; the line by `SSH_MSG_DEBUG`
  (`handler_forward.rs`, where `tcpip_forward`'s body moved) and on the stderr of the next session
  that runs a program (`Forwards::untold`, in `handler.rs`'s `start`).
- Tests: `remote_forward_tests.rs` (the client's line and its one showing);
  `crates/podssh-ssh/tests/serve_remote_forward.rs` (a channel of the port-0 forward names the
  published port); `serve_forward.rs`'s own (the words of each end of a node, the label's shape, an
  end with no forward at once); `crates/podssh-cli/tests/serve_remote_forward.rs` (OpenSSH's
  `ssh -v -N -R 0:127.0.0.1:PORT` through `serve --stdio --publish-remote` and the stand-in relay: serve's line, the
  pair stored, OpenSSH's `Allocated port` and `Remote: podssh serve: -R ... is published as LABEL`,
  no listening socket of serve, `podssh operator LABEL` reads the test server's banner, the client's
  end stops the pair (the stand-in's `reverse: stopped NAME`) and forgets the copy, no line holds a
  token; `PODSSH_OFFLINE` refuses the forward, 255 with `ExitOnForwardFailure`; the live relay,
  ignored).
- The manual (`notes_serve.rs`, a note of its own), `docs/cli.md` (a bullet, and the row of
  `REQUEST_FAILURE`), `docs/STATUS.md` (the row).
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_remote_forward`: 2 passed.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::remote_forward`: passed, in `--lib`'s 548.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve_forward`: passed, in `--lib`'s 1287.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man::notes_serve` (the note names the cap):
  passed; `man_page` 11, `man_flag_parity` 6, `flag_table` 9, `man_json` 4 passed.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_remote_forward`: 4 passed, with OpenSSH 9.6p1.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_algorithms_openssh`: 4 passed.
- The whole suite on `main` with the take of `v0.83.0`: 429 suites, 4294 passed, 3 failed (`job_far`, at this
  container's stand-in of `rm`, as before).
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_remote_forward -- --ignored` (the live
  relay): not run here (this container's proxy passes HTTPS alone; it runs as a live test of the relay, T-251).
- The types: the build holds both (`ChannelStream<russh::server::Msg>` as a node handler's `Stream`, and
  `Forward::run`'s future as `Send`).
- `cargo todo remap docs/cli.md` after the merge (a bullet added in the section of `podssh serve`).
  The citations of `crates/podssh-cli/src/node.rs`, `crates/podssh-cli/src/serve.rs` and
  `crates/podssh-ssh/src/server/handler.rs` were moved by hand, each line compared; a `cargo todo
  remap` of those files should change nothing.

Left (the entry stays partial): step 4, a listener on the node where serve's user asks for one,
behind T-124's bind (a flag, its rows in the flag table, the manual and the parity tests); the
live run above.

Q108 was settled by the owner on 2026-11-24, as recommended (`docs/decisions.md`, exception 10 of rule 2).

2026-11-25, step 4 in the main session: `podssh serve --remote-listen` answers a client's `-R` with a listener on
this host's `127.0.0.1` (`crates/podssh-cli/src/serve_listen_forward.rs`, a second `Publish` beside the relay's): the
port asked, or one that the system picks for port 0, whatever address the client named (sshd's `GatewayPorts no`);
each connection opens a `forwarded-tcpip` channel naming its own address and port, 32 at once for a forward at most;
a bind that fails refuses the forward with its reason, or gives it to `--publish-remote`'s pair where both are on;
`PODSSH_LISTEN=no` refuses the flag at serve's start (78); the forward's end aborts the listener. The flag's row
(`crates/podssh-cli/src/flags/serve.rs`), `--print-unit`'s switch, the manual's note of serve, `docs/cli.md`, and
`scripts/repo_listeners.py` (exception 1 of rule 2: a listener that the user asks for, the bind its probe).

Results (2026-11-25, OpenSSH 9.6p1): `CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_remote_forward`: 6
passed, 1 ignored (the live relay); the new cases: OpenSSH's `ssh -R 0:...` through `serve --stdio --remote-listen`
is told the bound port, a connection to `127.0.0.1:PORT` reads the banner of the client's service, serve holds that
one listening socket and makes no pair, and the client's end closes it; `PODSSH_LISTEN=no` ends serve with 78 and its
line. Planted: a listener that never accepts fails the first (no banner); the check of `PODSSH_LISTEN` removed fails
the second. What waits: the live run of the relay's pair (`-- --ignored`; this container's proxy intercepts the
relay's TLS), with the release checks (T-251).


# T-124: `podssh serve --listen`: SSH on a TCP port on a host that allows it

**Source:** GitHub #18 (EpicEric/sandhole `src/config.rs`, lines 197-210:
`connect_ssh_on_https_port`; VLOD-ZDOV/quic-ssh: TLS over TCP on one port);
the operator's ruling on Q1 (2026-10-08).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Outside a cage, an operator may want `podssh serve` as a plain SSH server: on
a VM with no sshd, or on a network that lets only port 443 in. Without
`--listen`, serve reaches clients only through `--stdio` and the relay.

## Premise

- Read: the operator ruled on Q1 (2026-10-08): a local listener is allowed
  when the user asks for it and a probe at run time allows the bind. The
  default is loopback and AF_UNIX; the user can set the address and can turn
  listening off. The rules still say that podssh never listens
  (`AGENTS.md:418-446`, `docs/architecture.md:301-318`).
- Read: russh has the listener: `Server::run_on_socket` and `run_on_address`
  (`Eugeny/russh:russh/src/server/mod.rs`, lines 900-1010 at `22c3b88`). doctor binds a
  TCP and an AF_UNIX socket to test the host, listens once on each, and closes them at once
  (`crates/podssh-cli/src/doctor/unix.rs:150-276`).
- Read in the report of GitHub #18, not verified here: sandhole can take SSH
  on its HTTPS port, and quic-ssh falls back to TLS over TCP on one port.

## Approach

1. The probe first. Before each bind, run doctor's bind probe for that exact
   address. When it fails, exit 69 with one line that names the address, the
   errno and the remedy, for example "cannot listen on 127.0.0.1:2222: bind
   refused (Permission denied); use --stdio or podssh serve NAME". Invariant:
   no listener without the flag and a probe that passed.
2. `--listen ADDR`, which can be given more than once: `PORT` alone is
   loopback, `unix:PATH` is AF_UNIX, and another address only when the user
   writes it. Listening is off unless asked; `--no-listen` turns off a
   listener that a settings file asks for (T-048).
3. Each accepted connection goes to the entry point of `--stdio` (T-107).
   `from=` of T-114 now has a client address to match.
4. Limits: a cap on connections at once and on connections that have not
   authenticated, and russh's constant rejection time.
5. Later step: SSH and TLS on one port. Read the first bytes: `SSH-2.0-` goes
   to SSH; a TLS ClientHello (0x16) is refused.
6. Same commit: the flags, the manual, `docs/cli.md`, and the rules in
   `AGENTS.md:418-446` and `docs/architecture.md:301-318`, which then name this
   exception and the ruling.

## Decision

2026-11-24 (a drafting agent).

- The accept loop serves each connection through `server::serve_under` under one `Control` and one
  `Keys` for the whole listener, as `podssh serve NAME` does (`crates/podssh-cli/src/node_serve.rs`),
  so a stop, a reload and `--revoke-ends-sessions` span each connection. Lost: russh's
  `run_on_socket`, which owns its accept and its handler factory and knows nothing of serve's table
  of live connections (T-842), its stop (T-117) or the client's address for `from=`.
- The binds reuse `pipe`'s: its address grammar (`tcp_port`, `socket_name` of
  `crates/podssh-cli/src/pipe/address.rs`) and its socket of mode 0600 with the check of the peer's uid
  (`pipe::listen::Listener`); TCP binds with tokio as `ssh -L` does
  (`crates/podssh-cli/src/ssh/local_bind.rs`), for the client's address. Lost: a third listener
  module. PodUtils/podcrates has no listener of this shape (`pod-link`'s tcp carrier listens for
  its own TLS), so nothing is asked there.
- The binds come before the drop of the capabilities (`harden::Moment::AfterBind`), in a runtime of
  one thread, as the relay role binds before its drop. Lost: the drop at the start, as `--stdio`
  drops, which would refuse each port under 1024 even where the start holds
  `cap_net_bind_service`.
- `--max-connections N` (default 64, 1 to 65536): a client past it reads serve's version line and
  a DISCONNECT of reason 12 in the clear, then serve reads its bytes until its end (at most 64 KiB
  and 5 s) so the close sends no reset ahead of the words. At most 16 such refusals at once; past
  them a connection is closed with no word, and one line a second says so. Lost: a close with no
  word for each (OpenSSH's `MaxStartups`), which tells the client nothing; a DISCONNECT through
  russh, which first needs the client's version line and sends its KEXINIT, so the refusal would
  come after the key exchange began and cost a task for each.
- `--no-listen` is not added: no settings keyword asks serve to listen (T-048's keywords are the
  relay's), so it would turn off nothing; `PODSSH_LISTEN=no` is the switch, refused with 78 before
  any bind. Lost: a flag that does nothing, which the manual would have to explain.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_listen
sh scripts/dev.sh check
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

The test file crates/podssh-ssh/tests/serve_listen.rs binds loopback port 0
and an AF_UNIX path, and checks the connection caps. In the gate, OpenSSH's
`ssh -p PORT` logs in to `podssh serve --listen PORT`. In the box, where the
seccomp filter refuses `bind`, a new step shows that serve exits 69 with the
line that names the address and the errno. A planted serve that binds before
the probe, or with no `--listen`, fails a check of its open sockets.

## Start condition

T-107 to T-112 are done: `podssh serve` exists, with its authorized keys and its answer to each
request. The operator holds them (Q32, `docs/decisions.md`), so this entry waits as they wait.

## Correction

2026-11-05. The Start condition's "the operator holds them (Q32)" no longer holds: Q92 (2026-11-03,
`docs/decisions.md`) released the holds, and T-107 to T-112 go by their priority
(`TODO/PROGRESS.md`, "The holds are released"). The Start condition is the list of entries alone.

2026-11-24 (a drafting agent), read at `e9db680f`:

- The Premise's "the rules still say that podssh never listens" no longer holds: rule 2 of
  `AGENTS.md`, section 5, names as its first exception "a listener that the user asks for, when a
  probe at run time allows the bind". Step 6 changes no rule of `AGENTS.md`; the list of listeners
  that the user asks for in `docs/architecture.md:307-308` names `podssh serve --listen`.
- Step 1: the bind is the probe, as `pipe`'s listeners decided (T-177,
  `crates/podssh-cli/src/pipe/listen.rs:1-6`): a probe socket bound and closed before the real bind
  adds a second listener and a race, and proves nothing that the bind does not. A refusal by the
  host is 77, as `pipe` exits for it (`crates/podssh-cli/src/pipe/listen.rs:68-72`), not 69; another
  failure (a port in use) is 69.
- Step 4: the cap on connections that have not logged in, and the deadline from the accept, are
  T-631's; this entry gives the cap on connections at once. russh's constant rejection time is
  already in serve's settings (`auth_rejection_time`, russh's 1 s, with the first `none` at 0:
  `crates/podssh-ssh/src/server/mod.rs`, `config`).
- Step 5 (SSH and TLS on one port) is the relay role's `--sshd ADDR:PORT` (T-644, done), which
  peeks the first bytes and hands `SSH-` to an sshd: `podssh relay serve --sshd 127.0.0.1:2222` in
  front of `podssh serve --listen 2222` serves both on 443. Not written a second time in serve
  (shared code first).

## Done

Drafted 2026-11-24; merged, built and tested by the main session (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).

- The listener: `crates/podssh-cli/src/serve_listen.rs` (`Plan::of`, `Bound::all`, `run`), with its
  unit tests in `crates/podssh-cli/src/serve_listen_tests.rs` (each `--listen` value and its words,
  the cap's bounds, a plan with an address twice, the line of a failed bind, a bind of port 0 and a
  socket of mode 0600 whose file goes with it, a port taken is 69). `cargo test -p podssh-cli --lib
  serve_listen`: passed (in `cargo test -p podssh-cli --lib`: 1279 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The caps and the refusal: `crates/podssh-ssh/src/server/listen.rs` (`Gate`, `Entry`, `refuse`,
  the DISCONNECT packet in the clear), its tests in `listen_tests.rs` (each length of a reason reads
  back, the cap and the refusals' cap give their places back, a refusal ends at the client's end).
  `cargo test -p podssh-ssh --lib server::listen`: passed (in `cargo test -p podssh-ssh --lib`: 509 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `crates/podssh-ssh/tests/serve_listen.rs`: russh's client over a loopback port and a Unix socket,
  `from="127.0.0.1"` met and `from="10.0.0.0/8"` not, the third client of a cap of 2 reads the
  version line and a DISCONNECT of reason 12 with no KEXINIT before it, and a place comes back.
  `cargo test -p podssh-ssh --test serve_listen`: 6 passed (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The command line: `--listen ADDR` (repeated: `crates/podssh-cli/src/tree.rs`, `appended_in`) and
  `--max-connections N` (`crates/podssh-cli/src/flags/serve.rs`); one of `--stdio`, NAME and
  `--listen` (`one_mode` in `crates/podssh-cli/src/serve.rs`, its table test); `--print-unit` with
  `--listen` is 64. `cargo test -p podssh-cli --lib serve`: passed (in `cargo test -p podssh-cli --lib`: 1279 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The manual (`crates/podssh-cli/src/man/notes_serve_listen.rs`), `docs/cli.md` ("`podssh serve`",
  the bullet of `--listen`), `docs/architecture.md`, and a row of `docs/STATUS.md`.
- The main session added the Prove's login by OpenSSH: `crates/podssh-cli/tests/serve_listen_openssh.rs`
  (`podssh serve --listen 127.0.0.1:0`, the port read back from serve's line; OpenSSH's `ssh -p PORT`
  runs `echo; exit 7` and gets its output and 7; a key that is not listed gets 255 and "Permission
  denied"; serve ends on SIGTERM). `cargo test -p podssh-cli --test serve_listen_openssh`: 1 passed with
  OpenSSH 9.6p1, 1.2 s (2026-11-24); clippy and rustfmt clean.
- Waits for T-251: the box's refused bind (`scripts/test_in_box.sh`, exit 77 and the line), and the
  planted serve that binds with no `--listen`.

# T-222: `podssh serve` finds a shell with no passwd entry and no `/etc/shells`, and names each candidate that failed (GitHub #32)

**Source:** GitHub #32 (2026-10-08); each claim read again here on the tree
of 2026-10-08 (code at `3ee70dc`).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh serve` runs with no passwd entry and no `/etc/shells`
(`docs/ROADMAP.md:184-189`), so no user database names a shell. A shell that
does not exist lets the login succeed, then ends the session at once, with
no reason (`docs/target-environment.md:88-89`).

## Premise

- Read: no source in `crates/` reads `SHELL` or selects a shell; `serve` is
  not a verb (`crates/podssh-cli/src/flags.rs:405-488`). The line numbers in
  the report are older; the content is at the lines given here.
- Read: the report says that `docs/cli.md` records why podssh does not call
  `getpwuid`. It does not; that record is `docs/target-environment.md:37-44`.
- Read: a sandbox mounts `/tmp` and `$HOME` noexec (`docs/STATUS.md:545`):
  the mode bits pass there, the exec fails, and `access(X_OK)` fails. doctor
  runs a real copy, as "only a real attempt tells them apart"
  (`crates/podssh-cli/src/doctor/host.rs:246-248`).
- Read in the report, not verified here: `rssh-org/rssh:src-tauri/src/terminal/pty.rs`
  checks the exec bit; a directory `sh` and a data file `dash` pass `exists()`.

## Approach

1. A function in crates/podssh-ssh/src/server/shell.rs gives the shell, or
   each failure. Order: the named shell (`--shell PATH`, or a later field of
   the pairing record of T-078), `SHELL`, then `/bin/sh`, `/usr/bin/sh`,
   `/bin/bash`, `/usr/bin/bash`, `/bin/ash` and `/bin/dash`.
2. Each candidate: an absolute path, a regular file after its links, and
   `faccessat(X_OK, AT_EACCESS)`; `exists()` is not the test. Read access is
   not needed. A spawn that still fails (`ENOEXEC`, a missing loader) fails
   that candidate, and the next one is tried.
3. One line names each failure and why, for example
   `SHELL=/x: not executable (noexec mount); /bin/bash: no such file`.
4. Probe at each session start, with no cache: the answer can change in the
   same image (`docs/target-environment.md:116-118`). Probe at the start of
   serve too (see Decision).
5. doctor gets a `shell` line in its host checks
   (`crates/podssh-cli/src/doctor/host.rs:12-28`) from the same function.
6. T-108 runs the result. Never call `getpwuid`. Same commit: `--shell` in
   `crates/podssh-cli/src/flags.rs`, `SHELL` in
   `crates/podssh-cli/src/man/facts.rs:46-292`, `docs/cli.md`.

## Decision

Recommendation: a shell that the operator names is strict: when it fails,
serve refuses (exit 78 at the start, failure for a session) and uses no
other. `SHELL` and the list fall back in order, and the line names each
failure, so no probe changes the behaviour in silence
(`docs/target-environment.md:116-118`). At the start, no usable shell is exit
78, unless `--no-shell` says that the node serves only SFTP and forwards.
Starting with a warning lost: that is the login that ends at once.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_shell
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib -- server::shell
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve_shell
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_openssh -- shell
sh scripts/plant-each.sh --here t222-exists-test
sh scripts/dev.sh check
"$BIN" serve --stdio --authorized-keys ak --shell /nonexistent </dev/null 2>err; test $? -eq 78
grep -q '/nonexistent: no such file' err
```

crates/podssh-ssh/tests/serve_shell.rs gives the function a directory `sh`,
a data file `dash` (mode 0644), a data file with mode 0755 (the spawn or its
run fails), a link to a missing file and a good shell: each failure is
named, and the good shell wins. A planted `exists()` test fails the
directory case (`t222-exists-test`). A copy of `/bin/sh` in `/dev/shm`
(noexec: `docs/STATUS.md:492`) is refused as `--shell`, in serve_shell.rs
and through the binary in crates/podssh-cli/tests/serve_openssh.rs, each
"did not run" where `/dev/shm` is not noexec. The binary refuses a missing
named shell with 78, and OpenSSH's client meets the same line. The static
binary (`$BIN`) refuses a missing named shell.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-13. The Premise, read again at `4c98f8b`:

- "No source in `crates/` reads `SHELL`" no longer holds:
  `crates/podssh-cli/src/ssh/local_command.rs:20` reads it for `LocalCommand` on the client, with
  `/bin/sh` after it. That choice is the client's, and stays apart; the server's search is
  crates/podssh-ssh/src/server/shell.rs. `serve` is a verb since T-107, with its flags in
  `crates/podssh-cli/src/flags/serve.rs` (Approach item 6's `flags.rs` is that file).
- `docs/STATUS.md:544` is now the head of a table of two sandboxes and says nothing of noexec. The
  noexec mount that the record measured is `/dev/shm` (`docs/STATUS.md:492`, `docs/STATUS.md:519`),
  and a home that runs no program is podvm's `/state/home` (`docs/target-environment.md:37-44`).
  The Prove's `docs/STATUS.md:490` is `docs/STATUS.md:492`.
- doctor's "only a real attempt tells them apart" moved to `crates/podssh-cli/src/doctor/host.rs:232`.
- Approach item 2's spawn that fails: glibc's `execvp`, which Rust's `Command` calls with a
  `pre_exec`, hands a file that the kernel refuses with ENOEXEC to `/bin/sh` as a script, so the
  start of a data file of mode 0755 can succeed, and only its status tells. Each candidate is
  therefore run once, `CANDIDATE -c 'exit 0'`, with its standard files on pipes (a cage may have
  no `/dev/null`), within 5 s, and passes with status 0; then the session's own spawn runs it. The
  search runs on a blocking thread of the session's runtime, as it waits for the run.
- Approach item 1's later field of T-078's pairing record is not in this draft: `--shell` alone.
- The line at the start is said only when a candidate was passed over: a ProxyCommand's stderr is
  the client's terminal, and the host key's line is there at each start already. doctor's line
  `shell` is `ok` with no shell too, a fact as no pty is: serve then runs with `--no-shell` alone.

## Done

Not done. Drafted 2026-11-13 on the branch `draft-t108` (no build, no test run), with T-108: the
search in crates/podssh-ssh/src/server/shell.rs (the candidates, the checks with
`faccessat(X_OK, AT_EACCESS)` and `statvfs`'s noexec flag, the run of `-c 'exit 0'`, the line of the
failures), its call at each session's start in the handler, the check at serve's start in
crates/podssh-cli/src/serve_shell.rs (78), `--shell` and `--no-shell`, doctor's line `shell`
(`crates/podssh-cli/src/doctor/host.rs`), the manual (`SHELL` in ENVIRONMENT, the notes of serve, exit
code 78), `docs/cli.md`, the row of `docs/STATUS.md` with T-108, the tests of the Prove and the plant
`t222-exists-test`. Merged, built and run by the main session the same day:

- `cargo test -p podssh-ssh --test serve_shell`: 4 passed.
- `cargo test -p podssh-ssh --lib server::`: 8 passed; `cargo test -p podssh-cli --lib serve_shell`: 2 passed.
- `cargo test -p podssh-cli --test serve_openssh` (the missing shell, and `/dev/shm` where it is noexec): passed
  with the others (7).
- The plant `t222-exists-test`: caught (`each_failure_is_named_and_the_good_shell_wins` failed).
- The gate's job `ssh` (Alpine's build image, run of `33b22e5`) failed `each_failure_is_named_and_the_good_shell_wins`:
  its good shell was a link named `good` to `/bin/sh`, busybox there, which picks its applet by the name it runs as
  and ran nothing (127). The link is now named `sh`, in a directory of its own; the search was right to refuse it.
- `target/debug/podssh serve --stdio --authorized-keys ak --shell /nonexistent`: exit 78, "no shell runs here:
  --shell /nonexistent: no such file: --shell names the one shell, and no other is tried".

2026-12-03, closed under Q88. The native runs above proved the search for a shell: each failure named (a directory, a
data file, a link to nothing, a noexec mount), the good shell winning, the strict `--shell`, and exit 78 at the start
with its line, against OpenSSH 9.6 (`serve_shell` 4, `--lib serve_shell` 2, `serve_openssh` with the shell cases; the
plant `t222-exists-test` caught). The build image already found one defect of the test (busybox's applet name),
repaired above. The gate that ran the build image: the gate of `cc933ad` (run 47097439937), whose `gate (ssh)` and `gate (release)` passed (`gate (ssh)` runs the crates' suites in
`rust:1-alpine`; `gate (release)` builds the static binary and runs `scripts/interop*.sh` on it). Deferred by Q88,
each by name: the planted run of `t222-exists-test` in the build image, the run of the Prove's static binary (`$BIN`,
exit 78 for a missing `--shell`) in the build image (the same check passed on the debug binary), and the whole release
check of T-251.

# T-248: A tty for `podssh serve` where `/dev/ptmx` is missing: a new devpts instance, or a tty in user space

**Source:** the operator's ruling of 2026-10-08 on T-113 (`docs/decisions.md`):
the exit criterion of M5 keeps `vi`, `less` and Ctrl-C, and two routes to a
tty are allowed after a probe; "the boxes don't have user namespaces, but
sure if it works". The study of rio-vt in the same session found that a VT
library cannot give a child a tty.
**Category:** research
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

In a cage with no `/dev/ptmx`, `podssh serve` can give a child only pipes.
For the child, `isatty()` is false, termios calls fail, no SIGWINCH comes, and
there is no job control. `vi`, `less` and `top` do not work, and the exit
criterion of M5 (T-113) needs them.

## Premise

- Read: `podssh doctor` asks for a pty with `posix_openpt`
  (`crates/podssh-cli/src/doctor/unix.rs:95-153`). Both real sandboxes have no
  `/dev/ptmx` (`docs/STATUS.md:545`), and the target has no `/dev/pts`
  (`docs/target-environment.md:26`).
- Read: the box and the sandboxes run with `NoNewPrivs=1` and a seccomp
  filter (`docs/STATUS.md:508`). With `NoNewPrivs=1`, a process can add a
  filter of its own; a filter is inherited by each child.
- Read, not measured here: for a program, a tty is the success of the tty
  `ioctl` calls on its descriptors. musl's `isatty` calls `TIOCGWINSZ`;
  glibc's calls `TCGETS`.
- Not measured: whether a sandbox allows `unshare(CLONE_NEWUSER)`, a devpts
  mount in that namespace, seccomp user notification, `process_vm_writev` to
  a child, or `ptrace` of a child. The operator: the boxes have no user
  namespaces.

## Approach

1. Probes, each one line in `podssh doctor` and a check at the start of
   `podssh serve`, each in a child process that exits at once:
   - route 1: `unshare(CLONE_NEWUSER | CLONE_NEWNS)`, a private tmpfs, a
     devpts mount with `newinstance` on it, then `ptmx` from that mount;
   - route 2a: a filter that returns `SECCOMP_RET_USER_NOTIF` for `ioctl`
     only, its notification descriptor, and `process_vm_writev` into the
     child;
   - route 2b: `PTRACE_TRACEME` with a filter that returns
     `SECCOMP_RET_TRACE` for `ioctl` only.
2. Route 1: when its probe passes, the child runs in the new namespaces with
   a pty of the new instance. The rest is T-110.
3. Route 2: the child's descriptors 0, 1 and 2 are pipes. podssh answers the
   tty calls on them: `TCGETS`, `TCSETS`, `TCSETSW`, `TCSETSF`,
   `TIOCGWINSZ`, `TIOCSWINSZ`, `TIOCGPGRP`, `TIOCSPGRP`, `TIOCSCTTY`,
   `TIOCNOTTY`, `TIOCGSID`, `FIONREAD`, `TCFLSH`, `TCXONC` and `TIOCOUTQ`.
   Each other call goes on to the kernel. Invariant: podssh puts no code into
   the child, and it answers only for the descriptors that it gave.
4. The answered termios state drives the line discipline of
   `podssh-terminal`: canonical mode, echo, `ISIG`, `VMIN` and `VTIME`
   (T-111, after T-125 to T-129). A window change sends SIGWINCH to the
   foreground process group. Ctrl-C, Ctrl-Z and Ctrl-\ send SIGINT, SIGTSTP
   and SIGQUIT to that group.
5. Name what still fails: `ttyname()` (a pipe has no tty name), a program
   that opens `/dev/tty`, and a child that clears the filter (it cannot: a
   seccomp filter cannot be removed).
6. Measure each route in the box, with both profiles of T-245, and in both
   real sandboxes: `vi`, `less`, `top`, Ctrl-C, Ctrl-Z and a window change.
   Write the results in `docs/STATUS.md`, the order of the routes in
   `docs/decisions.md`, and the entries for the implementation.

## Decision

Recommendation: route 1 first where its probe passes, because it is a real
pty with no emulation. Route 2 where route 1 fails: user notification first
(only `ioctl` stops the child), `ptrace` as the fallback. `LD_PRELOAD` lost:
the decisions forbid it, and it does nothing to a static binary.

## Prove

```sh
podssh doctor                                      # one line for each route: ok, or the errno
cargo test -p pod-term                            # the line discipline, in PodUtils/podcrates (T-684)
cargo test -p podssh-cli --test serve_tty          # a child under route 2: test -t 0, stty size
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

The test in the box runs `vi`, `less` and `top` through `podssh serve
--stdio` with no `/dev/ptmx`, and reads the screen of each. Planted defect:
answer `TCGETS` with an error; `test -t 0` in the child then fails, and the
test fails.

## Correction

2026-11-03. The blocker cleared: the operator released the hold (Q92, `docs/decisions.md`);
the entry joins the work order by its priority.

2026-11-05. `podssh-terminal` left this tree: its code is `pod-term` of PodUtils/podcrates, taken by
the git tag `v0.1.0` (T-684; `crates/podssh-cli` depends on it). Each `podssh-terminal` of this
entry reads `pod-term`, and a path under `PodUtils/podssh:crates/podssh-terminal/` is
`PodUtils/podcrates:crates/pod-term/` now, with its own line numbers. The echo discipline,
`Event::Signal`, the passthrough and the ring of T-221 are there. Rule Q3 holds: a change of the
terminal code is done in PodUtils/podcrates (or asked as an issue there), and podssh takes it by the
next tag. The Prove's `cargo test -p podssh-terminal` named a package that is gone; its line is
dropped, and the line discipline's own tests run in PodUtils/podcrates (`cargo test -p pod-term`).

2026-11-13 (T-110's draft). `podssh doctor`'s line `pty` is now `podssh serve`'s own probe,
`podssh_ssh::server::pty::open` (`crates/podssh-ssh/src/server/pty.rs:62-123`): it opens `/dev/ptmx`,
then `/dev/pts/ptmx`, by path, where it called `posix_openpt`; route 1's `ptmx` of a new devpts
instance can be one more path of that list, and serve grants a `pty-req` on whatever it opens.

2026-11-13 (T-248's draft; the measurements are [docs/research/serve-tty.md](../docs/research/serve-tty.md)).

- The citations of the Premise moved: the sandboxes' "no `/dev/ptmx`" is `docs/STATUS.md:544`, the
  box's `NoNewPrivs=1` and seccomp `docs/STATUS.md:507`, and the refusals of `unshare`, `mount` and
  `chroot` `docs/target-environment.md:19`.
- The third Premise holds, measured: a static glibc 2.39 `isatty` asks `TCGETS` and a static musl one
  `TIOCGWINSZ`.
- The fourth Premise is measured on this host in a cage that stands for the target (uid 65534, no
  capabilities, NoNewPrivs=1, no `/dev/ptmx` and no `/dev/pts`), not in a sandbox: route 1 needs
  neither a uid map nor `/proc`, but a process of one thread (EINVAL from serve's threads, so a forked
  helper); route 2a needs `seccomp` with a listener (EBUSY where the sandbox's filter has one),
  `kcmp` or `pidfd_getfd` or `/proc`, and `process_vm_writev` or `/proc/PID/mem`.
- The Correction of the same day above is wrong in one point: the `ptmx` of a new instance is not one
  more path of `PTMX`. The instance is mounted in a helper's namespace, which is gone when the child
  runs, and `ptsname` names `/dev/pts/N` of the host's instance (absent in the cage, another pty
  where it exists): the slave comes by `TIOCGPTPEER`, the pair from a forked helper by `SCM_RIGHTS`,
  and the slave has no path (no `SSH_TTY`).
- Approach item 3: the child's descriptors 0 to 2 are one `AF_UNIX` stream socket, not pipes (a
  slave is one file read and written, and `/dev/tty` must be the same file); the kernel answers
  `FIONREAD` and `TIOCOUTQ` on it; the filter also sends `open`, `openat` and `openat2`, and serve
  gives a copy of the socket for `/dev/tty` by `SECCOMP_IOCTL_NOTIF_ADDFD` (less reads its keys
  there, bash opens it); the termios2 family (`TCGETS2` to `TCSETSF2`) is answered too; a descriptor
  is known by its open file description (`kcmp`), never its number.
- Approach item 5: a program that opens `/dev/tty` works on route 2a (measured with less and bash).
  What still fails is in the research document, "What fails on each route 2".
- The box's seccomp profiles let `unshare`, `mount` and `ptrace` pass (`scripts/box/seccomp.json`),
  where the real sandboxes refuse the first two: Approach item 6 needs a profile that refuses them.

## Done

Not done. The study, drafted 2026-11-13 on the branch `draft-t248` (no build of podssh): C probes
under docs/research/serve-tty/ (`cage.c`, `route1.c`, `route2.c` with `route2.h`, `route2b.c`,
`isatty.c`, `realpty.py`), run by `sh docs/research/serve-tty/run.sh` as root on Linux 6.18.44 (a
Firecracker VM, Ubuntu 24.04, glibc 2.39), and their results in
[docs/research/serve-tty.md](../docs/research/serve-tty.md). Measured in the cage:

- Route 1 works: a pair of a new devpts instance from a helper that exits in 0.5 to 5.8 ms; the
  child, in no namespace of its own, has a controlling terminal, `stty size` `43 132`, and a resize
  reaches its `trap ... WINCH`. Refused where `unshare` is (EPERM), from a threaded process (EINVAL),
  and at the uid map with no `/proc` (it works with no map).
- Route 2a works with `test -t 0`, `stty`, static glibc and musl, Python's SIGWINCH, bash's job
  control (Ctrl-C ends `sleep 30` with 130, Ctrl-Z stops `sleep 31`, `jobs`, `kill -9 %1`), vim
  (`:wq` wrote the file), less (keys from `/dev/tty`) and top. It works with `ptrace` refused, with
  `process_vm_writev` refused (through `/proc/PID/mem`), with no `/proc` (`kcmp`); it fails with
  neither `process_vm_writev` nor `/proc`, and is refused (EBUSY) under a filter with a listener of
  its own. A call sent to podssh costs 3.4 to 27 µs, one passed straight 0.13 µs.
- Route 2b works where `ptrace` is allowed, also under a listener; refused (EPERM) where it is not.

The recommendation (the research document, "Recommendation"): the order real pty, route 1, route 2a,
route 2b, route 3 (T-111's discipline with no tty), each after its probe, each probe a line of doctor
(`pty`, `pty devpts`, `pty notify`, `pty ptrace`); route 1 into T-110's `pty::open` as a forked helper
with `TIOCGPTPEER`; and for T-111, pod-term's discipline driven by the termios that route 2 answers
(an issue in PodUtils/podcrates, Rule Q3).

Merged 2026-11-13. The main session ran `sh docs/research/serve-tty/run.sh .work/t248` again as root
on the same kind of host (Linux 6.18.44): each route gave the study's result in each cage (route 1:
works, EPERM with `unshare` refused, EINVAL from a thread, the map refused with no `/proc`; route 2a:
works with `ptrace` refused, through `/proc/PID/mem` with `process_vm_writev` refused, NOTTY and "Bad
address" with neither, EBUSY under a listener; route 2b: works, also under a listener, EPERM with
`ptrace` refused), static glibc and musl `isatty` true, SIGWINCH at 100x30, Ctrl-C's 130, the file that
vim wrote, less and top. A call sent to serve cost 25 to 34 µs here (the study: 3.4 to 27 µs); one
passed straight, 0.12 to 0.13 µs. Route 2b's `open("/dev/tty")` gave a descriptor that is not a tty.

The entries of the implementation are filed: T-775 (route 1 in `pty::open`, the line `pty devpts`),
T-776 (route 2a with pod-term's discipline, the line `pty notify`, the test `serve_tty`), T-777 (route
2b, the line `pty ptrace`) and T-778 (the box's profile that refuses `unshare`, `mount`, `setns` and
`ptrace`); the order of the routes is written in T-775's Decision, as it changes no ruling of
`docs/decisions.md`; pod-term's mode that follows a termios is asked of podcrates as COORD-055 (#232).
Left: this entry's Prove, which needs T-775 to T-778, and the doctor lines in both real sandboxes,
run by the operator's agents.

2026-12-04, the local part of the Prove on `main` at `86294a7` (Linux x86_64 6.18, a cloud container as root, Rust
1.99.0): `cargo test -p podssh-cli --test serve_tty` 3 passed (13.9 s); `podssh doctor` gave `ok` on each of `pty`,
`pty devpts`, `pty notify` and `pty ptrace` (64 ok, 0 FAIL). Left: the doctor lines in both real sandboxes, run by the
operator's agents.

# T-393: `--install` that always restarts: systemd without a start limit, a cron watchdog, a LaunchAgent; and `ssh -N -R --persist`

**Source:** the operator, 2026-11-01: the study of Nemo-010/d-mon (T-389's Source); its fifth
finding.
**Category:** feature
**Milestone:** none
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

An installed node is the tunnel that a server keeps across reboots, and each way it stays down
locks the server out: systemd's unit restarts only `on-failure` and gives up after 5 starts in 10 s
(its default start limit); the cron line runs only `@reboot`, so a node that ends is not started
again before the next boot; macOS has no way of `--install`; a Windows task of logon waits for a
logon after a reboot; and a reverse tunnel of `podssh ssh -N -R --persist` cannot be installed.

## Premise

- Read: `Restart=on-failure`, `RestartSec=10`, no `StartLimitIntervalSec`
  (node_install/text.rs:153, moved to `pod-unit` in T-820).
- Read: the cron line is `@reboot` alone (node_install/unix.rs:137, moved to `pod-unit` in T-820).
- Read: the Windows task restarts each minute, 999 times, at a logon
  (node_install/text.rs:256, moved to `pod-unit` in T-820).

## Approach

systemd: `Restart=always`, `RestartSec=5`, `StartLimitIntervalSec=0`, with
`RestartPreventExitStatus=64 78` (77 stays a refusal that the user must see). cron: beside
`@reboot`, a `*/5` line that starts the node when its lock (T-392) is free. macOS: a LaunchAgent of
the user with `KeepAlive` and `RunAtLoad`, loaded by `launchctl bootstrap gui/UID`. Windows: the
task's line says that it waits for a logon, and names the task of `schtasks /ru SYSTEM` that an
administrator may make. `podssh ssh --install NAME -N -R ... --persist` writes the same units.

## Decision

- **The watchdog's test of "not running": a lock of the service's own.** A run with `--env-file
  FILE` holds an exclusive lock on `FILE.lock` (`File::try_lock`: `flock` on Unix, `LockFileEx` on
  Windows) for its life, with its pid in the file (`crates/podssh-cli/src/node_install/lock.rs`).
  Each service runs with the `--env-file` that `--install` wrote, so each way gets one run at a
  time, and the crontab's line each 5 minutes is the same command as the line at boot. T-392's
  `detached/NAME.lock` is not there yet, and is a lock of `--detach --name`; when it comes, it can
  take this one's place, which is taken in one function (`lock::enter`). Lost: a file of the pid
  and `kill -0` in the cron line (a pid is reused, and a stale file keeps a dead service down until
  the next boot); `pgrep` or `ps` (a tool that the host may lack, rule 1 of `AGENTS.md`, and a name
  that another program matches); `flock(1)` in the line (util-linux's, absent from busybox and
  macOS); the relay's 409 for a second node of a pair (a node retries a 409 for 10 minutes before
  it ends, so a copy each 5 minutes would run beside the first, and a tunnel of ssh has no such
  refusal, only a port in use on the server).
- **A held lock ends the second run with 0, and says so only on a terminal.** cron mails each
  output, which would be a mail each 5 minutes while the service runs; the code changes nothing for
  systemd or launchd, which start it again either way, and 0 keeps the Windows task from its
  restart after a failure. Lost: a line always; 75, T-392's code for its own lock.
- **A lock that cannot be taken lets the run go on**, with a line: a service that never starts
  locks its server out, and two runs are the lesser fault.
- **One way for each install, as T-121; a new install removes what another way made for the same
  NAME.** Lost: the crontab beside systemd or launchd as a second supervisor: a person's
  `systemctl --user stop` would be undone within 5 minutes by cron, and the two would start runs
  that the lock ends, each 5 s.
- **macOS: a LaunchAgent where `launchctl print gui/UID` answers, else the crontab.** The probe's
  order on each Unix is systemd, launchd, cron: a Linux host has no `launchctl`, and a Mac no
  `systemctl`. Lost: the background domain `user/UID` with no login session: an agent there is not
  loaded again after a reboot either, and its session types are its own (UNVERIFIED), where the
  crontab's line at boot needs no login.
- **`RestartPreventExitStatus=64 78`, as the Approach says.** 77 starts again, so that a pair made
  again is taken at the next start with no new `--install`. Lost: a start after each code, which
  would fill the journal each 5 s with a refusal that no start changes. `StartLimitInterval=0` in
  `[Service]` too, where a systemd older than 230 reads the limit.
- **`ssh --install`: the typed words but `--install NAME`, in the directory where they were
  typed**, after `-o BatchMode=yes`, `-o ForkAfterAuthentication=no`, `-o ControlPath=none`,
  `-o ExitOnForwardFailure=yes` and `--env-file` (`crates/podssh-cli/src/node_install/ssh.rs`).
  Lost: the words built again from the parsed flags, as a node's are: ssh has some 80 flags and
  keywords, and a list built from them drops each flag that a later entry adds. `-N` and
  `--persist` are asked for, not added, so that the service runs what the user can run in the
  foreground; `--persist` connects again within the process, sooner than a new start. T-391's
  `--persist=always`, when it comes, goes into the service as typed.
- **Windows: a time trigger each 5 minutes** (`IgnoreNew` for a running instance) is the task's
  watchdog, as its restart after a failure ends after 999, about 16 hours; a task at boot needs an
  administrator, and its line says so.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib node_install::
cargo test -p podssh-cli --test serve_install
cargo test -p podssh-cli --lib man::notes
```

The units are checked by `systemd-analyze verify` where it exists, and the plist by `plutil -lint`
on macOS in CI.

## Correction

The Premise holds. The cron line is made by `cron_line`, in
`crates/podssh-cli/src/node_install/text.rs` (line 128 at `ea2bd4f`), and given to crontab by
`cron`, at the line that the Premise cites. The lock of T-392 that the Approach names does not
exist (T-392 is open): the watchdog takes a lock of the service's own (Decision).

## Done

2026-11-01: drafted (`worktree-agent-aac2458476d4808b9`), merged, built and run the same day. At the
merge the tunnel's service gained `--persist-forever` (T-391, done meanwhile) after `--env-file`,
unless the words hold it, so that an outage never ends it between two starts; and a sentence of the
note of `ssh --install` that named -W and -R together, which the manual's test of the note of -R
refuses, became two.

- systemd: `Restart=always`, `RestartSec=5`, `RestartPreventExitStatus=64 78`, and
  `StartLimitIntervalSec=0` in `[Unit]` (with `StartLimitInterval=0` in `[Service]`); a tunnel's
  unit has `WorkingDirectory=-DIR` (`unit` in `crates/podssh-cli/src/node_install/text.rs`).
- cron: two lines under one mark, `@reboot` and `*/5 * * * *`, the same command; the mark of T-121
  above its one line is still found, and a line of the user's after it stays (`cron_lines`,
  `cron_table`).
- A LaunchAgent, `~/Library/LaunchAgents/dev.podssh.VERB.NAME.plist`, with `RunAtLoad`,
  `KeepAlive`, `ThrottleInterval` 5 and its stderr in `VERB-NAME.log`, loaded by `launchctl
  bootstrap gui/UID` after a `bootout` and an `enable`, removed by `bootout`
  (node_install/launchd.rs, moved to `pod-unit` in T-820).
- Windows: a time trigger each 5 minutes beside the logon; the line names the task at boot that
  only an administrator can make (node_install/windows.rs, moved to `pod-unit` in T-820).
- The lock of a service's run, and `podssh ssh --install NAME`, `--uninstall NAME` and
  `--env-file FILE` (`crates/podssh-cli/src/flags/node.rs`, `crates/podssh-cli/src/ssh/args.rs`);
  the manual's notes of `node` and `ssh` and its FILES; `docs/cli.md`; `docs/STATUS.md`.
- `cargo test -p podssh-cli --lib node_install::`: 12 passed (7 of them new:
  `a_unit_restarts_after_each_end_with_no_limit_of_starts`,
  `a_tunnel_s_unit_runs_in_its_directory_and_names_its_own_removal`,
  `the_line_of_an_earlier_install_is_replaced_and_the_user_s_next_line_stays`,
  `a_tunnel_s_lines_change_to_its_directory_first`,
  `the_launch_agent_reads_back_as_its_program_and_keeps_it_alive`,
  `a_tunnel_s_words_are_the_typed_ones_but_install`,
  `a_second_try_of_a_lock_is_refused_until_the_first_lets_it_go`).
- `cargo test -p podssh-cli --test serve_install`: 9 passed (4 of them new:
  `a_launch_agent_where_launchctl_has_a_login_session`,
  `a_tunnel_of_ssh_becomes_a_user_unit_of_its_typed_words`,
  `what_cannot_be_a_tunnel_s_service_is_refused_and_nothing_is_written`,
  `a_second_start_of_a_service_ends_at_once_while_its_lock_is_held`; the crontab's test asks for
  the watchdog's line).
- `cargo test -p podssh-cli --lib man::`: 36 passed (each flag, keyword and variable that the
  new notes name exists). Clippy `-D warnings`, here and for `x86_64-pc-windows-gnu`: clean.
- Planted, each failed its test: `Restart=on-failure` back in the unit (the unit's test); the
  watchdog's line dropped (three tests of the crontab); a lock that takes nothing (the lock's
  test); `SERVICE_OPTIONS` empty (the words' test).
- `systemd-analyze verify` (systemd 255 here) of the unit that `podssh ssh --install bastion -N -R
  2222:127.0.0.1:22 --persist me@example.org` wrote, with a stand-in `systemctl`: no finding.
- Not measured here: `plutil -lint` of the plist and a real `launchctl bootstrap` (macOS), a real
  cron's watchdog after a kill, and the task of Windows; the record of each is T-251's.

# T-631: `podssh serve --listen`: a deadline from the accept for a client that never logs in, and a cap on those that have not

**Source:** GitHub #129 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A listener's first callers are handshakes that never end. The plan of `podssh serve` asks russh for no
inactivity cut, and russh's own bounds stop at the version line or count activity, so a client that
connects and says nothing, or one that sends a byte now and then, holds a task and a descriptor for as
long as it likes; a few of them fill a cap on connections.

## Premise

Read at `2042200`:

- The head of this file said "No server code exists yet." (T-107 changes it), and T-107's step 2 asks russh for
  `TODO/serve.md:43-44`, which says "no inactivity cut (russh: 600 s)".
- russh bounds the client's version line alone with its `inactivity_timeout`:
  `vendor/russh/src/server/mod.rs:1393` says "tokio::time::timeout(t, read.read_client_ssh_id()).await??",
  and the key exchange and the login run in the session that
  `vendor/russh/src/server/mod.rs:1237` spawns.
- In the session, the inactivity timer starts again at each event
  (`vendor/russh/src/server/session.rs:886-890`): a cut for silence, not a deadline.
- T-124's step 4 asks for a cap with no time: its Approach, step 4, says "a cap on connections at
  once and on connections that have not authenticated".
- What a deadline needs is there: `vendor/russh/src/server/session.rs:487` (`Handle::disconnect`) and
  `vendor/russh/src/lib_inner.rs:315` says "TooManyConnections = 12,".

## Approach

1. In the server of T-107 (crates/podssh-ssh/src/server/, as T-107 decides), a module of the limits:
   one instant taken at the accept; a permit of a cap on connections not yet logged in, taken before a
   byte is read, and past it `TooManyConnections` and the end.
2. The deadline wraps `run_stream` and goes on into the session: a waiter on the same instant, which the
   first successful authentication cancels, and which else sends `ByApplication` with one line that
   names the limit, then drops the session; it ends with the session, so a login of 5 ms keeps no
   sleeping task.
3. `--login-timeout SECS` (default 60, as OpenSSH's `LoginGraceTime` is 120 and a sandbox's link is
   short) and `--pending-max N` (default 16) on `podssh serve --listen`; each reaped connection is a
   line of the server's log.
4. `--stdio`, a node's sessions and the operator's road take no listener and keep their one client.

## Decision

2026-11-04 (the drafting agent of the triage). Milestone backlog, as T-124: the deadline is for
`--listen` alone, whose entry is in the backlog, and a deadline in M5 would come before the listener
that it bounds. Lost: M5, as the serve entries of the cage are, which would order it before T-124.

2026-11-05 (a drafting agent). The entry waits for T-124, as its Start condition says, and is a row of
"Parked open work" in `TODO/PROGRESS.md`. Read on 2026-11-05: no source has a server of `podssh
serve` (no crates/podssh-ssh/src/server/; `russh::server` only in the tests' harness of
`crates/podssh-cli/tests/ssh_harness/`), T-107 is open and T-124 is parked behind T-107 to T-112,
and this Prove extends T-124's test of the listener. Each line of the Premise holds there. Lost: a
module of the limits drafted now with no server (T-107 decides where the server goes and the shape
of its handler, where the first authentication cancels the waiter, and a deadline with no listener
to bound is code that nothing calls); the entry open with no condition (the work order would take
it, and nothing could be done).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_listen
```

In T-124's new test of the listener, on the loopback: a client that says nothing is gone within the
limit and a margin, and the line names the limit; one that sends a byte each second is gone at the
same limit; a login inside the limit outlives it; one past `--pending-max` gets `TooManyConnections`
before the key exchange; the count of the server's tasks comes back after each. Planted: the deadline
as a timer of inactivity, and the test of the byte each second fails.

## Start condition

T-124 is done: `podssh serve --listen` exists, with the server of T-107 whose session the deadline
follows and the test of the listener that this Prove extends. T-124 waits for T-107 to T-112.

## Correction

2026-11-24 (a drafting agent), read at `e9db680f`: each line of the Premise holds there
(`vendor/russh/src/server/mod.rs:1393` and `:1237`, `vendor/russh/src/server/session.rs:884-890`,
`vendor/russh/src/server/session.rs:487`, `vendor/russh/src/lib_inner.rs:315`), and the server of
T-107 is `crates/podssh-ssh/src/server/`. Drafted with T-124 in one worktree, as its Start condition
asks for T-124's listener and test: this entry's commit comes after T-124's. Two refinements of the
Approach:

- Step 1's refusal past the cap is serve's version line and a DISCONNECT of reason 12 in the clear,
  written by `server::listen::refuse` before russh starts (T-124's Decision), not
  `Handle::disconnect`, which needs the client's version line and comes after russh's KEXINIT.
- Step 2's waiter is a branch of the session's own `select!` (`listen::reaped` in
  `crates/podssh-ssh/src/server/mod.rs`), not a task: it ends with the session, and the first login
  ends its timer and gives back the place among those not logged in. The login is told by a watch
  beside the flag of T-869 (`Conn::logged_in` in `crates/podssh-ssh/src/server/live.rs`).

## Done

Drafted 2026-11-24; merged, built and tested by the main session (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).

- The cap and the deadline: `Limits { pending, login }`, `Gate::pending`, `Login`, `reaped` in
  `crates/podssh-ssh/src/server/listen.rs`; `server::serve_admitted` and the deadline over russh's
  `run_stream` and beside the session in `crates/podssh-ssh/src/server/mod.rs`; the watch of the
  first login in `crates/podssh-ssh/src/server/live.rs`. Unit tests in `listen_tests.rs` on a paused
  clock (the pending cap refuses and a login gives its place back; the deadline passes at its time
  and not after a login; no deadline never passes). `cargo test -p podssh-ssh --lib server::listen`:
  passed (in `cargo test -p podssh-ssh --lib`: 509 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- `crates/podssh-ssh/tests/serve_listen.rs`: a silent client and one that sends a byte each 200 ms
  are gone between 2 s and 7 s with the line naming `--login-timeout`, the places back at 0; a
  client past its version line hears `no login within 2 s of the connection (--login-timeout)` in a
  disconnect; a login in time outlives the deadline and its pending place came back; a client past
  `--pending-max` reads the refusal before any key exchange. `cargo test -p podssh-ssh --test
  serve_listen`: 6 passed (2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The command line: `--pending-max N` and `--login-timeout SECS`
  (`crates/podssh-cli/src/flags/serve.rs`, `Caps` and `seconds` in
  `crates/podssh-cli/src/serve_listen.rs`, each with `--listen` alone: `one_mode` of `serve.rs`);
  each reaped connection is a line of serve's log (`admit`). `cargo test -p podssh-cli --lib serve`:
  passed (in `cargo test -p podssh-cli --lib`: 1279 passed, 2026-11-24, on the stack at `a64e47d`, Rust 1.99.1).
- The manual (`DEADLINE` of `crates/podssh-cli/src/man/notes_serve_listen.rs`), `docs/cli.md`
  (the bullet of the deadline) and a row of `docs/STATUS.md`.
- Left for the main session: the planted defect of the Prove (the deadline as a timer of
  inactivity, which the test of the byte each 200 ms must catch) waits for T-251.

# T-698: `podssh serve` drops each capability of its start, with the relay role's drop in a module that both share

**Source:** GitHub #168 (2026-11-07).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh relay serve` gives up each capability of its start after its bind (T-629, GitHub #127).
`podssh serve` (T-107) plans no such drop. It runs a command for each authenticated client, so it
holds more authority than a relay that pumps bytes. A start of `serve --stdio` by a supervisor
that runs as root (inetd, a systemd unit) would keep every capability for the life of the
connection.

## Premise

- `crates/podssh-cli/src/relay_serve.rs` said `mod harden;` before this entry: the drop was private to
  `relay_serve`. Its only call is `crates/podssh-cli/src/relay_serve.rs:207`
  (`harden::give_up()`); `crates/podssh-cli/src/relay_serve/certs.rs:168` only reads
  `harden::dropped()`. The files are `harden.rs` (284 lines), `harden_sys.rs` (118) and
  `harden_tests.rs` (228).
- `crates/podssh-cli/src/first_thread.rs` and `crates/podssh-cli/src/main.rs:58` hold the hand-off
  of the first thread. A drop on the calling thread alone is not enough (T-629's Correction); a
  drop of `serve` inherits this.
- T-107's Approach (`TODO/serve.md:36`, steps 1 to 5) does not mention capabilities. No entry
  plans a drop for `serve`.
- T-631 covers the deadline and the cap of pending connections for `--listen` only. The drop asks
  for no listener, so it needs no parking.
- No file here is in a module that PodUtils/podcrates took. The work stays in podssh.

## Approach

1. Move `harden.rs`, `harden_sys.rs` and `harden_tests.rs` to a shared module of `podssh-cli`
   beside `first_thread.rs`. Keep each file at 500 lines or fewer. Keep `status_sets` nameable,
   so that a later report of `doctor` can read the same sets.
2. Add one parameter: what the caller keeps. It is empty for the relay role. It is empty for
   `serve` until a measurement says that a pty or a child needs one (T-110, T-248).
3. The relay role calls the drop after its bind, as today. `serve --stdio` calls it at start,
   before the runtime starts its threads. `serve --listen` calls it after its bind.
4. Keep the convention of `harden.rs`: probe first; where a capability was held, a failed step
   refuses the start (exit 78); `EPERM` and `EINVAL` of the bounding-set drop are taken as done;
   each thread of `/proc/self/task` is read again. A start as root keeps uid 0, and the first
   line of the start says so.
5. Do the extraction now. The call from `serve` goes into T-107's Approach, and T-107's Prove
   gets one check: after the start, under both entry points and as root, the process reports no
   capability. T-107 gets a Start condition: this entry is done.
6. Run `cargo todo remap` on each moved file, and correct the citations of T-629 in the same
   change.

## Decision

2026-11-09 (Q-168), the call of the triage:

- This is its own entry, and T-107 waits for it. Lost: a step inside T-107's Approach. T-107 is
  large and open; the extraction touches only the relay role and needs no listener, so it can be
  done now and T-107 meets a finished module.
- The keep-list is a parameter that is empty today. Lost: a keep-list with a guess of what a pty
  needs. It is not known; a measurement fills it, not a default.
- A start as root keeps uid 0, as T-629 decided for the relay role. Lost: a change of uid, which
  is a different feature.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay_serve
cargo test -p podssh-cli --lib harden
```

The relay role's tests pass after the move, unchanged. (The check of `serve` as root on every thread of
`/proc/self/task` moved to T-107's Prove: see the Correction of 2026-11-12.)

## Correction

2026-11-09 (the drafting agent of T-698). The Premise holds at `739d851d`: `mod harden;` is at
`relay_serve.rs:22`, the call at `:239`, the read of `dropped()` at `certs.rs:123`, and the three
files have 284, 118 and 228 lines. Step 2 is made as `give_up(keep: &[u32])`: the numbers become a
mask, which `plan` leaves in the bounding set and `Calls::clear(keep)` leaves in the effective and
permitted sets (only what the thread holds, as `capset` refuses a raise), and `threads_holding(keep)`
does not count. The module is `crate::harden` (`crates/podssh-cli/src/harden.rs`, `harden_sys.rs`,
`harden_tests.rs`); the words of the first line and of the refusals still say "after the bind", which
is `serve`'s to make general (T-107). The plant `scripts/plants/t629-capset-failure-taken.plant` follows the
new path; `t629-drop-after-runtime.patch` was already stale. T-107's Approach got its call as a
`## Correction` of 2026-11-09.

2026-11-12 (main session). The Prove named the interop script of `serve` (`interop-serve.sh` under `scripts/`) and its test `serve_auth`, which do not exist yet: T-107 writes
them with `serve` itself, and their check as root is T-107's step 6. This entry closes on its own two
commands.

## Done

Partial, 2026-11-09. The extraction (steps 1, 2, 4, 6 of the Approach) is drafted (DRAFT T-698,
`450f0021`) and merged by the main session, with no repair; the
call of `serve` (steps 3 and 5) waits for T-107.

- Moved: `PodUtils/podssh:crates/podssh-cli/src/relay_serve/harden{,_sys,_tests}.rs` to
  `crates/podssh-cli/src/`, declared in `lib.rs` beside `first_thread`; `relay_serve.rs` calls
  `crate::harden::give_up(&[])`, `certs.rs` reads `crate::harden::dropped()`. No change of behaviour.
- `cargo test -p podssh-cli --lib harden`: 13 passed. New test:
  `a_kept_capability_stays_in_the_bounding_set_and_reaches_the_clearing`.
- `cargo test -p podssh-cli --test relay_serve`: 27 passed. The plant of T-629 at its new path
  (`sh scripts/plant-each.sh --here t629-capset-failure-taken`): caught.
- clippy (the gate's lints): no warning; rustfmt: no change. The build image's run waits for the gate.
- `cargo todo remap` for the files that cite `harden.rs`: done (`TODO/cli.md` cited
  `relay_serve/harden.rs:234`, moved by hand to `harden.rs:245`).
- The call from `serve` and its check as root on each thread of `/proc/self/task` are T-107's step 6
  (its Correction of 2026-11-09), as `serve` does not exist yet to call it.

Done, 2026-11-12: the entry's own part, a drop that both roles share with a keep-list, is complete and
tested; the two entries waited on each other, so the call now lives in T-107 alone, which owns `serve`.

# T-709: A node as a hardened system service of a named user: `--print-unit`, `--install --system --run-as`

**Source:** PodUtils/podcrates#35, cfb's ask A-S-02 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A server of cfb runs its node as one user, under systemd as root's unit, with no way to read the unit before
it is installed. `podssh node --install` writes a user unit only. It needs `systemctl --user`, and a host
without a user manager gets a cron line. The unit has no hardening.

## Premise

- Read: the ways are a user unit, a LaunchAgent, cron and a Windows task
  (`crates/podssh-cli/src/node_install/ways.rs:20-25`); the probe is `systemctl --user show-environment`
  (node_install/unix.rs:19-27, moved to `pod-unit` in T-820); the units go to `~/.config/systemd/user`
  (`crates/podssh-cli/src/node_install/ways.rs:103-110`).
- Read: the unit has `Restart=always` and no `User=`, `NoNewPrivileges` or `ProtectSystem`
  (node_install/text.rs:134-162, moved to `pod-unit` in T-820).
- Read: no token is in a unit now. The variables go to a private file beside the pair, and a secret is
  never carried (`crates/podssh-cli/src/node_install/env.rs:39`, `:7-9`). Keep that.
- Read: T-593 made the cache follow `HOME` into another user's home; a system unit of a named user must name
  that user's `HOME` and `XDG_CACHE_HOME`.
- Not measured: the hardening set on a systemd of 2026's hosts.

## Approach

1. `podssh node --print-unit NAME ...`: print the unit to stdout and write nothing, for any OS. Same words
   as `--install` would write. Add `podssh serve --print-unit`.
2. `--install --system --run-as USER`: write `/etc/systemd/system/podssh-node-NAME.service`, with `User=`,
   `Environment=HOME=`, `StateDirectory=` and the private env file of the user, then `systemctl daemon-reload`
   and `enable --now`. Probe first: root, `/run/systemd/system`, a passwd entry of USER (rule 1). Else a
   refusal with 77 or 69 and the words of the missing part. `--uninstall --system` removes it.
3. Hardening in the unit: `NoNewPrivileges`, `CapabilityBoundingSet=` (empty), `ProtectSystem=strict`,
   `ProtectHome=tmpfs` with `BindPaths` of the cache directory, `PrivateTmp`, `PrivateDevices`,
   `ProtectKernel*`, `RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX`, `SystemCallFilter=@system-service`,
   `LockPersonality`, `MemoryDenyWriteExecute`, and the `Restart` words of T-393. A node with `--exit` or
   `--routes` or a roost needs fewer limits: name each relaxed line in the unit's comment.
4. No token in the unit. A test reads the unit text for the names in `env::SECRET`.
5. Later, on `pod-unit` (PodUtils/podcrates T-102): when it is released and taken, the text of the unit moves
   there and this entry's command stays. Until then podssh writes the text itself.

## Decision

2026-11-16, made with the draft:

- **The file of the variables of a system unit is `/var/lib/podssh-node-NAME/node-NAME.env`**, in the unit's
  `StateDirectory=` (mode 0700, made USER's at the install), of mode 0600 and USER's. root writes it as a new file
  (`O_EXCL`, `O_NOFOLLOW`), gives it to USER by its descriptor (`fchown`) and renames it into place: the directory's
  parent is root's, so no link of USER's can lead root's write elsewhere, and the lock of `--env-file` beside it
  is writable under `ProtectSystem=strict`. Lost:
  - USER's cache, beside the pair, as the Approach said: root would write in a tree that USER owns, where a link
    swapped into `~/.cache` leads the write anywhere (the hole of T-593's kind); writing there safely needs a walk
    of `openat` with no link followed, or a helper that drops to USER (rule 3);
  - `/etc/podssh/node-NAME.env`: the file must be USER's for `read_private`, and its lock beside it would fall on a
    read-only `/etc`;
  - systemd's `EnvironmentFile=`: its quoting differs from `--env-file`'s, and podssh's refusal of a token in the
    file would be lost.
- **root reads none of USER's files.** The pair and the keys stay in USER's cache, which the unit names
  (`HOME`, `XDG_CACHE_HOME`, `XDG_CONFIG_HOME` of USER's passwd entry, as T-593 requires) and binds in through
  `ProtectHome=tmpfs` (`BindPaths=` of `HOME/.cache/podssh`, `BindReadOnlyPaths=-` of `HOME/.config/podssh`). The
  install probes that this cache exists and is USER's (else 69, with `podssh relay pair NAME` run as USER as the
  remedy), as `BindPaths=` of a missing directory fails each start. The installer's own `XDG_CACHE_HOME`,
  `XDG_CONFIG_HOME` and `PODSSH_CACHE_DIR` are not carried into the file, with a note. Lost: a copy of root's pair
  into USER's cache (a secret moved by root across users), and reading the pair as root (root's `closed` check
  refuses another user's private file, and it is USER's run that must read it).
- **The probes and their codes**, in the Approach's order: not root, 77 (`EX_NOPERM`); no `/run/systemd/system`
  (`sd_booted`'s test), 69; no line of USER in `/etc/passwd`, read as a file as T-500 and T-593 read it (a static
  binary has no NSS), 69; no cache of USER's, 69. `--run-as` of uid 0, or a name that `User=` cannot hold, 64; a
  home with a character that a unit's list of paths cannot hold (a blank, `:`, `%`, a quote), 78. A unit of that
  name that podssh did not write (no `# Written by podssh` first line) is not replaced (73). `--print-unit` probes
  the passwd entry alone, as it writes nothing. The probes are a struct of functions (`system::Probes`), so that the
  tests give each one.
- **The flags.** `--system` and `--run-as USER` go together for `--install` and `--print-unit`; `--uninstall
  --system` needs no user. `--print-unit` goes with neither `--install` nor `--uninstall`, nor `--detach`,
  `--env-file`, `--carrier` or `--ask`. serve takes `--print-unit`, `--system` and `--run-as` alone, no
  `--install`: the Approach asks for its printed unit only, and serve's sessions are a login, which an
  administrator puts in place on purpose. serve's unit runs `serve NAME` (a node of a pair; `--stdio` is refused, as
  one ProxyCommand's connection is no service) and names no file of variables: serve has no `--env-file`.
- **The hardening** is the Approach's list with what `systemd-analyze security` also scores and a node does not
  use: `RestrictSUIDSGID`, `ProtectKernelLogs`, `ProtectControlGroups`, `ProtectClock`, `ProtectHostname`,
  `ProtectProc=invisible`, `RestrictNamespaces`, `RestrictRealtime`, `SystemCallArchitectures=native`,
  `SystemCallErrorNumber=EPERM` (a call that the filter misses fails, and kills nothing) and `UMask=0077`. Left
  out: `PrivateUsers` (the cache's owner check of T-593 would read root's `/home` as `nobody`'s and pass the cache
  over), `RemoveIPC` (it removes each IPC object of USER at each stop, also those of USER's other programs),
  `ProcSubset=pid` (a resolver or iroh's netwatch may read `/proc/net`), and `IPAddressDeny` (each TARGET may be
  on loopback).
- **The relaxed lines.** `--exit`, `--routes` and `--iroh` add `AF_NETLINK` to `RestrictAddressFamilies`, with a
  comment: an exit reads the host's own addresses (`getifaddrs`, which asks the kernel by netlink on Linux) to keep
  them out of a wide range, and the iroh road watches the interfaces. A roost (`--sshd`) dials an sshd of this
  host, which no line limits: its comment says that none is relaxed. serve's unit leaves out each line that would
  change what a session may do, as sshd's sessions have them (sudo, the home, `/tmp`, devices, any program, any
  socket), each named in a comment with its reason; it keeps `ProtectKernel*`, `ProtectClock`, `ProtectHostname`,
  `ProtectControlGroups` and `RestrictRealtime`. The directory of each file that a flag names is let through:
  bound in where `ProtectHome` hides it, read-only unless the run makes the file there (`--key`, `--iroh-key`,
  `--host-key`), and `ReadWritePaths=-` outside the homes where it does.
- **The user unit keeps no hardening.** Its text and the tests of T-121 and T-393 stay as they were: a user
  manager gives the sandbox's namespaces only where unprivileged user namespaces are allowed, and a unit whose
  namespaces cannot be made fails at each start, which would break each install that works now. Lost: the
  seccomp lines alone in the user unit (each implies `NoNewPrivileges`; no host measured them in a user unit).
- **The steps of systemctl** are the user unit's: `daemon-reload`, `enable`, `restart` (not `enable --now`, which
  leaves a running node on its old unit), each bound by `PROGRAM_LIMIT`; a step that fails removes the unit again.
  `WantedBy=multi-user.target`, `Wants=` and `After=network-online.target`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib node_install::
cargo test -p podssh-cli --test node_install
```

New tests on the text: the unit holds `User=`, the hardening lines and no secret; `--print-unit` writes no
file. A run in the build image (`scripts/test_in_box.sh`, systemd as PID 1 where it exists) lists
`systemd-analyze security` for the unit with a score under 3.0. The run waits for T-251's image checks
where the box has no systemd.

## Start condition

Items 1 to 4 start now. Item 5 waits for podcrates T-102 (`pod-unit`) and its release.

## Done

Partial, 2026-11-16, drafted on the branch `draft-t709` (DRAFT T-709); items 1 to 4 are written, item 5 waits for
podcrates T-102. The Premise holds at the cited lines (`mod.rs:116-126`, `unix.rs:19-37`, `text.rs:134-168`,
`env.rs:36`).

- `crates/podssh-cli/src/node_install/print.rs`: `podssh node ... --print-unit` and `podssh serve NAME ...
  --print-unit` (the unit on stdout, nothing written; `env::planned` names the file that `--install` would write).
- `crates/podssh-cli/src/node_install/system.rs`: the flags (`system::flags`), the account of `--run-as`
  (`account_in`, read from `/etc/passwd`), the probes (`Probes`, `check`); `system_install.rs` (Unix): the file of
  the variables in the state directory, the unit, `systemctl`, and `--uninstall --system`;
  `system_text.rs`: the unit's text, its hardening, the relaxed lines and the paths let through.
- `mod.rs`: `Kind::Serve`, `Kind::removal`, `Target`, `prepare` for a printed or a system unit, the dispatch;
  `env.rs`: `HOME_BOUND`, `body_for_system`, `without`, `planned`; `text.rs`: the user unit's first line by
  `Kind::removal` (the same words for node and ssh). `NodeArgs` and `ServeArgs` take `print_unit`, `system`,
  `run_as`; `--print-unit` is refused with `--carrier` and `--ask`; `dispatch.rs` sends `serve --print-unit` to
  `print::serve`.
- The flag rows (`flags/node.rs`, `flags/serve.rs`), the manual's notes (`man/notes_unit.rs`, a paragraph of
  node's and one of serve's), and `docs/cli.md` ("A unit read before it is installed, and a system unit of a named
  user"). The citations of each changed file (among them T-709's own Premise, `docs/cli.md` and
  `node_install/mod.rs`) move by `cargo todo remap FILE` at the merge.
- Tests: `crates/podssh-cli/src/node_install/system_tests.rs` (the unit's `User=`, places, each hardening line,
  no name of `env::SECRET` in either unit, the relaxed lines of `--exit`, `--routes`, `--iroh`, a roost and serve,
  the paths let through, each probe's refusal with the probes given, the flags, the passwd reader, the
  installer's places left out, and a printed unit that writes no file); `crates/podssh-cli/tests/node_install.rs`
  (as a process: the printed units of node and serve on stdout with no file written, the flags refused with 64,
  77 with no root, 69 for a user with no passwd entry).

Results:

- `cargo test -p podssh-cli --lib node_install::`: 24 passed (2026-11-16, at the merge); `--lib` whole: 1197 passed.
  Planted, `NoNewPrivileges` taken out of the hardening: three tests fail (the system unit's, the relaxed lines', serve's).
- `cargo test -p podssh-cli --test node_install`: 5 passed; `--test node --test node_detach`: 9 and 8 passed.
- `cargo test -p podssh-cli --test serve_install` (the user unit's text of T-121 and T-393, unchanged): 18 passed.
- `cargo test -p podssh-cli --lib man` and `--test man_page --test man_flag_parity --test man_json` (the new flags
  and notes, sentences of 25 words or fewer): passed (`man::pod_model`'s text rules among them), and `--test flag_table`.
- Clippy on `x86_64-unknown-linux-gnu` and `-musl`, and `cargo check --target x86_64-pc-windows-gnu -p
  podssh-cli --all-targets` (the stubs of `system.rs` off Unix): clippy on `x86_64-unknown-linux-gnu` clean, rustfmt
  clean; the musl and Windows builds are the gate's (its `release` and `windows` jobs).

2026-11-17: the gate's `windows` job at `843e3c5` failed 7 tests of the system unit, which build Unix paths
(`/home/alice`) that Windows does not read as absolute; a system unit is systemd's, so those 7 run on Unix alone
(`#[cfg(unix)]`), and `a_printed_unit_writes_no_file` with the env's tests still run on each OS.

Waits: a run in the build image with systemd as PID 1 (`scripts/test_in_box.sh`): `--install --system --run-as`
of a real user, the node online, and `systemd-analyze security podssh-node-NAME.service` under 3.0 (T-251's image
checks); item 5 (podcrates T-102, `pod-unit`).

2026-11-17: the run with systemd as PID 1 goes to GitHub's Ubuntu runner, whose PID 1 is systemd: the job `system` of
`service-live.yml`. A user made for the run pairs on the live relay; root runs `podssh node NAME 127.0.0.1:PORT
--install --system --run-as USER` with the binary in `/usr/local/bin` (ProtectHome hides the runner's home); the job
asks that the relay sees the node online, that `systemd-analyze security` scores the unit under 3.0, that no token of
the pair is in the unit or its file of variables, and that `--uninstall --system` leaves neither.

Done, 2026-11-17: `service-live.yml` at `8a22c79` (run 44099438455, job `system`, passed): `--install --system
--run-as podnode` exited 0; the unit was active, ran as `podnode`, and the relay saw the node online ("online: the
relay takes this pair's sessions" in its journal); `systemd-analyze security` scored it 1.5 (OK), under the Prove's 3.0;
no token of the pair was in the unit or its file of variables; `--uninstall --system` exited 0 and left neither.
Item 5, the move of the unit's text to `pod-unit`, goes with that crate's take (T-684), as the Approach says ("when
it is released and taken"); this entry's command stays as it is.

# T-774: `podssh serve` checks the user-presence flag of a security key's signature, as sshd does by default

**Source:** the draft of T-114 (2026-11-13): serve does not read the flags of a security key's signature.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A login with a security key (`sk-ssh-ed25519@openssh.com`, `sk-ecdsa-sha2-nistp256@openssh.com`) signs a flags
byte; bit 0 says that the user touched the key. sshd refuses a signature without it unless the key's line says
`no-touch-required`. podssh serve takes the signature with no look at the flags, so a key that signs without a
touch (malware on the client host with the key plugged in) logs in where sshd would refuse.

## Premise

- russh verifies a security key's signature through ssh-key, whose `make_sk_signed_data`
  (src/signature.rs of ssh-key) signs over the flags and checks none.
- T-114's options: `no-touch-required` is taken with no change; `touch-required` and `verify-required` refuse
  their line (`crates/podssh-ssh/src/server/options.rs`).

## Approach

Read the flags of an sk signature at login (the signature blob of the `publickey` request, before russh's check,
or after it by a hook of `vendor/russh` or vendor/ssh-key, a patch beside the others). Refuse a signature with
bit 0 clear unless the key's line says `no-touch-required`, with the reason on serve's stderr; take
`verify-required` where bit 2 (verified) is set. The options of T-114 then mean what sshd's do.

## Decision

2026-11-13, made with the draft:

- **Where the flags are read: a hook of russh, `VerifiedPublicKey::sk_flags`** (a new patch,
  `vendor/patches/russh/0010-sk-flags.patch`). russh decodes the signature (`ssh_key::Signature`, whose bytes for
  an sk algorithm end with the flags byte and the counter, as ssh-key's `Decode` appends them), verifies it over
  the flags, and then calls `Handler::auth_publickey` with the key and the algorithm alone. The patch puts the
  flags byte of the signature it just verified into the struct that it passes; the struct is `#[non_exhaustive]`
  and built by russh alone, so no caller changes, and the flags that serve reads are the ones that the key signed.
  Lost:
  - reading the signature blob of the `publickey` request before russh's check: the handler never sees the
    packet, so it would take a hook of its own all the same, and the flags read there would not yet be proven;
  - a hook in ssh-key (a `Signature::sk_flags()` or a check in its `Verifier`): ssh-key already keeps the byte
    where any caller can read it, and a check inside the verifier knows no key line, so it could not honour
    `no-touch-required`;
  - refusing every sk key at login until a hook exists: it would refuse what sshd takes.
- **The line that decides**, as sshd's `userauth_pubkey`: the options of the line that admitted the key (the
  first that lets it in now, T-114) hold; a signature that falls short of them refuses the login, and no later
  line of the same key is tried. sshd reads the flags after `user_key_allowed` chose the line, the same way. Lost:
  trying the next line (a second line with `no-touch-required` would then waive the first's touch, which sshd
  does not do).
- **The meaning of each option**, as OpenSSH's `auth-options.c`: `touch-required` is the default (a line may name
  it; `no-touch-required` waives it, and of two the last holds); `verify-required` asks for bit 2 and
  `no-verify-required` takes it back; `restrict` changes neither. A security key's signature whose flags could
  not be read is read as no bit set, so it fails closed. The reason goes to serve's stderr with the key's
  fingerprint ("refused: the security key signed with no touch ... no-touch-required", or "verify-required:
  ..."), and the client hears `Permission denied (publickey)`, as for each other refusal at login (T-114).
- **The test's key** is a security key in software in the test itself (an Ed25519 key of aws-lc-rs that signs
  the hash of the application, the flags, the counter and the hash of the message, as a FIDO device does), so
  each flag is chosen; podssh's own `sk::soft` is private to the crate. Against OpenSSH, with a real device, no
  test is possible here: no device, and OpenSSH's client sets the flags that the device gives.

## Prove

```sh
cargo test -p podssh-ssh --test serve_options -- touch
```

A login whose sk signature has the flag of presence clear is refused, and taken with `no-touch-required`; a plant
that skips the check fails the test.

## Done

Done 2026-11-13, merged from the draft of the branch `draft-t774`, built and tested by the main session:

- russh: `VerifiedPublicKey::sk_flags`, the flags byte of a verified sk signature
  (`vendor/patches/russh/0010-sk-flags.patch`, applied to `vendor/russh/src/server/mod.rs` and
  `vendor/russh/src/server/encrypted.rs`; its row in `vendor/README.md`, and the count in `AGENTS.md`'s map).
- serve: `Rules::no_touch_required` and `Rules::verify_required` read from the line
  (`crates/podssh-ssh/src/server/options.rs`; `touch-required` and `verify-required` no longer refuse it);
  `Rules::sk_refusal` (`crates/podssh-ssh/src/server/rules.rs`); `auth_publickey` refuses a signature that falls
  short, with the reason on serve's stderr (`crates/podssh-ssh/src/server/handler.rs`).
- Tests: the unit test `the_flags_of_a_security_key_are_read_as_sshd_reads_them` and the changed examples
  (`crates/podssh-ssh/src/server/options_tests.rs`); three tests of `crates/podssh-ssh/tests/serve_options.rs`
  whose names hold `touch`, with a security key in software that signs with chosen flags.
- The manual's note of serve and `docs/cli.md` ("The options of a key line"); a row of `docs/STATUS.md`; the plant
  `t774-touch-unchecked`; the hunks of the plants `t114-forced-command-ignored` and `t114-restrict-keeps-pty` moved
  to their new lines.

Results:

- `cargo test -p podssh-ssh --test serve_options -- touch`: 3 passed (a software key of the test that signs with
  chosen flags: no touch refused, taken with `no-touch-required`; `verify-required` with bit 2 clear refused).
- `cargo test -p podssh-ssh --lib server::`: 53 passed.
- `cargo test -p podssh-ssh --test serve_options --test serve_auth`: 11 and 7 passed.
- `cargo test -p podssh-cli --test serve_options_openssh` against OpenSSH 9.6p1's client: 5 passed.
- `cargo test -p podssh-cli --lib man`: 100 passed; `--test man_page --test man_flag_parity --test man_json`:
  6, 4 and 11 passed.
- `sh scripts/plant-each.sh --here t774-touch-unchecked`: caught; `t114-forced-command-ignored` and
  `t114-restrict-keeps-pty` still caught.
- Clippy as the gate runs it on `x86_64-unknown-linux-gnu` and `-musl`: clean; rustfmt: clean; `cargo check
  --target x86_64-pc-windows-gnu -p podssh-ssh -p podssh-cli --all-targets`: clean.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,849 passed, none failed.

The citations of each file that the draft changed were moved by `cargo todo remap` at the merge, and the root
`Cargo.toml`'s comment of russh's patches counts ten.

# T-775: `podssh serve` gives a pty from a new devpts instance where `/dev/ptmx` is missing and `unshare` is allowed

**Source:** T-248's study (2026-11-13, [docs/research/serve-tty.md](../docs/research/serve-tty.md), route 1).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Where the host has no `/dev/ptmx` and no `/dev/pts/ptmx`, T-110's `pty::open` finds no master, and a
`pty-req` is refused. Where the host allows an unprivileged `unshare(CLONE_NEWUSER | CLONE_NEWNS)`, a new
devpts instance gives a real pty of the kernel with no device of the host: T-248 measured it in a cage
that stands for the target (a pair in 0.5 to 5.8 ms, a controlling terminal, `stty size`, SIGWINCH).

## Premise

- T-110's `pty::open` tries the paths of `PTMX` and nothing else (`crates/podssh-ssh/src/server/pty.rs`).
- The study: a forked helper of one thread (serve's threads make `unshare` fail with EINVAL) mounts
  devpts `newinstance`, opens its `ptmx`, unlocks it, takes the slave by `TIOCGPTPEER` and sends both by
  `SCM_RIGHTS`; `ptsname` names no path that the child could open, so there is no `SSH_TTY`.

## Approach

One more source after the paths of `PTMX`: the helper of the study, forked before any thread of its own,
its pair sent back and the helper reaped within a time limit; the `Pair`'s name says "a devpts instance of
podssh"; the child gets the slave as with T-110, and no `SSH_TTY`. `podssh doctor` gets the line `pty
devpts`, each step named with its errno where it fails (`unshare`, `mount`, `ptmx`, `TIOCSPTLCK`,
`TIOCGPTPEER`). The probe runs again at each `pty-req`, as T-110's does (AGENTS.md section 5, rule 1).

## Decision

The order of the routes is the study's: the real pty, then this one, then T-776, then T-777, then T-111
(no tty). This route comes first of the new ones because it is the kernel's own tty, with nothing answered
by podssh. The order is written in each entry, not in `docs/decisions.md`: it changes no ruling there.

## Prove

```sh
cargo test -p podssh-ssh --test serve_pty -- devpts
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

In a cage with no `/dev/ptmx` and `unshare` allowed, `test -t 0` is true in the child, `stty size` gives
the request's size, and a `window-change` reaches a `trap ... WINCH`; where `unshare` is refused, the line
`pty devpts` names EPERM and the request falls to the next route. Planted defect: the slave opened by
`ptsname` in place of `TIOCGPTPEER`; the test fails.


## Done

Done 2026-11-13. `crates/podssh-ssh/src/server/pty_devpts.rs` (Linux): a helper forked for each
request makes a user and a mount namespace, makes `/` private, mounts devpts `newinstance` on `/dev/pts`,
`/dev` or `/tmp` (the first that takes it), opens its `ptmx`, unlocks it (`TIOCSPTLCK`), takes the slave
by `TIOCGPTPEER`, and sends both by `SCM_RIGHTS` over a `SOCK_SEQPACKET` pair, or the step that failed
with its errno; the parent waits 2 s at most, then kills and reaps the helper. After the fork the helper
makes only system calls, on values made before it. `pty::open_with(paths, devpts)` tries the host's
masters, then the instance; a test's `Settings::ptmx` keeps its meaning (`Settings::devpts`: None tries
the instance with the default masters only). The pair says it has no path (`Pair::path`), and
`env::with_tty` then sets no `SSH_TTY` and drops serve's own. `podssh doctor` has the line `pty devpts`,
and the fact of `--tier` counts a pty of either; the manual (`notes_serve.rs`) and `docs/cli.md` say so.
Decision on the plant: the Prove's "slave by `ptsname`" opens the new instance's slave inside the helper's
namespace, so it would pass; the plant is the route never tried (`t775-devpts-never-tried`).

- `cargo test -p podssh-ssh --test serve_pty -- devpts` as root on this host (Linux 6.18.44): passed, a
  pty of 132x43 with `test -t 0` true, no `SSH_TTY`, and a `window-change` that reached the child's
  `trap ... WINCH` (`30 100`); the same binary in T-248's cage with `unshare` refused (`cage -n`): passed
  on its other branch, the request refused (`unshare: Operation not permitted`) and the command on pipes.
- `cargo test -p podssh-ssh --test serve_pty --test serve_exec`: 7 and 11 passed; `--lib -- pty_devpts
  env:: pty::`: 10 passed (the instance's pair a tty, its size set).
- `podssh doctor` here: `pty devpts  a pty of a devpts instance of podssh's own can be made here`;
  `cargo test -p podssh-cli --lib -- doctor man`: 213 passed; `--test doctor --test man_page --test
  man_flag_parity --test man_json`: 13, 6, 4 and 11 passed.
- The plant `t775-devpts-never-tried`: caught (`sh scripts/plant-each.sh --here`).
- clippy as the gate runs it, on `x86_64-unknown-linux-gnu` and `-musl`: clean; `cargo check --target
  x86_64-pc-windows-gnu -p podssh-ssh -p podssh-cli --all-targets`: clean; rustfmt clean.
- `cargo test -p podssh-ssh -p podssh-cli --no-fail-fast`: 2,845 passed, none failed.
- The box (`sh scripts/test_in_box.sh`, `unshare` refused since T-778): exit 0, 22 properties, sandbox-check 14 ok; doctor there: `pty devpts  none: unshare: Operation not permitted (os error 1); podssh serve gives no pty of its own here`.

# T-776: `podssh serve` answers a child's tty calls by seccomp user notification where no pty opens

**Source:** T-248's study (2026-11-13, [docs/research/serve-tty.md](../docs/research/serve-tty.md), route 2a).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

The real sandboxes have no `/dev/ptmx` and refuse `unshare`, so neither T-110 nor T-775 gives a tty there.
A child whose descriptors 0 to 2 are one `AF_UNIX` stream socket, under a seccomp filter that sends its
`ioctl` and `open` calls to serve, sees a tty: T-248 measured `test -t 0`, `stty`, static glibc and musl,
SIGWINCH, bash's job control, vim, less and top this way, at 3.4 to 34 µs a call that is sent to serve.

## Premise

- The study's probe `docs/research/serve-tty/route2.c` with `route2.h`: the calls answered, a descriptor
  known by `kcmp` (or `pidfd_getfd`, or `/proc`), the answer written by `process_vm_writev` (or
  `/proc/PID/mem`), `/dev/tty` given by `SECCOMP_IOCTL_NOTIF_ADDFD`; EBUSY where a filter with a listener
  already stands.
- The discipline that the answered termios drives is T-111's, in `pod-term` (PodUtils/podcrates): it
  needs a mode that follows a termios (asked of podcrates by a COORD issue, Rule Q3).

## Approach

The study's "Recommendation": a supervisor task in serve for each such child, the probe `pty notify` as a
line of `podssh doctor` and at each `pty-req`, the calls of the study answered from one termios state that
drives pod-term's discipline, SIGINT, SIGQUIT and SIGTSTP to the foreground group that `TIOCSPGRP` set, and
SIGWINCH on a `window-change`. podssh puts no code into the child, and answers only for the descriptors
that it gave. What still fails is named in the manual (the study, "What fails on each route 2").

## Decision

After T-775 in the order (T-775's Decision). Taken over `LD_PRELOAD`, which the decisions forbid and which
does nothing to a static binary.

## Prove

```sh
cargo test -p podssh-cli --test serve_tty
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

Through `podssh serve --stdio` with no `/dev/ptmx` and `unshare` refused: `test -t 0`, `stty size`, Ctrl-C
ending `sleep 30` with 130, and vi, less and top with their screens read. Planted defect: `TCGETS`
answered with an error; `test -t 0` then fails, and the test fails.

## Correction

2026-11-14. The blocker ended: podcrates `v0.41.0` gave `pod_term::termios` (COORD-055, #232), and podssh
took it (`6f77eaa`, COORD-063). It said: PodUtils/podcrates must give `pod-term` a line discipline that follows a termios state (asked as COORD-055, #232; podcrates' entry 539, in work for a later tag, as its COORD-080 says): its supervisor answers the tty calls from a termios state that drives that mode. podssh takes it by that tag (work on a taken crate is done in PodUtils/podcrates), then this entry opens again.

The probe of a `pty-req` asks `TIOCGWINSZ`, not `TCGETS`, so that the Prove's planted `TCGETS` shows in the
session and not as a host that refuses. `--pty notify` asks for this route alone (refused where the probe
fails); `--pty auto` takes it after a real pty and devpts, before the line discipline of T-111.

## Done

2026-11-14. `crates/podssh-ssh/src/server/notify/`: `filter.rs`, the program of the study's probe
(the tty family of `ioctl`, `open` and `openat` to serve; another architecture's numbers to the kernel),
installed between the fork and the exec after `PR_SET_NO_NEW_PRIVS`, its listener sent back by
`SCM_RIGHTS`; `reach.rs`, the socket told by `kcmp`, else `pidfd_getfd`, else `/proc/PID/fd`, and the
child's memory by `process_vm_readv` and `process_vm_writev`, else `/proc/PID/mem`; `supervisor.rs`, a
thread that answers `TCGETS`, `TCGETS2`, the six `TCSETS*`, `TIOCGWINSZ` and `TIOCSWINSZ`, `TIOCGPGRP` and
`TIOCSPGRP`, `TIOCGSID`, `TCFLSH`, `TCXONC` and the requests with no effect here from one state, passes the
socket's own (`FIONREAD`, `FIONBIO` and the like) and each other descriptor's to the kernel, says `ENOTTY`
for the rest, and answers an open of `/dev/tty` with `SECCOMP_IOCTL_NOTIF_ADDFD` (with
`SECCOMP_ADDFD_FLAG_SEND`, else in two steps); `run.rs`, pod-term's termios mode between the client and the
socket, its two rules for the caller kept (the output held between `StopOutput` and `StartOutput`, the held
bytes dropped at a flushing signal); `mod.rs`, the probe (once for the process) and the spawn.
`PtyMode::Notify` and `--pty notify`; doctor's line `pty notify`; the manual's note of serve, the flag's
row, `docs/cli.md`, and the box's step `BOX_RUN=notify` (`scripts/box/notify-session.sh`).

- `cargo test -p podssh-cli --test serve_tty`: 2 passed, three runs in three: OpenSSH 9.6p1's `ssh -tt`
  into `podssh serve --stdio --pty notify --shell /bin/bash`, with no pty: bash runs interactive (readline,
  bracketed paste), `TTY-YES-24x80` from `test -t 0` and `stty size`, Ctrl-C ends `sleep 30` and
  `AFTER-130` follows, less draws on the alternate screen and reads its `q` from `/dev/tty`
  (`LESS-DONE-0`), vi takes `:q!` (`VI-DONE-0`), top draws one frame (`load average`, `TOP-DONE-0`), and
  `exit 9` is the status; and `--pty` names `notify` among its modes.
- `cargo test -p podssh-ssh --lib notify`: 3 passed (the program's jumps; the memory and the socket told
  in this process; a state read back as `TCGETS` gives it).
- `cargo test -p podssh-ssh --no-fail-fast`: 561 passed, none failed; `podssh-cli --lib`: 1,172 passed;
  `serve_line_openssh`, `man_page`, `man_json`, `man_flag_parity`, `flag_table`: passed. Clippy as the
  gate runs it on gnu and musl: clean; `cargo check --target x86_64-pc-windows-gnu`: clean; rustfmt: clean.
- `podssh doctor` here: `pty notify  podssh serve can answer a program's tty calls here`.
- Planted (`scripts/plants/t776-tcgets-refused.plant`, `TCGETS` answered with EIO): caught.
- The box: `BOX_RUN=notify sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh` (the
  binary of `scripts/box/build-podssh.sh`), exit 0. In the box doctor says `pty  none: /dev/ptmx: No such
  file`, `pty devpts  none: unshare: Operation not permitted` and `pty notify  podssh serve can answer`;
  OpenSSH 9.6p1's `ssh -tt` into `podssh serve --stdio --pty notify` there through `podman exec -i`, with
  the box's busybox sh: `TTY-YES-24x80`, Ctrl-C gives `AFTER-130`, and exit 9, in 13 s.

vi and less in the box are T-113's Prove, which this route now serves.

# T-777: `podssh serve` answers a child's tty calls by ptrace where user notification is refused

**Source:** T-248's study (2026-11-13, [docs/research/serve-tty.md](../docs/research/serve-tty.md), route 2b).
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Where a seccomp filter with a listener already stands (EBUSY), T-776 cannot start, but `ptrace` with a
`SECCOMP_RET_TRACE` filter can answer the same calls: T-248 measured it under a listener; refused (EPERM)
where `ptrace` is.

## Premise

- The study's probe `docs/research/serve-tty/route2b.c`; its `open("/dev/tty")` gave a descriptor that is
  not a tty (measured again 2026-11-13), so a program that reads its keys from `/dev/tty` does not work on
  this route as probed.

## Approach

The calls and the state of T-776, stopped by `PTRACE_O_TRACESECCOMP` in place of a notification, with the
probe `pty ptrace` as a line of `podssh doctor` and at each `pty-req`; `/dev/tty` made to work, or named in
the manual as failing on this route.

## Decision

After T-776 in the order (T-775's Decision): it stops the child at each tty call, and takes `ptrace` from
the user.

## Prove

```sh
cargo test -p podssh-cli --test serve_tty -- ptrace
```

With user notification refused and `ptrace` allowed, `test -t 0` and `stty size` in the child. Planted
defect: `TIOCGWINSZ` passed to the kernel; `stty size` fails, and the test fails.

## Correction

2026-11-14. The blocker ended with the take of podcrates `v0.41.0` and T-776's route 2a. It said: PodUtils/podcrates must give `pod-term` a line discipline that follows a termios state (asked as COORD-055, #232; podcrates' entry 539, in work for a later tag, as its COORD-080 says): it answers the same calls from the same state as T-776, whose mode is that one. podssh takes it by that tag (work on a taken crate is done in PodUtils/podcrates), then this entry opens again.

2026-11-14. The Prove's planted defect, `TIOCGWINSZ` passed to the kernel, would fail the probe too, which
asks that request, so the test would say that it did not run and pass: the plant is instead an open of
`/dev/tty` answered with ENXIO, which the session's `test -t 3 3</dev/tty` reads and the probe does not ask.
`--pty notify` takes this route where notification is refused, as the probe of a `pty-req` finds; no flag of
its own.

## Done

2026-11-14. `crates/podssh-ssh/src/server/notify/`: `tracer.rs` (the seize before the exec, the loop over each
tracee, the calls answered at their stops, `/dev/tty` as `fcntl(F_DUPFD)`, the leader's exit left to its
reaper), `regs.rs` (the call from the registers, skipped with a value or made another, on x86_64 and aarch64),
`answer.rs` (the answers of T-776, moved out of the supervisor so that both routes share them), `probe.rs` (both
probes; the trace probe forks a child, seizes it, answers its `TIOCGWINSZ`, and reads its exit, with a bound
that kills it only before the reap); `filter.rs` gives the program with `SECCOMP_RET_TRACE` and installs it
with no listener; the grant takes notification, else ptrace, else the line discipline, and serve says when it
traces. Doctor's line `pty ptrace`; the manual's note of serve and `docs/cli.md`.

- `cargo test -p podssh-cli --test serve_tty`: 3 passed, three runs in three. Its new test runs serve behind a
  Python wrapper that installs a filter with a listener (kept open across the exec), so serve's notification
  gets EBUSY: serve says that it answers by ptrace, and bash gives `TTY-YES-24x80`, `DEVTTY-2` (`/dev/tty`
  opens, as a copy of the socket, and is a tty), `AFTER-130` after Ctrl-C, less's screen and `LESS-DONE-0`,
  and exit 9. T-776's test now reads `/dev/tty` the same way.
- `podssh doctor` here: `pty ptrace  podssh serve can answer a program's tty calls by ptrace here`.
- Planted (`scripts/plants/t777-dev-tty-refused.plant`, `/dev/tty` answered with ENXIO): caught. T-776's plant
  moved to `answer.rs` with its code, and is caught.
- Three defects found and repaired on the way: each `ptrace` call passed `addr` as a 32-bit 0 to a variadic
  function, where the kernel reads a pointer; a tracee's stops come to its tracer's `waitid` with no
  `WSTOPPED`, which the loop took for the leader's exit (it reads `si_code` now); and the probe's bound could
  have killed a pid given again after the reap.


# T-795: `podssh serve` as root refused to start in a release build: a thread of ZeroTier's static constructor held its capabilities

**Source:** T-791's lane, 2026-11-16: `scripts/m5-in-sandbox.sh` in `pod-lab`'s `listen-denied`, and as root outside a lab.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A release build (`--features iroh,warp,zerotier`) of `podssh serve`, started as root, said "the threads N of this
process keep capabilities after the drop; the role does not serve with them" and exited 78, each time. The thread is
not podssh's: ZeroTier's `node/Metrics.cpp` holds a global `SaveToFile saver` of prometheus-cpp-lite, whose member
`std::thread worker_thread` starts in the static constructor, before `main` (`gdb`: `pthread_create` from
`std::thread` under `__libc_start_main`'s `call_init`), and sleeps 10 ms in a loop for the life of the process, until
the destructor (`strace -f`). The drop of `harden::give_up_at` reaches this thread and the first, not that one, so it
kept root's capabilities, and the check refused. The same thread woke each 10 ms in each process of a release build,
as root or not.

## Premise

- `crates/podssh-cli/src/harden.rs:314` says "keep capabilities after the drop; the role does not serve with them":
  the refusal.

## Approach

1. The vendored header (`save_to_file.h` of `vendor/zerotier-node/ext/prometheus-cpp-lite-1.0`) starts the saver's
   thread only when a file is given (its constructor with a file calls `restart`), and joins it only when it runs:
   ZeroTier's core never gives its global `saver` a file, so no thread starts before `main`.
2. The patch in `vendor/patches/zerotier-node/`, and the change in `vendor/zerotier-node/README.podssh.md`.

## Decision

The patch of the vendored header, over a wait in podssh's check for a thread that ends (it never ends), over a call
of the saver's `stop` at the start of `main` (its destructor then joins a thread that is gone, which throws at exit),
and over a refusal's exception for the thread (it would serve with a thread that holds root's capabilities). It also
ends the wake each 10 ms of each process.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo build --release -p podssh-cli --features iroh,warp,zerotier
sh scripts/m5-in-sandbox.sh target/release/podssh
```

As root, `podssh serve` starts, and no thread of the process is older than `main`'s first.

## Done

2026-11-16. The header is patched (`vendor/patches/zerotier-node/0001-saver-starts-no-thread-before-main.patch`,
noted in `vendor/zerotier-node/README.podssh.md`). A first try, a wait of 1 s in `harden.rs` for a thread that ends,
did not help (each start refused): the thread never ends, and that change is gone. A second defect on the way:
`crates/podssh-zerotier/build.rs` named only the sources as its inputs, so a change of a vendored header built no
new core, and the first build of the patch still started the thread; it names the tree too now. With a release build
(`--features iroh,warp,zerotier`), as root: five starts of `podssh serve` each dropped the capabilities "on each of its
2 threads" and went on (to "no pair is stored", 78, as no pair was); `scripts/m5-in-sandbox.sh target/release/podssh`
exited 0 here (a tty, Ctrl-C's 130, vi, less, `exit 9`, 200 MiB up in 52 s and down in 45 s, SHA-256 equal), and in each
of `pod-lab`'s `listen-denied`, `udp-denied`, `no-ptmx`, `no-passwd-entry`, `noexec-home`, `no-proc`,
`seccomp-nonewprivs`, `ro-etc-ssl`, `no-tun` and `bind-denied` (with `--allow-connect` of the proxy's port), each step
ok. `cargo test --release -p podssh-zerotier` 14 passed.

# T-834: A bearer identity in the session's OPEN, bound to the session and its carrier

**Source:** the donor study of 2026-11-18, report 08 (francoismichel/ssh3 at 5b4b242, and quic-go/quic-go at 554d543); the tracker issue is PodUtils/podssh#317.
**Category:** research
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A user of `podssh serve` must hold a key, an agent or a password (T-107, T-115). Some operators want a
person who holds an external identity, a signed short token, to log in with no key file on the host.
SSH3 does this with a JWT of 10 seconds whose `jti` binds it to the connection. Its OIDC path does not
bind (no `jti` cache), which is the lesson: a token that is not tied to the session and the connection
can be copied.

## Premise

- Read: the client's methods are the agent, key files, keyboard-interactive and a password
  (`crates/podssh-ssh/src/auth.rs`); the layer's proof is a key's (`crates/podssh-relay/src/session/mod.rs:1`,
  `pod-session` of PodUtils/podcrates). No entry covers authentication by a token.
- Read in the donor report: the key path of SSH3 binds `jti` to a TLS exporter of the connection
  (francoismichel/ssh3:conversation.go:44-47, client_auth.go:331-339, auth/plugins/pubkey_authentication/server/server_plugin.go:37-67);
  the OIDC path ignores the conversation (francoismichel/ssh3:server_auth/authorized_identities.go:38),
  and one binding serves all conversations of a connection (francoismichel/ssh3:conversation.go:93-96).
- Not read: which roads of podssh give a TLS exporter (`pod-tls`, `pod-quic`, the WebSocket road).

## Approach

1. Research first: which roads give an exporter, and which need a nonce from the server instead. Write
   the table in `docs/design.md`, section 5.
2. If a bearer is wanted (the `## Correction` below changes this step): a feature name in OPEN
   (`bearer.v1`) that announces it, and a token of 20 to 30 seconds with `exp` and a `jti` that is
   `HMAC-SHA256(binding, client nonce)` of the layer's `OPEN`, where the binding is the end-to-end
   channel's handshake hash or exporter on each road with a node, and a TLS 1.3 exporter on a road
   whose far end is the TLS peer. The token rides in the end-to-end proof, as a grant does, never in
   argv, a URL or an environment variable. The node checks it before it dials, keeps each `jti` for the
   token's life, and records the user and the method on the session.
3. A resume mints a new token only where the road runs a new handshake; the session id stays the handle.
4. Signers: first a key listed in the user's identity file; an OIDC ID token comes after, and only with
   the replay cache. The `email_verified` claim is required, not assumed.
5. Shared code first: OPEN's field and the verifier belong to `pod-session` and `pod-identity`; ask
   podcrates by a COORD issue. podssh writes the use in `podssh serve` and the client's source of the token.
6. The decision about scope is the operator's: write a question in `TODO/PROGRESS.md` if step 1 finds a
   road with no exporter and no nonce.

## Decision

2026-11-25, the main session, by the owner's rule "Decisions" (add the feature behind an opt-in, remove nothing):
a bearer is built. It rides where the grant of T-226 rides, inside the end-to-end channel, bound to the channel's
handshake hash; a token of at most 30 s, signed by a key of the user's identity file, with a `jti` of
`HMAC-SHA256(binding, client nonce)` and a replay cache for its life. Lost: a token in `OPEN` (no field, and no
session id there yet); a TLS exporter as the binding (a hop's on the reverse road, none on the cleartext road); an
OIDC token first (it has no binding without a proof of possession). The binding and the verifier are shared code:
asked of podcrates by COORD-145 (PodUtils/podssh#355).

2026-11-25, the main session, after the take of `v0.84.0` (podssh's wiring of the shared parts):

1. The client: `--bearer SIGNER` beside `--grant` on the same commands (`operator`, `proxy node://`, `ssh node://`,
   `pipe`'s `node:` side), refused with `--grant` (64) and with `--no-e2e` (64). SIGNER is a podssh key file, read as
   `client.key` is read and never made (78 when it cannot be read), or `agent`: the first Ed25519 key of the SSH agent
   (`SSH_AUTH_SOCK`; on Windows also OpenSSH's pipe and Pageant, as the login's agent), or the one that
   `agent:SHA256:...` names (78 with no agent or no such key). Each is checked before anything connects. The bearer
   is minted inside `operator_bound`'s `mint`, with `iat` now, 32 random bytes of the OS as its nonce, and the
   client's own e2e key as its holder; only the run's first channel carries one, as a grant. An agent that fails to
   sign at connect time is said in one line and the channel carries no bearer, so the node's door decides.
   Lost: a bearer minted before the connect (it has no binding until the handshake); a separate `podssh bearer`
   verb that prints a token (a token outside the channel can be copied, the lesson of the Problem); refusing `agent`
   on Windows (russh's agent client reaches the pipe and Pageant there already, so the refusal would remove a road
   that works).
2. The node: the door of `grants::door` sends a blob with `is_bearer` to one `Bearers` of the process, with the
   binding of `pod_e2e::ends::binding()`, the peer's key as the holder, and as signers the issuers of that same door
   (the node's own key, a key of `--allow`, a member of the net, each for what it may reach itself; the exit's
   issuers for an exit's target). A certificate keeps its path unchanged. Lost: a separate list of bearer signers
   (a second trust list that could drift from the grants'); a record of `jti`s on disk (a bearer lives 30 s and is
   bound to one channel, so a restart lets no copy in).
3. The agent's signature: russh's `AgentClient::sign_request_signature` (SSH_AGENTC_SIGN_REQUEST, flags 0 for
   Ed25519) through podssh-ssh's `connect_agent`, with a limit of 20 s, in `podssh_ssh::agent_ed25519`. Lost: a
   second agent client written by hand (russh's is the login's, tested against OpenSSH's agent).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_bearer   # a bearer let in, a copy on another session, a signer not taken
cargo test -p podssh-cli --lib bearer          # the flag's refusals, the agent's key, the node's choice and check
cargo test -p podssh-ssh --lib agent_ed25519   # the agent's signature blob and key
```

## Correction

2026-11-23, from the research of step 1 (`docs/design.md`, section 5, "A bearer in `OPEN`"):

- "No entry covers authentication by a token" holds for a bearer, but a token that a node checks
  exists: the grant of T-226, an OpenSSH user certificate that rides inside the end-to-end channel
  and is bound to the key that the channel proved (pod-relay `src/grant/mod.rs:8-13`, PodUtils/podcrates
  at v0.82.0). A bearer is the grant's case with no key at the holder.
- Step 2 said the token rides "inside OPEN" with `HMAC(exporter, session id)`. `OPEN` has no field for
  it (feature names only, pod-session `src/record.rs:40-52`, `:293-307`), and a new session has no id
  at `OPEN`: the far end draws it after (`src/handshake.rs:376-408`). On the reverse road the TLS
  exporter is a hop's, not the far end's (`crates/podssh-relay/src/serve/reverse/node.rs:1-5`). Step 2
  is changed above.

Research step, 2026-11-23 (the entry's earlier `## Done`): wrote the table of roads in `docs/design.md`, section 5 ("A bearer in
`OPEN`: where a binding exists"): what rustls and noq give, which roads have a TLS exporter at the far
end (the forward road to the role's layer over TLS 1.3, HTTP/2 and QUIC with a per-session value;
the node's own TLS behind a passthrough tunnel), which have none (the reverse road, the cleartext road,
a stdio `serve`), and that the end-to-end channel is the binding every road with a node has. Found: `OPEN`
cannot carry a token; a new session has no id at `OPEN`; the TLS 1.2 exporter is not unique without the
extended master secret, so a binding takes TLS 1.3 only; a token that an identity provider signed has
no binding without a proof of possession. No road lacks both an exporter and a nonce, so step 6's
question for `TODO/PROGRESS.md` is not raised; whether a bearer is worth a change in `pod-e2e` (the
handshake hash or exporter given to the grant's callback) is for the main session and the operator.
Nothing was built or run; the cited lines were read in the worktree, in pod-session, pod-e2e, pod-relay
and pod-ws at v0.82.0, and in rustls 0.23.46 and noq 1.4.0. Not read: iroh 1.4.1's `Connection` (its
source is not on the machine). The entry stays partial for step 2 onward.

2026-11-25: step 2's Decision is above; its shared parts are asked of podcrates by COORD-145 (PodUtils/podssh#355):
the handshake hash of `pod-e2e` given to the grant's check, and a bearer form of the grant with its verifier. The
entry is blocked on that answer; podssh's part (serve's acceptance, the client's source of the token, the test
`serve_bearer`) follows the tag that carries it.

2026-11-25, the take of PodUtils/podcrates `v0.84.0` (T-684): the entry was blocked on "PodUtils/podcrates: the answer
to COORD-145 (PodUtils/podssh#355), a binding of the end-to-end channel given to the grant's check, and a bearer grant
with its verifier". `v0.84.0` carries both (its release notes, "pod-e2e" and "pod-relay", PodUtils/podcrates@T-1367 and
PodUtils/podcrates@T-1368): `pod_e2e::Binding` (SHA-256 of `pod-e2e grant binding`, a zero byte and the Noise handshake hash after the
node's message), `ends::binding()` inside `Node::redeem`, and `ends::operator_bound` for the client; `pod-relay`'s
feature `grant` gives `grant::bearer` (221 bytes, `mint` for a key file, `Unsigned` for an agent, `is_bearer`) and
`Bearers::verify` (`LIFE` 30 s, `SKEW` 10 s, `SEEN` 16384, one `Refused` variant for each check, a bearer with no
binding refused); the wire of the relay is version 2. podssh takes the tag in the take; this entry wires it
(`operator_bound` at the client, `Bearers::verify` in serve's `Redeem` with `is_bearer`), and is open.

2026-11-25, the draft: the Prove named `cargo test -p podssh-ssh --test serve_bearer`, but the door and the client's
channel are podssh-cli's (`crates/podssh-cli/src/grants.rs`, `crates/podssh-cli/src/channel.rs`), and "serve's
`Redeem`" is the door of each `podssh node` road (`grants::door`), not `podssh serve`, which runs no end-to-end
channel. The Prove above moves to `-p podssh-cli --test serve_bearer`, with the unit tests of `-p podssh-cli --lib
bearer` and `-p podssh-ssh --lib agent_ed25519`; expiry is pinned by pod-relay's own tests of `Bearers::verify`
(`PodUtils/podcrates:crates/pod-relay/src/grant/bearer_tests.rs` at `v0.84.0`), so the test here pins podssh's
wiring: a bearer let in, a copy on another channel, a signer not taken.

## Done

Drafted 2026-11-25 (DRAFT T-834; nothing built or run, each result UNVERIFIED):

- `crates/podssh-cli/src/bearer.rs` (new): the client's `--bearer` (`ask`, `check`, `read`, `from_agent`, `choose`),
  the proof for `ends::operator_bound` (`proof`, `proof_of`, `make`), and the node's check (`is_bearer`, `redeem`,
  `redeem_in`, `signs`) over one `Bearers` of the process. Its tests, `crates/podssh-cli/src/bearer_tests.rs`:
  `each_refusal_of_bearer_has_its_code` (table), `a_key_file_is_a_signer`,
  `the_agent_s_key_is_its_first_or_the_one_named`, `a_signer_reaches_what_it_may_reach_itself` (table),
  `the_node_takes_a_bearer_once_and_names_each_refusal`, `the_door_tells_a_bearer_from_a_certificate`,
  `the_proof_is_the_grant_or_a_bearer_of_the_channel`: UNVERIFIED.
- `crates/podssh-ssh/src/agent_ed25519.rs` (new): the agent's Ed25519 keys and its signature of plain bytes, 20 s
  each; tests `an_ed25519_signature_blob_gives_its_64_bytes`, `a_signature_of_another_kind_is_refused`,
  `an_ed25519_key_is_its_32_bytes`: UNVERIFIED.
- `crates/podssh-cli/src/channel.rs`: `around_told` runs `ends::operator_bound` with `bearer::proof`.
- `crates/podssh-cli/src/grants.rs`: the door sends a bearer to `bearer::redeem`; its start line names bearers.
- The flag: `crates/podssh-cli/src/flags/grant.rs` (four rows), `flags.rs`, `flags/operator.rs`, `flags/relay.rs`,
  `flags/pipe.rs`; parsed in `operator.rs`, `proxy_node.rs`, `ssh/args.rs`; checked in `operator.rs`, `ssh/mod.rs`,
  `ssh/resolve.rs` (a destination with no podssh end) and `pipe/remote.rs`.
- The manual: `crates/podssh-cli/src/man/notes_grant.rs` (node, operator, proxy, ssh, pipe); `docs/cli.md`, "A
  bearer in a grant's place"; `docs/STATUS.md`, a row marked UNVERIFIED. `llms-full.txt` waits for a build
  (`podssh man --llms full`).
- `crates/podssh-cli/tests/serve_bearer.rs` (new): `a_bearer_from_a_key_file_lets_the_operator_in`,
  `the_same_bearer_on_a_second_session_is_refused`, `a_signer_that_the_node_does_not_take_is_refused`: UNVERIFIED.
  Plants: `signs` that takes each key (the third fails), no binding in `redeem` (the first fails): UNVERIFIED.
- Not done here: `agent` against a real `ssh-agent`, and a run through the live relay.

Merged by the main session on 2026-11-25 (the draft's diff applied on `main` after `f0f7e2c`, podcrates `v0.85.0`),
built and tested on Linux (Rust 1.99.0): `cargo test -p podssh-cli --test serve_bearer`: 3 passed (after one repair:
the test's helper `session` wanted `G: 'static`, as `tokio::spawn` takes the channel); `-p podssh-cli --lib`: 1317
passed, `bearer` among them (two repairs: the table expected "--no-e2e turns it off" where the line says "which
--no-e2e turns off"; the manual's operator note named `--allow` alone, which `each_name_in_a_note_exists` takes as
the operator's own flag: it now says `podssh node --allow`); `-p podssh-ssh --lib agent_ed25519`: 3 passed;
`--test node_routes`, `operator`, `pipe_remote`, `node_carrier`, `channel_cli`, `predict_e2e`, `flag_table`,
`man_flag_parity`, `man_json`, `man_page`: each passed; `--lib man::` 72 passed with `llms.txt` and `llms-full.txt`
written again; clippy (`-D warnings`) of podssh-ssh and podssh-cli, all targets, clean; rustfmt clean;
`cargo check --tests --target x86_64-pc-windows-gnu -p podssh-ssh -p podssh-cli` clean. Waits: `agent` against a
real `ssh-agent` (no test drives one), and the two planted runs (T-251).

# T-836: A gateway role: a user name chooses the upstream, and the client's own key proves the second hop

**Source:** the donor study of 2026-11-18, report 10 (tg123/sshpiper at its pinned commit); the tracker issue is PodUtils/podssh#317
**Category:** research
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

One host in front of many private hosts (a bastion that holds no local account for each user) needs
to pick the target from the first user name and to log in upstream with no password stored. sshpiper does
it by joining two SSH handshakes at the packet layer. podssh has `-J` for a client, and the relay role for
a pair, and no gateway that routes a stock `ssh` client by its user name.

## Premise

- Read: `podssh serve` ignores the login name: "the login name selects nothing: the key alone decides"
  (`crates/podssh-ssh/src/server/handler/auth.rs:149-158`). It refuses a key before a signature
  (`crates/podssh-ssh/src/server/handler/auth.rs:122-146`), which is the check that sshpiper lacks.
- Read: who may reach which node is the net's policy (T-430), signed by its owner; a gateway's table
  would be a second table.
- Read in the report, not verified here: sshpiper stops the downstream handshake after the service
  request, so the first user name arrives with the first userauth request, and it dials upstream before
  the client has signed (tg123/sshpiper:ssh/server.go:805-846, fork `67a2713`). An empty route becomes
  an upstream `none` (tg123/sshpiper:cmd/sshpiperd/internal/plugin/grpc.go:356-362), and the upstream
  host key check is optional (:445-452). Upstream keyboard-interactive is not relayed (:307-354).
- Read in the report, inferred: a podssh gateway can relay the client's signature over the upstream
  session id, so the private key never leaves the client; a stock client needs an assertion that the
  upstream trusts, signed with `pod-identity`.

## Approach

1. Research only, first: read the pinned `russh` server (`vendor/russh`) for two things: whether the
   offered-key query and the signed attempt are separate (they are, at `auth_publickey_offered` and
   `auth_publickey`), and whether a client can sign a blob that another side supplies. Write the result in
   `docs/design.md`.
2. Decide among three paths: (a) the client's agent signs the upstream's blob (a stock client run with
   `-A`; the signature itself cannot be relayed, see `## Correction`), (b) a gateway assertion signed
   with `pod-identity` and a trust set at the upstream, which is an OpenSSH user certificate (`pod-relay`'s
   `Mint`), (c) a mapped key for a stock upstream. Write the choice, the audit line each leaves upstream, and what a compromised gateway can
   do, in the entry's `## Decision`.
3. A route table keyed by user name pattern, read by the first callback of `serve`, owned by the net's
   policy where one exists (T-430), else a file. A route that is empty refuses; it never maps to `none`.
   Each route pins its upstream host key.
4. Dial upstream only after the signed attempt, never on a key query (a client that offers many keys would
   cause many upstream logins).
5. Anything for `pod-identity` (the assertion, the trust set) is a COORD issue `(to podcrates)`.

## Decision

2026-11-23, from the research of step 1 (`docs/design.md`, section 4, "A gateway in front of private
hosts"). Build (b), the gateway as a short-lived certificate authority, first. Keep (a) as a second mode
for a client that forwards its agent. Do not build (c).

What each path does, from the code read:

| | (a) the client's agent signs | (b) a certificate of the gateway | (c) a mapped key |
| --- | --- | --- | --- |
| What the client needs | `ssh -A` and its key in an agent | a stock `ssh`, its key admitted by the route | the same as (b) |
| What the upstream needs | its own `authorized_keys`, nothing else | `TrustedUserCAKeys` and a principal list on a stock sshd; `cert-authority` in `podssh serve`, which refuses it today (`crates/podssh-ssh/src/server/options.rs:115-116`) | the route's key in its `authorized_keys` |
| When the gateway dials | after the client is let in and asked for agent forwarding (`vendor/russh/src/server/encrypted.rs:1977-1991`, after authentication), so the gateway's own admission decides first | in `auth_publickey`, after the signature (`encrypted.rs:1239`) | as (b) |
| What upstream logs | the user's own key, from the gateway's address | the certificate: the gateway's CA key, the key id and the serial; the gateway sets the key id to the route, the user name and the user key's fingerprint, so one line ties the login to the user | the route's key: the user is in the gateway's log alone |
| A compromised gateway | has no key of any user; signs only while a user's connection is open, and only for the servers that the agent's `ssh-add -h` constraints allow (`crates/podssh-ssh/src/agent_bind.rs:1-7`); holds nothing at rest | holds the CA key: it mints a certificate for any principal that an upstream's list allows, at any time, until the upstream drops the CA. It holds no key of a user. A certificate lasts 30 s, with `source-address`, and a route's own CA key limits the loss to that route | holds one credential for each route at rest: a copy of the file logs in from anywhere until the route's key is replaced |

Why (b) first. It is the only path that a stock `ssh user-a@gateway` can use with no `-A` and no patched
client, which is the Prove of this entry. It works against a stock sshd, as `TrustedUserCAKeys` is
OpenSSH's own feature (not read here). The parts exist: the certificate is `pod-relay`'s `Mint` with
principals, a window and critical options (PodUtils/podcrates v0.82.0, `src/grant/cert.rs:149-210`), and
russh's client logs in with a certificate and a key in the process (`vendor/russh/src/client/mod.rs:675-683`),
the key a fresh one for each login. The gateway proves the first hop itself: the user's signature is
verified before any callback that can dial (`encrypted.rs:1225-1239`), and the route table lists the
keys that may take a route.

Why (a) is second, and kept. It is the strongest against a compromised gateway, and it is what the entry's
title asks for: the client's own key proves the second hop. But the agent channel exists only after
the client is let in (`encrypted.rs:1450`, `:1775`), so the gateway needs its own list of keys per route
anyway, the client must run with `-A`, and a shell request waits for the upstream's login. It adds to
(b); it does not replace it.

Why (c) lost. It needs a long-lived upstream secret for each route at rest, with no limit by principal
and no line that names the user. It is (b) with the worse parts of both.

What this changes in the entry's words. The title and the Premise's last item say that the client's key
proves the second hop; under (b), the gateway's certificate does, on the strength of the client's
signature at the first hop. The private key still never leaves the client.

What step 3 and the Prove need, found by the research:

- A route's key list and its CA key are `pod-identity` things (Shared code first): the certificate's
  minting is `Mint`; the gateway's use of it, the route table and the CA keys are for a COORD issue
  `(to podcrates)` only where a second project needs them. `podssh serve`'s `cert-authority` support
  (the `Redeem`-like check of a certificate against a principal list) is podssh's, and is needed before an
  upstream that is a podssh can be a route.
- The dial in `auth_publickey` holds the client's own connection loop (`encrypted.rs:1239`): it has a
  time limit, one line when it fails, and a refusal of the login (never a success with no upstream).
- A route with no match refuses in `auth_publickey` with `Auth::reject()`; no path maps to `none`.
- russh gives no join of two connections at the packet layer: each channel request of the downstream
  (pty, shell, exec, subsystem, window change, signal, `direct-tcpip`) has to be forwarded to an upstream
  channel. That is the larger part of the work, and is a step of its own.
- The planted gateway of the Prove (one that dials in `auth_publickey_offered`) is a real fault of that
  callback: it runs for keys that proved nothing, and for a signed request that no probe preceded
  (`encrypted.rs:1207-1216`).

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::gateway
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib serve_gateway
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_gateway_openssh
```

The last, against OpenSSH (see `## Correction` of 2026-11-25): OpenSSH's `ssh user-a@gateway` and `ssh user-b@gateway` reach two
OpenSSH servers; a user name with no route is refused (255, one true line); an upstream key that is not
pinned is refused; a client that offers 20 keys and signs none causes no upstream connection. A planted
gateway that dials on the key query fails the last check.

## Correction

2026-11-23, from the research of step 1:

- The Premise's last item, "a podssh gateway can relay the client's signature over the upstream session id,
  so the private key never leaves the client", does not hold as written. A signature covers the session
  identifier of the connection that it was made on (`vendor/russh/src/server/encrypted.rs:1384-1388`,
  `src/client/encrypted.rs:1635-1645`): what the user signed for the gateway is worth nothing upstream.
  The client must sign a second time, over the upstream's blob: through its agent, by a channel that the
  gateway opens after login (`src/server/session.rs:254`), or in a patched client.
- Approach step 2's "(a) ... needs a patched client" is changed above: a stock client with `-A` is
  enough. Step 1's question about the callbacks is answered: they are separate, with the rider that a
  signed request with no probe before it calls `auth_publickey_offered` too (`encrypted.rs:1207-1216`).
- The Prove's "a client that offers 20 keys and signs none causes no upstream connection" is true, but
  russh does not cap the offers: a probe answered `PK_OK` is not a rejection (`encrypted.rs:63-80`, `:249-269`).
  A cap on the offers, if wanted, is the gateway's.

2026-11-25, from the draft of steps 3 and 4:

- The Decision's "the certificate is `pod-relay`'s `Mint`" does not fit a stock upstream: `Mint::sign`
  writes no extension, as `ssh-keygen -O clear` makes a certificate (PodUtils/podcrates v0.83.0,
  pod-relay's `src/grant/cert.rs`, `sign`), and OpenSSH's sshd then refuses a pty and each forward
  to it. The draft signs with podssh's own `cert::certify` (`crates/podssh-ssh/src/cert.rs`, the signer of
  `podssh keygen -s`, T-021), which writes `permit-pty` and `permit-port-forwarding`, takes an RSA or ECDSA
  CA too, and returns russh's own `Certificate`, so the Done's open question of a lossless conversion of
  `Cert::blob()` does not arise. No second copy was written: the ask to podcrates is in Done.
- The Prove's test is `crates/podssh-cli/tests/serve_gateway_openssh.rs`, not `--test gateway_route` of
  `podssh-ssh`: it runs the binary as OpenSSH's ProxyCommand, as each other test of serve against OpenSSH
  does, and starts the upstreams with `crates/podssh-cli/tests/live_harness/sshd.rs`. The route table's
  own test is a unit test of `podssh-ssh`. The Prove becomes `cargo test -p podssh-ssh --lib
  server::gateway`, `cargo test -p podssh-cli --lib serve_gateway` and `cargo test -p podssh-cli --test
  serve_gateway_openssh`.
- Step 3's "owned by the net's policy where one exists (T-430)" is not drafted: the table is a file of
  `--gateway`. A route in the net's signed document is a later step, and its own entry once T-430's
  policy can name an upstream.

## Done

Research step, 2026-11-23: wrote the two answers of step 1 in `docs/design.md`, section 4 ("A gateway in
front of private hosts: what the pinned russh allows"), with the lines of `vendor/russh` that give them,
and the step-2 decision above, with the audit line and the compromised-gateway case of each path. Found
that the offered-key query and the signed attempt are separate callbacks, that the signed request can
also call the offered callback, that a signature cannot cross sessions, and that a stock client's agent
can sign the upstream's blob only after login and only with `-A`. Nothing was built or run; the lines were
read in the worktree and in PodUtils/podcrates v0.82.0. Not read: OpenSSH's own `TrustedUserCAKeys`, `source-address` and
its log line (stated from its documented behaviour, to be checked against a stock sshd in step 2's test),
and whether `pod-relay`'s `Cert::blob()` converts to russh's `ssh_key::Certificate` without a loss (to be
tried at the first build). The entry stays partial for steps 3 to 5.

Steps 3 and 4 and the forwarding, 2026-11-25: drafted by a drafting agent (`draft/d-t836`, `5e387c2`), merged by the
main session the same day, built and run (the results are the paragraph after the list):

- The route table, `crates/podssh-ssh/src/server/gateway/routes.rs`: blocks of `route PATTERN` with
  `upstream`, `host-key` (pinned), `principal`, `ca-key`, one `key` line for each key, and an optional
  `source-address`; the first match decides, a key that the route does not list is refused with no later
  route tried, and an unmatched name is refused. A missing part, a part twice, an unknown word or a bad
  value refuses the file with its line. `gateway/mod.rs` reads it as `authorized_keys` is read
  (`pod_core::files::read_own`, others may read and not write), each CA key closed to others with no
  passphrase and no security key, refuses an empty table, and reads it again on SIGHUP
  (`crates/podssh-cli/src/serve_keys.rs`, `reload`). `podssh serve --gateway FILE`
  (`crates/podssh-cli/src/serve_gateway.rs`, a row in `crates/podssh-cli/src/flags/serve.rs`) refuses
  the table at the start (78) and the flags of serve's own sessions (64); it runs no shell here.
  Table-driven test: `routes_tests.rs`, 26 files; `serve_gateway.rs`'s test, 9 refusals.
- The login, `gateway/handler.rs` and `gateway/upstream.rs`: `auth_publickey_offered` reads the table
  and never dials; `auth_publickey` checks the route and its keys (a security key must be touched), makes
  a fresh Ed25519 key, signs its certificate with the route's CA (the principal alone, 60 s back to 30 s
  ahead, `permit-pty` and `permit-port-forwarding`, the route's `source-address`, key id
  `podssh-gateway route=PATTERN user=NAME key=SHA256:...`), dials as a forward dials (through
  `HTTPS_PROXY`), checks the upstream's host key against the pin, and logs in with
  `authenticate_openssh_cert`, all within 20 s; any failure is one line on serve's stderr, a refused
  login, and an audit line. The upstream's end ends the client's connection (`Conn::end`); the client's
  end disconnects the upstream. `crates/podssh-ssh/src/server/mod.rs` chooses the handler by
  `Settings::gateway` and drives either one with the same stop, reload and deadline (`drive`).
- The forwarding, `gateway/pump.rs`: each session channel opens a twin at the upstream before the
  client's open is answered; pty, shell, exec, subsystem and env requests are sent with a reply wanted and
  answered with the upstream's reply, in order, within 20 s (a lost reply closes the pair); window changes
  and signals are sent on; data, stderr, EOF, exit status, exit signal and close come back; each
  `direct-tcpip` opens at the upstream on a task, counted in the audit log. The client's window opens as
  the upstream takes its bytes. X11, agent forwarding, `-R` and Unix sockets are refused.
- Tests against OpenSSH (`crates/podssh-cli/tests/serve_gateway_openssh.rs`): `user-a@` and `user-b@`
  reach two stock sshd with `TrustedUserCAKeys` and no key of their own, each by its `SSH_CONNECTION`
  port and the certificate's key id in its log; a name with no route and an upstream key that the route
  does not pin are refused (255, one line); 20 keys of the route behind a passphrase that batch mode does
  not ask are each offered and accepted, and no certificate reaches the upstream. A host with no sshd says
  the test did not run.
- The manual's note (`crates/podssh-cli/src/man/notes_serve_gateway.rs`), the flag row, `docs/cli.md`
  (section `podssh serve`) and a row of `docs/STATUS.md` (`unreleased`).
- What the main session checks at the build: the russh client calls inferred from `vendor/russh`
  (`authenticate_openssh_cert`, `channel_open_direct_tcpip`, the split halves' `data_bytes` and
  `extended_data_bytes`, `Handle::exit_signal_request`), the generic `drive` in `server/mod.rs`, the
  `ask!` macro's borrows, ssh-key's `Certificate` getters in `upstream.rs`'s test, and
  `cargo todo remap` of `docs/cli.md`, `crates/podssh-ssh/src/server/mod.rs` and
  `crates/podssh-cli/src/serve.rs`, which entries cite at lines.
- Known limits of the draft: the upstream's channels open their windows as russh's client does (on
  arrival), so a client that reads slowly holds the upstream's connection once a channel's queue is full;
  and a request that waits for the upstream's reply holds the client's connection for 20 s at most. Each
  is bounded, and said here for the measurement.
- For podcrates, a COORD issue `(to podcrates)`, filed by the main session as COORD-146 (PodUtils/podssh#356), with
  T-903 to take its answer: "pod-relay's `Mint` writes
  no extension, so a certificate that it signs cannot open a pty or a forward at a stock sshd; podssh's
  gateway (T-836) signs with its own `cert::certify` for that. If a second project needs a short-lived
  user certificate for a stock sshd, `Mint` could take the extensions, and podssh would take it from
  there." Nothing is asked of `pod-identity`: the route table and its CA keys are podssh's alone today.

The merge, 2026-11-25 (Rust 1.99.1, OpenSSH 9.6p1): the draft built at once, with no change of the inferred
russh and ssh-key calls. `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::gateway`: 3 passed (the table of 26
files among them); `-p podssh-cli --lib serve_gateway`: 1 passed (9 refusals); `--test serve_gateway_openssh`: 3
passed, after two repairs. (1) A name with no route was refused at the key's offer with no line, as the offer is never
signed: `auth_publickey_offered` now says the refusal, once for a connection. (2) The test made its locked keys with
`podssh keygen -N`, which podssh refuses by design; OpenSSH's `ssh-keygen` makes them. The planted gateway that dials
in `auth_publickey_offered` fails the third test ("a key offered and never signed went upstream": 20). Clippy with the
gate's lints, also for `x86_64-pc-windows-gnu`, and rustfmt: clean. The suites found two more: the RSA scan of T-257
(`no_rsa_private_op`) forbade `authenticate_openssh_cert` anywhere, and the gateway signs with a fresh Ed25519 key
alone, so the scan now allows it in `gateway/upstream.rs` only; and four sentences of the manual's note were over 25
words. Then `cargo test -p podssh-ssh --no-fail-fast`: 782 passed and the scan's 2; `-p podssh-cli --no-fail-fast`:
257 suites, 2593 passed, the three of `job_far` (this container's stand-in of `rm`) failed, and `--lib man` 119
passed after the note was cut. The gate at `2fb3bf2` (run 45548590253) failed the `windows` job alone, on
`routes_tests.rs`'s case of a CA that does not read: its expected words held a `/` where Windows joins with `\`. The
words now stop before the separator; `--lib server::gateway`: 3 passed. Step 3's route in the net's policy is
T-902; the certificate by `Mint` is T-903. The entry is done.

# T-837: A live shell shared by name: a read-only name, and one writer at a time

**Source:** the donor study of 2026-11-18, report 13 (tmate-io/tmate at its pinned commit); the tracker issue is PodUtils/podssh#317
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A user who wants a colleague to watch a shell, or to type in it, sends `ssh NAME@host`. tmate does it
with the name as the SSH user and a second, read-only name; neither needs a client install. podssh can
attach a second client (T-158) only as a take-over; it has no viewer that cannot type, and no rule for
which of two writers' bytes reach the pty.

## Premise

- Read: `podssh serve` gives each session channel its own pty and child, and the login name selects
  nothing (`crates/podssh-ssh/src/server/handler/auth.rs:149-158`,
  `crates/podssh-ssh/src/server/handler.rs:345-368`); `--listen` is T-124, still open.
- Read: the attach of T-158 refuses "a second client unless take" (`TODO/resume.md` T-158's Done); there
  is no viewer with a different right.
- Read: per-key rules exist (`crates/podssh-ssh/src/server/rules.rs:115`, `pty_refusal`), so a right per
  attachment has a place.
- Read in the report, not verified here: tmate picks the role by the first channel request, makes the name
  the user, mints the read-only name as `ro-` plus a fresh token
  (tmate-io/tmate-ssh-server:tmate-ssh-daemon.c:94-131), takes only one channel for each connection
  (tmate-io/tmate-ssh-server:tmate-ssh-server.c:104), and has no lease: the windows of two writers
  interleave. Its window size is the owner's floor (tmate-io/tmate:resize.c:86).
- Read: T-159, T-161 and T-303 hold the persistence and the screen of an attach, not concurrent input.

## Approach

1. A table in the serve session registry: `name -> (session, mode)`. The name is minted from 128
   random bits, shown once as `ssh NAME@ENDPOINT` where the endpoint is the relay road or T-124's
   listener. A miss is not told at auth time, and says the same as a wrong key.
2. Read-only is a property of the name, kept at one gate: the channel handler, before bytes reach the
   pty. A viewer may send window-change and nothing else. Do not scatter checks at write sites.
3. One writer lease: one writable viewer's bytes reach the pty at a time; a lease has a generation and
   an idle deadline (150 to 250 ms is the starting point to measure); acquire by an explicit claim. No
   byte-level interleaving.
4. Window size is the minimum over writers and the owner. Where T-161 gives a screen, a viewer gets a
   viewport instead of a crop.
5. Revoke by deleting a name; rotating the read-only name leaves the writable one alone.
6. Ask first the cost to `pod-term`: the lease belongs in the session so that a future screen frame
   shares one authority; if `pod-term` should own it, a COORD issue `(to podcrates)`.

## Decision

Draft, 2026-11-23. What it stands on: the relay road (`serve NAME`, reached as `podssh ssh
node://NAME@NODE`) and `serve --stdio` behind a ProxyCommand (`ssh NAME@HOST`) carry a name as the SSH
user today, so neither T-124 (`--listen`) nor T-159 (kept shells) is needed for the share to be useful;
without T-159 the shell, and its names, end when the owner leaves, as any shell of serve does.

- **Who offers, and when.** `serve --share` offers each login shell on a pty that the kernel gives
  (a `shell` request, not `exec`, not a forced `command=`), and tells its two names once on the
  owner's channel stderr. Lost: a per-session ask by an `env` request (`--accept-env` lets no new name
  in by default, so the owner would need two flags and a client option); a per-key option of
  `authorized_keys` (OpenSSH has none, and a line that serve cannot pass to sshd breaks the file's
  other use); sharing each `exec` on a pty too (a script run with `-t` is not a shell to watch).
- **The name.** `rw-` or `ro-` and 128 bits from aws-lc-rs's generator in hex (35 characters, a valid
  OpenSSH user). The prefix tells a person the right; the table decides it. Lost: base32 (shorter by
  6 characters, but podssh has no encoder, and hex has no letters to misread); tmate's single token
  with a derived read name (a read name must not reveal the write name). With no random bytes the
  shell runs unshared and the owner is told.
- **The credential.** A name that the table holds lets any public key in, under the name's right
  alone, as tmate's names do: the colleague needs no line in `authorized_keys`. Its key's
  fingerprint is still said on serve's stderr. A name that the table lacks falls to the authorized
  keys, so a miss reads as a wrong key, at offer and at signature. Lost: a name that also needs an
  authorized key (the colleague would need the owner's file changed first, which defeats the
  share); `none` or keyboard-interactive authentication for a name (a second method on the server,
  and a login with no fingerprint in the log). A login under a name is a connection of `live.rs`'s
  table with no key, so `--revoke-ends-sessions` never ends it; its name and its shell do.
- **One registry.** The table `name -> (shell, mode)` hangs off `live.rs`'s table of live
  connections (`Live::shares`), holds each shell weakly, and loses a shell's names when its output
  ends. Lost: a second registry in `Control`.
- **The one gate.** The right is applied once, when a name's `shell` request attaches the channel
  (`share_view::attach`): a read-only channel gets `tokio::io::sink()` as its input and never a handle
  of the pty, so no path (typed bytes, the bytes kept before the attach, extended data, a signal,
  whose slot holds no group) reaches it. A name's `exec`, `subsystem` and forward are refused. Lost:
  a check of the mode in the feeder or at the pty's write (the planted defect of the Prove: a second
  path, the early paste, slips past it).
- **The lease.** Every writer, the owner among them, writes through one lease: the bytes of one seat
  reach the pty at a time; another writer's chunk waits (in a pipe of 32 KiB in serve, then in its
  channel's window) until the holder was silent for `LEASE_IDLE`, 200 ms, the middle of the entry's
  150 to 250. Each change of holder is a new generation. The claim is the write itself: a writer's
  first byte claims a free or idle lease. Lost: an explicit claim by a key or a `break` request
  (OpenSSH's client sends neither without an escape that a colleague does not know, and a held byte
  is a claim already); the owner outside the lease (the owner's typing and a writer's would
  interleave, which the entry forbids); dropping the held bytes (a paste would lose its middle).
- **The size.** The least, field by field, of each seat's window: the owner's, each writer's and each
  watcher's. The Prove asks that a watcher's window change reach the pty, so a watcher's window
  counts too; a smaller watcher then sees no wrapped lines. Lost: the owner's size alone (tmate's
  floor), and writers only (Approach item 4; it contradicts the Prove).
- **The output.** The owner's pty output goes to the owner's channel, then a copy to a broadcast of
  64 chunks; a seat that falls behind skips to the present, and no seat ever holds the owner. A seat
  sees the output from its attach on: no screen is replayed before T-161, whose viewport (Approach
  item 4) stays there. When the shell's output ends, each seat gets exit status 0, EOF and close.
- **Revoke and rotate.** `Control::unshare(name)` deletes a name (a seat that it opened stays) and
  `Control::reshare(name)` puts a new name of the same right in its place, the other name left
  alone (Approach item 5). No command line reaches them yet: the owner has no control channel to
  serve inside its session, and inventing one belongs to its own entry (filed in Done).
- **Where the lease lives.** In `podssh serve` (`server/share.rs`), not in `pod-term`: it is about 40
  lines, specific to serve's shared shell, and no sibling serves a shell to several clients. When
  T-161's screen frames come, the frame and the lease want one authority; that entry asks podcrates
  by a COORD issue then (Approach item 6).
- **Not shared yet:** a shell on serve's own tty (`--pty line` or `notify`, T-111, T-776): its input
  and output take other paths; the owner is told that the shell is not shared.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_share
```

A test that does not exist yet: OpenSSH connects with the read-only name and reads the owner's output,
its typed bytes never reach the pty, a window change does; with two writable names, bytes of the second
are held while the first holds the lease, and the output of `cat` shows no interleaved line; a deleted name
refuses a new login and leaves an attached one. A planted handler that checks the mode at the write site
of the pty and not at the gate fails a test that sends input through the second path (a paste).

## Correction

2026-11-23: the cited lines of `handler.rs` held at `c33214c0` (the login name at `:248-254`,
`pty_request` at `:379-405`), and `rules.rs:115` is `pty_refusal`. This entry changes the first fact:
with `--share`, a name of the table selects a shared shell; without it, the login name still selects
nothing. The handler moved: `start_program` and the SFTP start went to `server/program.rs`, so the
lines of `handler.rs` move (remap). T-841, T-842, T-838 and T-856 changed `server/` today without
moving these facts.

## Done

Draft, 2026-11-23: `podssh serve --share` (`crates/podssh-ssh/src/server/share.rs`: the names, the
table in `live.rs`'s `Live`, the lease, the least size; `share_view.rs`: the one gate, the tee of the
owner's output, each seat's view; `pty_child.rs`: the login shell's input through the lease and its
output through the tee; `handler.rs`: a name at authentication, a name's pty and shell request;
`program.rs`: the start of a program and of SFTP, moved out of `handler.rs` to keep it under 500
lines; `Control::unshare`, `reshare` and `shared`). The flag row, `ServeArgs`, the unit of
`--print-unit`, the manual's note of serve and `docs/cli.md` (section `podssh serve`, "A shell shared
by name").

- Unit tests (`server/share_tests.rs`): the lease as a table of holder, deadline and seat; a name's
  form, `find`, `reshare`, `unshare` and its death with the shell; the least size as seats come and
  go; a second writer held until the first one's silence, on a paused clock. Merged and run here (2026-11-23, Linux,
  Rust 1.100): 4 passed.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_share`: a watcher with an unknown key reads
  the owner's output, and its paste before the attach, its typed keys and its extended data never
  reach the pty, while its window change does (`stty size` gives 10 40); a name's `exec` is refused;
  a deleted name refuses a new login and leaves the seat it opened; two writers under the `rw-` name
  give whole lines under `cat`; the names die with the shell and each seat exits 0; without
  `--share` a name is a wrong key. 4 passed; every suite of podssh-ssh passed; podssh-cli `--lib` 1256 and the serve
  tests against OpenSSH passed; clippy clean after two type aliases (`Named`, `Case`), fmt clean.
- The planted defect (a handler that gives a watcher the pty's writer and checks the mode only in the
  feeder) waits for T-251.
- `llms-full.txt` holds the manual: write it again after the build (`podssh man --llms full >
  llms-full.txt`): done at the merge.

Filed at the merge: T-860 (the owner's command line to delete or rotate a name), T-861 (`--share` on serve's own
tty, `--pty line` and `notify`), T-862 (a measure of `LEASE_IDLE` with two people typing). What stays of this entry:
Approach item 4, the viewport, which waits for T-161.

2026-11-25, item 4 closed in the main session. T-161 is done and keeps no model of the screen on the far end (60 KiB
a screen, 2.5 MB of scrollback for each shell; `docs/design.md`, section 5), and a viewport of a bigger pty in a
smaller window needs that model to choose its rows. The rule that holds instead is the Decision's: the pty's size is
the least of each seat's window, so no seat's window is smaller than the pty and nothing is cropped. What item 4 was
for, a seat that sees the screen, T-901 gave on 2026-11-25: a seat that joins gets the modes and its rows' last lines
from a ring of 64 KiB of the owner's output (`crates/podssh-ssh/src/server/share.rs`, `subscribe_with_screen`;
`CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_share`: 7 passed, the new case among them). The entry is
done; its planted defect waits for the release checks (T-251).

# T-841: `podssh serve` offers one stated set of algorithms, and a table test refuses the rest

**Source:** the donor study of 2026-11-18, report 19 (janmojzis/tinyssh at its pinned commit); the tracker issue is PodUtils/podssh#317.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh serve` takes the key exchange, host key, cipher and MAC lists from the default of russh. A russh update can add or remove an algorithm of the server with no line in podssh's record, and no test says which names the server accepts. tinyssh fixes its three tables and tests each named limit and each refusal against one source (janmojzis/tinyssh:tests-plan.md:88).

## Premise

- Read: the server's `config` sets `methods`, `keys`, `window_size`, the timeouts and nothing of the algorithm lists, then `..russh::server::Config::default()` (`crates/podssh-ssh/src/server/mod.rs:126-149`).
- Read: the limits that the server states are named constants (`crates/podssh-ssh/src/server/mod.rs:116`, `DIAL_LIMIT`, `MAX_FORWARDS`, `KEEPALIVE`).
- Read: the client has its own algorithm list and a table of the names it knows (`crates/podssh-ssh/src/algorithms/`).
- T-631 is the listener's deadline and cap; this entry is about the content of the handshake, not about its time.

## Approach

1. Name the server's set in one place: `preferred` of `russh::server::Config` set from a constant that lists the key exchanges, host key types, ciphers and MACs that podssh serves. Start from russh's default list minus none; the entry does not choose a new set, it states the present one.
2. A test that reads every name that the client's table knows, connects with each alone, and asserts: the names of the set are accepted, every other is refused with the one wire reply. A set, not a ranking: to require a name, remove the others.
3. A table of what each refusal sends (`CHANNEL_FAILURE`, `REQUEST_FAILURE`, `USERAUTH_FAILURE`, `UNIMPLEMENTED`, `DISCONNECT`) with the request that causes it, tested against OpenSSH's client.
4. Same commit: `podssh serve` in `docs/cli.md` names the set.

## Decision

Recommendation: a constant and a test, no new crate. The donor's split of one core per connection (janmojzis/tinyssh:main_tinysshd.c) fits a process of one connection; podssh serves many connections in one process on russh's handler. Lost: a `podssh-sshd-core` crate (a second copy of the handler's state, with no second user); a counting allocator for zero allocations after login (russh allocates, and the test would pin russh).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_algorithms
```

The test does not exist yet. Planted: add one name to the constant that the table does not list, and the test fails.

## Done

Not done. Draft, 2026-11-23, on the branch `draft-t841-842` (no build, no test run):

- The set: `crates/podssh-ssh/src/server/algorithms.rs` names the key exchanges (with the four extensions that ride
  in their list), the host key algorithms, the ciphers, the MACs and the compressions, as consts, and `SERVED`, the
  `Preferred` of russh that `server::config` now sets (`preferred: algorithms::SERVED`). It is russh 0.65.2's
  default, stated (Approach item 1: no new set chosen).
- The test of the Prove, `crates/podssh-ssh/tests/serve_algorithms.rs`: `the_constant_is_the_table` holds each
  const and the config's `preferred` against the test's own table of names; and
  `each_name_of_the_set_is_let_in_and_each_other_is_refused` offers each name of `algorithms::spoken` (the client's
  table of T-505) of the key exchanges, host key algorithms, ciphers and MACs alone, against a server whose host key
  is of the name's type (Ed25519, ECDSA P-256, P-384, P-521, RSA 2048), and asserts a login for a name of the table,
  and the server's `No common <kind> algorithm` for each other. Merged and run here (2026-11-23, Linux, Rust 1.100): 2
  passed; `--lib server::` 63 passed.
- Item 3: the table of the replies is `REPLIES` in `crates/podssh-cli/tests/serve_algorithms_openssh.rs` and the
  table "The reply of each refusal" of `docs/cli.md`. Against OpenSSH's client: `USERAUTH_FAILURE` (an unlisted
  key, `Permission denied (publickey)`), `CHANNEL_FAILURE` (`-s` a subsystem other than sftp), `REQUEST_FAILURE`
  (`-R`, `remote port forwarding failed for listen port`); `CHANNEL_OPEN_FAILURE` and `DISCONNECT` are pinned by
  `serve_forward_openssh.rs` and `serve_lifecycle_openssh.rs`. The same file offers each name of `ssh -Q kex`,
  `cipher` and `mac` alone: a name of the set logs in, each other ends with `no matching ... found`, and OpenSSH's
  `Their offer:` is the set; a host certificate is refused with the host key alone as the offer. Run against OpenSSH
  9.6p1: 3 passed (not skipped).
- Found: russh's server never sends `UNIMPLEMENTED` (a message that it does not know is passed over, where RFC 4253
  section 11.4 asks for the reply); the table says so. A new entry for it (a patch of russh) is the main session's
  to file. Found too: with an RSA `--host-key`, russh's server signs the exchange through the `rsa` crate, the
  private operation that T-257 keeps out of podssh's own code; the set keeps RSA as it was, for the main session
  to weigh in an entry.
- Item 4: `docs/cli.md` ("The algorithms (T-841)") names the set; the manual's note of `serve` names it too, and
  `man::notes_serve`'s test holds the note against the constant. A row of `docs/STATUS.md`.
- The plant `t841-name-beside-the-table` (`aes128-gcm@openssh.com` added to the constant alone): waits for the
  release check (T-251), as each plant does until podssh is stable (Q88).

# T-842: `podssh serve`: a key that a reload removes ends its open sessions when asked

**Source:** the donor study of 2026-11-18, report 21 (openziti/zrok at its pinned commit); the tracker issue is PodUtils/podssh#317.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

An operator who removes a key from the authorized keys and sends SIGHUP stops new logins by that key. Each session that the key already opened goes on, with its shell, its forwards and its files. To end them the operator restarts the node, which ends every session. zrok's revoke deletes the access and closes its live channels (openziti/zrok:controller/unaccess.go), so removing a person does not leave the stream running.

## Premise

- Read: a reload replaces the set of keys whole, a new login uses the new set, and open sessions continue (`crates/podssh-ssh/src/server/stop.rs:11`, `crates/podssh-ssh/src/server/stop.rs:47-49`); this is T-117's invariant "never drops a session".
- Read: the server knows each connection's fingerprint at login (T-114 logs a refusal with it).
- Not verified: whether the handler keeps a handle to each live connection that a reload can reach; reading `crates/podssh-ssh/src/server/handler.rs` settles it.
- T-159 (sessions that outlive the client) will make this more needed: a kept shell is not bound to a socket that ends.

## Approach

1. Keep a table of the live connections of a server: the fingerprint, the connection's handle and the session number.
2. On SIGHUP, with `--revoke-ends-sessions` (off by default, so T-117's invariant stands without it), compare the table with the new set; for each connection whose key is gone, send a disconnect with one line that names the cause ("key removed"), SIGHUP to its children's process groups, as T-117's stop does.
3. A file that does not parse keeps the old set, and ends nothing (T-117).
4. A session that came by `expiry-time` of T-114 is ended at its time by the same path.
5. Same commit: the flag, the manual, `docs/cli.md`, the audit line of T-116 if it exists.
6. Not here: a `Share` record with a token, an access mode and `serve revoke share TOKEN`. That waits for T-159.

## Decision

Draft, 2026-11-23. A key is out when the new set does not admit it now from the connection's address: a key that
no line lists, and also one whose line now refuses it (a `from=` that no longer matches, an `expiry-time=` past).
Lost: only an unlisted key (an operator who adds `expiry-time=` to cut a key would see its session go on). The
client is told `podssh serve: the key SHA256:... is no longer authorized`, and the operator's line gives the
reason with the file and line; lost: the line's reason in the disconnect, which would show the operator's file
paths to the client. The flag governs the end at `expiry-time=` too (item 4), so that without it nothing of
T-842 ends a session; lost: always ending at the expiry, which would break T-117's invariant with no word from
the operator. The table lives in the `Control` that each connection of a server shares (weak, so it holds no
connection), not in the `Keys`; lost: a table in `Keys`, which a caller can share across servers that stop apart.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_lifecycle
```

A test that does not exist yet, in that file: log in with two keys, remove one, reload; the removed key's session ends with the line and its child is gone, the other lives; without the flag, neither ends.

## Done

Not done. Draft, 2026-11-23, on the branch `draft-t841-842` (no build, no test run):

- Premise checked: `crates/podssh-ssh/src/server/handler.rs` kept no handle to a live connection that a reload could
  reach (the `Served` of each connection is russh's, and the `Control` held the children's groups of all connections
  in one list); the reload is `crates/podssh-cli/src/serve_keys.rs`'s, on SIGHUP, under `--stdio` only.
- Item 1: `crates/podssh-ssh/src/server/live.rs`: `Live`, the table of a server's connections (weak, so an ended one
  leaves it), each with the key of its login and its fingerprint, the client's address, its own list of children's
  groups (each slot also in the server's, `Groups::adopt`), and a `watch` of its end; `Control::sessions()` counts
  the logged-in ones. `serve_under` joins the table before the first byte, and selects on the connection's end
  beside the stop. The handler puts the key in the table before it checks it, so a reload during a login either
  comes first and refuses it, or finds it; a key that is refused leaves it.
- Item 2: `server::live::reload(keys, control, set, ends)` replaces the set (T-117) and, with `ends`, ends each
  connection whose key the new set does not admit now from its own address (`Unlisted`: "removed from the
  authorized keys"; `Refused`: the line's reasons). The end is `stop::wind_down`, which now takes the groups and the
  reason: the disconnect `podssh serve: the key SHA256:... is no longer authorized` (no file of the operator's goes
  to the client), the hangup of that connection's groups alone, the kill after `GRACE` or at a second stop.
  `serve_keys::reload` takes the `Control` and the flag, says its line, then one line per key ended. Children's
  process groups: as T-117's stop (SIGHUP, SIGCONT, then SIGKILL).
- Item 3: a file that does not read, and a set with no key (`Reloaded::Refused`), end nothing.
- Item 4: with the flag, a key's `expiry-time=` ends its sessions the second after it, by the same path
  (`live::end_at_expiry`, a timer that sleeps at most a day at a time and is aborted when the connection ends).
- Item 5: the flag `--revoke-ends-sessions` (`crates/podssh-cli/src/flags/serve.rs`, `ServeArgs`, `Settings`, the unit
  that `--print-unit` writes), the manual's notes of `serve`, `docs/cli.md` ("A key that a reload takes out"), a row of
  `docs/STATUS.md`. T-116's audit log does not exist yet: no audit line.
- Tests: `crates/podssh-ssh/tests/serve_lifecycle.rs`,
  `a_reload_that_takes_a_key_out_ends_its_session_when_asked_and_the_other_goes_on` (two keys, each with a child;
  without the flag neither ends; a set with no key ends nothing; with it the first key's connection ends cleanly, the
  client is told the key's fingerprint, its child is gone, the other's child and connection live and run a new
  command) and `a_key_that_expires_ends_its_session_at_its_time_when_asked`; `server::live`'s unit tests (the table,
  once, a connection with no login); `crates/podssh-cli/tests/serve_lifecycle_openssh.rs`,
  `with_revoke_a_sighup_that_takes_the_key_out_ends_the_client_with_its_name` (OpenSSH's client, the key file
  rewritten, SIGHUP: the client ends within 5 s with the reason, serve's line names the key, serve exits 0, the child
  is gone). Merged and run here (2026-11-23): `serve_lifecycle` 7 passed, `--lib server::` 63 passed,
  `serve_lifecycle_openssh` 2 passed against OpenSSH 9.6p1; `serve_openssh` 9, `serve_options_openssh` 5 and
  `node_install` 5 passed; podssh-cli's `--lib` 1256 passed; clippy and fmt clean. One repair at the merge: the guard of
  `watch::Receiver::wait_for` was held across an await in `server::live::ended`, which made `serve`'s future not
  `Send`; the value is now cloned out first.
- The plant `t842-revoke-ends-nothing` (the revoke finds no connection to end): waits for the release check (T-251,
  Q88).

# T-854: `podssh serve` answers a message that it does not know with `UNIMPLEMENTED`

**Source:** T-841's merge, 2026-11-23: its table of the replies found no row for `UNIMPLEMENTED`.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

RFC 4253, section 11.4, asks an SSH end to answer a message number that it does not know with
`SSH_MSG_UNIMPLEMENTED` and the packet's sequence number. `podssh serve` passes over such a message in
silence, so a client that probes a feature waits for its own timeout in place of a refusal.

## Premise

- Read in T-841's draft: russh's server sends no `UNIMPLEMENTED`; it passes over an unknown message
  (`vendor/russh/src/server/mod.rs`, the encrypted loop). Not verified at a line; the first step reads it.
- The replies of each other refusal are a table of `docs/cli.md` and of `crates/podssh-cli/tests/serve_algorithms_openssh.rs`
  (T-841).

## Approach

1. Read the pinned russh's server loop and find where an unknown message number is dropped.
2. A patch of `vendor/russh` (the fourteenth, `vendor/patches/russh/`) that sends `UNIMPLEMENTED` with the
   sequence number there, in the server and the client alike if the client drops one too.
3. A row `UNIMPLEMENTED` in T-841's table and its test: a raw message of an unassigned number after the
   key exchange gets the reply with its sequence number.
4. Ask upstream russh for the same change (an issue of russh, through the operator), so that the patch can go.

## Decision

**What "does not know" means.** A number that russh names no message of (the constants of `msg.rs`, the list
`msg::KNOWN`) gets UNIMPLEMENTED, in any state after the key exchange; a named message out of its place (a
CHANNEL_OPEN before the login, a SERVICE_REQUEST after it, CHANNEL_SUCCESS that the server never asked for) is passed
over, as before. RFC 4253, section 11.4, asks for the reply to "unrecognized" messages; a known message out of place
is a protocol error of another kind, and RFC 4252, section 5.1, asks to ignore a USERAUTH_REQUEST after the login.
Lost: OpenSSH's rule (each message that the state's dispatch table does not take gets UNIMPLEMENTED, but the
USERAUTH_REQUEST after the login): a wider change of russh's behaviour than the entry asks for, and a reply to a
CHANNEL_SUCCESS or a REQUEST_SUCCESS that russh passes over on purpose would tell a peer something false. Lost too:
the ranges of RFC 4250 as the rule (all of 30 to 49, 60 to 79 known): a number of a method that russh does not speak
is not recognized.

**Where the test is.** russh's own test harness of crafted packets over the `none` key exchange
(`tests::raw_no_crypto`, already in the copy) sends a packet of one byte of any number to russh's server and reads
the reply's bytes; `vendor/russh/src/server/unimplemented.rs` uses it, with a table of numbers before and after the
login, and `vendor/russh/src/client/unimplemented.rs` drives the client's `reply` on a crafted packet. Lost: a test
in `crates/podssh-ssh/tests/serve_algorithms.rs` against `podssh serve` itself: after a real key exchange the client
must encrypt and MAC its packet, and russh's client has no call that sends a raw message (it would need a second
patch for a test alone, or a client of SSH's transport written in the test); and `podssh serve`'s set has no `none`
cipher, nor a way to give it one, by design (T-841). The patch is in russh's loop, which podssh's handler never sees,
so the layer of the test is the layer of the change. In podssh the row of T-841's table names that test, and
`crates/podssh-cli/tests/serve_algorithms_openssh.rs` (`each_row_that_openssh_cannot_cause_is_pinned_elsewhere`)
fails when the file or its test is gone.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_algorithms
cargo test -p podssh-cli --test serve_algorithms_openssh
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib server::unimplemented
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib client::unimplemented
```

## Correction

Read on 2026-11-23 in the pinned russh: the drop is not in `src/server/mod.rs` but in
`vendor/russh/src/server/encrypted.rs`, at two places: `process_packet`'s last arm (`_ => Ok(())`,
`vendor/russh/src/server/encrypted.rs:172` with the patch), which passes over each message that the state before the
login takes no message of, and `server_read_authenticated`'s last arm (`unknown message received`,
`vendor/russh/src/server/encrypted.rs:2260` with the patch), after the login. `vendor/russh/src/server/mod.rs:1422`
passes over IGNORE, UNIMPLEMENTED and DEBUG, as RFC 4253 asks. The client passes over an unknown message after its
login in silence too (`vendor/russh/src/client/encrypted.rs:1186`); before its login it ends the connection
(`Inconsistent`, `vendor/russh/src/client/encrypted.rs:140` and `:483`), which is no silence, and stays. The sequence
number of the packet is the loop's count less one (`pkt.seqn`, incremented after read(), as the server's strict-kex
check reads it); no function below `reply` saw it, so the patch keeps it in `CommonSession`. Item 3's test is at
russh's session layer (the Decision). Approach items 1 and 2 hold.

## Done

Draft, 2026-11-23 (no build, no test run):

- The fourteenth patch of russh, `vendor/patches/russh/0014-unimplemented.patch`, applied to `vendor/russh` (the
  tree before it plus the patch gives the copy: checked with `git apply` on an export of the tree before, then
  `diff -r`, no difference): `msg::is_known` (the list `KNOWN`); `CommonSession::read_seqn`, set in the server's and
  the client's `reply` from the count that read() incremented (wrapping); `session::write_unimplemented`; the
  server's `process_packet` (a new arm before `_`) and `server_read_authenticated` (its last arm), and the client's
  `client_read_authenticated` (its last arm), answer an unknown number. Each constructor of `CommonSession` (three in
  tests) takes `read_seqn: 0`.
- russh's tests: `server::unimplemented` (after the login, 31 numbers of a table: 20 answered with the packet's
  sequence number and 11 named ones passed over, each followed by a probe whose answer comes next; before the
  login, 9 numbers; and the table against `msg::is_known`), and `client::unimplemented` (11 numbers through the
  client's `reply`, and a count that wraps to `u32::MAX`). Merged and run here (2026-11-23, Linux, Rust 1.100): `cargo test
  --manifest-path vendor/russh/Cargo.toml --lib unimplemented` 4 passed, and russh's whole `--lib` 240 passed.
- T-841's table: the row `UNIMPLEMENTED` of `docs/cli.md` ("The reply of each refusal") and of `REPLIES` in
  `crates/podssh-cli/tests/serve_algorithms_openssh.rs`, with the new table `PINNED` and its test
  `each_row_that_openssh_cannot_cause_is_pinned_elsewhere` (each row with no words of OpenSSH names a file and a test
  that are there; it runs on a host with no OpenSSH client too). Result: `--test serve_algorithms_openssh` 4 passed,
  after the merge with T-838's row of `DISCONNECT` in both tables.
- `vendor/README.md` (the list of the shipped tree, now with 0012 and 0013 too, which it lacked; the row of 0014; the
  commands of the crate's own tests) and `AGENTS.md`'s map (fourteen patches, T-854). A row of `docs/STATUS.md`.
- Approach item 4 (an issue of russh upstream) is the operator's, as `vendor/README.md` says of each patch.

# T-855: `podssh serve NAME` reads its keys again on SIGHUP, as `--stdio` does

**Source:** T-842's merge, 2026-11-23: `--revoke-ends-sessions` acts only at a key's expiry under `serve NAME`.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh serve --stdio` reads its authorized keys again on SIGHUP (T-117), and with `--revoke-ends-sessions`
ends the sessions of a key that the new set refuses (T-842). `podssh serve NAME`, which answers the sessions
of a pair's node, has no such reload: an operator who removes a key must stop the node, and the flag acts only
at a key's `expiry-time`.

## Premise

- Read: the reload is `serve_keys::reload`, called from the `--stdio` path; the NAME path starts the node's
  sessions in `crates/podssh-cli/src/serve.rs` with no SIGHUP handler (T-842's notes).

## Approach

1. The NAME path takes the same SIGHUP handler, the same `serve_keys::reload` and the same table of live
   connections (`crates/podssh-ssh/src/server/live.rs`), shared by each session of the node.
2. A file that does not read keeps the old set (T-117's invariant); the line of each ended key as T-842's.
3. Same commit: the manual's note of `serve NAME` and `docs/cli.md`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_node_reload
```

A test that does not exist yet: a node of `serve NAME` behind the stand-in relay, two keys logged in, one
removed and SIGHUP; with the flag its session ends and the other's lives; without it, neither ends.

## Done

Draft, 2026-11-23 (`draft-serve-rest`):

- Premise verified: `serve.rs` hands the NAME path's keys, settings and one `Control` to `node_serve::Served`,
  which every session of the node shares, and installs no SIGHUP; a node catches SIGTERM, Ctrl-C and SIGUSR2
  (`node_upgrade::stop`) only, so SIGHUP's default ended `serve NAME`.
- `serve_keys::Hangups`: a guard that catches SIGHUP in the node's runtime and runs the same `reload` (the same
  `Keys`, the same table of live connections in `Control`, `--revoke-ends-sessions` from the settings) for each
  one, its lines in one write on stderr; aborted when it drops. A SIGHUP that cannot be caught is one line, and
  the keys of the start stay. `node_serve::Served` carries the `Sources`; `node_serve::hangups()` starts the
  guard, nothing for another kind of node; `node::serve` holds it for the node's whole run, each return among
  them.
- The manual's note of `serve NAME` (`man/notes_serve.rs`) and `docs/cli.md` ("A key that a reload takes out").
- Test `crates/podssh-cli/tests/serve_node_reload.rs`: two tests through the stand-in relay, two keys of a file
  each holding a session; with the flag the removed key's session ends within 10 s, the node names the key, and
  the other session lives to its end; without it both live, the removed key's next login is refused (255), and a
  file that is gone keeps the set before while the kept key logs in again. Merged and run here (2026-11-23,
  Linux, Rust 1.100): 2 passed, and `--test serve_node` 3 passed. `llms-full.txt` written again; the manual's checks
  (`--lib` 1256, `--test man_flag_parity` 6, `flag_table` 9, `man_page` 11, `man_json` 4) passed; clippy and fmt clean.

# T-856: `podssh serve` with an RSA host key signs through the `rsa` crate

**Source:** T-841's merge, 2026-11-23: the stated set keeps `rsa-sha2-256` and `rsa-sha2-512` as host key
algorithms, and russh's server signs the exchange with an RSA `--host-key` through the `rsa` crate.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-257 moved each RSA signature of podssh's client off the `rsa` crate, whose private operation is open to a
timing attack (RUSTSEC-2023-0071). The server's side was not in its scope: `podssh serve --host-key` with an
RSA key signs each key exchange through that crate, where a network peer can time it.

## Premise

- Read in T-841's draft: the server signs through russh's own key types; an RSA host key reaches the `rsa`
  crate. Not verified at a line; the first step reads it.
- T-257's way for the client signs RSA through aws-lc-rs (`Done` of T-257 in `TODO/ssh.md`).

## Approach

1. Read where the server signs the exchange hash (`vendor/russh/src/server/`) and which signer an RSA host key
   takes.
2. Either sign through T-257's aws-lc-rs signer (a patch of russh, or a host key type of podssh's own), or
   refuse an RSA `--host-key` with a line that says why (78) and keep Ed25519 and ECDSA. Write the call in a
   `## Decision`, with the one that lost.
3. Same commit: T-841's set and table, `docs/cli.md`, and the manual's note of `--host-key`.

## Decision

Read on 2026-11-23: russh's server signs the exchange hash at one place
(`vendor/russh/src/server/kex.rs:378`, `sign_with_hash_alg`, with the patch), whose RSA arm (`vendor/russh/src/helpers.rs:205`) is
ssh-key's signer over the `rsa` crate; `server::Config::keys` holds `ssh_key::PrivateKey`s and nothing else signs,
so the Premise holds. **Taken: sign through aws-lc-rs, by a patch of russh and a signer of podssh's.** The patch
(`vendor/patches/russh/0015-host-key-signer.patch`, the fifteenth) adds `server::HostKeySigner` and
`Config::host_key_signer`, asked first at that one place: its signature goes, `None` leaves the key to russh, an
error ends the exchange; the default keeps russh's behaviour. About 40 lines of russh and a test: the contained
change that the brief prefers. podssh's signer (`crates/podssh-ssh/src/server/host_sign.rs`) holds T-257's
`RsaSigner` (aws-lc-rs) of the host key, made once in `server::config`, signs `rsa-sha2-512` and `rsa-sha2-256`, and
for an RSA key never answers `None`: a key that aws-lc-rs refused, or SHA-1, ends the exchange, fail safe. Two calls
follow from it:

- `ssh-rsa` leaves T-841's set: aws-lc-rs signs no SHA-1 (as T-257 found for the client), and a set that offers
  `ssh-rsa` with an RSA host key would let a client choose a name whose exchange then fails. OpenSSH's client offers
  no `ssh-rsa` by default since 8.8. The list is also `server-sig-algs` (RFC 8308): a client that reads it no longer
  sees `ssh-rsa` there; russh's server still verifies an `ssh-rsa` signature of a user key, as before (no list of
  russh's server filters a login's algorithm).
- A host key that serve cannot sign with is refused at the start with one line and 78 (`host_key::check`, called by
  `host_key::parse`, so both `--host-key FILE` and the file of the cache): an RSA key outside aws-lc-rs's 2048 to
  8192 bits, with the size and the way out (an Ed25519 key), and a key of another type than Ed25519, ECDSA or RSA
  (a DSA or a security key's, which no name of the set serves). An RSA key of 2048 to 8192 bits that a user kept
  works as before, now through aws-lc-rs. The key that serve makes is Ed25519, unchanged.

Lost: **refuse each RSA `--host-key` (78) and drop `rsa-sha2-*` from the set**: smaller, but it takes away a key that
works and that users keep (an existing `ssh_host_rsa_key` handed to `--host-key`), where the patch is contained.
Lost: **a host key type of podssh's own, with no patch**: russh's `Config::keys` is a list of `ssh_key::PrivateKey`
and its server signs them itself at that one place, so no type outside russh can sign there. Lost: **a signer that
answers `None` for what it cannot sign** (SHA-1, a small key): it would hand those back to the `rsa` crate, the path
this entry closes.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_algorithms
cargo test -p podssh-ssh --test serve_auth
cargo test -p podssh-ssh --test no_rsa_private_op
cargo test -p podssh-ssh --lib server::
cargo test -p podssh-cli --lib man::notes_serve
cargo test --manifest-path vendor/russh/Cargo.toml --target-dir .work/russh-target --lib server::host_key_signer
```

## Done

Draft, 2026-11-23 (no build, no test run):

- russh's fifteenth patch, `vendor/patches/russh/0015-host-key-signer.patch`, applied to `vendor/russh` (the tree
  before 0014 plus 0014 and 0015 gives the copy: `patch -p1` on an export, then `diff -r`, no difference):
  `server::HostKeySigner`, `Config::host_key_signer` (default none, in `Debug` as whether it is set), and the
  signer asked first in `server/kex.rs`. Its test, `server::host_key_signer` (russh's client against russh's server
  over a pipe: its own signature taken, `None` russh's, a refusal and another key's signature refused, the signer
  asked once each): 1 passed (2026-11-23).
- podssh: `crates/podssh-ssh/src/server/host_sign.rs` (`HostSigner`, through `rsa_key::RsaSigner`), set by
  `server::config`; `server::host_key::check`, called by `parse`; `ssh-rsa` out of `algorithms::HOST_KEYS`, with
  the unit test `no_host_key_algorithm_signs_with_sha1`. Tests: `server::host_sign::tests` (an RSA key signs both
  SHA-2 hashes and aws-lc-rs's verifier takes them; SHA-1, a key of 1024 bits and a signer of another key sign
  nothing and leave nothing to russh; Ed25519 and ECDSA are russh's; serve's config carries the signer);
  `tests/serve_algorithms.rs` (the table without `ssh-rsa`, so `ssh-rsa` offered alone is now refused by the
  handshake; `an_rsa_host_key_is_never_signed_by_russh`: 1024 bits ends the exchange, the same config with no
  signer is let in, 2048 bits through aws-lc-rs is let in); `tests/serve_auth.rs`
  (`an_rsa_host_key_that_aws_lc_rs_refuses_is_refused_with_its_reason`). Run here: `--test serve_algorithms` 3,
  `serve_auth` 8, `no_rsa_private_op` 2 passed; podssh-ssh, each suite passed; clippy and fmt clean.
- The manual's note of the host key (two sentences) and of the algorithms (no `ssh-rsa`), with
  `man::notes_serve`'s test now holding the note's host key algorithms equal to the set: podssh-cli's `--lib` 1256
  passed, `llms-full.txt` written again.
  `docs/cli.md` ("The host key", "The algorithms (T-841)"), `SECURITY.md` (the rule of the `rsa` crate covers serve
  now), `deny.toml`'s reason of RUSTSEC-2023-0071, `vendor/README.md` (the row of 0015) and `AGENTS.md`'s map
  (fifteen patches). A row of `docs/STATUS.md`.
- Against OpenSSH's client with an RSA `--host-key` (`ssh -o HostKeyAlgorithms=rsa-sha2-512`): not run; the
  logins of the table run russh's client, which verifies each signature. Planted (the signer taken out of
  `server::config`): `an_rsa_host_key_is_never_signed_by_russh` must fail; waits for the release check (T-251, Q88).

# T-860: `podssh serve --share`: the owner deletes or rotates a name from the session

**Source:** T-837's merge, 2026-11-23: `Control::unshare` and `Control::reshare` exist as a library call alone.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The owner of a shared shell sees its two names once and cannot take one back: a name given to the wrong person
stays good until the shell ends.

## Premise

- Read: T-837 put `Control::unshare` (delete a name; the seats it opened stay) and `Control::reshare` (a new
  name in place of one) in `crates/podssh-ssh/src/server/share.rs`; nothing calls them from a session.

## Approach

1. A way for the owner's session to reach serve: an escape of the owner's own client is not serve's, so serve
   reads a request on the owner's channel (an `env` or a subsystem request of the owner's connection, chosen in a
   `## Decision`), and answers with the new name or one line.
2. Only the connection that owns the shell may do it; a seat of a name may not.
3. Same commit: the manual and `docs/cli.md`.

## Decision

Draft, 2026-11-23. The Premise holds: `Control::unshare` and `Control::reshare` are in
`crates/podssh-ssh/src/server/share.rs`, and only `tests/serve_share.rs` calls them.

- **The way: a subsystem request, `share@podssh`, on a new session channel of the owner's connection**
  (`server/share_ctl.rs`). Its input is one line, `rotate WHICH` or `delete WHICH` (WHICH: `rw`, `ro` or a whole
  name); the answer is the new name (or what was deleted) on stdout with status 0, or one line on stderr with
  status 1. A subsystem reaches serve's handler (russh calls `subsystem_request`), OpenSSH's client sends one
  with `-s` on a master's connection (`ssh -S SOCKET -s HOST share@podssh`), and its channel carries a whole
  answer and a status. The name follows T-158's `shells@podssh` (RFC 4250's `name@domain` of podssh's own).
  Lost:
  - an `env` request on the shell's own channel, as `detach@podssh` is: OpenSSH's client sends `env` only
    before the shell, the reply is SUCCESS or FAILURE with no room for the new name, and the name would then go
    to the shell's stderr, in the middle of the screen;
  - an `env` request on a new channel: the same reply with no data, and a channel that then runs nothing;
  - a channel request or a global request of podssh's own type: russh answers a type it does not know with
    FAILURE and calls no handler (`docs/terminal.md`, "The requests are `env` and `subsystem` requests");
  - an `exec` of a fixed command: it would pass through a key's `command=` and `restrict`, and shadow a real
    program of that name;
  - an escape that serve reads in the owner's typed bytes: it steals bytes from the shell, and the owner's own
    client sees `~` first (the entry's Approach item 1);
  - the verb in the subsystem's name (`rotate-rw@podssh`): it cannot carry a whole name, which two shells on
    one connection need.
- **Who.** The connection that holds the owner's seat of the shell: its channels' seats name the shells it owns
  (`share_ctl::owned`). A login under a name is refused as each of its requests but the attach is
  (`share_view::RUNS_NOTHING`); a second connection of the owner's key holds no seat, so it owns no shell. Each
  refusal before the line is a failure reply, one line on stderr and a close, as a program that did not start.
  Lost: any connection of the owner's key (one key may serve several people; the seat is the proof).
- **WHICH.** `rw` and `ro` mean that right's name of the connection's one shared shell; with two, the whole name
  is asked for. A name that no shell of this connection holds says the same whether another owner's shell holds
  it or none does, so a connection learns nothing of another's names.
- **Bounds.** The line is at most 256 bytes and must come within 10 s; serve's log says that a key rotated or
  deleted a name, never which (a name is a credential).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_share
```

## Done

Draft, 2026-11-23: the subsystem `share@podssh` (`crates/podssh-ssh/src/server/share_ctl.rs`: the line, its parse,
the owner's shells, `rotate` by `Shares::reshare` and `delete` by `Shares::unshare`, the answer and the status);
`Shares::names_of` in `share.rs`; the hook in `handler.rs`'s `subsystem_request`; the manual's note of serve
(`crates/podssh-cli/src/man/notes_serve.rs`) and `docs/cli.md` (section `podssh serve`, "The owner deletes or
rotates a name"). The harness of `tests/serve_share.rs` moved to `tests/share_harness/mod.rs`, with `ask`, to keep
the file short.

- Unit tests (`server/share_ctl.rs`): the line as a table (verbs, `rw`, `ro`, a whole name, too few or too many
  words, a verb in capitals, not UTF-8); a line read to its newline or its end, and one past 256 bytes refused; a
  right resolved among one connection's shells, another owner's name read as no name, two shells asking for the
  whole name, a rotation that leaves the other name, a delete, and an ended shell. Run here (2026-11-24, merged): passed.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_share`: the owner rotates the `rw-` name (the old one
  is a wrong key, the new one lets in, the seat that the old one opened still types, the `ro-` name is left
  alone), deletes the `ro-` name by its whole name (a wrong key from then on, `shared()` is 1, its watcher still
  reads), and a gone name, a gone right and an unknown verb each give one line and status 1; a seat of a name and
  a second connection of the owner's key each get a failure reply and a close, and both names stay. Run here (2026-11-24,
  merged, Linux, Rust 1.100): `--lib server::share` 7 passed, `--test serve_share` 6 passed, every podssh-ssh suite
  passed, podssh-cli `--lib` 1257; clippy clean after two type aliases (`Case`), fmt clean.
- `llms-full.txt` holds the manual: write it again after the build (`podssh man --llms full > llms-full.txt`).

# T-861: `podssh serve --share` for a shell on serve's own tty (`--pty line`, `notify`)

**Source:** T-837's merge, 2026-11-23: a shell with no kernel pty is not shared, and the owner is told why.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Where `/dev/ptmx` is missing, serve runs a shell on a tty of its own (T-111, T-248). `--share` shares only a
shell on a kernel pty, so a host with no pty cannot share a shell.

## Premise

- Read: T-837's `share_view::attach` feeds a seat from the kernel pty's output (`crates/podssh-ssh/src/server/share_view.rs`).

## Approach

1. Feed the seats from the line discipline's output (`pod_term`), with the same gate for a viewer and the same
   lease for writers.
2. Same commit: the manual's note of `--share`.

## Decision

Draft, 2026-11-23. The Premise holds in substance: a seat subscribes to the hub's broadcast
(`share_view::attach`), which only `pty_child.rs`'s tee of the kernel pty's output fed; a shell on serve's own tty
told its owner that it was not shared (`share_view::told`).

- **Where the share sits: around the discipline, not inside it.** `share_view::offer_tty` takes the discipline's
  input pipe (the keys' end that `line.rs` and `notify/mod.rs` give the channel) as the hub's input, and wraps the
  discipline's screen in the same tee as the kernel pty's output. So each writer's bytes, the owner's among them,
  reach the discipline through the one lease; a watcher's channel gets the same sink at the same gate
  (`share_view::attach`, unchanged); and each seat sees what the discipline draws: the echo, the prompt and the
  child's output. Both ttys of serve (the line discipline on pipes and the tty answered by seccomp or ptrace) take
  the one helper. Lost: a seat fed from the child's output alone, before the discipline (a seat would then miss
  the echo of what a writer types, and a watcher would see a different screen from the owner's); a share inside
  `pod_term` (the lease is serve's, T-837's Decision; nothing in the discipline needs to know of seats).
- **The size.** The hub's least size goes to the grant's size channel, which the discipline already reads for a
  window change; it sends only a change. A seat's window change goes to the hub, as on a kernel pty.
- **The owner's EOF.** The discipline's input is now the hub's, held while any writer may type, so the EOF of the
  owner's channel no longer ends the shell's input. On a kernel pty it never did (a pty has no half-close, and
  serve keeps the master). Ctrl-D on an empty line, and `exit`, end it as before. Lost: closing the shared input
  at the owner's EOF (a writer would then lose the shell while the owner merely closed its stdin, as `ssh -tt <
  file` does).
- **One helper for the hub.** `share_view::open_hub` opens the hub with the owner's seat and keeps the owner's line
  of names; `pty_child.rs` and `offer_tty` both call it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_share
```

## Done

Draft, 2026-11-23: `share_view::offer_tty` and `share_view::open_hub`
(`crates/podssh-ssh/src/server/share_view.rs`), called by `line.rs` and `notify/mod.rs` (the discipline's input
through the lease, its screen through the tee) and by `pty_child.rs` (the same hub as before); `line::size_of` is
`pub(super)`; `share_view::told` no longer says that a shell on serve's own tty is not shared. The manual's note of
`--share` (`crates/podssh-cli/src/man/notes_serve.rs`) and `docs/cli.md` (section `podssh serve`, "A shell shared by
name").

- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_share`: the watcher (its paste, keys and extended data
  never reach the tty; its window size counts where the shell has a tty to ask), the two writers (no byte of one
  beside a byte of the other; on a tty with a canonical echo, whole lines), and the names' end with the shell, each
  on each tty that the host gives (`Tty::here()` in `tests/share_harness/mod.rs`: the kernel's pty, `--pty line`,
  and `--pty notify` where its probe passes; each one missing is said). The tests of T-860 run on the kernel's pty,
  else on the line discipline. Run here (2026-11-24, merged): passed.
- `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_line --test serve_pty`: the ttys without `--share`
  are unchanged. Run here (2026-11-24, merged): passed.
- `llms-full.txt` holds the manual: write it again after the build (`podssh man --llms full > llms-full.txt`).

2026-11-24, the gate at `84b2f435` (run 45321305649), job `macos`: `writers_take_turns_and_no_line_interleaves` failed on its
own reading, not on the lease: macOS's shell redrew the typed `exec cat` (`exec ca`, an erase, `t`), so the test found no
`exec cat`, read from the start, and met `ab` in the runner's host name in the prompt. The test now reads from the first
writer's own bytes; `--test serve_share` 6 passed three times here.

# T-862: A measure of `serve --share`'s writer lease with two people typing

**Source:** T-837's merge, 2026-11-23: `LEASE_IDLE` (200 ms) is a guess.
**Category:** measurement
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The lease passes to another writer after 200 ms of the holder's silence. Too short, and two people's keys
interleave within a word; too long, and the second writer waits after each pause.

## Premise

- Read: `LEASE_IDLE` in `crates/podssh-ssh/src/server/share.rs`.

## Approach

1. Two scripted typists with human gaps (100 to 400 ms between keys, words, pauses), through the stand-in or the
   loopback; count interleaved words and the second writer's waits for 100, 200, 400 and 800 ms.
2. Write the result in `docs/terminal.md`, and set the constant from it.

## Decision

`LEASE_IDLE` is 400 ms: of the spans measured, the least that broke no word, and so the least waiting of those (26.2 s
held over 62.6 s of two people typing). Lost: 200 ms, the guess of T-837 (41 of 46 words broken: a span under the
gaps between a person's keys hands the lease over inside a word); 500 ms (no word broken, 3.2 s more held, a margin
of 100 ms past the script's longest gap between keys, but the rule of the entry is the least waiting); 600 and 800 ms
(the second writer held to 5.3 s at the 95th, as the holder's gaps between words stop passing the lease). The hook
of the measure is `server::share_measure` (hidden): a span in place of the constant and the waits kept only while a
measure runs; off, `Lease::take` reads the constant through one atomic load.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib server::share
cargo test -p podssh-ssh --test serve_share
cargo test -p podssh-ssh --test share_lease_measure -- --ignored --nocapture
```

## Done

2026-11-24 (Linux, the kernel's pty, russh's client over pipes in memory, worktree `draft-t862`):

- The measure: `crates/podssh-ssh/tests/share_lease_measure.rs` (`#[ignore]`), two scripted typists under the
  `rw-` name of one shell under `cat` (`stty -echo -icanon`), words of 3 to 8 letters, 100 to 400 ms between keys,
  400 to 1500 ms between words, a pause of 2 to 4 s before one word in eight, seeded; the hook
  `crates/podssh-ssh/src/server/share_measure.rs` sets the span and keeps each wait of a held writer.
- The run (`cargo test -p podssh-ssh --test share_lease_measure -- --ignored --nocapture`, 1 passed in 384 s), 62.6 s
  of typing and 46 words for each span: words broken / waits / time held / 95th wait: 100 ms 41 / 64 / 3.5 s /
  101 ms; 200 ms 41 / 89 / 16.2 s / 470 ms; 400 ms 0 / 34 / 26.2 s / 2193 ms; 500 ms 0 / 34 / 29.4 s / 1890 ms;
  600 ms 0 / 31 / 37.8 s / 5285 ms; 800 ms 0 / 25 / 42.8 s / 5316 ms. The table is in `docs/terminal.md`, "The
  writer lease of a shared shell (T-862)".
- `LEASE_IDLE` is now 400 ms (`## Decision`); `docs/cli.md` says so, and `serve_share`'s bound moved to 350 to 450 ms.
- `cargo test -p podssh-ssh --lib server::share`: 7 passed. `--test serve_share`: 6 passed. `cargo clippy -p
  podssh-ssh --all-targets -- -D warnings -A clippy::collapsible_if`: clean. `cargo fmt --check`: clean.

# T-869: `podssh serve`'s lines at a client's normal end, a host key file of text, `serve NAME`'s warning, and the policy's line

**Source:** T-809's third black-box pass, 2026-11-24 (an agent with the debug binary of `8f5a6ce2`, `podssh man` and README.md alone, no source), finding 9, 10, 11 and 12.
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`serve --stdio --host-key FILE` with a file of plain text says `PEM preamble contains invalid data (NUL byte)`, and the file holds none. Each OpenSSH ProxyCommand's teardown logs `SIGHUP: the authorized keys read again, N in all`, and after a refused pty or forward also `the SSH connection failed: Broken pipe` or `early eof`, at a normal end. `serve NAME`'s start-up warning says "whoever reaches this node's door ... reaches TARGET", and serve has no TARGET. `serve --policy`'s mismatch line doubles the field (`ciphers: ciphers expected X, got Y`) where doctor's is `FIELD: expected A,B, got C`.

## Premise

- Seen by the pass, not yet read in the code: the commands and outputs above. The first step reads the code.

## Approach

1. A host key file that is no key: one true line naming what it is not.
2. Under `--stdio`, a SIGHUP that comes with the end of stdin is the client's end, not a reload; a broken pipe at the client's normal end says nothing (or one line that is true).
3. `serve NAME`'s warning names what it serves.
4. One formatter of a mismatch for serve, doctor and the JSON (T-838's `Verdict::line`).
5. Tests pin each line.

## Decision

- The premise holds, read in the code: (1) `host_key::parse` gave ssh-key's error as it came, and pem-rfc7468's
  `strip_preamble` says `Error::Preamble` ("PEM preamble contains invalid data (NUL byte)") for any text with no
  `-----BEGIN` boundary, NUL or not; (2) `serve_until_stopped` took each SIGHUP as a reload, and OpenSSH's `ssh.c`
  closes its packet's descriptors, then sends its ProxyCommand SIGHUP; `serve_under` mapped each `russh::Error::IO`
  to `the SSH connection failed: E`, so a client that left with no DISCONNECT (OpenSSH's fatal exit after a refused
  `-W`) or before reading serve's last bytes was a failure (exit 1); (3) `channel.rs`'s `OPEN_DOOR` is the line of
  a node with a TARGET, said for `serve NAME` too, which has no TARGET, no `--allow` and no `--carrier`; (4)
  `policy_gate.rs` joined `Verdict::line` (which lists the fields) with its own `words` (each field again, with no
  colon), and doctor had a third form.
- The client's end under `--stdio`: a SIGHUP waits up to 250 ms (`serve_end::GRACE`) for the end of the input, seen
  where russh reads it and asked of descriptor 0 by `poll` (POLLHUP) besides; at the end it reloads nothing and says
  nothing. Lost: ignoring SIGHUP under `--stdio` (T-117 makes it the reload there too, and an operator's reload of a
  live session must stay); reloading and saying nothing (a reload at a logout still reads the files, and with
  `--revoke-ends-sessions` it could end what is ending anyway); a wait for the connection's end alone (russh's last
  write is bounded by 10 s, `FINAL_WRITE`, past which no end is sure; the end of the input comes first).
- An I/O error of a client's close (`UnexpectedEof`, `BrokenPipe`, `ConnectionReset`, `ConnectionAborted`) after a
  login (by a key or a share's name, `Conn::accept`) is the client's end, `Ok`; before a login it is one line, `the
  client closed the connection before it logged in (E)`, still a failure (1), as nobody logged in. Lost: each close
  `Ok` (a client that drops in the key exchange, or a host key that its user refused, is worth the operator's line);
  keeping the failure after a login (the finding: each OpenSSH `-W` refusal said `early eof` at a normal end).
- One form of a mismatch, `Mismatch::line` (doctor's `FIELD: expected A,B (optional C), got D`, `nothing` for an
  empty list), and `Verdict::detail` for serve, which says each field once. The JSON keeps its fields: a client
  reads them as data, and a schema change for a line's words is a change of no use. Lost: serve's `none` for an
  empty list (doctor's `nothing` is the documented form).
- A host key file with no OpenSSH PEM block is named for what it holds (empty, binary, a public key, a PEM block of
  another label, a PuTTY key, other text), then what serve takes. Reading a PKCS#8 or PuTTY host key was not taken:
  serve's manual names one format, and a second is a feature, not this defect.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_lifecycle
cargo test -p podssh-ssh --test serve_auth
cargo test -p podssh-ssh --lib server::tests
cargo test -p podssh-ssh --lib server::policy_gate
cargo test -p podssh-ssh --lib policy::tests
cargo test -p podssh-cli --lib serve_end
cargo test -p podssh-cli --lib node_serve
cargo test -p podssh-cli --lib doctor::policy
cargo test -p podssh-cli --test serve_end_openssh
cargo test -p podssh-cli --test serve_lifecycle_openssh
cargo test -p podssh-cli --test serve_policy_openssh
cargo test -p podssh-cli --test serve_options_openssh
cargo test -p podssh-cli --test serve_node_reload
```

## Done

Draft, 2026-11-24 (worktree `serve-lines`, not built):

- (1) `crates/podssh-ssh/src/server/host_key.rs`: `parse` names what a file with no `-----BEGIN OPENSSH PRIVATE
  KEY-----` line holds, in one line, before ssh-key reads it; a comment before the block still reads. Pinned by
  `serve_auth`'s `a_host_key_file_that_is_no_key_says_what_it_holds` (a table of six).
- (2) `crates/podssh-cli/src/serve_end.rs` (new): the input's end, watched where it is read and asked of descriptor
  0; `serve_keys::serve_until_stopped` takes a SIGHUP at the end of the input as the client's end. Unit tests
  `serve_end::tests` (2). `crates/podssh-ssh/src/server/mod.rs`: `closed` maps a client's close after a
  login to `Ok`, before one to one line; `live::Conn::accept` marks the login (`handler.rs`, by a key and by a
  share's name). Pinned by `server::tests::a_close_by_the_client_after_its_login_is_its_end` and
  `serve_lifecycle`'s `a_client_that_leaves_with_no_disconnect_ends_its_connection` (after a login and before one).
  Against OpenSSH, with no wrapper so that its own SIGHUP reaches serve:
  `crates/podssh-cli/tests/serve_end_openssh.rs` (a command, a pty refused by `no-pty`, `-W` refused by `restrict`
  and by `--no-forwarding`: no `SIGHUP`, `the SSH connection failed`, `Broken pipe` or `early eof` line of serve).
  The operator's reload stays: `serve_lifecycle_openssh` (T-117's SIGHUP on a live session still says
  `read again`, and T-842's revoke) and `serve_node_reload` (T-855, unchanged path).
- (3) `crates/podssh-cli/src/node_serve.rs`: `open_door` gives `serve NAME` its own line (no TARGET, no `--allow`,
  no `--carrier`); `channel.rs` calls it. Pinned by `node_serve::tests`.
- (4) `crates/podssh-ssh/src/policy/verdict.rs`: `Mismatch::line` and `Verdict::detail`; `policy_gate.rs` and
  `doctor/policy.rs` use them. Pinned by `policy::tests::a_mismatch_has_one_form_and_the_detail_names_each_field_once`,
  `policy_gate`'s table (each field once, `FIELD: expected`), `doctor::policy`'s table (unchanged words) and
  `serve_policy_openssh` (`key exchanges: expected ...`, once).
- The manual (`man/notes_serve.rs`, `man/notes_policy.rs`) and `docs/cli.md` say each line. (run at the merge, below): `cargo fmt
  --check`, clippy, `python scripts/check-repo.py`, `cargo todo check`.

Merged and run here (2026-11-24, Linux, Rust 1.100, OpenSSH 9.6p1): podssh-ssh `--test serve_lifecycle` 8, `serve_auth` 9,
`--lib` 470 (`server::tests`, `server::policy_gate`, `policy::tests` among them); podssh-cli `--lib` 1264 (`serve_end`,
`node_serve`, `doctor::policy`); `--test serve_end_openssh` 1 passed three times, `serve_lifecycle_openssh` 2,
`serve_policy_openssh` 3, `serve_options_openssh` 5, `serve_node_reload` 3, `serve_openssh` 9. Two repairs at the merge:
the new test's row of a refused pty expected 0, where OpenSSH ends a session whose forced pty was refused with 255 (as
`serve_options_openssh` pins); and one sentence of the manual was cut to 25 words or fewer. clippy (one redundant borrow
removed) and fmt clean; `llms-full.txt` written again.

# T-902: The gateway's routes in the net's signed policy

**Source:** T-836's step 3 ("owned by the net's policy where one exists (T-430), else a file"), left at its close
(2026-11-25)
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`podssh serve --gateway FILE` reads its routes from a file on the gateway's host. Where the owner keeps a net
(T-430), the routes of a gateway are one more policy that the owner signs in one place; a file per gateway drifts.

## Premise

- Read: the gateway's table is a file read at the start and at SIGHUP
  (`crates/podssh-ssh/src/server/gateway/mod.rs:1`, `crates/podssh-ssh/src/server/gateway/routes.rs:1`).
- Read: the net's policy is a signed document with rules of who reaches which node (T-430, done), read again each TTL
  with `--net-url` (Q105).

## Approach

1. A section of the net's document for a gateway's routes, in the form of the route file's blocks; the node that
   serves `--gateway net:NAME` takes the section of its name, and keeps the last good one when a read fails.
2. The same refusals as the file: a route with no key, an upstream with no pinned key, a CA key that is not the
   gateway's own (the private key stays on the gateway's host; the document names its public half).
3. `docs/cli.md`, `docs/mesh.md`, the manual's note.

## Decision

2026-11-25, the draft's calls, each with what lost:

- **The section is text of the route file's blocks, in a field `gateways` keyed by the gateway's name**: `{"gw":
  {"routes": TEXT}}`, read by the route file's one reader (`routes::plan`, split out of `Routes::parse`), so the
  refusals of the file and of the document are one code, and `net gateway show NAME` gives back a file that `set`
  takes. Lost: a JSON form of each route (a second parser of the same parts, and a second set of words); the routes
  as a list of lines (no gain over one text, and a split that the reader does anyway); a section inside `policy`
  (whose form T-430 checks strictly, and which each node reads).
- **`ca-key` in the document is the CA's public key; the private key is a file of `serve --gateway-ca FILE`**
  (repeatable, read as a route file's `ca-key FILE` is: this user's, mode 0600, no passphrase, no security key). A
  route whose public key is none of them is left out with one line, and the other routes are taken. Lost: the private
  key in the document (a secret signed out to each end); a file on the gateway that maps each route to its CA (a
  second table to keep in step, which the owner's signature does not cover); refusing the whole section for one CA
  (one gateway's missing CA would close each route of the section).
- **`requires` does not name the section**: only the gateway that a section names reads it, and an end that does
  not read it lets in nothing more by skipping it. Lost: a part in `requires`, with which each end of before T-902
  would refuse the whole document and keep an older net for a field that it never uses.
- **What keeps the routes in force, and what replaces them.** A read that fails keeps them, with one line: no
  document, a document whose signature fails (held, or fetched by `--net-url`), a fetch that fails. A newer serial
  that verifies replaces them whatever it holds: a route that the owner removed, or the whole section (`gateway rm`),
  lets nobody in by it at the next look, and a section that this podssh does not read (a later field, a wrong form, a
  block that does not read) lets nobody in by it. Lost: keeping the routes before on any fault of a newer document,
  which would keep a revoked key's route open for as long as a later podssh's word or a typing mistake stands; and
  refusing a section's routes one by one for a fault of its form, which the owner's `set` refuses before it signs.
- **A document past its end, or a copy of `--net-url` past its stale window, closes the gateway** (each login
  refused with that line; the routes stay held for a newer document), as a node's door refuses by its end. Lost:
  serving an ended document's routes, which a node would refuse.
- **`--net-url` on `serve` reuses `net::remote` whole** (`start_as`, the same plan, fetch, record and keeper as
  `podssh node`, its lines headed `podssh serve`). `--stdio` starts once for each client as a ProxyCommand, so a
  start whose copy from the URL is younger than its TTL fetches nothing: Q105's one GET each TTL holds however many
  clients come. Lost: no `--net-url` on serve (a gateway host would need a node beside it to keep its document); a
  fetch at each start (one GET for each client); a fetch by `--stdio` and none at the start of NAME or `--listen`.
- **A long-lived serve (NAME, `--listen`) looks at the document held each 5 s** (one local file of 60 KiB at most and
  its signature), and on SIGHUP, so that a document that the channel, `net take` or `--net-url` brings is in force
  within 5 s. Lost: a hook in `net::store`'s writers (three writers, one of them in another process); the file's time
  alone (a replace within one second of the last is missed).
- **`--gateway net:NAME` is the form**, beside `--gateway FILE`; a file whose name begins with `net:` is given as
  `./net:...`. Lost: a flag of its own (`--gateway-net NAME`), which would need a refusal of the two together.
- **Outside the entry, repaired here** (`AGENTS.md` rule 8): `serve NAME --print-unit` dropped `--gateway` from the
  unit (T-836); it writes `--gateway`, `--gateway-ca` and the `--net-*` flags now.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib server::gateway
cargo test -p podssh-cli --lib net::gateway
cargo test -p podssh-cli --lib serve_gateway
cargo test -p podssh-cli --lib net::remote
cargo test -p podssh-cli --test serve_gateway_openssh
cargo test -p podssh-cli --test node_net_url
cargo test -p podssh-cli --test net
```

A gateway that takes its routes from a signed net document routes `user-a@` as the file did; a document whose
signature fails leaves the last routes in place, with one line.

## Correction

2026-11-25, read in the code at the draft:

- The Premise's "read again each TTL with `--net-url`" holds for `podssh node` alone: `serve` had no `--net-url`,
  and its gateway reads no net. The draft gives `serve` the same four flags over `net::remote` (Decision).
- The Approach's "the node that serves `--gateway net:NAME`": the gateway is any `serve` (`--stdio`, `--listen` or
  NAME), and reads the document that its host holds (`net::store`), whoever brought it.
- The Prove's one test is joined by the unit tests of the section, of the source and of the start's refusals, and
  by the tests whose code moved (`net::remote`'s start, `node_net_url`, the net's commands).

## Done

2026-11-25: drafted by a drafting agent (`draft/d-t902`, `89b7f3c`), merged by the main session the same day, built and
run (the results are the paragraph after the list):

- The reader of the blocks, `crates/podssh-ssh/src/server/gateway/routes.rs`: `plan` reads each route with its parts
  and refusals, its `ca-key` a word; `Routes::parse` finds each CA file from it as before; `Planned::with_ca` and
  `Routes::of` make the routes whose CA was found apart. `crates/podssh-ssh/src/server/gateway/mod.rs`: a table reads
  a `Source` (the file of T-836, or another), `reload` gives the count and a line for each route left out, `closed`
  refuses each login while the source says so (`handler.rs`, both callbacks), and `read_ca` is public for
  `--gateway-ca`. Unit tests: `routes_tests.rs`, the table of T-836 unchanged and one test of `plan`
  (the `ca-key` word kept whole, no CA read, `with_ca` and `Routes::of`).
- The section, `crates/podssh-cli/src/net/gateway.rs`: `section`, `check` (the owner's), `routes_of` (the
  gateway's). Its commands, `crates/podssh-cli/src/net/gateway_cmd.rs`: `podssh net gateway set NAME FILE`, `show
  NAME`, `rm NAME`, signed as each change of the owner (`net/edit.rs`, `net/mod.rs`; the flag rows of `--owner-key`
  and `--days`, the positionals' help). Table-driven tests: `crates/podssh-cli/src/net/gateway_tests.rs`, three
  (thirteen forms of a section, the CA found by its public half, eight files of the owner).
- The gateway, `crates/podssh-cli/src/serve_gateway_net.rs`: `NetRoutes` (the source over `net::store`), its look
  each 5 s, and `open`, which reads the CA keys, starts `net::remote::start_as` (`crates/podssh-cli/src/net/remote.rs`:
  the head of its lines and the fresh copy of `--stdio`; one reader for a process), and refuses an empty or ended
  start (78). `serve_gateway.rs` takes `net:NAME`, and refuses the new flags where they do not belong (64);
  `serve.rs` holds them (`NetFlags`); `flags/serve.rs` has their rows, and `tree.rs` keeps each `--gateway-ca`.
  `serve_keys.rs`'s SIGHUP says each route left out. Tests: `crates/podssh-cli/src/serve_gateway_net_tests.rs` (2: a
  bad signature keeps the routes with one line said once, a newer serial swapped in, a route of a CA not held left
  out, a removed section empties the table, an ended document closes it; no document and a broken one do not read)
  and seven rows more in `serve_gateway.rs`'s table of refusals.
- Against OpenSSH and two stock sshd, `crates/podssh-cli/tests/serve_gateway_openssh.rs`,
  `a_gateway_of_the_net_routes_by_the_owner_s_signed_document`: the owner's `net init` and `net gateway set`, the
  document served over TLS of the test's CA (`crates/podssh-cli/tests/net_doc_kit/mod.rs`), `user-a@` reaches
  upstream a, a second client within the TTL causes no GET, serial 3's bytes under serial 2's signature leave
  `user-a@` at a with one line, and serial 3 itself moves it to b.
- The manual (`man/notes_serve_gateway.rs`'s `GATEWAY_NET`, `man/notes_net.rs`, the flag rows), `docs/cli.md`
  (`podssh net` and `podssh serve`), `docs/mesh.md` (section 3), and a row of `docs/STATUS.md` (`unreleased`).
- At the merge, for the main session: `cargo todo remap docs/cli.md crates/podssh-cli/src/serve.rs
  crates/podssh-cli/src/tree.rs` (entries cite `docs/cli.md` past the two insertions, `serve.rs` in
  `docs/design.md`, and a range of `tree.rs` around the changed line); `llms-full.txt` written again; then `cargo
  todo set T-902 done`. Nothing is asked of podcrates: the net's document, its store and its fetch are podssh's own
  (`crates/podssh-cli/src/net/`), and the gateway's table is podssh-ssh's.

The merge (2026-11-25, Rust 1.99.1, OpenSSH 9.6p1): the draft built at once. `CARGO_BUILD_JOBS=4 cargo test -p
podssh-ssh --lib server::gateway`: 4 passed; `-p podssh-cli --lib -- net::gateway serve_gateway`: 6 passed; `--test
serve_gateway_openssh`: 4 passed, the net's case among them; `--test node_net_url` 1 and `--test net` 12 passed (the
fetch moved into `start_as`). Planted: a gateway that keeps the routes in force when a newer serial reads fails
`serve_gateway_net`'s unit test (the routes stay `[]`); the OpenSSH case runs serve under `--stdio`, a process for
each connection, so it reads each document anew and does not meet that plant. Clippy with the gate's lints (one type
alias for the section's table), also for `x86_64-pc-windows-gnu`, and rustfmt: clean. The suites: `cargo test -p
podssh-ssh --no-fail-fast`, 45 suites, 784 passed; `-p podssh-cli --no-fail-fast`, 257 suites, 2600 passed, the three of
`job_far` (this container's stand-in of `rm`) failed. The entry is done.

# T-903: The gateway's certificate by `pod-relay`'s `Mint`, once it takes extensions

**Source:** T-836's merge (2026-11-25): its certificate is signed by podssh's `cert::certify`, as `Mint` writes no
extension
**Category:** chore
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Two signers of OpenSSH user certificates: `pod-relay`'s `Mint` (the grants of T-226) and podssh's `cert::certify`
(`podssh keygen -s`, and the gateway of T-836). A stock sshd refuses a certificate with no `permit-pty` a pty, so the
gateway cannot use `Mint` today.

## Premise

- Read: the gateway signs with `cert::certify` (`PodUtils/podssh:crates/podssh-ssh/src/server/gateway/upstream.rs`, line 134 at `d434da877`).
- Read: `Mint` signs with principals, a window and critical options, and no extension (PodUtils/podcrates:crates/pod-relay/src/grant/cert.rs
  at `v0.83.0`).

## Approach

1. When podcrates' `Mint` takes extensions (COORD-146, PodUtils/podssh#356), take its tag and sign the gateway's
   certificates with it.

## Decision

- **An Ed25519 CA signs by `Mint::sign_with`; a CA of RSA or ECDSA keeps `cert::certify`** (2026-11-25, the take of
  `v0.84.0`; the Correction says why). Lost: refusing a CA that is not Ed25519 (a route that works today would stop);
  an ask of podcrates for other issuers first (the entry would stay blocked for a case that `cert::certify` already
  serves).
- **The extensions: `[PermitPty, PermitPortForwarding]`**, the two that `cert::certify` wrote after `clear`. Lost:
  `OPENSSH_DEFAULT` (more than a login through the gateway needs).

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_gateway_openssh
```

The gateway's tests pass with `Mint`'s certificate.

## Correction

2026-11-25, the take of PodUtils/podcrates `v0.84.0` (T-684): the entry was blocked on "PodUtils/podcrates: `Mint`
with extensions (COORD-146, PodUtils/podssh#356)". `v0.84.0` carries it: `grant::Extension` (each extension of
OpenSSH, `Other` for a custom one, `OPENSSH_DEFAULT` for the five permits of `ssh-keygen -s`) and
`Mint::sign_with(&issuer, &[Extension])`, which writes them in the order of their names (PodUtils/podcrates@T-1371).

Two facts the Approach did not name. `Mint` signs with an Ed25519 issuer alone (a `pod_identity::Identity`), where a
route's CA is any key that `podssh ssh -i` reads (`crates/podssh-ssh/src/server/gateway/mod.rs:168`); and the
gateway's certificate holds two permits, `permit-pty` and `permit-port-forwarding`, not `OPENSSH_DEFAULT`
(which would add the agent, X11 and `~/.ssh/rc`, each a widening of what a login through the gateway may do).

## Done

2026-11-25, in the take of `v0.84.0` (T-684). `crates/podssh-ssh/src/server/gateway/upstream.rs`: `certificate`
signs with `pod_relay::grant::Mint::sign_with(&Identity::from_seed(CA), &PERMITS)` for an Ed25519 CA (the principal,
the window of `SKEW` before now to `LIFE` after it, the key id, a random serial and nonce, and `source-address` as a
critical option whose data is a string of the list), and reads the bytes back as ssh-key's `Certificate`; a CA of
RSA or ECDSA keeps `cert::certify` with the same fields. podssh-ssh names `pod-relay` (feature `grant`) and
`pod-identity`, both in the tree already. Run here (Rust 1.99.1): `cargo test -p podssh-ssh --lib gateway`, 4 passed
(the certificate's test is a table of an Ed25519, an ECDSA P-256 and an RSA 2048 CA: each field, the two permits
alone, and ssh-key's check of the CA's signature); `cargo test -p podssh-cli --test serve_gateway_openssh`, 4 passed
against OpenSSH 9.6p1's sshd with a CA that `ssh-keygen -t ed25519` made, so each login there ran on `Mint`'s
certificate.

# T-942: A bearer that the node refuses is said to the operator as a grant, and its session as one "by a grant"

**Source:** the black-box pass of 2026-11-25 against a local `podssh relay serve` (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

An operator of `--bearer SIGNER` whose bearer the node refuses reads "the node refused: this grant does not let this
key in: it was used already, its window is not now, or it is not for this key, this node or this route"; it sent no
grant. A session that a bearer let in is logged at the node "came in, ..., by a grant". The node's own line of the
refusal names the bearer ("a bearer refused (signer)").

## Premise

- Read: `pod-e2e` sends `GRANT_REFUSED` for each proof that the node's `Redeem` refuses, a grant or a bearer
  (PodUtils/podcrates:crates/pod-e2e/src/ends.rs, `GRANT_REFUSED` and the node's verdict), and says "by a grant" for
  each proof let in (`person_of`).
- Read: podssh's operator said the crate's words as they came (`crates/podssh-cli/src/channel.rs:246`); the bearer
  is made in `proof_of` (`crates/podssh-cli/src/bearer.rs`), so the run knows that it sent one.

## Approach

1. `bearer.rs` keeps whether this run's channel carried a bearer (`SENT`, set where a bearer is made);
   `refused_line` (`crates/podssh-cli/src/bearer.rs:227`) says the node's refusal of a bearer in a bearer's words
   (taken already, its 30 s passed, its signer may not let this key reach what it asked, not for this key or channel;
   the node's log says which), and a grant's refusal as before.
2. `judged` takes `refused_line` for `GRANT_REFUSED`; the exit stays 77.

## Decision

- The operator names the bearer from its own knowledge, not from new words on the wire: the wire's refusal is the
  crate's, and a node of an earlier podssh sends the same words.
- The node's log "by a grant" is the crate's word: asked of podcrates (a COORD issue): `Redeem` returns the kind of
  proof that it took (a grant or a bearer), and the node's event says "by a bearer" for a bearer; the operator's
  refusal of a bearer gets its own words (`BEARER_REFUSED`) on the wire. The node's line before it already says "came
  with the bearer of SIGNER", so the log names the bearer meanwhile.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib bearer
cargo test -p podssh-cli --test serve_bearer
```

`a_refused_bearer_is_named_a_bearer_at_the_operator`: with a bearer sent, the line starts "the node refused this
run's bearer (--bearer)" and names no grant; with none, a grant's words as before. By hand: `podssh operator lab
--bearer KEYFILE` of a key that the node does not take: exit 77 and the bearer's line.

## Done

Drafted 2026-11-25 by a drafting agent; UNVERIFIED (not built, not run).

- Changed: `crates/podssh-cli/src/bearer.rs` (`SENT`, `refused_line`, `refused_line_of`),
  `crates/podssh-cli/src/bearer_tests.rs` (the test), `crates/podssh-cli/src/channel.rs` (`judged`).
- Not done here: the node's "by a grant" (the crate's, asked above).
- UNVERIFIED: each Prove line.

Merged by the main session on 2026-11-25 (after `707bc0e`) and run: `cargo test -p podssh-cli --lib` 1356 passed,
`--test cover_refusal`, `exit`, `exit_routes`, `net`, `net_invite`, `node_net_url`, `node_routes`, `operator`,
`operator_cut`, `ping`, `ping_nodes`, `proxy`, `proxy_exit`, `proxy_lists`, `relay`, `relay_code`, `relay_code_role`,
`relay_conform`, `relay_offer_read`, `relay_rank`, `relay_serve`, `relay_serve_node`, `relay_spec`, `serve_bearer`,
`flag_table`, `man_flag_parity`, `man_json` and `man_page`: each passed; `-p podssh-relay --lib` (with `serve,plain-ws,
quick,quic`) 275 and `--test identity`, `-p podssh-ws --lib`: passed. Repairs at the merge: `node_routes` expected the
old refusal of a key of routes alone that asks no route, which T-945 now refuses at the door (both name NAME/ROUTE);
`node_net_url`'s new case of a node that holds a net needed a target that answers, as a node dials its target before its
door's lines; three sentences of the manual over 25 words were split. Clippy (`-D warnings`) and rustfmt clean; the
Windows check clean; `llms.txt` and `llms-full.txt` written again.


# T-990: `serve`'s file flags say a missing file each in its own words, and `--audit-log` names a lock file

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

- `serve --stdio --policy MISSING` exited 78 with "No such file or directory (os error 2)", where `--shell`,
  `--motd`, `--gateway` and `--authorized-keys` say "no such file".
- `serve --audit-log /nonexdir/a.log` exited 78 with "opening the lock file /nonexdir/a.log: ... (os error 2)": a
  lock file that the user never named, and not the missing directory.
- `serve --totp-new /nonexdir/t` exited 73 with "(os error 2)".

## Premise

- Read, at `58a21c1`: `--policy` says the system's words of an open (line 15 of `crates/podssh-cli/src/policy.rs`),
  which 58a21c1 freed of the suffix but not made "no such file".
- Read, at `58a21c1`: the log is its own lock, and the lock's failure is shown whole, pod-core's "opening the lock
  file" in it (line 110 of `crates/podssh-ssh/src/server/audit/mod.rs`); an append's failures show `{e}` too.
- Read, at `58a21c1`: `--totp-new`'s failure shows the `io::Error` whole (line 83 of
  `crates/podssh-ssh/src/server/totp/mod.rs`); `--audit-verify` says the system's words (line 48 of
  `crates/podssh-cli/src/serve_audit.rs`).

## Approach

1. `podssh_ws::text::file_said(path, e)`: "no such file", or "the directory D does not exist" where the file's
   directory is missing, else `said(e)`; a table-driven test.
2. `--policy`, `--audit-verify` and `--totp-new` take it; `Audit::open` takes the I/O cause of the lock's failure
   (`Failure::io_cause`) and says it of the log, never of a lock file; an append's failures go through `said`.
3. Tests: `policy::tests` (the missing file's words), `serve_audit::tests`, `serve_totp::tests` (a missing directory,
   no os error), and `server::audit::tests::a_log_in_a_missing_directory_names_the_directory`.

## Decision

One helper in `podssh-ws` beside `said`, as each crate of podssh already takes `said` there; a missing directory is
named, as it is what the user must make. `PODSSH_SETTINGS` with an absolute missing path already says the system's
words with no suffix since 58a21c1, so it is left as it is. The rest of `podssh-ssh`'s `(os error N)` is T-989's.
Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ws --lib text
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- policy serve_audit serve_totp
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::audit
```

By hand: `podssh serve --stdio --policy /x/none` says "--policy /x/none: the directory /x does not exist" (78);
`--audit-log /nonexdir/a.log` names `/nonexdir`, no lock file (78); `--totp-new /nonexdir/t` names it (73).

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-991: A forward that `serve` cannot dial reaches the client with "(os error N)"

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A direct-tcpip open that `serve --listen` could not dial reached OpenSSH's client as "open failed: connect failed:
podssh serve: could not connect to 127.0.0.1:1: Connection refused (os error 111)"; the manual shows the line with no
suffix.

## Premise

- Read, at `58a21c1`: the dial's failure is shown by `to_string` (line 147 of
  `crates/podssh-ssh/src/server/direct.rs`), and the gateway's dial of a route too (line 148 of
  `crates/podssh-ssh/src/server/gateway/upstream.rs`).

## Approach

Both go through `podssh_ws::text::said`; the audit log's reason is the same line.

## Decision

The two dials of serve alone; each other line of `podssh-ssh` is T-989's. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::direct
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_forward_openssh w_to_a_closed_port
```

`w_to_a_closed_port_is_255_with_the_system_s_reason` asks that OpenSSH's line has no "os error" (an OpenSSH client
here, else it says that it did not run).

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-992: `serve --listen localhost:PORT` listens though the manual says no name is resolved, and a bad host is called a bad port

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

- `serve --listen localhost:2222` listened on 127.0.0.1, where the manual says "no name is resolved".
- `serve --listen badaddr` said "PORT is a number from 0 to 65535": a host with no port read as a bad port.

## Premise

- Read, at `58a21c1`: `localhost` is taken as 127.0.0.1 on purpose, with no lookup (line 237 of
  `crates/podssh-cli/src/pipe/address.rs`), and the manual does not say it (line 7 of
  `crates/podssh-cli/src/man/notes_serve_listen.rs`).
- Read, at `58a21c1`: a value with no colon is a port, whatever it holds (line 234 of
  `crates/podssh-cli/src/pipe/address.rs`).

## Approach

1. The manual and `docs/cli.md` name `localhost` as the one name taken, as 127.0.0.1, with no lookup.
2. A value with no colon and no digit is a host with no port: "no port: an address takes one after it, as
   127.0.0.1:2222; PORT is a number from 0 to 65535" (64), for `serve --listen` and `pipe`'s `tcp-listen:` alike.
3. Rows of the table of `serve_listen_tests`.

## Decision

`localhost` stays taken, as `pipe`'s `tcp-listen:` and the bind's error already name it, and no lookup is made: a
refusal (64) would break each script that names it, for no gain. A word with a digit and no colon stays a bad port:
`22x` is a typed port. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- serve_listen pipe::address
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-993: A command or shell that `serve` refuses reaches OpenSSH's client with no reason

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A key with `command="internal-sftp"` that asked for a command, and `serve --no-shell` asked for a command or a shell:
OpenSSH's client said only "exec request failed on channel 0" (or "shell request failed"), and serve's stderr had no
reason for `--no-shell`. The manual says a refusal by a rule goes "with its line on the channel's stderr".

## Premise

- Read, at `58a21c1`: serve sends the line on the channel's stderr, then the failure (line 224 of
  `crates/podssh-ssh/src/server/handler.rs`, and `refuse_for` at line 115). OpenSSH's client ends at once on the
  failure of its session's request (`fatal` in `client_status_confirm` of its `clientloop.c`), before it writes the
  stderr that came first, so the line is lost; russh's client keeps it, so serve's own tests saw it.
- Read, at `58a21c1`: `--no-shell`'s refusal is never said on serve's stderr (line 205 of
  `crates/podssh-ssh/src/server/handler.rs`).

## Approach

1. A refused command, shell or `sftp` of a channel that runs nothing yet is taken: SUCCESS, the line on the channel's
   stderr (CR LF on a pty), `exit-status` 1, EOF and close, as a kept shell that cannot be joined already ends
   (`ended_with`, beside `join_kept`, which takes it too).
2. The same line goes to serve's stderr with the key, for `--no-shell` and a shell that does not run too.
3. Tests: `serve_exec` (a shell that does not run, and `--no-shell`: taken, the line, status 1, in order),
   `serve_options` (`command="internal-sftp"`), `serve_share` (a name's command), and OpenSSH's client in
   `serve_options_openssh::a_refused_command_shows_its_reason_to_openssh` (status 1, the line, no "request failed").

## Decision

Taken and ended with 1, not failed: the one answer that shows the reason to OpenSSH's client, as a program that
cannot run would; podssh's own client and russh's see the same. 1, as a kept shell's refusal already ends. A
`pty-req` is still refused, as OpenSSH's client goes on after it and shows the line. A second request on a channel
that runs is still a failure. Lost: a client that tells a refused request from a program that failed by the reply
alone sees status 1 instead; the line says which.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_exec a_shell_that_does_not_run
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_options a_forced_internal_sftp
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_share
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test serve_options_openssh a_refused_command
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Against OpenSSH's client: `a_refused_command_shows_its_reason_to_openssh` passes. The planted run waits for T-251.


# T-994: A key that no line lists is said nowhere but the audit log

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A client whose key no line lists: serve's stderr said only "the client closed the connection before it logged in
(early eof)", and the audit log alone had `serve.auth.refused`. The manual says that a key refused at login is said on
serve's stderr.

## Premise

- Read, at `58a21c1`: a key that lines refuse is said with each reason, and an unlisted key is not (line 64 of
  `crates/podssh-ssh/src/server/handler/auth.rs`).

## Approach

An unlisted key is said as a refused one is: "key SHA256:... refused: not an authorized key"; a test of
`serve_options` reads it.

## Decision

One line for each key offered, as the client offers each of its keys: russh's bound of tries for a connection (10)
bounds the lines, and the listener's caps bound the connections. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --test serve_options an_unlisted_key
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1043: `serve NAME` with no pair stored makes a host key, then refuses

**Source:** the ninth black-box pass (2026-11-26, a debug build of `b562ec9`), finding 16.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh serve LABEL --authorized-keys F` with no pair stored under LABEL made `serve_host_ed25519_key` in the cache
and said its fingerprint ("made now"), then exited 78 "no pair is stored". A run that could not serve left a key.

## Premise

- Read, at `b562ec9`: serve makes or reads its host key (line 295 of `crates/podssh-cli/src/serve.rs`) before
  `run_node` (line 331 of the same file), whose `prepare` looks for the pair (line 223 of
  `crates/podssh-cli/src/node.rs`). A node with no pair may still take a road unasked: DERP's with a door (Q50,
  `crates/podssh-cli/src/node_derp.rs:78`) or a tunnel's (Q78, `crates/podssh-cli/src/node_sshj.rs:47`).

## Approach

`node_serve::no_road(NAME)`: the node's own refusal (`pairs::stored`) when no usable pair is stored and neither
`node_derp::unasked` nor `node_sshj::last_of_all` would serve the node; serve says it before the host key, with the
node's code (78, or 77 for an expired pair). A check that cannot be made is left to the node. The manual's note of
the host key says it; `tests/serve_node.rs` holds 78, the line, and no key in the cache.

## Decision

- The node's own decisions of its unasked roads, read again, not a copy of their rules: a node with no pair that one
  of them serves still starts. Lost: nothing; a road added later that serves a node with no pair must be named here.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_node
cargo test -p podssh-cli --test man_page
```

## Done

Drafted 2026-11-26 by a drafting agent:

- Changed: `crates/podssh-cli/src/node_serve.rs`, `crates/podssh-cli/src/serve.rs`,
  `crates/podssh-cli/src/man/notes_serve.rs`, `crates/podssh-cli/tests/serve_node.rs`.

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 317 binaries passed after the merge's repairs (one clone for clippy; a FIFO on the server, which OpenSSH's sftp-server does not write into as it seeks before each write, is refused in its own words, 73, and stays a FIFO, where the test had asked a success); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1072: `podssh man serve` says 200 ms for the `--share` writer lease against `LEASE_IDLE`'s 400 ms

**Source:** `docs/HANDOFF.md` / drift check after T-862 (QA pass 10 batch B).
**Category:** docs
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-862 measured the `--share` writer lease with two typists, raised `LEASE_IDLE` in
`crates/podssh-ssh/src/server/share.rs` from 200 ms to 400 ms, and updated `docs/cli.md`, but left
`crates/podssh-cli/src/man/notes_serve.rs` saying `until 200 ms of its silence`.

## Premise

- Read, at `40a83e5`: `crates/podssh-ssh/src/server/share.rs` defines
  `pub const LEASE_IDLE: Duration = Duration::from_millis(400);` (and `pub mod share;` is exported unconditionally
  from `podssh_ssh::server`).
- Read, at `40a83e5`: `crates/podssh-cli/src/man/notes_serve.rs` said `until 200 ms of its silence` and had no test
  pinning that span against `LEASE_IDLE`, unlike `the_note_of_r_names_the_cap` right below it.

## Approach

Change `200 ms` to `400 ms` in `crates/podssh-cli/src/man/notes_serve.rs`, and add
`the_note_of_share_names_the_writer_lease` in `notes_serve.rs`'s `tests` module asserting that the `--share` note
contains `until {ms} ms of its silence` for `podssh_ssh::server::share::LEASE_IDLE.as_millis()`, so the manual and
the constant cannot drift again.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib man::notes_serve::tests
cargo test -p podssh-cli --test man_page
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): `man::notes_serve::tests` 3 passed (including `the_note_of_share_names_the_writer_lease`), `tests/man_page.rs` 11 passed, `man::llms` 3 passed, clippy and rustfmt clean.


# T-1074: `podssh serve`: privilege separation, so a session's shell runs without NoNewPrivs while the network worker keeps it

**Source:** GitHub #370 (the owner, 2026-11-28)
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

`podssh serve` gives up its privileges for the whole process before it serves, so each shell and `exec` of a session
inherits `NoNewPrivs=1`: the kernel ignores the setuid bit and the file capabilities of `sudo`, `su`, `newuidmap`
and `newgidmap`, and the rootless helpers of podvm fail in a session. The unit that `node_install/` writes for serve
relaxes `NoNewPrivileges` because "sudo in a session needs it", which the process then undoes itself.

## Premise

- `crates/podssh-cli/src/serve.rs:247` calls `crate::harden::give_up_at(&[], moment)` with nothing kept, whatever
  the mode of serve.
- `crates/podssh-cli/src/harden.rs:130-147`: the plan's first step is `Step::NoNewPrivs`, then the bounding set and
  the sets are cleared.
- `crates/podssh-cli/src/node_install/system_text.rs:66-72` (`SERVE_RELAXED`) relaxes `NoNewPrivileges`,
  `CapabilityBoundingSet` and `AmbientCapabilities` for serve's unit because a session's `sudo` needs them.
- Related: T-107, T-108, T-118 and T-248 (M5's server, `partial`).

## Approach

1. Keep `NoNewPrivs`, the empty bounding set, seccomp and Landlock on the process that listens, exchanges keys,
   parses before authentication and runs the SFTP server.
2. After authentication, start a shell or an `exec` outside that process: through `systemd --user`'s
   `StartTransientUnit` into a slice of its own where the user's bus is there (probed), else through a helper forked
   before `give_up_at` that holds no socket of the network and takes only `(argv, env, cwd, pty)` over a private
   `socketpair` (`SCM_RIGHTS`).
3. `--no-shell`, `--gateway`, `--sftp-only` and `relay serve` keep `NoNewPrivs` in each process.
4. `serve --json` and the manual name the mode: `privsep_mode` of `systemd-user`, `exec-helper` or
   `confined-no-shell`.

## Decision

- **The helper is forked, not this binary started again.** `podssh_ssh::server::privsep::start` forks before the
  bind and before `give_up_at`: no runtime runs yet, and the process has two threads (`main.rs`: the first, which
  waits on a channel, and the command's). The child never returns: it closes each descriptor but its socket
  (`close_range`, else `/proc/self/fd`, else each number to the limit), puts `/dev/null` on 0 to 2, empties its
  capability sets (the bounding set stays, as a set-user-ID `sudo` takes its capabilities from it), sets
  `PR_SET_PDEATHSIG` and checks its parent, leads a session of its own (`setsid`) and ignores SIGHUP, SIGINT,
  SIGQUIT, SIGTERM, SIGUSR1 and SIGUSR2, so that a hangup or a Ctrl-C of serve's group or terminal, or a reload
  by `pkill -HUP`, ends serve first and never the helper under a serve that goes on; it says `R`, and serves
  requests until its socket ends; it ends by `_exit`, also from its panic hook, before the release's abort.
  Each program that it starts gets each signal's default action and an empty mask back in its `pre_exec`, so a
  serve started under `nohup` or with `&` (SIGHUP, or SIGINT and SIGQUIT, ignored) gives its sessions none of
  that. A thread of serve (`fork.rs`, `watch`) reaps the helper, marks it down, and says one line when it ends
  while serve runs; the thread sets `NoNewPrivs` and empties its own capability sets before the start goes on,
  so no thread of serve keeps a privilege at `give_up_at`. Lost: an exec of `/proc/self/exe`, a clean process, which needs a hidden command in the one table of
  the manual and a binary that may have been replaced (`podssh update`). Rule 3 of `AGENTS.md` holds: the
  helper is no other program and no shim, but serve's own fork, which execs only what a session asks for.
- **One request kind, a socket for each reply.** A request is one `SOCK_SEQPACKET` datagram (`codec.rs`: a
  version, the session, the hold of a scope, then length-prefixed strings; at most 160 KiB, 4096 arguments and
  4096 variables, no NUL, no `=` in a name, no byte after the last string) with its descriptors: a new
  `SOCK_STREAM` socket for the replies, stdin, stdout, stderr (three pipes, or a pty's slave three times), and the
  scope's two ends (T-122). Received with `MSG_CMSG_CLOEXEC` and room for six; a cut message or another count is
  refused (`N`). The replies are 5 bytes each: the pid (`P`), with the child's pidfd beside it, or the errno of
  the start (`E`), then the wait status (`X`). A reply socket for each request keeps the requests of concurrent
  sessions apart with no demultiplexer, and its `X` is the child's end for a child that is not serve's. A `P`
  that serve no longer reads kills the child. serve kills a child by its pidfd (`pidfd_send_signal`), never by a
  pid that the helper may have freed; a kernel before 5.3 has none, and the start says so in a line.
- **Nothing blocks serve's runtime.** The request is sent with `MSG_DONTWAIT`, again each 20 ms while the
  socket is full, and the replies are read by the runtime (`readable` and `recvmsg`), so the starts that wait for
  the helper hold no thread of a `current_thread` runtime. A helper that takes no request, or answers none,
  within 10 s counts as stuck: it is stopped by its pidfd, marked down, and the session starts in serve, said
  (or fails, under `require`). The helper still runs one start at a time: a start that waits for an exec or a
  scope's hold delays the next one, not serve's other connections.
- **Threat model, and the default.** A fault of serve that runs code before or after a login holds the
  account's uid either way. Unlike sshd's monitor, which does the authentication itself, the helper serves any
  request of serve: a fault before a login gets, through it, an exec with no `NoNewPrivs`, so a set-user-ID
  `sudo` of a NOPASSWD rule, or `newuidmap` within the account's subordinate ids. Only the account's own rights
  bound it. So the helper is off by default: `--privsep` takes `no` with no flag (`privsep_mode confined`, the
  behaviour before T-1074), and `auto` or `require` turns it on; `--print-unit` writes the flag only where the
  user gave it. Lost: `auto` by default, which #370 asks for, as it weakens the bound of a fault before a login
  on each host that updates. The helper never changes its uid, holds no capability and no socket of the network,
  and ends with serve.
- **A question for the owner** (for `TODO/PROGRESS.md`): should `podssh serve` fork its helper by default
  (`--privsep auto`), so that `sudo` and `newuidmap` work in each session as #370 asks, at the cost that a fault
  of serve before a login gets an exec with no `NoNewPrivs`? Recommendation: keep it off by default until the
  owner rules; on by default would weaken the bound of a fault before a login. A helper that authenticates (the
  key exchange's session id and the login checked by it, as sshd's monitor) would remove the cost, and is larger
  work.
- **No core of serve's memory.** The helper sets `RLIMIT_CORE` to 0 and ends by `_exit` from its panic hook.
  Lost: `PR_SET_DUMPABLE` 0, which would make `/proc/PID/fd` of the helper unreadable to its own account, so
  neither the account nor the tests could see that it holds no socket of serve; the same account can read serve
  itself, which holds more.
- **No helper across a node's upgrade.** `serve NAME` upgrades by `execve` (T-668), which keeps serve's
  `NoNewPrivs`, so the binary after it can fork no helper; the old helper ends with its socket (close-on-exec)
  or its parent thread. Passing its socket across the `execve` would keep a helper whose parent thread is gone
  (`PR_SET_PDEATHSIG` is the thread's) and whose watcher is not there. So `--privsep require` refuses the upgrade
  before it, with one line, and the node serves on: a restart of serve takes the new binary with a helper. With
  `auto` the upgrade goes on, and its line says that the sessions after it keep `NoNewPrivs` (the new binary's
  start says `privsep_mode confined` too): an update is not held back for `sudo`.
- **Fail safe.** No helper where serve runs as root (its sessions would each hold every capability: the
  T-698 advice stands), or where serve started with `NoNewPrivs` (a unit's `NoNewPrivileges=yes`, a container's
  `no-new-privileges`), or where the fork or the ready word fails within 2 s: the start says `privsep_mode
  confined: no helper (WHY)` and serves as before. `--privsep require` refuses those starts (78). A helper that
  is gone later: each session starts in serve, said, unless `--privsep require`, where the session fails.
- **What stays in serve.** `--pty notify` (T-776): its seccomp filter needs `NoNewPrivs` in the child. The probe
  of the shell (T-222): a run of `-c 'exit 0'`. `--no-shell` and `--gateway` fork no helper
  (`confined-no-shell`). `relay serve` is untouched.
- **`systemd-user` is not made.** `StartTransientUnit` of a service would start a session from the user's
  manager with no helper, but the session's standard files must go by D-Bus (`StandardInputFileDescriptor`, type
  `h`), which `busctl`'s command line cannot pass; it needs a D-Bus client in the process. Its next step: an entry
  that adds one, behind a probe of the user's bus, with `privsep_mode systemd-user`.
- **The unit (`SERVE_RELAXED`).** `NoNewPrivileges`, `CapabilityBoundingSet` and `AmbientCapabilities` stay
  relaxed: systemd sets them on the unit's main process, from which the helper is forked, and a session's `sudo`
  needs them there. serve itself sets `NoNewPrivs` and gives up its capabilities, so the network process keeps
  them in the unit too; the reasons say so.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_privsep
cargo test -p podssh-ssh --test serve_privsep_helper
cargo test -p podssh-ssh --lib server::privsep
cargo test -p podssh-cli --lib serve_privsep
cargo test -p podssh-cli --test man_page
```

## Correction

Verified 2026-12-02 at the cited lines (before this work: `serve.rs:207`, `harden.rs:130-147`,
`system_text.rs:50-54`): the Premise holds. Four parts of GitHub #370 do not match the code:

- serve's own process applies no seccomp filter and no Landlock rule: its drop is `NoNewPrivs` and the capability
  sets (`harden.rs`). Only the child of `--pty notify` installs a filter (T-776). Approach item 1 keeps what is
  there; a filter and Landlock on the network process are new work, not done here.
- `CapBnd: 0` on the network process needs `CAP_SETPCAP`: `harden::plan` drops the bounding set only where the
  start held it (root, or a file capability). An unprivileged serve, the usual one, keeps its bounding set, as before.
- No `--sftp-only` flag exists: SFTP alone is a key's `command="internal-sftp"`, served in serve's process, which
  keeps `NoNewPrivs`. No `serve --json` exists: the mode goes in a line at the start, `podssh serve: privsep_mode
  MODE: ...`, and the manual names each mode.
- `systemd-user` (Approach item 2, first road) is not made: see the Decision. The helper serves each host; on a
  host with systemd, a pty child still moves into a scope of its own by `StartTransientUnit` (T-122), from the
  helper now.

## Done

Drafted 2026-12-02 (not built by the drafter), then fixed after a security review (signals, the helper's own
session and its watcher, a node's upgrade, no wait on serve's runtime, pidfds, the wording of the threat
model, off by default, no core):

- `crates/podssh-ssh/src/server/privsep/`: `codec.rs` (the request and the replies, with their bounds),
  `sys.rs` (socketpair, `SCM_RIGHTS`, `close_range`, pidfds, `capset`, the signals' defaults, `RLIMIT_CORE`),
  `fork.rs` (the probe, the fork, and the thread that reaps the helper), `helper.rs` (the helper's process),
  `client.rs` (serve's side, async, and `Child`, whose end comes on its socket and whose kill goes by pidfd).
- `crates/podssh-ssh/src/server/spawned.rs`: `Spawned`, a child of serve or of the helper, which `child.rs`
  (pipes), `line.rs` (serve's line discipline), `pty_child.rs` (a pty, with the scope's hold passed to the
  helper), `kept_run.rs` and `notify/` take; their starts are async now; `Settings::helper` and
  `Extras::helper`.
- `crates/podssh-cli/src/serve_privsep.rs`: `--privsep no|auto|require` (default `no`), the mode and its line,
  and the refusal of a node's upgrade under `require` (`node_upgrade/mod.rs`); `serve.rs` forks before the bind;
  the flag row, `--print-unit` carries it, the manual's note, `docs/cli.md`, `SECURITY.md`, `SERVE_RELAXED`'s
  reasons. `llms-full.txt` is to be written again from the built binary (`podssh man --llms full`), as the manual
  and `SECURITY.md` changed.
- Tests: `privsep::codec` (a table of broken requests, the bounds, the count of descriptors, the replies);
  `serve_privsep::tests` (each ask and its mode, its line, whether a helper is forked; no flag is `no`);
  `tests/serve_privsep_helper.rs` (the helper's child has `NoNewPrivs` 0 while a child of the test's thread has
  1, ignores no signal though the test ignored SIGHUP at the fork, its output and status come back; the helper
  leads its own session, ignores SIGHUP, SIGINT and SIGTERM, and holds `/dev/null`, sockets and pidfds alone,
  none of its parent's); `tests/serve_privsep.rs` (OpenSSH: an exec under `--privsep require` reads
  `NoNewPrivs: 0` and `SigIgn` 0 while serve, started in the background of a shell, reads `NoNewPrivs` 1; the
  parent is the helper, in its own session and not serve's group, whose descriptors are `/dev/null`, unix
  sockets and pidfds, and which outlives a SIGHUP, a SIGINT and a SIGTERM and still tells the status 5; a pty
  shell reads 0; no flag, `--privsep no` and `--no-shell` keep 1 and say their mode; a serve under `setpriv
  --no-new-privs --privsep auto` serves on, said, and `--privsep require` exits 78).
- Results: not run in the draft (each Prove command above, clippy, rustfmt, the 500-line check, and the build for macOS and
  Windows, where `privsep` has only its codec and `Spec`).

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1083, T-1086, T-1085 and T-1074 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`, and of the slim build (`--no-default-features --features slim-serve`): clean after an explicit deref in the codec and a complex type of its test, named; rustfmt: clean; two files past 500 lines split at the merge (`serve_where.rs` from `serve.rs`, `server/drive.rs` from `server/mod.rs`); `cargo test --locked --no-fail-fast` of the default members: 4,679 passed, the failures the manual's rule of 25 words (sentences of these entries split), `llms-full.txt` (written again), `job_far`'s three of the shell's `rm` stand-in, and T-1098; `podssh-cli --lib` then 1,463 passed. run as an unprivileged user (`podtest`; as root serve forks no helper, and the tests say so): `--test serve_privsep`: 4 passed (an exec and a pty shell read NoNewPrivs 0 while serve reads 1; the confined modes keep 1 and say so; a serve started under NoNewPrivs serves on confined, and `--privsep require` refuses it); `podssh-ssh --test serve_privsep_helper`: 1 passed (the helper's child reads NoNewPrivs 0 and the helper holds nothing of its parent). An outside review's seven findings were repaired before the merge (signals reset, the helper in a session of its own and watched, the upgrade refused under require, a send that cannot freeze serve, pidfds, the wording, no core dump), and privsep is opt-in (`--privsep no` by default) until the operator rules (PROGRESS, Questions).

The owner ruled on 2026-12-09 that `--privsep auto` is the default (`docs/decisions.md`); T-1227 makes it.

# T-1075: `serve NAME`: the flags of `podssh node`, and two roads at once

**Source:** GitHub #371 (the owner, 2026-11-28), requirements 1 and 2
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

`podssh serve NAME` runs the node of the pair NAME with each of `podssh node`'s settings at its default, so the
flags of the roads, of the allowlist and of the net (`--iroh`, `--derp`, `--quick-tunnel`, `--access-host`,
`--relay-host`, `--allow`, `--require-allow`, `--net-url`, `--spares`, `--exit`, `--routes`, `--shares`) cannot be
given to it, and a named Cloudflare Tunnel by `--tunnel-token-file` is not there. A node also holds one road at a
time, so a road that rotates or stalls drops the node until it reconnects.

## Premise

- `crates/podssh-cli/src/serve.rs:390` builds the node as `NodeArgs { name: Some(name.clone()), ..Default::default() }`.

## Approach

1. Take the node's flags into `serve NAME` from the one table of `podssh node`'s flags, so the help, the parser and
   the manual stay one; add `--tunnel-token-file`, the flag of `podssh funnel` (`crates/podssh-cli/src/flags/funnel.rs:10`)
   for its client of a named tunnel with no `cloudflared`, the file refused when its mode lets others read it or it is a link (T-1081).
2. `--modes relay,derp` (and the other roads): each road with its own loop of reconnection, its health in
   `status --json`, and the node reachable on the other road while one rotates.

## Decision

- **One table.** `serve`'s table is its own rows, then `funnel`'s row of `--tunnel-token-file` (one const, so
  the two commands say it as one), then the rows of `podssh node` that `FROM_NODE` names
  (`crates/podssh-cli/src/flags/serve.rs`), copied at compile time from `NODE_FLAGS` by a const fn; a name
  that node's table does not have stops the build. Lost: a second list of rows in serve's file (the text
  would drift from node's), and a clap `Command` merged at run time (the help and the manual walk `VERBS`,
  which is data).
- **Which rows.** Taken: `--relay-addr`, `--ca-file`, `--pair-file`, `--plain`, `--resume-deadline`,
  `--spares`, `--key`, `--ephemeral-key`, `--allow`, `--no-e2e`, `--derp`, `--derp-server`, `--quick-tunnel`,
  `--warp`, `--revoked`, `--ask`, `--access-host`. Not taken: the roads that do not carry serve's sessions yet
  (iroh, OpenTunnel, the last fallbacks of Q78, frp, GSRN, the relay role): each of them dials a TARGET, so a
  serve NAME that reached one ended with "missing TARGET" (64); the flags of a TARGET (`--sshd`, `--exit`,
  `--routes`, `--shares`, `--caller-line`, `--publish-tls`, `--carrier`); and the flags of a service
  (`--detach`, `--restart`, `--install`, `--uninstall`, `--env-file`), which are T-1076's. `--net-url` and its
  kin stay serve's own rows; with NAME the node reads them too (one reader of a URL for a process, as
  `net::remote` already allowed), so they no longer need `--gateway net:NAME` beside NAME.
- **The steps of `podssh node` before its run** (Access hosts, `--revoked`, `--ask`), which live in
  `node_install::dispatch`, run in `serve_node::before_key`, before the host key, with the token's read and the
  road check of T-1043; `--grant-to` is not taken, as it mints a grant and serves nothing.
- **Two roads at once.** The node already ran the DERP road and the pair's road at once (`node_derp`, T-164),
  each with its own loop and one keeper; only `serve NAME` could not reach it. So `--derp` with a pair stored
  under NAME is "relay and DERP at once": the tail of `node_derp::serve` moved to `node_derp_roads.rs`, generic
  over what a session opens (TARGET, or a pipe to serve, `node_serve::pipe`), and serve's layer names
  `keep.v1` on both roads where it keeps shells. Lost: a new `--modes relay,derp` grammar. It would be a second
  spelling of what `--derp` says, beside node's one table, and `--modes derp` alone would need a way to turn
  the pair's road off that node does not have; the roads are named by node's flags, as `podssh node` names them.
- **The named tunnel** of `--tunnel-token-file` is the quick tunnel's road (`node_quick`), registered with
  the token's credentials in place of a new quick tunnel, as `funnel` does, and carrying serve's sessions. A
  tunnel of Cloudflare's and `--derp` at once (and a tunnel beside the pair's road) need the quick road to run
  beside the others under one keeper: that is the next step, refused with 64 until then.
- **Each road's health** goes to a private file `roads-LABEL.json` in the cache, written by a thread at each
  change and each 30 s (`node_health.rs`), as `exits` of T-721 is; `podssh status` reads it as `roads`, with
  `stale` past 90 s without a write, so it opens no connection. The states come from each road's own words:
  the pair's road's `online` line and its other lines (pod-relay's documented `NodeConfig::say`), and the DERP
  road's event kinds (pod-derp's `far::ONLINE`, `ENDED`, `UNREACHABLE`). Lost: a socket to ask the node (a
  listener, rule 2), and a parse of stderr by status.
- **The tunnel beside the others** (2026-12-03, the next step). serve NAME with a tunnel of Cloudflare's and a
  pair stored under NAME (or `--pair-file`), or `--derp`, or both, runs `node_serve_roads`: one key, one door
  (`--allow`, else the net), one end of the channel, and the runner of `node_derp_roads`, whose DERP road is now
  optional and which runs the tunnel as a third road (`node_tunnel_road`) under the same keeper; each visitor of
  the tunnel is a session of the pair's handler under serve's layer. Each road asked must start: a DERP road with
  no server that answers is 69, a tunnel that the API does not give 75 or 69, as alone; after the start each road's
  end is its own. A tunnel with no pair and no `--derp` stays `node_quick`'s road alone (until T-1076 of 2026-12-03,
  which runs each tunnel of serve through `node_serve_roads`, for the lock of `serve reload`). A quick tunnel's name
  stays across an upgrade in place, as `node_quick` keeps it (`kept_tunnel`). Lost: a generic set of N roads (a
  trait for each road), which three roads of different shapes (a socket of a relay, a home that roams, an edge of
  two connections) do not need; and a tunnel beside `--iroh`, whose node is `node_iroh`'s own runner: refused (64)
  before the token is read.
- **The iroh road for serve** (2026-12-03). `node_iroh::serve` was already generic over what a session opens
  (`Roads { handler, open }`, as `podssh chat --listen` uses it); serve NAME `--iroh` gives it serve's pipes
  (`node_serve_iroh`) and no TARGET, with `keep.v1` in the layer of each of its roads where serve keeps shells.
  So `--iroh` and `--iroh-relay` join `FROM_NODE`. Lost: nothing more was needed than a TARGET that is serve's.
- **The tunnel's health** comes from its own lines (`quick::keep`): `registered at ...` for a connection that the
  edge took, a line that ends `connecting again in N s` or `trying again in N s`, `unregistered`, or `the node
  keeps one connection` for one lost; the road is online while one of its two connections is registered
  (`node_health::tunnel_say`). The quick tunnel alone (`node --quick-tunnel`) writes it too.
- **The iroh road's health** (2026-12-03, the remainder) comes from the endpoint's own status of its home relays
  (`Endpoint::home_relay_status`, read by `node_iroh_health.rs` until the endpoint closes): online while one home
  relay holds a connection, else connecting, with the first failed dial as the why. Its path goes in a new field
  `via` of each road (null for the others): the home relay, and whether direct paths may take UDP, from the UDP
  probe at the start (`probe::Answer::keeps_udp`). A move of the home relay changes `via` and keeps `since_ms`. The
  iroh runner now writes the pair's road and the DERP road too (`pair_say`; `ended` for a pair's road that ended and
  a DERP road that did not come online), a node's alone: `chat --listen` keeps no file. Lost: the lines of
  `pod_iroh::home_relay::say_changes` parsed back (a second reading of words that the status already holds, and no
  line for a relay first seen, so a moved home would not show); a direct path for each peer (a node has one path
  for each client, not one for the road, and `status` would show a list that changes with each session).
- **A stand-in of the edge for a node** (2026-12-03, the remainder). `PODSSH_TEST_TUNNEL_EDGE=HOST:PORT` points
  `quick::edge::find` at a test's stand-in in place of the SRV record and the fixed names, and
  `PODSSH_TEST_TUNNEL_EDGE_CA=FILE` adds its CA to the edge's roots only while the first is set: the TLS is still
  checked, by the edge's name `h2.cftunnel.com`, so neither variable alone redirects or trusts anything. A node
  says the stand-in in one line, and the manual's ENVIRONMENT names both "for tests only", as
  `PODSSH_TS_TEST_CA_FILE` is. The edge's side is `podssh_relay::quick::stand_in` (feature `quick-standin`, a
  dev-dependency of podssh-cli, so no crate and no line of the lock is added): HTTP/2's client, the control stream
  answered with the reference encoder's bytes (`tests/fixtures/quick/rpc-return-capability.bin` and
  `rpc-return-details.bin`), what the node registered with read back by podssh's own reader of Cap'n Proto, and a
  visitor's WebSocket. Lost: `SSL_CERT_FILE` for the edge (it replaces the roots of the pair's trust, not the
  edge's, whose roots are podssh's and cloudflared's); a `podssh-ca.pem` beside the binary (shared by each test of
  the build); a flag (a user-visible way to send a token's secret elsewhere); the stand-in inside the test with
  `h2` as a dev-dependency (a new line of the lock, which a draft cannot make).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_node
cargo test -p podssh-cli --test man_page
cargo test -p podssh-cli --test derp_road derp_serve
cargo test -p podssh-cli --test status roads
cargo test -p podssh-cli --lib serve_node node_health node_derp_roads
```

## Correction

- `podssh node` has no `--relay-host` and no `--require-allow`, which the Problem lists from GitHub #371: a
  node's relay is the one its pair names (`podssh relay pair NAME --relay-host HOST`), and its door is
  `--allow FILE` or a net that names its key, refused at the start without either on each road that a
  stranger can reach (DERP's, a tunnel's). serve NAME takes `--allow`; the other two are not flags to take.
- The Approach's `--modes relay,derp`: see the Decision; the two roads at once are `--derp` with a pair.
- `node_serve::no_road` (T-1043) counted the unasked tunnels of Q78 as a road of serve NAME with no pair; they
  dial a TARGET, which serve has not, so such a start went on to a "missing TARGET" (64) after its host key
  was made. It now counts only the roads that carry serve's sessions (DERP's, a tunnel of Cloudflare's, a
  pair file), and refuses the rest with 78 before the host key.
- 2026-12-03. The Next of the last step asked for "a session over the tunnel that resumes on the pair's road in
  a test". The stand-in of the edge is not what blocks it: no client holds a tunnel of Cloudflare's and the
  pair's road of one node for one session. `podssh ssh cf://HOST` has the tunnel alone, and `node://NAME`
  races the pair's road with the iroh, DERP, OpenTunnel, transit and Piping roads
  (`crates/podssh-cli/src/ssh/node_roads.rs`), and takes a quick tunnel only from a member's record of pkarr
  (T-445), which a named tunnel has no name for. So the test proves what the node does: both roads at once, each
  one's health, a visitor of the tunnel under serve's layer, and the node reachable on the pair's road while the
  tunnel connects again. The resume across the two roads needs a client road first: a new entry (`node://`'s
  race with a tunnel that the net document names for a member), for the main session to file.

## Done

Drafted 2026-12-02 (not run in the draft: nothing was built or run in the draft).

1. Flags: `serve`'s table takes 17 rows of `NODE_FLAGS` and `TUNNEL_TOKEN_FILE`
   (`crates/podssh-cli/src/flags/serve.rs`, `crates/podssh-cli/src/flags/funnel.rs`); `serve_node.rs`
   reads them into `NodeArgs` (`NodeFlags::of`), refuses each without NAME (64, named), builds NAME's node
   (`node_of`, with the net's flags), reads the token by `secret_file` before the host key (78 for a file that
   others can read, or a link), runs node's steps before its run, and writes the flags into
   `--print-unit`'s words. Manual: `crates/podssh-cli/src/man/notes_serve_node.rs` (serve's note, and `roads` of status).
2. Two roads: `node_derp_roads.rs` (the pair's road and the DERP road at once, for TARGET or serve),
   `node_derp.rs` (no TARGET under serve), `node_quick.rs` (serve's sessions, the named tunnel),
   `node_serve.rs` (`pipe`, `layer`, the named tunnel, `no_road`).
3. Health: `node_health.rs`, `status.rs` (`roads`), hooks in `node.rs` and `node_derp`'s events.
4. Tests (not run in the draft): `serve_node_tests.rs` (node's rows as they are, no long twice; each flag alone reaches
   the node and is named with `--stdio`; the token asks the tunnel's road; the unit's words read back the
   same; a 0644 token and a link are 78; `--derp` with a tunnel is 64); `node_health_tests.rs` (the words of
   each road and the file read back, stale past 90 s); `node_derp_roads` (the DERP layer of serve);
   `crates/podssh-cli/tests/serve_node.rs` (a node flag with `--stdio` is 64; the token file refused, 78, before a host key);
   `crates/podssh-cli/tests/man_page.rs` (serve's manual and help show each row); `crates/podssh-cli/tests/status.rs` (`roads` by label, stale);
   `crates/podssh-cli/tests/derp_road.rs` module `derp_serve` (serve NAME over the stand-in DERP servers with its pair's relay
   refusing: a login by serve's key and the exit back, `roads` in status with the DERP road online and the
   pair's not, the home's move and a login over the old ticket).

Next step (the entry stays `partial`): a tunnel of Cloudflare's beside the pair's road and the DERP road
under one keeper (relay and cloudflare at once), and the iroh road for serve's sessions.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1075 and T-1076 in one build: two conflicts of `serve.rs` and `flags/serve.rs` (both sides kept) and one call of `node_serve::no_road`, whose argument T-1075 changed, repaired; clippy of the gate's packages with `-D warnings`, `--all-targets`: clean; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,716 passed, the failures the manual's rule of 25 words (sentences of these entries split), `llms-full.txt`, `job_far`'s three of the shell's `rm` stand-in, T-1098, and this entry's lines alone; `podssh-cli --lib` then 1,479 passed. the merge's tests of serve's node flags, `--tunnel-token-file` and `status` roads passed in the lib and in `--test serve_node`, `--test man_page`, `--test status`; `--test derp_road` with `derp_serve`: passed. Next (the entry stays `partial`): a tunnel of Cloudflare's beside the pair's road and the DERP road, and the iroh road for serve.

Drafted 2026-12-03, the next step (not run in the draft: nothing was built or run in the draft).

1. A tunnel of Cloudflare's beside the pair's road and the DERP road: `node_serve_roads.rs` (the set of roads
   beside the tunnel, the checks, the start and its lines), `node_tunnel_road.rs` (the tunnel taken before the
   first line, and kept by `quick::keep` under the shared keeper), `node_derp_roads.rs` (the DERP road optional,
   the tunnel a third road, `Layers`), the hook in `node_localtunnel::or_quick`; `serve_node::before_key` no
   longer refuses `--derp` with a tunnel, and refuses `--iroh` with one (64).
2. The iroh road for serve: `node_serve_iroh.rs`; `node_iroh.rs` takes no TARGET under serve and runs serve's
   layer on its roads; `--iroh` and `--iroh-relay` in `FROM_NODE`, `NodeFlags`, the unit's words;
   `node_serve::no_road` counts `--iroh`.
3. Health: the road `tunnel` (`node_health::tunnel_say`), on the tunnel beside the others and on `node
   --quick-tunnel` alone.
4. The manual (`notes_serve_node.rs`: each road, the refusal beside `--iroh`, `tunnel` in `roads`) and `docs/cli.md`
   ("serve NAME's roads at once"; `cargo todo remap docs/cli.md` moves the citations after it).
5. Tests (not run in the draft): `node_serve_roads_tests.rs` (the roads beside the tunnel for each combination
   of `--derp`, `--pair-file` and a stored pair; the flags that no road of it carries; the first line);
   `node_health_tests.rs` (each line of the tunnel by its connection, a GOAWAY and a road that gave way change
   nothing); `node_tunnel_road` (a quick tunnel said by its name, a named one by its id); `node_serve_iroh`
   (`keep.v1` after the iroh road's features, `--features iroh`); `serve_node_tests.rs` (a tunnel beside `--derp`
   passes the checks of the start, beside `--iroh` is 64; `--iroh` and `--iroh-relay` by the table's tests);
   `tests/man_page.rs` takes the two new rows by `FROM_NODE`. No stand-in of Cloudflare's edge for a node exists in
   `crates/podssh-cli/tests` (only a client's, `cloudflare_layer_alive.rs`), so the tunnel beside the others is
   proved at unit level only: UNVERIFIED. Results: UNVERIFIED.

Prove of this step:

```sh
cargo test -p podssh-cli --lib node_serve_roads node_health node_tunnel_road serve_node node_derp_roads
cargo test -p podssh-cli --features iroh --lib node_serve_iroh
cargo test -p podssh-cli --test serve_node --test man_page --test status
cargo test -p podssh-cli --test derp_road derp_serve
```

Merged and run by the main session, 2026-12-03 (Linux x86_64, Rust 1.99.0): no conflict and no repair; clippy of the
gate's packages and of `--features podssh-cli/iroh-test`, `-D warnings`, `--all-targets`: clean; `cargo check --tests
--target x86_64-pc-windows-gnu -p podssh-cli`: clean; `podssh-cli --lib` 1,493 passed (`node_serve_roads`,
`node_health`, `node_tunnel_road`, `serve_node`, `node_derp_roads` among them); `--features iroh-test --lib
node_serve_iroh`: passed; `--test serve_node` 6, `--test serve_node_reload` 3, `--test serve_service` 6, `--test
status` 13, `--test man_page` 12, `--test flag_table` 9, `--test man_flag_parity` 7: passed; `--test derp_road
derp_serve`: passed. An outside review of the draft found no defect in this step (four in T-1076's, repaired there).

Next (the entry stays `partial`): a stand-in of the edge's registration for a node, so that a session over the
tunnel resumes on the pair's road in a test; the iroh road's health in `podssh status`.

Drafted 2026-12-03, the remainder (not run in the draft: nothing was built or run in the draft).

1. The iroh road's health: `node_health.rs` (the road `iroh`, `Look`, `iroh_look`, `iroh_state`, the field `via`,
   `tell_via`), `node_iroh_health.rs` (feature `iroh`: the watch of the home relays, the pair's road's lines, the
   ends of the pair's road and of a DERP road that did not come online), `node_iroh.rs` (the file kept and removed,
   the UDP probe's answer, the hooks), `lib.rs`; the manual (`notes_serve_node.rs`, `STATUS_ROADS`: `iroh`, `via`)
   and `llms-full.txt` (that paragraph, wrapped at 79 as the rest), `docs/cli.md`.
2. The stand-in of the edge: `crates/podssh-relay/src/quick/edge.rs` (`TEST_EDGE_ENV`, `TEST_EDGE_CA_ENV`,
   `for_tests`, `add_test_roots`), `crates/podssh-relay/src/quick/stand_in.rs` and its feature `quick-standin`
   (`crates/podssh-relay/Cargo.toml`), the dev-dependency in `crates/podssh-cli/Cargo.toml`, the node's line in
   `node_quick::edge_roads`, ENVIRONMENT (`notes_serve_node::VARIABLES`, chained in `man/facts.rs`).
3. Tests (not run in the draft): `node_health_tests.rs` (the iroh road's looks by a table: online with and
   without UDP, a failed dial, a dial, no relay; `via` in the file read back); `quick::edge` (a test's edge by
   `HOST:PORT`, IPv6 in brackets, eight values refused with one line that does not repeat them);
   `quick::stand_in` (the node's own registration read back, a call before the bootstrap refused, the stand-in's
   answers register the node at `msp01` and it finishes question 1);
   `crates/podssh-cli/tests/serve_tunnel_roads.rs` (serve NAME `--tunnel-token-file` with a pair at the stand-in
   relay and the stand-in edge: both connections registered with the token's account and tunnel, the stand-in
   said, `tunnel` and `pair` online in `status`, a visitor's first frame the layer's GREETING; the edge drops
   each connection and refuses: `tunnel` connecting with its why while `pair` stays online and a login over the
   pair's road runs `echo DONE`; the edge takes connections again: the tunnel registers again and is online).
   Results: UNVERIFIED.

Prove of the remainder:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib node_health
cargo test -p podssh-cli --features iroh-test --lib node_health node_serve_iroh
cargo test -p podssh-relay --lib quick::edge
cargo test -p podssh-relay --features quick-standin --lib quick::stand_in
cargo test -p podssh-cli --test serve_tunnel_roads
cargo test -p podssh-cli --test status --test man_page --test man_flag_parity --test serve_node
cargo clippy -p podssh-cli -p podssh-relay --all-targets --features podssh-cli/iroh-test -- -D warnings
```

The planted defects (for the lead): `node_health::tunnel_say` tells nothing on a loss (its `false` arm
removed), and `serve_tunnel_roads` fails at "the roads did not come to the state wanted"; `node_tunnel_road`'s
connector given another tunnel id, and it fails at "the token's tunnel"; `iroh_state` online with no connected
relay, and `the_iroh_road_s_looks_say_its_state_and_its_path` fails.

Merged and run by the main session, 2026-12-03 (Linux x86_64, Rust 1.99.0), no conflict and no repair. Clippy of the
gate's packages and of `--features podssh-cli/iroh-test`, `-D warnings`, `--all-targets`: clean; `podssh-cli --lib`
1,508 passed (`node_health`'s table with the road `iroh` among them); `podssh-relay --lib` 84 and `--features
quick-standin --lib quick::` 83 passed; `--test serve_tunnel_roads` 2 (it runs: the stand-in edge registered both
connections), `--test status` 13, `--test man_page` 12, `--test man_flag_parity` 7, `--test serve_node` 6: passed.
Planted: `tunnel_say` that tells online on a loss fails `serve_tunnel_roads` at "the roads did not come to the state
wanted", and the test passes on the code. Each UNVERIFIED above holds by these runs.

Closed 2026-12-03: serve NAME takes node's flags and holds the pair's road, DERP's, a tunnel and iroh at once, each
with its health in `podssh status`. A session that resumes across the tunnel and the pair's road needs a client that
holds both roads of one node first: T-1113.

# T-1076: `serve NAME` as a service: `--install`, `--detach --restart`, a reaper as PID 1, and a reload

**Source:** GitHub #371 (the owner, 2026-11-28), requirements 3 and 4
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** L
**Status:** partial

## Problem

`serve NAME` has no way to install itself as a service of the host, no restart of its own where no init runs, no
reaper when it is PID 1 of a container (orphaned grandchildren stay `<defunct>`), and no reload of its settings and
keys that keeps the live sessions.

## Premise

- `node_install/` writes units through `pod-unit` for `podssh node` (T-820, `partial`), including serve's relaxed
  hardening (`crates/podssh-cli/src/node_install/system_text.rs:66-72`); `serve NAME` does not reach it
  (`crates/podssh-cli/src/serve.rs:390`).

## Approach

1. `--install` and `--uninstall` through `pod-unit` (PodUtils/podcrates#277): systemd system units with the target
   user's numeric UID written out (`XDG_RUNTIME_DIR=/run/user/UID`, never `%U` in a system unit), systemd user units,
   OpenRC and runit.
2. `--detach --restart` where no init runs.
3. A reaper (`SIGCHLD`, `waitpid(-1, WNOHANG)`, `SIGTERM` passed on) when `getpid() == 1` or with `--reap`.
4. `SIGHUP` and `podssh serve reload`: read the settings and keys again and cycle the roads, keeping the sessions of
   the resumable layer.

## Decision

2026-12-02.

- **One installer.** `serve NAME --install` and `--uninstall` go to the installer of `node`
  (`crates/podssh-cli/src/node_install/serve.rs`): `ways::install` for a user's service and
  `system_install::install_serve` for a system unit; `--print-unit` prints the same unit, with `--env-file`. Lost: a
  unit with no file of variables (T-709's), whose serve has no proxy at a host whose only way out is a proxy.
- **The runtime directory.** A system unit of serve writes `XDG_RUNTIME_DIR=/run/user/UID` with USER's number from
  `/etc/passwd`; `%U` of a system unit is the manager's (root's). The directory is there while logind keeps it (a login
  of USER, or lingering); the note says so. A node's unit names none: it runs no login.
- **`--detach --restart`.** The path of `node --detach` (`detach::start`, the supervisor of T-390), with `serve` among
  the verbs whose detached child holds its name's lock. Only for NAME, whose node says `online`; `--stdio` and
  `--listen` refuse it (64): their runs say no ready. Lost: a ready of `--listen` after the bind, which no request
  asked for.
- **The reaper.** As PID 1, or with `--reap`, the process forks serve (this binary again, the same words,
  `PODSSH_SERVE_REAPER` set to its pid, in a process group of its own) and reaps with `waitpid(-1, WNOHANG)`; with
  `--reap` on Linux it is a subreaper (`PR_SET_CHILD_SUBREAPER`). Lost: a `waitpid(-1)` inside serve, which would
  take the statuses of the sessions that serve waits for by pid, so that each session's exit code would be lost. The
  variable names the reaper's pid, and a run whose parent is another pid reaps as asked: a `serve --reap` in a
  session of a served serve is not fooled by a copy of it. Signals go to serve alone, not to its group: serve ends
  its sessions itself on a stop, and a second SIGTERM of the same moment kills them at once (T-117). serve takes the
  terminal where the reaper was the foreground group, so that a Ctrl-C reaches it once. `--reap` with `--detach` is
  refused (64): the reaper would hold the detached child's ready. The reaper keeps its privileges, as it does nothing
  but wait: a NoNewPrivs on it would reach serve and stop the helper of T-1074.
- **The reload.** `podssh serve reload NAME` sends SIGHUP to the serve NAME that holds `serve/NAME.lock` in the cache
  (found by the lock, never by a pid alone, as `podssh detached` does). serve takes the lock once its SIGHUP is caught
  (`node_serve::hangups`), so that no reload ends a serve whose default action of SIGHUP still holds. `reload` as the
  first word is the reload always: a pair whose label is `reload` is not served as `serve reload`. Lost: a flag
  (`serve NAME --reload`), which the request did not name. What SIGHUP reads again is T-117's, T-855's and T-1078's
  (the keys, the CAs, the revoked keys, the routes). A reload of the node's settings and a cycle of its roads that
  keeps the sessions of the resumable layer is the next step of this entry.

2026-12-03, the reload that cycles the roads.

- **A cycle drops a road's run, never stops it.** At SIGHUP, after the keys, `serve_cycle::reload` reads again what a
  road was started with and can change while it runs: the pair (`--pair-file`'s, or the one stored under NAME) and the
  file of `--tunnel-token-file`. A road whose setting changed drops `reverse::run` (or the tunnel's keep), as a lost
  socket would end it, and runs again on the new one with the same handler and keeper. Lost: a stop of the run, which
  sends each session's `close` and ends it for good; a new start of the process, which ends every road's sessions.
- **What tells a setting apart.** A pair by its name and relay: a renewal, or a rotation of its tokens, is the same
  pair and cycles nothing. A named tunnel by its id and account, never its secret. Lost: a hash of the whole file,
  which would cycle the road at each renewal of its pair.
- **The door cycles nothing.** `--allow` and the net's document are read at each login on each road (T-1043, Q105), so
  the reload says who may come in and cycles no road for them. The DERP road and the iroh road have no setting that a
  reload reads; they never cycle. A setting that cannot be read again (gone, expired, unreadable) keeps the road on
  its link, with one line that says why.
- **One line each.** `podssh serve: SIGHUP: the pair's road cycled: ...` names the relay and the pair's end, never the
  pair's name or a token; else `no road's settings changed; each road keeps its link`.
- **The lock on every road.** Each road's runner catches SIGHUP (`node_serve::hangups`): the relay's (`node.rs`), the
  DERP road's (`node_derp.rs`), iroh's (`node_serve_iroh.rs`) and the tunnel's beside them (`node_serve_roads.rs`,
  which now serves each tunnel of serve, alone too). Before, only the relay road's did, so a SIGHUP ended serve NAME on
  the others and `serve reload` found no lock.
- **`--plain`.** A session with no resumable layer ends with its link at a cycle: it has no keeper to outlive it.

2026-12-03, the repair of the draft after its review.

- **The renewal follows the cycle.** `node_expiry::watch` hands its `Held` to `serve_cycle::hold`; the pair's road moves
  it to the new pair at each cycle (`Held::move_to`), so T-592's renewal and T-615's rotation act for the new pair and
  the pair before (which the user may have replaced because it leaked) is renewed no more. The `stored` flag of the
  watch stays right: a cycle keeps the source (the store, or `--pair-file`). A reload compares with the `Held`'s pair,
  which an expiry's repair moves too, so a repaired road is not cycled again. Lost: a second watch for each pair,
  whose tasks would race the first's at the store.
- **A road that ended.** A guard of each road marks it ended when its run ends; a reload says so, and that a new
  start brings it back. A new pair or tunnel that ends within 60 s of its cycle, as nobody asked (refused, stopped,
  expired, unusable), gives way to the one before, once, with one line. Lost: no window, which would send a road
  back to a pair that the user replaced days ago.
- **The door as the start's.** With no `--allow`, the reload reads the node's key at its place and says the net
  that names it; else, on the pair's road, the connect token; else nobody.
- **A tunnel's secret.** The mark holds a digest of the secret (SHA-256, 8 bytes, in memory only): a rotated secret
  cycles the road, as each registration sends the secret of its start. Lost: a connector whose secret changes in
  place, in `quick::register`, which a reload alone would use.
- **The stop.** `pair_runs` makes the node's stop once and each run hears it by a flag, `biased` with the stop first:
  a SIGTERM, SIGINT or handover that lands with a cycle is not lost.
- **A pair read and not taken.** A reload that reads the same setting again drops the next pair or tunnel that an
  earlier reload read, so that A, B, A moves nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_service
```

## Correction

2026-12-02. The Premise holds in part: `serve NAME --print-unit` reached `node_install` already (T-709,
`crates/podssh-cli/src/node_install/print.rs`), but `--install` did not. `pod-unit` renders no OpenRC and no runit
unit at podssh's pin (podcrates `v0.87.0`) nor on podcrates' `main` read on 2026-12-02: PodUtils/podcrates#277 asks for
them. Approach item 1 for OpenRC and runit waits for that release; serve NAME runs there under `--detach --restart`.

## Done

2026-12-02, DRAFT (not run in the draft: no build ran in the draft).

- `--install` and `--uninstall`, with `--system --run-as USER`, through `node_install`: the user's way that a probe
  finds, or the system unit with `XDG_RUNTIME_DIR=/run/user/UID`; `--env-file` and its lock; `--print-unit` names the
  file of the variables. Waits: OpenRC and runit (PodUtils/podcrates#277).
- `--detach`, `--restart` and `--detach-name` for NAME; `podssh detached` lists and stops a detached serve.
- The reaper as PID 1 and with `--reap` (`crates/podssh-cli/src/serve_reap.rs`).
- `podssh serve reload NAME` by the lock of the serve that runs (`crates/podssh-cli/src/serve_reload.rs`). Waits: a
  reload of the settings and a cycle of the roads that keeps the resumable layer's sessions (drafted 2026-12-03,
  below).
- The manual (`notes_unit.rs`, `notes_serve_service.rs`, the rows of `flags/serve.rs`) and `docs/cli.md`.
- Tests: `cargo test -p podssh-cli --test serve_service` not run in the draft; `cargo test -p podssh-cli --lib
  node_install::serve_tests serve_service serve_reload` not run in the draft.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1075 and T-1076 in one build: two conflicts of `serve.rs` and `flags/serve.rs` (both sides kept) and one call of `node_serve::no_road`, whose argument T-1075 changed, repaired; clippy of the gate's packages with `-D warnings`, `--all-targets`: clean; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,716 passed, the failures the manual's rule of 25 words (sentences of these entries split), `llms-full.txt`, `job_far`'s three of the shell's `rm` stand-in, T-1098, and `--test serve_service`'s detached run, whose reload a detached serve ignored: T-1106, repaired; `podssh-cli --lib` then 1,479 passed. `--test serve_service`: 6 passed after T-1106 (`--reap` reaps an orphan and keeps the session's code; as PID 1 in a user and PID namespace too; `--detach --restart` comes back after a SIGKILL and each reload reaches the run; `serve reload` with no run: 69). Waits (the entry stays `partial`): OpenRC and runit units (PodUtils/podcrates#277), and a reload that cycles the node's roads.

Drafted 2026-12-03, the reload that cycles the roads (not run in the draft: no build ran in the draft).

- `crates/podssh-cli/src/serve_cycle.rs` (new): the settings of each road at its start, the verdict of a reload, one
  line for each road cycled, and `pair_runs`, the pair's road that runs again on a new pair; the pair's road of
  `node_serve.rs`, `node_derp_roads.rs` and `node_iroh.rs` runs through it. `node_tunnel_road.rs` keeps the token's
  next tunnel at a cycle. `serve_node::before_key` registers the files; `serve_keys::Hangups` calls the reload after
  the keys.
- `node_serve::hangups` in `node_derp.rs`, `node_serve_iroh.rs` and `node_serve_roads.rs`: the lock of `serve reload`
  on every road. Every tunnel of serve runs through `node_serve_roads` (`set_of` returns a `Set`), alone too.
- The manual (`notes_serve_service.rs`, `RELOAD`) and `docs/cli.md` (the bullet of this entry; `cargo todo remap
  docs/cli.md` for the lines moved).
- Tests: `cargo test -p podssh-cli --lib serve_cycle node_serve_roads` (a road cycles only when its setting reads as
  another; a tunnel is told apart by its id and account, never its secret; a road of another node never cycles; the
  roads' line with and without a pair asked) UNVERIFIED. `cargo test -p podssh-cli --test serve_reload_roads` (with
  the stand-in relay: a reload that changed nothing says so and a held session lives to its end; another pair stored
  under NAME cycles the pair's road, its line names the relay and no pair, and a new login on the new pair runs its
  command; the same pair again cycles nothing) UNVERIFIED. `--test serve_service`, `--test serve_node_reload`,
  `--test serve_node`, `--test man_page` again UNVERIFIED.
- Waits (the entry stays `partial`): OpenRC and runit units (PodUtils/podcrates#277). Limits: a session made on the
  old pair resumes only on another road or while the old pair's relay holds it, as its client's connect token is the
  old pair's.

Repaired 2026-12-03 after the review of the draft (not run in the draft):

- `serve_cycle.rs` (the roads' state: off, runs, ended; `hold`, `follow`, the door of the start, the tunnel's mark
  with a digest of its secret, the next setting dropped on a same verdict), `serve_cycle_runs.rs` (new: `pair_runs`
  with one stop, the fallback, `take`), `serve_cycle_tests.rs` (new), `node_expiry.rs` (`hold`), `node_tunnel_road.rs`
  (the guard and the fallback), `serve_node.rs` (the key's place), the manual's `RELOAD`, `docs/cli.md`,
  `tests/serve_reload_roads.rs` (the held session ends on a word written after the reload; the door's line).
- Tests: `cargo test -p podssh-cli --lib serve_cycle` (a cycle moves what the renewal holds; a repair moves the mark
  that a reload compares; a road that ran ends and one that did not stays off; only a new pair that ends at once goes
  back; a tunnel is told apart by its secret too, which no mark holds; the door is the start's) UNVERIFIED;
  `--test serve_reload_roads` again UNVERIFIED.

Merged and run by the main session, 2026-12-03 (Linux x86_64, Rust 1.99.0), the draft and its repair in one commit:
no conflict and no repair at the merge; clippy of the gate's packages and of `--features podssh-cli/iroh-test`,
`-D warnings`, `--all-targets`: clean; `podssh-cli --lib` 1,501 passed (`serve_cycle` 8, `node_serve_roads` among
them); `--test serve_reload_roads` 2, `--test serve_service` 6, `--test serve_node_reload` 3, `--test serve_node` 6,
`--test status` 13, `--test man_page` 12, `--test derp_road derp_serve` 1: passed. Planted: `follow_in` that moves
nothing fails `a_cycle_moves_what_the_renewal_holds`, and the test passes again on the code. Each UNVERIFIED above
holds by these runs. Waits (the entry stays `partial`): OpenRC and runit units (PodUtils/podcrates#277); a cycle of
the tunnel's road has no test of its own (no stand-in of the edge's registration for a node).

# T-1077: `podssh verify-access`: an end-to-end check of each configured road

**Source:** GitHub #371 (the owner, 2026-11-28), requirement 4
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

An operator cannot check from one command that a node is reachable and lets them in on each of its roads: the
end-to-end channel, the SSH authentication and a command must each be tried by hand.

## Premise

- No command of `crates/podssh-cli/src/flags/` is named `verify-access` (read on 2026-12-01).

## Approach

`podssh verify-access TARGET --json`: for each configured road, the end-to-end handshake (Noise XX), the SSH
authentication and an `exec` of `true`, with each road's latency and the peer's identity; exit 0 only when each
required road passes, else the documented code of the first failure.

## Decision

2026-12-02. The Premise holds: no command of `crates/podssh-cli/src/flags/` is named `verify-access`, read at
`2b0de03`.

- **The roads of a target.** A node's are the race of `podssh ssh`, read as `podssh ping node://NAME` reads them
  (`ssh::node_roads::measure`): each road that starts opens its one connection once more before its check. Lost: a
  list made with no connection, which needs the setup of the race's roads a third time beside `ride` and `measure`.
  A host's are `relay`, and `direct` after it where `podssh ssh` takes that fallback; any other target has its one
  road.
- **One road alone.** Each race of the process keeps the road that `ssh::road_only` holds (one word, a process-wide
  choice, as `connect_bound` keeps one watch: the command checks its roads one after the other); `Roads::race` ends
  in `road_only::keep`, which also keeps the race's words and fallbacks when no road is chosen. `node_roads::reach`
  takes the race also for a road other than the pair's where the pair's would ride alone. Lost: a parameter through
  `ride`, `Raced` and `Rider`, whose files are at 500 lines (`roads.rs`) and whose four callers would each change.
- **Required.** A road that starts with the race is required; a fallback that nobody named is listed and not checked,
  so that a check costs its third party nothing (Q50, Q65, Q76); `--road` makes each road that it names required.
  Lost: each road required, which would fail each node with an unasked Piping Server road ("not tried") and send
  bytes to the fallbacks' third parties at each check.
- **The channel's key and failure.** `channel::around_told` tells `e2e_peer` the node's key when its check took it,
  and the channel's end in the words of `channel::judged`; a road's row reads them. Lost: a return of the key through
  `ride`'s hand-off, the same 500-line limit.
- **Exit codes.** sysexits, as `cp` and `chat`: 69 not reached, `true` refused or not 0, `PODSSH_OFFLINE`; 70 a channel
  that failed (`judged`'s fault); 75 a road's bound; 77 a key or a login refused; 78 a setting; 64 the command line.
  No new code. Lost: 255 as `ping` and `health` give, which cannot tell a refused key from a road out of reach.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test verify_access
```

## Done

Drafted 2026-12-02 (not run in the draft: nothing was built or run by the drafting worker).

- `crates/podssh-cli/src/verify_access/` (new): `mod.rs` (the arguments, the run, the bound, the words of `--road`),
  `roads.rs` (the list of a target's roads), `check.rs` (one road: reach, channel, login, `true`, each step's time
  and code), `show.rs` (lines, the JSON of stable keys, the exit); unit tests in each.
- `crates/podssh-cli/src/ssh/road_only.rs` (new): the road chosen, `Kind::id`, the list kept of a race; `roads.rs`
  calls it at the end of `race`; `node_roads.rs` takes the race for a chosen road; `e2e_peer.rs` (new) with the two
  lines of `channel.rs`; `ping::cold::first_command` is the crate's.
- The table (`flags/verify.rs`, the verb in `flags.rs` and its group), the parser (`tree.rs`, `parsed.rs`,
  `positionals.rs`, `help.rs`), dispatch, the manual (`man/notes_verify.rs`, an example, the rows of EXIT STATUS),
  `docs/cli.md` (a section and the exit codes), `README.md` and `AGENTS.md`.
- `cargo test -p podssh-cli --test verify_access`: not run in the draft (the table against `--help`, `man --json` and the
  parser; the refusals before anything connects; a node with no pair, 78 in lines and in JSON; `--direct` to the
  tests' server, 0 with each step; a login refused, 77 at `login`; `serve NAME` through the stand-in relay, the
  pair's road with the node's key, and another key 77). The unit tests of `verify_access`, `road_only`, `e2e_peer`,
  the manual's (`notes`, `examples`, `man_flag_parity`, `man_json`, `flag_table`): not run in the draft. Clippy, rustfmt and
  `check-repo.py`: not run in the draft. `cargo todo remap` of `docs/cli.md`, `tree.rs`, `channel.rs`, `node_roads.rs` and
  `ping/mod.rs`: not run.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1077, T-1078, T-1081 and T-1079 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`: clean after the tests' own fixes; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: each test of these entries passed, and the failures were T-1083's (held out of this merge), the manual's rule of 25 words (sentences of these entries split), `llms-full.txt` (written again), `job_far`'s three of the shell's `rm` stand-in, and T-1098. `--test verify_access`: 7 passed, after one repair at the merge (a refusal of SSH in two lines reached the row's `error`, which must be one line: `Row::fail` keeps one line); `podssh-cli --lib`: 1,442 passed, `verify_access`'s unit tests and the manual's tables among them.

# T-1078: SSH certificates: user CAs and host certificates in `podssh serve`, and `@cert-authority` at the client

**Source:** GitHub #372 (the owner, 2026-11-28), requirement 1
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

A fleet cannot log in to `podssh serve` with short-lived user certificates, and a client cannot verify a serve host
by a host certificate: each key must be listed, and each host is trusted on first use.

## Premise

- `crates/podssh-ssh/src/server/authorized.rs:157-159`: "A certificate is not its key, and is not taken here".
- `crates/podssh-ssh/src/server/algorithms.rs:69-74`: the server offers no host certificate
  (`host_key_certificates` is empty).

## Approach

1. Server: `TrustedUserCAKeys` (principals, validity, critical options, a KRL) and `HostCertificate` for the
   OpenSSH `*-cert-v01@openssh.com` forms.
2. Client: `@cert-authority` lines of `known_hosts` verify a host certificate with no prompt, and a principal that
   does not match is refused.

## Decision

2026-12-02, the draft's calls, each with what lost:

- **russh gets a patch, `0017-certificate-auth`.** russh's server gave `auth_publickey_offered` the plain key of an
  offered certificate, so serve, which trusts a CA and may list no key, refused each certificate before the client
  signed; it gave `auth_openssh_certificate` no flags of a security key; and it refused a certificate outside its
  times itself, with no line. The patch adds `PublicKeyOffer::certificate`, `VerifiedCertificate` with
  `Handler::auth_certificate` (default: `auth_openssh_certificate`), and `Handler::checks_certificate_times` (default
  false: russh's check as before). Lost: accepting each offer of an unlisted key while CAs are set (the client would
  sign with keys that no line takes, and the audit log would lose the refusal of the offer); a config flag for the
  times (the handler is where the check is, and the gateway's handler keeps russh's).
- **A clock skew of 60 s at the start, none at the end** (`CERTIFICATE_SKEW`). A CA whose clock runs ahead signs a
  certificate that starts "now" by its clock; a grace at the end would lengthen the life of each certificate that
  leaked. sshd gives none at either end. Lost: a symmetric skew; none at all (a fresh certificate of a fleet's CA fails
  on a host whose clock is behind).
- **The principal is the account's, never the login name** (a review of the draft, 2026-12-02: the draft matched
  the principals against the login name that the client chooses, while serve logs each login in as the one account
  that runs it, so a certificate of any person of a trusted CA got that account by logging in under its own name).
  A certificate must name one of its `cert-authority` line's `principals=`, else one of `--cert-principals`, else the
  name of the account that runs serve: the effective uid's entry in the user database, never `USER` or `LOGNAME`,
  which the environment may set to anything. That is sshd's rule (the target account's name). Where the account has no
  name, a CA with no `principals=` refuses the start (78) until `--cert-principals` names them. Lost: refusing
  `--trusted-user-ca-keys` with no `--cert-principals` at each start (stricter than sshd, with nothing more safe: the
  account's name grants exactly that account); taking `USER` as `env.rs` does for a child.
- **A certificate with no principal is refused for each user.** sshd takes one under a `cert-authority` line with no
  `principals=` (a "golden ticket" of its CA, `sshkey_cert_check_authority` with `require_principal` 0) and refuses it
  under `TrustedUserCAKeys`. serve refuses it in both: fail safe. Lost: sshd's exact behaviour.
- **The options merge as sshd's `sshauthopt_merge`**: each `permit-*` and `no-touch-required` needs both the line and
  the certificate; `verify-required` from either; a `force-command` that differs from the line's `command=` refuses
  the certificate (fail safe, where sshd takes the line's). A CA of `--trusted-user-ca-keys` is ruled by the
  certificate alone, as in sshd.
- **`principals=` on a plain key's line makes the line unused**: only a `cert-authority` line names principals.
- **The revoked keys are a text list** in the words of ssh-keygen's KRL spec (`key:`, `sha1:`, `sha256:`, `hash:`,
  `serial:`, `id:`, and bare key or certificate lines); a serial and an ID hold for each CA's certificates, where a
  KRL names one CA for them, so the list refuses more than a KRL, never less. ssh-key reads no KRL, and the binary
  format (PROTOCOL.krl: sections, bitmaps of serials, signatures) is a parser of its own: a binary KRL is refused with
  one line (78) and is a follow-up. A line that cannot be read refuses the whole file. Lost: reading the binary KRL now.
- **The CA and revoked files are read with the authorized keys**, at the start and at each SIGHUP, so a reload takes a
  revocation, and `--revoke-ends-sessions` ends the sessions of what it revokes; a login by a certificate is held in
  the server's table with its certificate, and its certificate's end is its expiry. At a SIGHUP a CA file that is
  missing or holds no key trusts no CA, and the set is taken even when it lets nobody in (`Authorized::close`): that
  is how a CA that leaked is taken out with no restart (the review, 2026-12-02); at the start it refuses (78). Lost:
  keeping the set before, the rule of the keys, which kept a leaked CA trusted until a restart that the flag refused.
- **No CA signature with SHA-1** (`ssh-rsa`), a user's or a host's certificate, as sshd since 8.2
  (`CASignatureAlgorithms`); ssh-key verifies one, as russh builds it with `sha1`.
- **A shared shell's name takes no revoked key and no certificate that is not valid now** (its type, its CA's
  signature, its times), whoever its CA is: a name lets any key attach (T-837), but `--revoked-keys` says that no key of
  it logs in. A gateway refuses
  both flags (64): it lets in its routes' keys alone. `--host-certificate` goes with a gateway too.
- **A host certificate that cannot be offered refuses the start (78)**: a user certificate, one of another key, one
  whose CA's signature does not verify, one that expired. One that starts later is said, not refused.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_certificates
```

## Correction

2026-12-02, read at the draft:

- `crates/podssh-ssh/src/server/algorithms.rs:69-74` holds, but is not where a server offers a host certificate:
  `Preferred::host_key_certificates` is the client's list alone (vendored russh, `src/negotiation.rs`); russh's
  server offers the certificates of `Config::certificates` whose key it holds, under the algorithms of
  `Preferred::key` (`server_certificate_names`). serve sets `Config::certificates` from `--host-certificate`
  (`crates/podssh-ssh/src/server/mod.rs`, `serve_inner`), and `algorithms.rs` stays as it is.
- Approach item 2 was done by T-027 (`crates/podssh-ssh/src/hostcert.rs`, `crates/podssh-ssh/src/hostkey.rs`,
  `crates/podssh-cli/tests/ssh_host_keys.rs`): `@cert-authority` lines verify a host certificate with no prompt, a
  principal that does not match and an expired one are refused (255), and `@revoked` holds for the host key and the
  CA. This entry adds a test of `podssh ssh` against `podssh serve`'s own host certificate.
- podssh's own client offers no user certificate (`CertificateFile` is taken with a note): the user certificates are
  proven with russh's client and OpenSSH's.

## Done

Drafted 2026-12-02 by a drafting agent; not run in the draft (nothing was built or run). Files: the patch
`vendor/patches/russh/0017-certificate-auth.patch`, applied in `vendor/russh/src/server/{mod,encrypted}.rs` and
named in `vendor/README.md`, `Cargo.toml` and `AGENTS.md`; `crates/podssh-ssh/src/server/`: `user_cert.rs` (with
`user_cert_tests.rs`), `revoked.rs`, `host_cert.rs`, `handler/auth_cert.rs`, and changes to `authorized.rs`,
`options.rs` (`cert-authority`, `principals=`), `rules.rs`, `live.rs`, `stop.rs`, `mod.rs`, `handler.rs`,
`handler/auth.rs`; `handler_start.rs` and `pty_mode.rs` take code out of `handler.rs` and `mod.rs`, which would pass
500 lines; `crates/podssh-cli/src/`: `serve_cert_files.rs`, `serve_host.rs`, `ssh/resolve_env.rs` (`account_name`), `serve.rs`, `serve_keys.rs`,
`serve_gateway.rs`, `flags/serve.rs`, `man/notes_serve_certs.rs`, `man/notes_serve.rs`, `node_install/print.rs`,
`node_install/system_text.rs`; `docs/cli.md`.

not run in the draft, for the main session to run:

- `cargo test -p podssh-cli --test serve_certificates`: the table of user certificates (among them another person's
  certificate logged in under that person's name, `--cert-principals`, no account name, a CA's SHA-1), the forced
  command, the CA's key as a plain key, `podssh ssh` and serve's host certificate, and the refusals at the start
  (`--cert-principals` with an empty name: 64).
- `cargo test -p podssh-cli --test serve_certificates_openssh` (OpenSSH's ssh and ssh-keygen; skips without them).
- `cargo test -p podssh-ssh --lib server::` (the units of `user_cert_tests.rs`: the account's principal, SHA-1 of a
  user's and a host's certificate, a shared shell's name; `revoked.rs`, `options_tests.rs`) and
  `cargo test -p podssh-cli --lib serve_cert_files` (a reload with an empty or missing CA file is taken and closed;
  `--cert-principals` names; a CA with no principal refuses the start).
- The review fixes of 2026-12-02 (commit "DRAFT T-1078: review fixes"): the principal is the account's,
  `--cert-principals`, a reload that removes the last CA, SHA-1 CA signatures, a shared shell's name.
- `cargo todo remap` of `crates/podssh-ssh/src/server/authorized.rs` and `docs/cli.md`, which this change moved.
- The manual's tests (each note's sentences, the flags that notes name), and clippy in the build image.

Left for follow-ups: a reader of the binary KRL of `ssh-keygen -k`; a user certificate offered by `podssh ssh`
(`CertificateFile`, and `KEY-cert.pub` beside `-i KEY`).

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1077, T-1078, T-1081 and T-1079 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`: clean after three lints of the tests (a needless borrow, a complex type, a temporary dropped while borrowed) and one of `revoked.rs` (`contains`); rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: each test of these entries passed, and the failures were T-1083's (held out of this merge), the manual's rule of 25 words (sentences of these entries split), `llms-full.txt` (written again), `job_far`'s three of the shell's `rm` stand-in, and T-1098. `--test serve_certificates`: 5 passed; `--test serve_certificates_openssh`: 1 passed against OpenSSH (`ssh-keygen -s` certificates, the host certificate under strict checking), after its assertion read serve's line of the certificate taken in place of OpenSSH's debug text, which LogLevel INFO does not print; `podssh-ssh --lib`: 651 passed, `user_cert`, `revoked` and `host_cert` among them; the russh patch 0017 built.

# T-1083: `podssh serve`: a channel window that grows with the path, and a pipelined SFTP server

**Source:** GitHub #373 (the owner, 2026-11-28), requirement 2
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

`podssh serve` offers a fixed window of 512 KiB and serves SFTP one request at a time, so a copy over a path with a
large bandwidth-delay product runs far below the link's rate.

## Premise

- `crates/podssh-ssh/src/run.rs:34` says "pub(crate) const WINDOW: u32 = 512 * 1024;", and the server takes it
  (`crates/podssh-ssh/src/server/mod.rs:176`).
- `crates/podssh-ssh/src/server/sftp/mod.rs` line 159 at `2b0de03` reads one packet after another in one loop.
- Related: T-779 (a copy of 200 MiB through `podssh serve NAME` failed once, `partial`).

## Approach

1. The server's channel window grows with the measured path up to 16 MiB.
2. The SFTP server answers reads and writes concurrently, with a bounded queue.

## Decision

2026-12-02, made with the draft.

**The window.** serve's channels already open their window as the reader takes the bytes (T-118,
`vendor/patches/russh/0009-server-window-on-read.patch`): `Handle::grant_window` adds bytes and never takes them
back, so a grant larger than what the reader took grows the window at run time. No new patch of russh is needed.
`crates/podssh-ssh/src/server/window.rs` keeps a `Meter` for each session channel (a command, a shell, SFTP):

- The round trip is the time from a grant to the first byte past the limit before it: the client cannot send that
  byte before the grant reached it, so each sample is the round trip or longer, and the least is kept for the
  channel's life (the safe side: a path whose round trip grows later keeps the smaller window). A sample past 2 s
  timed a pause of the client and is dropped.
- The rate is the bytes that the reader took over 100 ms, or a round trip where that is longer: not the bytes that
  came, as a client sends its whole window at once, and that burst is the rate of neither the path nor the reader
  (the first run grew the window of a reader of 1 MiB/s at 100 ms to 910 KiB from it).
- The target is twice the bytes of a round trip at that rate, as `pace::road` grows podssh's own client; the
  window grows toward it at most once an interval, and at most doubles: one sample cannot reach the cap.
- A reader slower than the client holds the grants back: what is measured is its rate, and the window stays.

**The bound.** The start stays `crate::run::WINDOW` (512 KiB). A channel grows to `CAP`, 16 MiB (podssh's own
cap off the relay, `pace::road::DIRECT_CAP`). All channels of the process together grow by `TOTAL_GROWTH`, 64 MiB,
at most, taken from one `Budget` and given back as a channel ends; one that finds none left keeps its window. So
the bytes that wait in serve for one channel are at most its window, and for the process at most each channel's
start and 64 MiB. The queue of a channel's messages (`INPUT_QUEUE`) grows from 128 to 640, 20 MiB of 32 KiB
messages, so that a client that keeps to a window at the cap never fills it and russh's loop never waits on one
channel (T-118's rule); tokio takes a slot's room only as a message fills it, so a channel at the start window
costs no more.

- Lost: a window that also grows for a forward (direct-tcpip) and the gateway. Their bytes wait in russh's queue
  of 100 messages and no queue of serve's: a window past it would make russh's loop wait behind a slow target,
  and stop each other channel of the connection (T-118). They keep 512 KiB.
- Lost: a ping to time the round trip (russh's `send_ping`, on the session alone). Its reply waits behind the
  client's data, as a byte of data does; and the server's `Handle` cannot send one without a patch.
- Lost: draining the window now and then to time a clean round trip, as podssh's client does (T-661). serve's
  samples are clean whenever the window holds the client, which is when growth matters; a drain costs speed.
- Lost: a window that shrinks. A grant is never taken back, and a smaller target would only withhold grants
  from a reader that keeps up.

**The SFTP queue.** `crates/podssh-ssh/src/server/sftp/queue.rs` is the loop. Reads and writes start in their
order and run side by side on 4 threads of the session (`THREADS`, `worker.rs`), 64 at most (`MAX_QUEUE`, as
OpenSSH's sftp sends 64) and 8 MiB of their data at most (`QUEUE_BYTES`); each reply goes out as its call ends,
with its request's id. A read or a write waits for one before it on the same handle and bytes where either writes,
so a read sees the writes before it and two writes to one place land in their order; a handle opened to append
writes at the end whatever the offset, so its writes keep their order. Each other request (open, close, stat, a
digest, a rename) waits until nothing is in flight, and nothing starts until it ended: a close follows the writes
before it, and a digest still covers them (T-150). A full queue reads no more of the input: the pipe of 1 MiB and
then the window fill, and the client waits. The memory of a session is then about 9 MiB: 8 MiB in flight, the
pipe, and one packet read ahead.

- The limit of a call counts from its start on a thread, not from its place in the queue; a call waits for a
  thread 16 limits at most (`START_WAIT`), a guard. A stuck call's thread is replaced at once; 8 stuck calls end
  the session, as before: 4 + 8 threads at most.
- Lost: one queue for each handle with no order between handles. A path request (a rename after a close)
  depends on the writes of a handle; a barrier for each request that is not a read or a write keeps
  `sftp-server`'s order where it matters, and costs nothing while data moves.
- Lost: a reply queue apart from the loop. The loop writes each reply itself, so a client that takes no reply
  stops the loop, which then reads no more requests: no reply waits in serve but the ones of the 64 in flight.
- Lost: OpenSSH's single thread. `sftp-server` answers one at a time and relies on the client's pipeline; a
  thread that reads while another writes keeps the disk and the path busy together.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test serve_sftp
cargo test -p podssh-ssh --lib -- server::window server::sftp
cargo test -p podssh-ssh --test serve_pressure --test serve_exec --test serve_pty --test serve_forward
cargo test -p podssh-cli --test serve_sftp_openssh --test serve_pressure_openssh --test serve_openssh
cargo test -p podssh-cli --test man_page --lib man
```

## Done

Drafted 2026-12-02 (not built; each result not run in the draft until the merge runs it):

- `crates/podssh-ssh/src/server/window.rs` (new, with `window_tests.rs`): the `Meter`, the `Budget` and `target`;
  `crates/podssh-ssh/src/server/channel.rs`: `Window::growing` for each session channel (each byte counted as it
  comes, each grant with its growth), `Window::fixed` for a forward (`direct.rs`) and the gateway
  (`gateway/pump.rs`), `INPUT_QUEUE` 640.
- `crates/podssh-ssh/src/server/sftp/`: `queue.rs` (the loop, with `queue_tests.rs`), `frames.rs` (the packets,
  read so that a dropped wait loses nothing), `worker.rs` (4 threads from one queue, the limit from a call's start),
  `answer.rs` (the handles say whether they append; reads and writes left to the queue), `mod.rs` (`MAX_QUEUE`,
  `QUEUE_BYTES`, `PIPE` and `THREADS` public).
- `crates/podssh-ssh/tests/serve_sftp.rs`: 200 writes in a shuffled order and then 200 reads, each sent before any
  reply is read: each id answered once, each read with its piece's bytes, the file whole (not run in the draft); a client
  that takes no reply of 400 writes finds serve taking no more than `MAX_QUEUE` and 40 (not run in the draft), then each
  answered once it reads (not run in the draft); the rule of the window, a row for each case (not run in the draft).
- Unit tests (not run in the draft): on simulated paths, a client that the window holds doubles it at most once an interval,
  to 16 MiB within 3 s at 100 ms, the round trip timed at 100 ms; a slow reader (1 MiB/s at 100 ms, 50 MiB/s at
  1 ms) keeps 512 KiB and what waits stays under the window; a budget of 1 MiB bounds two channels and is given
  back; a pause past 2 s times no round trip. The queue: 64 calls and then none until one ends; 32 writes of
  255 KiB and then none; a row for each case of the same bytes, another handle, and a handle that appends; a call
  on no handle answered at once. The threads run 4 calls side by side, and a call that waits for a thread is not
  stuck. The packets come whole across reads and a dropped wait.
- The manual (`crates/podssh-cli/src/man/notes_serve.rs`): the SFTP paragraph and the slow client's paragraph;
  `docs/architecture.md`, "Limits": a row for the window of a session channel and one for the SFTP queue.
  `llms-full.txt` is to be written again from the binary at the merge (`podssh man --llms full > llms-full.txt`).
- Waits for the merge: the build, the Prove, clippy, and a timed copy up and down through `podssh serve` (T-118's
  5,000,000 bytes of `serve_openssh.rs`, and a copy over a path of 100 ms) before and after.

The first run at the merge (2026-12-02) failed two tests; repaired in the draft (not run in the draft until the next run):

- `server::window::tests::a_slow_reader_keeps_the_start_window_and_what_waits_stays_under_it` grew the window of a
  reader of 1 MiB/s at 100 ms to 932067 bytes: the rate counted the bytes as they came, and the client's start
  window, all of it at 50 ms, then the first byte of the next grant at 162.5 ms, read as 512 KiB in 112.5 ms. The
  rate counts the bytes that the reader took now (`Meter::granting`): 4 grants of 32 KiB at most in an interval of
  100 ms, 1.25 MiB/s, a target of 256 KiB, under the start. A client that the window holds is unchanged: its reader
  takes each message as it comes, so the bytes taken are the bytes that came.
- `many_requests_in_flight_are_answered_each_with_its_id_and_its_bytes` read a handle that the test opened to write
  alone: `pread` gave EBADF, whose status is no such file, as `sftp-server`'s. The test opens it to read and write
  now; `queue_tests.rs` pins both the refusal of such a read and the order of a read sent behind a write of its
  bytes, 32 times, through the loop.
- Clippy and rustfmt: `try_update` in the place of the deprecated `fetch_update` (`window.rs`), `worker.rs`
  formatted. The manual's long sentences (25 words at most) split.

The second run (2026-12-02) passed the window's tests, and `many_requests_in_flight_are_answered_each_with_its_id_and_its_bytes`
waited 30 s for serve's end. No deadlock of serve: the test's client reads the replies while its task sends, as
OpenSSH's sftp does, and each request was answered. The test then dropped the write half of a pipe that it had
split, while the read half lived: a half of `tokio::io::split` closes nothing then, so serve never saw the end of
its input. The test shuts its side down now. A client that sends and never reads is held by the queue, and goes
on once it reads (`a_client_that_takes_no_reply_finds_the_server_reading_no_more`).

Measured in the draft's worktree, 2026-12-02, Linux x86_64, Rust 1.99.0, podcrates `v0.86.0`:

- `cargo test --locked -p podssh-ssh --test serve_sftp`: 8 passed (the 3 of this entry with the 5 of T-112).
- `cargo test --locked -p podssh-ssh --lib server::`: 170 passed, 34 of them `server::window` and `server::sftp`.
- `cargo test --locked -p podssh-ssh --test serve_pressure --test serve_exec --test serve_forward`: 3, 12 and 6
  passed (T-118's bound of the memory, and a channel beside one that reads nothing, with the larger queue).
- `cargo clippy --locked --all-targets -p podssh-ssh -- -D warnings -A clippy::collapsible_if`: no warning.
- Not run here (the lead's): the CLI's tests (`serve_sftp_openssh`, `serve_pressure_openssh`, `serve_openssh`,
  `man_page`, `--lib man`), `llms-full.txt` written again, and the plant `t118-window-on-arrival`.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1083, T-1086, T-1085 and T-1074 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`, and of the slim build (`--no-default-features --features slim-serve`): clean after a deprecated `fetch_update` (`try_update`); rustfmt: clean; two files past 500 lines split at the merge (`serve_where.rs` from `serve.rs`, `server/drive.rs` from `server/mod.rs`); `cargo test --locked --no-fail-fast` of the default members: 4,679 passed, the failures the manual's rule of 25 words (sentences of these entries split), `llms-full.txt` (written again), `job_far`'s three of the shell's `rm` stand-in, and T-1098; `podssh-cli --lib` then 1,463 passed. --test serve_sftp`: 8 passed (each of 400 requests in flight answered with its id and bytes, a client that reads no reply held under the queue's bound); `podssh-ssh --lib server::`: the window's rule and the queue's tests passed; `--test serve_pressure` (T-118's bound with the larger input queue): passed.

# T-1087: `podssh serve --gateway approve:URL`: logins that an approval service decides

**Source:** eph-ssh, the operator's approval service for throwaway machines on a tailnet (its design is kept outside
this repository), asked by the operator (2026-12-02)
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

eph-ssh puts one SSH gateway in front of throwaway machines on a tailnet. Which key may reach which
machine is decided by the operator, per request, through an HTTP service, long after the gateway started: a route
table read at the start (T-836) or a signed document (T-902) cannot hold a login that waits for a human, and a client
that has no key at all has no route.

## Premise

- Read: the gateway of T-836 decides at `auth_publickey` from a table, and logs in upstream by a 30 s certificate
  of the route's CA (`crates/podssh-ssh/src/server/gateway/handler.rs`, `crates/podssh-ssh/src/server/gateway/upstream.rs`).
- Read: russh reads the client's version line itself; a line before it (the service's WebSocket lane, which must say
  who the client is and which machine it wants) has to be read and taken off before russh starts.
- Read: the vendored russh accepts a login at `Auth::Accept` with nothing upstream, and answers keyboard-interactive
  with `Auth::Partial` (name, instruction, prompts), zero prompts included.

## Approach

1. `--gateway approve:URL` with `--gateway-token`, the one `--gateway-ca`, `--gateway-via-key`, `--gateway-hold`,
   `--gateway-hold-pty`, `--gateway-upstream-net` and `--gateway-label`; the refusals at the start (64 and 78).
2. The login: `POST login` after a signature; `granted` logs in upstream as a route does; `pending` accepts with no
   upstream; anything else refuses the key. A client with no key: keyboard-interactive, the URL as the instruction,
   held while `wait` is polled.
3. A pending session: hold pty and env, say the URL at the first start, poll `wait`, then log in upstream, open the
   twin, replay the held requests and the start, and pump; or say why and end with 255.
4. The first line: `SSH-` (direct), or a `PODSSH-VIA v1` preamble checked by HMAC, time and form; anything else
   closes.
5. The manual's note, the flag rows, `docs/cli.md`, `--print-unit`.

## Decision

2026-12-02, the draft's calls against eph-ssh's design, each with what lost:

- **The service is asked after the signature, never at the offer.** Each offered key is accepted as a probe; the
  signed key is sent with `POST login`, and a refusal lets the client try its next key, 8 asks at most for a
  connection. Lost: asking at the offer (a key that the client cannot sign with would start an approval).
- **A pending login is a login with no upstream** (`handler_approve.rs`, `approve/held.rs`): its session channels
  are local until the first start, which polls `wait` up to the hold; a grant serves each later channel of the
  connection at once. A grant's `until` is read at the login alone; a session that runs is not cut at it. Lost: a
  second login round that holds the client in authentication (OpenSSH shows nothing while it waits).
- **A client with no key waits in keyboard-interactive** for `--gateway-hold-pty` (600 s): it has no channel to be
  told on, and its approval holds for that connection alone. Its result is a second round with no prompt, whose
  instruction is the refusal when there is one. No auth banner: russh asks for it before the user is known. Under
  `--listen` the wait is within the listener's `--login-timeout` (T-631), which the deployment sets longer.
- **The preamble's key is the via key file's trimmed text, as bytes**, never decoded. Its nonce is taken once by the
  process within twice the window (240 s; 4096 at most, past which a preamble is refused): a gateway of `--listen`
  refuses a copy. Under `--stdio` (`Accept=yes`) each connection is a process, and a copy within the window goes
  unseen; such a line names a machine and a client address, and lets in nothing by itself. Lost: a store of nonces
  shared by the processes (a file and its lock at each connection).
- **The secret files are this user's, mode 0600** (`pod_core`'s reader refuses a bit for the group or others), as
  eph-ssh's design has them: owner `podssh-gw`, the user that the gateway runs as. Lost: a group that reads them.
- **An upstream is an IP literal in an allowed network** (`--gateway-upstream-net`, the tailnet's `100.64.0.0/10` by
  default): a name would be resolved by the gateway's host, outside the operator's grant.
- **`http://` only to a loopback address**, for a test or a service on the same host; a token never crosses a network
  in clear.
- **Outside the entry, repaired here** (`AGENTS.md` rule 8): `--print-unit` made `--gateway approve:URL` a path;
  it keeps it whole now, and writes the new flags.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib server::gateway
cargo test -p podssh-cli --lib serve_gateway
cargo test -p podssh-cli --test serve_gateway_approve
cargo test -p podssh-cli --test serve_gateway_openssh
```

OpenSSH's client through `serve --gateway approve:URL`, against a stock sshd that trusts the CA and a service that
the test plays: a grant runs at once; pending then granted runs, with the URL on stderr; pending to the end of the
hold exits 255; a denial and an upstream outside the networks are refused; a preamble names the machine and the
client, and one whose mac fails closes; a client with no key is let in once approved; under `--listen` the direct
lane's client is the TCP peer, and a copied preamble is refused.

## Done

2026-12-02: drafted for eph-ssh on the branch `eph-approval-gateway` (`b9669b18`, the gateway; `762e5082`, the
nonces of a gateway of `--listen`), built and run on a fleet host (Rust 1.100.1, OpenSSH 10.0p2's client and sshd):

- The service and its answers, `crates/podssh-ssh/src/server/gateway/approve/`: `answer.rs` (each decision read
  strictly; a status other than 200 is a refusal), `service.rs` (the HTTPS client with the bearer, `POST login`, the
  wait loop, the lines that the client is shown), `preamble.rs` (the first line, the HMAC, the stream that russh
  then reads), `held.rs` (a pending session: its held requests, the wait, the twin, the replay), `mod.rs` (the
  approval, its networks). Tests: `answer_tests.rs`, `preamble_tests.rs`, `service_tests.rs` (the wait under a paused
  clock), and the networks in `mod.rs`.
- The handler, `crates/podssh-ssh/src/server/gateway/handler_approve.rs` beside `handler.rs`; the pump takes a
  channel already split and the messages that came while it waited (`pump.rs`, `Backlog::early` in
  `crates/podssh-ssh/src/io/beside.rs`); `serve` reads the first lines before russh (`server/mod.rs`); the audit
  log's `serve.gateway.decision` lines (`crates/podssh-ssh/src/server/audit/marks.rs`).
- The command line, `crates/podssh-cli/src/serve_gateway_approve.rs`, its table of refusals in
  `serve_gateway_approve_tests.rs`, the flag rows, `--print-unit`, the manual's `GATEWAY_APPROVE`, `docs/cli.md`.
- Against OpenSSH, `crates/podssh-cli/tests/serve_gateway_approve.rs`: five tests, the service a thread of the
  test on the loopback, the fifth a gateway of `--listen`; the second also runs a pending session with a pty
  (`ssh -tt`), whose held pty request is replayed upstream before the start (`21f82f3e`).

The run: `CARGO_BUILD_JOBS=4 cargo test -p podssh-ssh --lib server::gateway`: 16 passed (the crate's `--lib`: 639);
`-p podssh-cli --lib serve_gateway`: 4 passed; `--test serve_gateway_approve`: 5 passed; `--test
serve_gateway_openssh`: 4 passed. Planted: a preamble whose mac is not checked fails two unit tests and
`a_preamble_names_the_machine_and_the_client_and_one_whose_mac_fails_closes` (the forged line logs in); a grant
outside the networks taken fails `a_grant_routes_only_inside_the_allowed_networks` and
`a_grant_runs_at_once_and_a_denial_or_a_far_upstream_is_refused`. Clippy with the gate's lints and rustfmt: clean.
`-p podssh-cli --lib`: 1420 passed, 5 failed that are not this entry's: three of `serve_keys` and one of
`list_hosts` under that host's umask 0002 (they pass under 022), and `man::facts`, which fails at `5dcfdcdc` too
(`AF_NETLINK` of `crates/podssh-cli/src/node_install/system_text.rs`). A static `x86_64-unknown-linux-musl`
release binary of `762e5082` went to the operator's eph-ssh, with its SHA-256 and the commit beside it. The entry is
done.

# T-1091: `podssh serve --gateway`: `ssh -R` is refused after a grant, while `-L` and SFTP pass

**Source:** GitHub #375 (a member of the team, 2026-12-02), from the operator's fleet of test machines
(PodUtils/podcrates#279, #287)
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Through `podssh serve --gateway approve:URL` (T-1087), a client's `tcpip-forward` global request is refused, so
`ssh -o ExitOnForwardFailure=yes -R 18082:127.0.0.1:18082 HOST` fails with "remote port forwarding failed" while
the same upstream sshd (`AllowTcpForwarding yes`) accepts it straight. Sessions in cloud sandboxes reach the fleet's
machines only through this gateway, and `-R` is how a machine calls a service on the session's host.

## Premise

- `crates/podssh-ssh/src/server/gateway/handler.rs`: the gateway's `russh::server::Handler` carries session
  channels and `channel_open_direct_tcpip` to the upstream, and has no `tcpip_forward` or `cancel_tcpip_forward`, so
  russh's default refuses each.
- `crates/podssh-ssh/src/server/gateway/upstream.rs:207`: the upstream's `client::Handler` (`Pinned`) has no
  `server_channel_open_forwarded_tcpip`, so a channel that the upstream opens back is refused.

## Approach

After a grant, the gateway sends each `tcpip-forward` and `cancel-tcpip-forward` of the client to the upstream
connection with the same address and port, and answers the client with the upstream's answer (the port that the
upstream bound, when the client asked for port 0). Each `forwarded-tcpip` channel that the upstream opens is opened
to the client with the same address, port and originator, and the two channels are carried by `pump.rs`. A refusal
by the upstream reaches the client as a refusal; a request before a grant, or on a route that does not permit port
forwarding, is refused with the audit line that a refused `direct-tcpip` writes. Agent forwarding stays off.

## Decision

- A request of `-R` waits for the upstream's answer inside the client's loop (20 s at most, `pump::REPLY_LIMIT`), as a
  session's request does: russh answers a global request with the handler's return alone. Lost: a task that answers
  later, which russh's server API does not allow.
- A login that waits for its operator (approve:URL, pending) cannot hold the request until the grant: OpenSSH asks its
  forwards before it opens the session whose start makes the gateway wait, and the client's loop would wait with it. It
  is refused with the URL and the code, as a `direct-tcpip` is; the user runs the command again once approved.
- The channels that the upstream opens reach the client's connection through a shared table (`remote::Back`, a mutex
  over the forwards granted and the client's `Handle`), not a queue to a task of the connection: the open of the
  client's channel runs on a task of its own for each channel (as a `direct-tcpip` does), bounded by the connection's
  slots of open forwards (`--max-forwards`, 256 by default), so a queue would add a second bound and a task to keep
  alive. The table refuses each channel for a port that no forward of this connection asked for, and each channel after
  the client left (the gateway's drop clears it).
- A channel is matched by its port, and by the address between two forwards on one port, as podssh's own client matches
  (`crate::remote::find`); the client is told its own address of the forward, which OpenSSH's client matches against.
- A fixed port is entered in the table before the upstream is asked, and taken out on a refusal, so that a connection
  that comes in the moment after the upstream binds finds its forward. A request of port 0 is entered when the answer
  names its port.
- At most 8 forwards of `-R` on a connection (`remote_forward::MAX_REMOTE_FORWARDS`, serve's own bound); the same
  address and port twice is refused before the upstream hears of it. A port 0 answered with no port, a port past 65535,
  or another port than the one asked is refused, and the port that the upstream bound is cancelled there.
- A cancel goes to the upstream only for a forward that it granted on this connection; one that the upstream refuses or
  does not answer stays counted.
- Each refusal is one line on serve's stderr, a `serve.forward.refused` line in the audit log with `remote: true` (also
  on each `-R` channel's open, refusal and close, `audit::Marks`), and an `SSH_MSG_DEBUG` to the client.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib gateway
cargo test -p podssh-cli --test serve_gateway_openssh --test serve_gateway_approve -- --nocapture
```

Against OpenSSH as the client and as the upstream sshd (the gateway's tests' harness): `ssh -R` through the gateway
forwards a connection made on the upstream back to the client's listener, `-R 0:...` gets the upstream's port, a
cancel frees it, and a refusal by the upstream is passed back.

## Correction

2026-12-02. The Premise, read at `82a430a`: `handler.rs` has no `tcpip_forward` or `cancel_tcpip_forward`, and russh's
defaults answer each with a failure (`vendor/russh/src/server/mod.rs:989-1007`), as it says. `Pinned` has no
`server_channel_open_forwarded_tcpip`, but russh's default of the client does not refuse: it accepts the channel and
drops it (`vendor/russh/src/client/mod.rs:4031-4042`), so a forward that an upstream granted would have taken each
connection and carried nothing. No upstream granted one, as the gateway never asked. Routes and grants have no permit of
their own for forwards: the certificate always permits port forwarding (`upstream.rs`, `PERMITS`), so "a route that does
not permit port forwarding" is `--no-forwarding` at the gateway, which already refuses `-L`, and the upstream's own
`AllowTcpForwarding` and `PermitListen`, whose refusal is passed back.

## Done

Drafted 2026-12-02 (UNVERIFIED: nothing was built or run by the drafting worker).

- `crates/podssh-ssh/src/server/gateway/remote.rs` (new): the table of the forwards granted (`Back`), the channel of
  the upstream opened to the client and carried by `pump::forward`, and the pure rules (`matched`, `refusal`, `bound`)
  with three table-driven unit tests.
- `crates/podssh-ssh/src/server/gateway/handler_forward.rs` (new, a part of `Gateway`): `-L`'s `direct-tcpip` moved
  from `handler.rs` (unchanged), `tcpip-forward` and `cancel-tcpip-forward` asked of the upstream.
- `handler.rs`: the two global requests, `Up.back`, and the table cleared at the drop; `upstream.rs`: `Pinned`'s
  `server_channel_open_forwarded_tcpip`; `approve/held.rs`: `Up.back`; `handler_approve.rs`: `waiting_words`;
  `audit/marks.rs`: `Marks` (`Trail::marks`).
- Tests: `serve_gateway_openssh.rs`'s `ssh_r_binds_at_the_upstream_and_comes_back_to_the_client` (a master's `-R` round
  trip, `-O forward -R 0:` gets the upstream's port and carries, `-O cancel` frees the port and leaves the other, the
  client's end frees the rest; an upstream of `AllowTcpForwarding local` refuses with "remote port forwarding failed"
  and serve's line; `--no-forwarding` refuses before the upstream, with its audit line); `serve_gateway_approve.rs`'s
  `ssh_r_binds_after_a_grant_and_is_refused_with_the_url_while_pending`; the shared `tests/remote_kit/`.
- The manual (`notes_serve_gateway.rs`) and `docs/cli.md` say what is carried.
- Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1 as client and upstream
  sshd), on podcrates `v0.87.0`: `cargo clippy --locked --all-targets` of the gate's packages with `-D warnings`: no
  warning; `cargo fmt --check`: clean; `cargo test --locked --no-fail-fast` (all default members): 4,563 passed, the
  `podssh-ssh` library 643 (the four tests of `gateway::remote`), and the only failures were two of the take (repaired
  in the take's commit: the catalog's last proxy node gone, and `llms-full.txt` written again) and `job_far`'s three
  of this shell's `rm` stand-in. `--test serve_gateway_openssh -- --nocapture`: 5 passed, run against OpenSSH (no "did
  not run"), `ssh_r_binds_at_the_upstream_and_comes_back_to_the_client` among them. `--test serve_gateway_approve`:
  `ssh_r_binds_after_a_grant_and_is_refused_with_the_url_while_pending` passed once the test's user name was read
  as its sibling file reads it (`USER`, `LOGNAME`, then `id -un`; it had said "did not run" in a shell with no
  `USER`); its `a_client_with_no_key_is_told_the_url_and_let_in_once_approved` fails here with or without this
  change (T-1098). `check-repo.py`: passed; `cargo todo remap` of the changed files: done.
- The fleet takes it when its gateway is built again from `main` (COORD to podcrates, with the take of `v0.87.0`).

# T-1098: `serve --gateway approve:URL`: a keyless OpenSSH 9.6p1 client is let in without seeing the URL in the test

**Source:** the merge of T-1091 (2026-12-02): `serve_gateway_approve.rs` ran in a cloud container for the first time
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`a_client_with_no_key_is_told_the_url_and_let_in_once_approved` fails on Linux x86_64 with OpenSSH 9.6p1 (Ubuntu
24.04's) as the client: the login is granted and the command runs, but the client's stderr holds no approval URL
(the assertion `err.contains(URL)`). It fails the same with T-1091's change taken out. A person at a keyless client
who must approve before the grant would then see no URL, if the cause is in the gateway and not in the test.

## Premise

- `crates/podssh-ssh/src/server/gateway/handler_approve.rs`: a pending keyless login is told the URL as the
  instructions of a keyboard-interactive request with no prompt (`told`).
- OpenSSH 9.6p1's `input_userauth_info_req` (`sshconnect2.c`) calls `logit("%s", inst)` for a non-empty instruction,
  which LogLevel INFO prints to stderr.
- The test's stand-in service answers the first call of each method pending and grants each later `GET`.

## Approach

Run the test with `ssh -vvv` and the service's calls printed, to learn which: the gateway skipped the pending answer
(the first ask came as a `GET` and was granted at once), OpenSSH did not print the instruction, or the test read
stderr before the line came. Repair the gateway if a pending login can pass untold; else make the test's service
grant only after the URL was given.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_gateway_approve -- --nocapture
```

## Correction

2026-12-03. The cause is OpenSSH's, not the test's: with `-vvv` the test passed, and the client's log held the URL as
`debug1: input_userauth_info_req: kbd int inst: ...`. OpenSSH 9.6p1 as Ubuntu 24.04 ships it shows the instruction of a
keyboard-interactive step at a debug level alone, so a person at such a client with no key never saw the URL that
the gateway sent. The gateway was right in each step; the words did not reach the person.

## Done

2026-12-03: russh patch `0018-pending-banner.patch` (`Handler::pending_banner`, None by default, asked after each
keyboard-interactive step and sent as `SSH_MSG_USERAUTH_BANNER` before the step's answer, which RFC 4252 allows at any
time before the success); the approval gateway gives the words of a pending login, and of a refusal at the end of
its hold, as that banner too, beside the instruction (`handler_approve.rs`, `handler.rs`). `vendor/README.md`,
`Cargo.toml` and `AGENTS.md` name the eighteenth patch. Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1 at `LogLevel=INFO`:
`--test serve_gateway_approve`: 6 passed, `a_client_with_no_key_is_told_the_url_and_let_in_once_approved` among them
(it failed before); `--test serve_gateway_openssh`: 5 passed; `podssh-ssh --lib` and each `--test serve*` of
`podssh-cli`: 2,282 passed, 0 failed; clippy of the gate's packages with `-D warnings`: clean; rustfmt: clean.

# T-1101: `serve --revoked-keys`: the binary KRL of `ssh-keygen -k`

**Source:** the merge of T-1078 (2026-12-02)
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`--revoked-keys` reads a text list in the words of ssh-keygen's KRL spec and refuses a binary KRL (78), so a fleet
that keeps its revocations with `ssh-keygen -k` must keep a second list for serve.

## Premise

- `crates/podssh-ssh/src/server/revoked.rs` reads text lines alone; ssh-key 0.7.0-rc.12 has no KRL reader.

## Approach

A reader of OpenSSH's `PROTOCOL.krl` (the header, the sections of certificates by serial list, range, bitmap and key
ID, of plain keys and of SHA-1 and SHA-256 hashes, and the signature section skipped with a line), bounded in size,
each section refused whole when malformed; table tests against KRLs that `ssh-keygen -k` writes in the test.

## Decision

- **One set for both forms.** The text list and the KRL fill one `Revoked`: plain keys as their wire blobs (as
  krl.c keeps them, so a key type that ssh-key reads only as opaque still matches), SHA-1 and SHA-256 hashes of
  those blobs, and the certificate rules (serial ranges, key IDs) in a map keyed by the CA's blob, `None` for each
  CA. The text's `serial:` and `id:` go under `None`, its documented behaviour; a KRL keeps its section's CA. Lost:
  two sets side by side (two checks at each login, and a second idea of a revoked key).
- **The signature section is read past with a line, not refused.** OpenSSH's PROTOCOL.krl says 9.4 and later refuse
  a signed KRL, but krl.c at master (the code that sshd runs) reads past it (`case KRL_SECTION_SIGNATURE`: the
  second string skipped), and no part of sshd checks it. Each revocation of a signed KRL still holds, so passing it
  over cannot let a key in. Lost: refusing it (78), which would refuse a file that sshd takes.
- **Exactly krl.c's refusals, no more.** Serial 0 and a backwards range refuse (krl.c's `revoke_serial_range`); a
  bitmap is an mpint of at most 2048 bytes past a sign byte, not negative, not past 2^64-1; a critical extension
  refuses, one that is not is passed over with a line; trailing bytes refuse. Not checked, as krl.c does not: the
  order of hashes, an empty blob section, the KRL's flags. A key ID that is not UTF-8 is kept (lossy): ssh-key reads
  no certificate with such an ID, so it can match none, and dropping it would be the only way to lose one.
- **Bounds.** The file (either form) is read up to 16 MiB through a new `cache::read_own_bytes` (the checks of
  `read_own`: no link, a regular file, the owner and the mode, the bound also against a file that grows while read);
  at most 1048576 entries in all, each bitmap run one range, so a file cannot grow into more memory than it names.
  The text list's bound was the cache's 64 KiB; it is now the same 16 MiB.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib server::revoked
cargo test -p podssh-cli --lib serve_cert_files
cargo test -p podssh-cli --test serve_certificates
```

## Done

Drafted 2026-12-02 by a drafting agent; not run in the draft (nothing was built or run). Files:

- `crates/podssh-ssh/src/server/revoked.rs`: the one set, `Revoked::read` (KRL or UTF-8 text, 16 MiB), the text
  lines into blobs and hashes, `notes()`, the CA-scoped rules; the matching by blob, SHA-256 and SHA-1 of the plain
  key (a certificate's key, and its CA's).
- `crates/podssh-ssh/src/server/revoked_krl.rs`: the reader of PROTOCOL.krl.
- `crates/podssh-ssh/src/server/revoked_tests.rs`: the text lines (moved from `revoked.rs`, the KRL line changed),
  a serial and an ID of the text for each CA, `read` of a file of neither form and of one too large.
- `crates/podssh-ssh/src/server/revoked_krl_tests.rs`: a small KRL writer; `each_section_is_read_into_the_set`
  (each section and subsection kind, CA scope, bitmaps with a sign byte and two bytes, a signature and extensions
  passed over with their lines) and `each_malformed_section_refuses_the_krl` (26 forms, each named by section and
  subsection, the entry bound among them).
- `crates/podssh-ssh/src/server/revoked_openssh_tests.rs` (Unix): `ssh-keygen -k` writes a KRL of one CA (serials
  that its cost model writes as a list, a range and a bitmap, a key ID, `key:`, `hash:`, `sha1:`, `sha256:`) and
  one of each CA (`-s none`); the test checks that each section kind is in it, and that serve's set and `ssh-keygen
  -Q` agree on 22 probes, with the words of serve's line. "did not run" where no ssh-keygen is.
- `PodUtils/podssh:crates/podssh-relay/src/cache/own.rs` (`pod_core::files` since T-820), `cache.rs`: `read_own_bytes`, `read_own` over the same checks.
- `crates/podssh-cli/src/serve_cert_files.rs`: the file read as bytes, the notes said on serve's stderr; its test
  (a cut KRL named by its header, a signed KRL read with its line); `crates/podssh-cli/tests/serve_certificates.rs`
  (the cut KRL's words).
- The manual (`notes_serve_certs.rs` REVOKED, the row of `--revoked-keys` in `flags/serve.rs`) and `docs/cli.md`.

Results: not run in the draft.

- `cargo test -p podssh-ssh --lib server::revoked`: not run in the draft.
- `cargo test -p podssh-cli --lib serve_cert_files`, `--test serve_certificates`: not run in the draft.
- clippy and the manual's tests (the help, the parser and the manual against one table): not run in the draft.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1100, T-1101 and T-1103 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`, and with `podssh-cli/ts`: clean after `contains_key`, and a test's large enum allowed with why; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,687 passed, the failures the manual's rule of 25 words, `llms-full.txt`, the table of values that are no I/O error (two lines of `revoked_krl.rs`, ssh-key's encoding errors), and a test whose KRL cut short gave a whole format word (now two bytes of it), `job_far`'s three of the shell's `rm` stand-in, and T-1098; `podssh-cli --lib` then 1,463 passed. `podssh-ssh --lib server::revoked`: 6 passed, among them the reads of KRLs that OpenSSH's `ssh-keygen -k` wrote, which serve and `ssh-keygen -Q` judge alike.

# T-1102: `serve`'s forwards and its gateway: a window that grows, over a queue bounded in bytes

**Source:** the draft of T-1083 (2026-12-02): forwards and the gateway keep a fixed 512 KiB
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

T-1083 grows a session channel's window with the path, but a forward and the gateway keep 512 KiB: their bytes wait
in russh's queue of 100 messages, so a larger window there would stall the whole connection behind a slow target.

## Premise

- T-1083's Decision: `Window::fixed` for forwards and the gateway.

## Approach

A queue of serve's own for each forward, bounded in bytes, between russh and the target; then the forward takes
T-1083's meter and budget.

## Decision

2026-12-02, made with the draft.

**The queue.** `crates/podssh-ssh/src/server/inflow.rs`: for each forward, a task reads russh's channel at all times
(`take`) and puts each message into a queue of serve's own, bounded in bytes (`MOST`, 16 MiB, the cap of a window):
a semaphore of bytes beside an unbounded queue of messages, each message costing its bytes and 64 at the least
(`MSG_COST`), so that messages with no data are bounded too. The target's side takes from it, and a message's room
comes back only once the target took its bytes, not when it leaves the queue. The window opens as the target takes
the bytes (T-118's rule) with the growth that the meter asks for (T-1083): each forward takes `Window::growing`, and
`Window::fixed` is gone. So the bytes in the queue are at most the window (the client sends no more than it was
granted, and a grant follows a byte that the target took), and a client that keeps to its window never fills it:
russh's loop never waits on a forward. A client that sends past its window finds the queue full, and only its own
connection waits.

**The bounds.** One forward holds at most its window: 512 KiB, or up to 16 MiB once grown. A connection holds at most
the start of each of its channels (64 sessions and 256 forwards, 160 MiB, and the channels of its `-R`) and the
growth that they took, as before this entry. The process holds the start of each channel and 64 MiB of growth at
most (`TOTAL_GROWTH`), one budget for sessions, forwards and the gateway.

**The close.** The client's close ends the queue behind what waits: the target takes it, then the forward ends.
A target that does not take it within 5 s (`DRAIN_LIMIT`) is cut, so that no TCP connection outlives its channel
for long. Before, each message was written before the next was read, the close too, and a stuck write held the close unread.

**The gateway.** Its client's side already kept the bytes beside a write of the upstream in a backlog of serve's own
(`crate::io::beside`, T-923), bounded in bytes. That backlog is the queue: its bound grows from 2 MiB to a window's
cap (`CLIENT_ASIDE`), and the client's channel takes `Window::growing`. Each byte is counted as it comes from russh
(`Metered`), not as the pump takes it from the backlog, so the round trip is the client's. The other way, the
upstream's window toward the gateway is the gateway's own client's to the upstream, not serve's; it stays as it is.

- Lost: the bound of russh's queue (`channel_buffer_size`) raised past 100. It would hold a window's cap only in
  messages of 32 KiB, a client's choice; a queue in bytes holds it whatever the messages.
- Lost: a queue for each connection, shared by its forwards. One slow target would then hold the others' room, the
  stall that T-118 forbids.
- Lost: a budget of growth for each connection beside the process's. T-1083 has none for sessions; a connection
  that takes the whole 64 MiB is still bounded, and the others keep their start.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib -- server::inflow server::window
cargo test -p podssh-ssh --test serve_forward_window --test serve_forward --test serve_remote_forward --test serve_pressure
cargo test -p podssh-cli --test serve_forward_openssh --test serve_gateway_openssh --test serve_gateway_approve
cargo test -p podssh-cli --test serve_remote_forward --test man_page --lib man
```

## Correction

2026-12-02: the Premise misses a channel of `-R` (`forwarded-tcpip`, T-123), which serve opens toward the client
for `--publish-remote` and `--remote-listen`. serve's handler leaves the window of each channel to its reader
(`window_on_read` is true for each), and `remote_forward::Opener::open` gave russh's `ChannelStream`, which grants
nothing: so the client's service stopped after 512 KiB, the start window. The tests carried a banner alone. The
opener gives `Forwarded` now, a stream over the same queue whose reader grants each message once it took the whole
of it; the CLI's handler of the relay's node takes it.

## Done

Drafted 2026-12-02 (not built; each result not run in the draft until the merge runs it):

- `crates/podssh-ssh/src/server/inflow.rs` (new, with `inflow_tests.rs`): the queue bounded in bytes (`queue`,
  `Sender::push`, `Receiver::next`, `Held`), the task that reads a channel at all times (`take`), and the stream over
  the queue (`Reader`), with `Meters` for a channel's `Window` or a stand-in.
- `crates/podssh-ssh/src/server/channel.rs`: `Window::fixed` removed; each window grows (`Window::growing`).
- `crates/podssh-ssh/src/server/direct.rs`: `carry` reads the channel into the queue, writes it to the target and
  grants as the target takes it; `DRAIN_LIMIT` after the client's close. A guest's vsock (`direct_guest.rs`) goes the
  same way.
- `crates/podssh-ssh/src/server/remote_forward.rs`: `Forwarded`, the stream of a channel of `-R`, which
  `Opener::open` gives; `crates/podssh-cli/src/serve_forward.rs` takes it (`--remote-listen` takes it unchanged).
- `crates/podssh-ssh/src/server/gateway/pump.rs`: the client's side grows (`Window::growing`), counts each byte as it
  comes (`Metered`), and keeps up to `CLIENT_ASIDE` (16 MiB) beside a write.
- `crates/podssh-ssh/src/server/window.rs`: the module's words, with the bounds of a connection and of the process.
- The manual (`crates/podssh-cli/src/man/notes_serve.rs`): the slow client's paragraph; `docs/architecture.md`,
  "Limits": the window's row, and a row for what waits for a forward's target. `llms-full.txt` is to be written
  again from the binary at the merge.

Tests (not run in the draft, not run in the draft):

- `server::inflow` (unit): 2,000 messages of 0 to 4,000 bytes through a queue of 64 KiB come once each, in their
  order, and each is given back to the window once, whole; a full queue holds its sender until the target took an
  item's bytes, not only until the item left it; a sender that waits hears that the target's side is gone, and gets
  its item back; a row for each case of an item's cost (its bytes, 64 at the least, the whole queue at most), and 10
  empty messages fill a queue of 640 bytes; the stream grants a message only after its last byte, ends at the EOF
  and reads nothing past it; the channel's end is the stream's end after what waits.
- `crates/podssh-ssh/tests/serve_forward_window.rs`: a target that reads nothing of 32 MiB holds its forward alone
  (a second forward beside it echoes 1 MiB within 15 s; the client still waits), the resident memory grows by less
  than 8 MiB and the window's growth, and once the target reads, each byte comes in its order; over a path of 200 ms,
  a forward to a target that keeps up grows its window (`GROWTH` past 0), carries 16 MiB whole, and gives the growth
  back at its end (the time printed: the throughput's sanity); a channel of `-R` carries 4 MiB from the client's
  service to a reader that waits 500 ms first, then the other way.
- The existing: `serve_forward` (bytes both ways, the EOFs, the close, the bound of forwards), `serve_remote_forward`
  (the stream of `-R`), `serve_pressure` (T-118), and the CLI's tests against OpenSSH for forwards and the gateway.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1104, T-1105, T-1102 and T-1096 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`: clean after `Metered::wait` as an `async fn`; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,730 passed, the failures `job_far`'s three of the shell's `rm` stand-in and T-1098 alone. `server::inflow`: 6 passed; `--test serve_forward_window`: 3 passed (a forward to a target that reads nothing leaves a second forward beside it at 1 MiB within 15 s, memory within its bound; a forward over 200 ms grows its window and carries 16 MiB whole; a `-R` channel delivers 4 MiB to a slow reader, the stall that the Correction found).

# T-1106: A detached `serve NAME` ignores SIGHUP: `--detach`'s ready sets it ignored over serve's own handler

**Source:** the merge of T-1076 (2026-12-02): its test of `serve reload` against a detached `serve NAME`
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh serve NAME --detach` (and each restart under `--restart`) catches SIGHUP to read its keys again (T-855), then
says ready; the ready of a detached run sets SIGHUP's action to ignored, which replaces serve's handler. A reload of a
detached serve (`kill -HUP`, `podssh serve reload NAME`) then does nothing, with no line: a revoked key stays.

## Premise

- `crates/podssh-cli/src/detach/child.rs` (`leave`): `libc::signal(libc::SIGHUP, libc::SIG_IGN)` after `setsid()`,
  whatever the action was.
- `crates/podssh-cli/src/serve_keys.rs` (`Hangups::start`): serve NAME's handler, installed on the relay road before
  its first `online` line, which calls the ready.

## Approach

Ignore SIGHUP only where its action is still the default; a handler that the run installed stays. After `setsid()`
the run has no terminal whose hangup could reach it, so nothing else needs the ignore.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_service a_detached_serve_comes_back_after_a_kill_takes_each_reload_and_stops
cargo test -p podssh-cli --test detach --test node_detach --test node_restart
```

## Done

2026-12-02: `leave` sets SIGHUP ignored, then puts back an action that was not the default. Linux x86_64, Rust 1.99.0:
`--test serve_service`: 6 passed (it failed before: the log held no line of the reload); `--test detach`, `node_detach`,
`node_restart`, `detach_scope`: 9, 8, 2 and 2 passed; `podssh-cli --lib`: 1,479 passed.

# T-1110: `--run-as nobody` on macOS: "/etc/passwd has no entry of nobody", where the entry's uid is -2

**Source:** the gate of `df6c729` (2026-12-03, run 47002364861), job `macos`: `tests/serve_service.rs`
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

macOS writes its `nobody` in `/etc/passwd` with the uid and gid -2, which the C library's `getpwnam` gives as
4294967294. podssh read each id as a u32 alone, so it passed the entry over and said that the file has no entry of
`nobody` (69): a line that is not true. The test of serve's system unit took the entry, and failed on macOS.

## Premise

- `crates/podssh-cli/src/node_install/system.rs` (`account_in`): `fields[2].parse().ok()?`, a `u32`.
- `crates/podssh-cli/tests/serve_service.rs` (`the_unit_of_serve_names_its_file_of_variables_and_a_system_unit_the_runtime_directory`):
  the first `nobody` whose uid is not 0.

## Approach

Read an id as the C library reads it: a negative id of 32 bits wraps to its `u32`; an id past 32 bits, or a word, is
no entry. The test computes the runtime directory's uid the same way.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib node_install::system
cargo test -p podssh-cli --test serve_service
```

## Done

2026-12-03: `system::id` reads an id as `getpwnam` does; `a_passwd_entry_is_read_as_the_c_library_reads_it` takes
macOS's `nobody` (-2 is 4294967294), a uid past 32 bits and a word (none). Linux x86_64, Rust 1.99.0: `--lib
node_install::system` 14 passed; `--test serve_service` 6 passed. The gate's `macos` job at `bb30d38` (run
47031408149): passed.

# T-1117: serve's documents and lines that the outside pass found untrue

**Source:** the black-box pass of 2026-12-03 (the session's features; the binary and the documents alone)
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

- F3: the manual says podssh ssh reaches `serve --stdio` through its ProxyCommand; podssh ssh runs no ProxyCommand
  (64 on the command line, 78 in ssh_config) and `--carrier exec:` is node://'s alone. OpenSSH's works.
- F9: `podssh ssh -W ... node://NAME` says "not implemented yet" and exits 64; EXIT STATUS gives 70 to "not
  implemented yet", and serve's text says -W cannot go with it.
- F11: the user unit of `--print-unit` leaves out ProtectKernel*, ProtectClock, ProtectHostname and
  ProtectControlGroups, which the manual says it keeps (the `--system` unit has them); the unit's comment holds
  "(T-1074)", a reference of the record; a second `serve NAME` of the same host does not see the first's lock and
  retries the relay's 409 for about 45 s, then 69; doctor's FAIL of a pair on the user's own CA suggests a proxy that
  re-signs TLS where no proxy is set.

## Premise

- `crates/podssh-cli/src/man/notes_serve*.rs`, `node_install/`, `ssh/` (-W with node://), `doctor/`, `serve_node.rs`.

## Approach

Each document made true, or the behaviour made to match it: the manual's ProxyCommand sentence names OpenSSH's (and
the way podssh ssh reaches a local serve); -W through a node a usage error's words, or 70; the user unit's list said
as it is (a user unit cannot set the kernel's protections) or the protections added; no record reference in a unit;
the lock of serve NAME taken before the relay; doctor's hint of a re-signing proxy only where a proxy is set.

## Decision

2026-12-03, made with the draft.

- **F3: OpenSSH's ProxyCommand alone.** podssh ssh runs no ProxyCommand (`ssh/options.rs`, 64 on the command line,
  78 in ssh_config), so the manual's first paragraph of serve names OpenSSH's, and gives podssh ssh's two ways to a
  serve: `serve --listen` with `podssh ssh --direct -p PORT user@127.0.0.1` (the road of
  `tests/serve_certificates_client.rs`), and serve NAME as node://NAME. Lost: a ProxyCommand in podssh ssh, a new
  feature against rule 3 and the ruling that refuses it.
- **F9: a usage error's words, 64.** The ruling of T-084 (2026-10-09, `TODO/reverse.md`, item 4) refuses `-W` with a
  node by name (64), and the manual says that -W cannot go with a node. No entry plans it: the node, not the client,
  sets what it dials, and `podssh pipe - node:NAME` carries that TARGET. So the words change, not the code: `-W cannot
  go with a node as the destination: the node sets its TARGET (podssh pipe - node:NAME)`. The iroh road and the DERP
  road said the same in "not implemented" words; each says "cannot go with" now (64, as before). Lost: 70 with "not
  implemented yet", which would promise work that no entry holds and change a code that scripts read.
- **F11 (a): the manual made exact, no line added.** `pod-unit` gives a user unit the lines of seccomp alone
  (`Need::Seccomp`): a user manager sets ProtectKernel*, ProtectClock, ProtectHostname and ProtectControlGroups only
  in a user namespace, which some hosts refuse. PrivateUsers would make one, but it maps each other account to nobody
  in each session (sudo, file owners), which serve's sessions must not lose. The manual says that the system unit keeps
  the five and a user unit RestrictRealtime alone; a test pins both units against `SERVE_KEPT` and `Need`.
- **F11 (b):** `SERVE_RELAXED`'s reasons are comments of the unit: their "(T-1074)" and "(T-698)" are gone, and a test
  finds no id of the record in either unit. No other string of `node_install/` names one.
- **F11 (c): a lock of the run, apart from the reload's.** serve NAME holds `serve/NAME.run` in the cache
  (`serve_reload::claim`) from before `serve::run`, so before each road; a second run ends at once with 75 and the
  holder's pid (75 as a second `--detach-name` of a run). The lock of reload (`serve/NAME.lock`) stays where it was,
  taken once SIGHUP is caught: a reload that found a lock before that would end the run. `.run` and `.lock` never
  meet for two NAMEs. Not taken: by a reaper (its child takes it), by the parent of `--detach` (its child does), and by
  the next binary of an upgrade on Windows (`handed_by_parent`, its parent holds it); an execve upgrade closes the
  descriptor and takes it again. Under `--restart`, 75 is not final, so the supervisor waits for the first to end. A
  lock that cannot be had is one line, and serve goes on (as `node_install::lock`). Lost: the reload's lock taken at
  the start (a reload's SIGHUP before the handler would end serve), and a 409 read as "another serve" (it also means a
  connection that the relay still holds).
- **F11 (d):** the hint is `pod-tls`'s (podcrates, taken), so doctor rewrites its line where it knows more:
  `doctor::pairs::issuer_words` keeps the proxy's words where a proxy is set for the relay (or the variable cannot be
  read), and with none names the CA that signs the relay's certificate, in the file of --ca-file, SSL_CERT_FILE or
  CaFile when one was given. A change of `pod-tls`'s own words, for each consumer, is podcrates' (not asked: the
  words are true where a proxy is set).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test serve_service --test node_install --test man_page
cargo test -p podssh-cli --lib doctor:: man::
```

## Done

Drafted 2026-12-03 (UNVERIFIED: nothing was built or run by the drafting worker but `python3 scripts/check-repo.py`,
which passed):

- F3: `crates/podssh-cli/src/man/notes_serve.rs`, the first paragraph.
- F9: `crates/podssh-cli/src/ssh/node.rs`, `ssh/iroh.rs`, `ssh/derp.rs` (the words of -W); a row of
  `tests/node_copy.rs` (`ssh -W 127.0.0.1:22 node://tester@lab`: 64, "-W cannot go with a node").
- F11 (a), (b): `crates/podssh-cli/src/man/notes_unit.rs` (serve's paragraph);
  `node_install/system_text.rs` (`SERVE_RELAXED` without ids); `node_install/serve_tests.rs`,
  `each_unit_of_serve_keeps_what_the_manual_says_and_names_no_entry`.
- F11 (c): `crates/podssh-cli/src/serve_reload.rs` (`claim`, `claim_in`, `run_path`, a unit test),
  `serve_service.rs` (the call), the manual (`notes_serve.rs`, serve NAME's paragraph; `data.rs`, the row of 75),
  `docs/cli.md` (serve reload's paragraph); `tests/serve_node.rs`: a second `serve lab` while the first is online ends
  with 75 within 10 s, its line "serve lab runs already" and no 409.
- F11 (d): `crates/podssh-cli/src/doctor/pairs.rs` (`issuer_words`, its table test).

To run at the merge (UNVERIFIED):

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib serve_reload:: node_install:: doctor::pairs man::
cargo test -p podssh-cli --test node_copy --test serve_node --test serve_service --test man_page
cargo todo remap docs/cli.md   # and each source file above that an entry cites at a line
python3 scripts/check-repo.py
```

The manual changed: `llms-full.txt` and each copy of the manual that the gate compares are to be written again from
the binary at the merge.

Merged 2026-12-03 (Linux x86_64, Rust 1.99.0). At the merge: `doctor/pairs.rs`'s tests moved after its last item
(clippy). Clippy of the gate's packages and of `--features podssh-cli/iroh-test`: clean; `podssh-cli --lib` 1,519
passed (`serve_reload::`, `node_install::`, `doctor::pairs`, `man::` among them); `--test node_copy` 3, `--test
serve_node` 6 (a second serve lab ends at once with 75, never after the relay's 409), `--test serve_service` 6,
`--test node_install` 6, `--test doctor_sshd` 2, `--test man_page` 12, `--test io_error_lines` 6: passed. Planted:
`serve_reload::claim` that takes no lock fails `serve_node`'s second run, and the test passes on the code. Each
UNVERIFIED above holds by these runs.

# T-1127: A refused start of serve says it listens or prints start lines; `net take DIR` is 65; a node with no pair makes `client.key`

**Source:** the outside black-box pass of 2026-12-04 (the binary and the documents alone), findings 11, 15 and 16
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

- Finding 11: `podssh serve --listen P` with no authorized key, or with `--authorized-keys` naming a directory or a
  missing file, first says `listening on 127.0.0.1:P: ... the authorized keys guard each login`, then refuses with 78.
  `podssh serve Srv`, a NAME that is no label, says three start lines (the helper's mode, the capabilities, the cgroup)
  before its refusal with 64, where 64 means that podssh did nothing.
- Finding 15: `podssh net take DIR` exits 65 with "Is a directory"; the manual puts the FILE of take that is missing or
  cannot be read under 66.
- Finding 16: `podssh ssh node://lab.` with no stored pair makes `client.key` before it says "no pair is stored".

## Premise

Read, at `8b37636d5`:

- serve forks its helper and says its mode (`crates/podssh-cli/src/serve.rs:230`), binds each listener
  (`crates/podssh-cli/src/serve.rs:236`), and `bind` says the line that it listens at once
  (`crates/podssh-cli/src/serve_listen.rs:188`). The capabilities' line comes at the drop
  (`crates/podssh-cli/src/serve.rs:246`); the keys are read after it (`crates/podssh-cli/src/serve.rs:259`), and their
  refusal is 78 after the line that keys guard each login.
- `serve_node::check` (`crates/podssh-cli/src/serve_node.rs:91`) checks only that a node's flag has NAME. NAME itself
  is checked by `node_serve::no_road` from `before_key` (`crates/podssh-cli/src/serve_node.rs:122`), called after the
  probe of systemd (`crates/podssh-cli/src/serve.rs:341`, `crates/podssh-cli/src/serve.rs:350`); so are `--iroh` with
  a tunnel of Cloudflare's and `--revoked` with `--no-e2e`, two refusals of the words (64).
- `net take` reads FILE with `sign::read_file`, whose every failure is 65
  (`crates/podssh-cli/src/net/mod.rs:340`), a read that failed among them; the manual's row of 66 names "the FILE of
  take ... is missing or cannot be read" (`crates/podssh-cli/src/man/data.rs:60`).
- `ssh`'s pair road loads or makes this client's key (`crates/podssh-cli/src/ssh/node.rs:232`) before it looks the pair
  up (`crates/podssh-cli/src/ssh/node.rs:239`). `reach`, the copies' road, already takes the pair first, and so do
  `operator` and `proxy node://NAME` (`operator::prepare`).

## Approach

1. serve's line that it listens: `Bound` keeps each bind's lines, and `serve_listen::run` says them first, once the
   keys, the host key and the rest of the start were read. The bind stays first (see Decision).
2. serve NAME's words: `serve_node::check` checks NAME with `pairs::check_label`, and makes the two refusals of the
   flags that `before_key` made; `run` and `serve_service::usage` call it before the helper.
3. `net take`: FILE is read by `take` itself, 66 for a read that fails (a directory among them), and parsed by
   `sign::of_bytes`, 65 for a document that is no net's, as `policy` and `gateway set` read their files.
4. `ssh node://`: the pair first in `ssh::node::connect`, then the channel's key.
5. Tests: one table of serve's start refusals (the binary), with the line of each and what comes before it; unit tests
   of `check` and of `Bound`'s lines; a row of `net take` for a directory and a missing file; a run of `ssh node://` with
   no pair that leaves no key file in the scratch home.

## Decision

2026-12-04, made with the draft.

- **The bind stays before the keys; its line moves.** The manual says that each bind comes before the drop of the
  capabilities (a port under 1024) and that serve gives up each capability before it reads a file
  (`notes_serve_listen::BIND`, serve's first paragraph). Reading the keys before the bind would read a file while
  holding a capability, against both. So the bind stays the probe, and its line waits for `serve_listen::run`, after
  each check of the start: the keys, the policy, the audit log, the code file, the shell, the message of the day and
  the host key. A refusal after the bind (78) then says no listener. A failed bind still says its line at once. Lost:
  the keys before the bind (above); a line of the bind and a second one that serves (two lines for one fact).
- **Each refusal of the words before the start's lines.** 64 means that podssh did nothing, so NAME and the two pairs
  of flags are checked in `check`, before the helper forks. Left as it is: a `unix:PATH` that is no socket, 64 at the
  bind, after the helper's line, as only the bind finds it (`pipe`'s listener); said here, no change.
- **`net take`: the read is 66, the `.sig` beside it stays 65.** FILE that cannot be read is the row of 66. A document
  with no signature in it and no readable `FILE.sig` is a document that is not signed, 65, as before. A file larger
  than a document is 65 too, as `policy` and `gateway set` say it.
- **The pair before the key on the pair's road alone.** The race of roads (`roads::ride`) already looks the pair up
  first, and goes on with no pair where another road may reach the node: there the key is needed. A carrier's road
  (`ssh::carried`) loads the key before it starts the carrier's program; the carrier's text is checked at the command
  line, so no refusal of the words comes after the key, and the start of a program before a key is the worse order.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib serve_node:: serve_listen::
cargo test -p podssh-cli --test serve_start_refusals --test channel_cli --test net --test serve_node --test serve_listen_openssh
cargo test -p podssh-cli --lib man::
python3 scripts/check-repo.py
```

## Done

Drafted 2026-12-04 (nothing was built or run by the drafting worker):

- Finding 11: `crates/podssh-cli/src/serve_listen.rs` (`Bound::said`, said by `run`), `serve.rs` (a comment);
  `serve_node.rs` (`check` takes NAME's label and the two refusals of the flags; `before_key` keeps the reads);
  `serve_node_tests.rs` (the refusals from `check`, a table); `serve_listen_tests.rs` (each bind's line kept);
  `tests/serve_start_refusals.rs` (new: 64 with serve's one line, 78 after a bind with no line that it listens).
- Finding 15: `crates/podssh-cli/src/net/mod.rs` (`take` reads FILE, 66), `net/sign.rs` (`read_file` is `of_bytes`);
  `tests/net.rs` (a directory and a missing file: 66, named, no "os error").
- Finding 16: `crates/podssh-cli/src/ssh/node.rs` (`connect`: the pair, then the key); `tests/channel_cli.rs`
  (`ssh node://nopair`: 255, "no pair is stored", no `*.key` under the scratch home, no pin).
- The manual: `notes_serve_listen.rs` (BIND: the line comes after the keys and the host key) and `notes_serve.rs`
  (serve NAME: a NAME that is no label is 64 before any line); `llms-full.txt` written again by hand at width 79
  (the merge wrote it from the binary with `podssh man --llms full`).

Merged and run 2026-12-04 by the main session (Linux x86_64, Rust 1.99.0): `cargo test -p podssh-cli --lib` 1535
passed, 1 ignored (`serve_node::` and `serve_listen::` among them, 61 tests of `serve_`); `--test
serve_start_refusals` 1, `--test channel_cli` 6 (`ssh node://nopair` 255 under `PODSSH_OFFLINE=1`, no key file, no
pin), `--test net` 13, `--test serve_node` 6 and `--test serve_listen_openssh` 1 passed. Two rows failed at first, in
`each_refusal_of_name_s_words_comes_from_the_check_of_the_start` and `serve_start_refusals`: a NAME of 129 characters
expected "longer than 128 characters", pod-core's words, which T-1123 replaced by the cause; each row now expects
T-1123's `it has 129 characters, 128 at most`, and passes. Clippy (`-D warnings -A clippy::collapsible_if`) and
`cargo fmt -p podssh-cli -- --check` clean. `llms-full.txt` written again from the binary (`llms.txt` did not
change). `cargo todo remap` moved the citations of each changed file; this entry's Premise reads at `8b37636d5`, and
T-1027's `ssh/node.rs` citation, which reads at `9574133`, moved with the code it names. The planted defects wait for
the release checks (Q88).

# T-1162: `podssh up`: one command that makes a host a node of the net, as a service, with no sshd and no tailscaled

**Source:** GitHub #396 (`podssh up`, the product issue of the owner's pass of 2026-12-07, P1), milestone M1
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The owner's goal is one static binary on every machine: `podssh up` on a host (a service, with no sshd, no tailscaled
and no setup scripts) and `podssh ssh NAME` on a client. Today the host's side is `podssh serve NAME` with its flags
(`--install`, `--net-url`, `--net-owner`, `--allow`), and the user assembles them.

## Premise

- Read: `serve NAME --install` makes the run a service of this user, as a probe finds one: a user unit, a LaunchAgent
  or a crontab line, with no token in it (`crates/podssh-cli/src/flags/serve.rs:203`; the unit by `pod-unit`,
  `crates/podssh-cli/src/node_install/mod.rs`).
- Read: the net's document gives names, tags and a policy (T-429, `crates/podssh-cli/src/net/doc.rs`), and a node reads
  it with `--net-url` and `--net-owner` (rule 2, exception 9, of `AGENTS.md`).
- Read: no verb `up` exists (`crates/podssh-cli/src/flags.rs` lists the verbs).
- The measured baseline in the issue (lab-a, the same relay): podssh client with serve, 1062 ms for the handshake and
  77.6 ms for an echo; OpenSSH with serve, 1270 and 89.5; OpenSSH with sshd, 1375 and 85.2. Not measured here.

## Approach

1. A verb `podssh up [--service] [--name NAME] [--tag TAG] [--allow FILE]`: create or load the identity (the node key
   beside the cache), read the net document (the owner's URL and key come from an invitation, T-429's `join`), start
   serve's roads for NAME with the net's policy as the door, and with `--service` install the unit and enable it.
   It is `serve NAME --install --net-url ... --net-owner ...` with defaults, in one place: no new server code.
2. At most one settings file; everything else has a default. A flag that `serve` has and `up` does not stays on
   `serve`.
3. `podssh up` prints, one line each: the name, the roads that are on, and where the unit is.
4. The manual (`podssh man`) and `docs/mesh.md` name the verb; the verb is new, so its row is added to the tables of
   `crates/podssh-cli/src/flags.rs` and the manual's pages (`crates/podssh-cli/src/man/`).

## Decision

`up` is a thin verb over `serve`, so that it adds no second path to the server. Lost: a separate daemon with its own
configuration file (a second thing to keep right beside `serve`, and the goal says one config file at most).

- NAME is required. Lost: a default from the host name (it need not be a member's name, and a wrong default would
  start a node that no document names) and a default from the member whose key is this host's (a read of the node's
  key before the net is read, which T-1163's lookup and the key files do not give yet; a later entry may add it).
- No `--tag`. Lost: a flag that writes a tag at the node: the tag is the owner's, given in the net's policy
  (`net/tag.rs`), and a host that named its own tag would be a host that gives itself a door.
- `--derp` is on by default, so that `up` needs no `podssh relay pair`. Lost: the pair's road alone (it needs a pair
  made first, the step that `up` is to remove).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib flags
cargo test -p podssh-cli --test serve_service
```

- `up --service --print-unit` prints the unit of `serve` for the net's name; `up` with no net says what is missing in
  one line (exit 64); the verb is in the help, the man page and the flag tables (the checks of `cargo todo check` and
  the man-page tests pass).

## Done

2026-12-09.

- `crates/podssh-cli/src/up.rs`: `UpArgs` and `run`. NAME (the word or `--name`, never two that differ) is checked as
  a pair label; the net is checked with `net::remote::plan_with` (flags, then `NetUrl` and `NetOwner`) or a document
  held; with neither, one line and exit 64. `serve_of` builds the `ServeArgs` of `serve NAME`: the net's flags,
  `--derp` (a road that needs no pair), `--allow`, and `--service` as `service.install` (`--print-unit` is serve's own
  flag and goes with no install there, so a run that prints installs nothing). The run says its name and its roads on
  stderr, then goes to `serve_service::run` (or to `node_install::print::serve` for `--print-unit`): no second path to
  the server. Unit tests in the file are table-driven (the refusals, the net from each place, the unit flags).
- `crates/podssh-cli/src/flags/up.rs` (the rows), the `up` row of `VERBS` in `flags.rs` (two rows of `cp` and `mv`
  joined to one line each so that the file stays at 500 lines), the group "An SSH server here" in `flags/groups.rs`,
  the positional NAME (id `label`) in `positionals.rs`, the usage tail in `help.rs`, `Parsed::Up` in `parsed.rs`,
  `tree.rs` and `dispatch.rs`, `pub mod up` in `lib.rs`, "up" in `DISPATCHED` of `tests/flag_table.rs`.
- The manual: `man/notes_up.rs` (five paragraphs, each sentence 25 words or fewer), registered in `man/mod.rs` and
  `man/notes.rs`. `docs/mesh.md` names the verb (section 3).
- `crates/podssh-cli/tests/up.rs`: the refusals (64, one line, nothing on stdout), the printed unit (the same for the
  word NAME and `--name`, with `--net-url`, `--net-owner` and `--derp`), and the verb in `--help`.

Run:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib up::
cargo test -p podssh-cli --lib flags
cargo test -p podssh-cli --lib man
cargo test -p podssh-cli --test up
cargo test -p podssh-cli --test flag_table
cargo test -p podssh-cli --test serve_service
cargo todo check && python scripts/check-repo.py
```

Results (2026-12-09, Linux x86_64): `cargo test -p podssh-cli --lib` 1564 passed (`up::` among them); `--test up
--test flag_table --test serve_service --test man_page --test serve_install` passed; clippy as the gate runs it (the
lead fixed two types of the draft's tests). UNVERIFIED: that the DERP road with no pair and a net's policy as the door
serve a client from end to end, and the installer's lines on a real host (T-1164 measures both). A NAME taken from
this host's key is T-1181.

Choices that the entry did not settle are in its `## Decision`.

# T-1164: The proof of `podssh up` on a fresh Debian host: the service, the reboot and the latency

**Source:** GitHub #396 (`podssh up`, the product issue of the owner's pass of 2026-12-07, P1), acceptance of M1
**Category:** measurement
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The acceptance of the first milestone of `podssh up` is a run on a fresh host, which no test of this repository does.

## Premise

- The bar, from the issue: one command installs and starts the service; `systemctl status` is healthy; no sshd and no
  tailscaled is installed; from a second host `podssh ssh worker-1` reaches a shell in under 1.5 s on the lab
  profiles; the service survives a reboot and the client reconnects with no step.
- `scripts/pod-lab-serve-lane.sh` is the lane of serve on `pod-lab`'s profiles (T-791), and `scripts/cloud-setup.sh`
  prepares a Linux host.

## Approach

After T-1162 and T-1163: a run in `pod-lab` (Debian 13, systemd 257) of the issue's four lines, the numbers in
`docs/STATUS.md`. A reboot test needs the lab's machine to restart; where it cannot, the run says so.

## Prove

```sh
sh scripts/pod-lab-serve-lane.sh
```

The four lines of the acceptance, with the time of each: measured 2026-12-09 (`## Done`).

## Start condition

T-1162 and T-1163 are done.

## Done

Done 2026-12-09. The first run, on the fleet's test machine of #407 (Debian 13, systemd 257, an xl container; podssh at
`f0acfb7`, a debug build), the client this cloud session's host, both behind their own egress:

1. `podssh net join --token-file` then `podssh up worker-1 --service`, as the user `user`: one user unit, enabled and
   started, lingering on (`systemctl --user status`: active, running). The box has an sshd and a tailscaled of its
   own (the fleet's setup); the unit uses neither.
2. `podssh ssh user@worker-1 -- 'echo ...'` over the DERP road (Tailscale's tailcat fleet): 1233, 1333, 1383, 1407,
   1475 and 1676 ms for the whole command, its shell answer included; five of six under 1.5 s. It needed two steps
   that the bar does not allow: the owner's `podssh net add worker-1 KEY --derp-ticket ...` (T-1188), and a restart
   of the unit after the key was added to `authorized_keys` (T-1189).
3. `kill -9` of the unit's process: systemd started it again in 5 s (`NRestarts=1`), and the client came back with no
   step in 1300 to 1358 ms.
4. The reboot: not run there (a container cannot restart).

The second run, on a VM of the fleet (#418: Debian 13.8, systemd 257.13, 2 vCPU, 2.5 GB; podssh at `ea0308a`, a release
build with glibc), the client this cloud session's host, both behind their own egress:

1. The owner's `net init` and `net mint-token worker-1 --token-file` here; the token to the VM by stdin; `net join
   --token-file` (0) and `podssh up worker-1 --service` (0): `pod-agent-serve-worker-1.service`, enabled and started.
   Two steps that the bar does not allow: the owner's `net add worker-1 KEY --derp-ticket ...` (T-1188, blocked on
   podcrates), and lingering, which `up` left off (T-1207, filed): the unit stopped at the user's last logout until
   `loginctl enable-linger` (as the user, no sudo: 0). The client's key is a member of the net (`net add laptop`), so
   no line in `authorized_keys` was needed.
2. `podssh ssh user@worker-1 -- 'echo ok'`, the whole command: 1138, 857, 900, 1326, 874 and 1128 ms, each under 1.5 s.
3. The reboot (the fleet's `reboot`): the box booted at 13:30:54 and the unit was active at 13:30:59, before any login
   (`NRestarts=0`, a new pid). The client's first try after the boot, with no step: 1218 ms; then 1207, 1129, 1129,
   1225, 1127 and 1163 ms. After a stop and a start of the unit: 1411 ms.
4. Found: with the unit stopped, `podssh ssh worker-1` waited on the DERP road for 110 s with no line (T-1208, filed).

The bar holds once T-1207 turns lingering on (its Prove repeats the logout and the reboot) and T-1188's ticket comes
with the join.

# T-1175: A neutral unit name by default, and `doctor` says what a prober sees of the relay

**Source:** GitHub #400 (defaults that look like a web app: cover site, ECH, padding, neutral names; part of `podssh up`, P2) and its comment (required: a neutral process title and unit name; `doctor` reports what a prober sees; no claim of stealth)
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The unit that `--install` writes, its file and its description name `podssh`. The owner asks neutral names by default
and a `doctor` that reports what a prober sees of the relay host: the status and the headers of the cover, the ALPN
and the ECH state. The comment on the issue adds that the relay's name has `ssh` in it and its `/` is a markdown
protocol page, so the endpoint is the bigger tell.

## Premise

- Read: `serve NAME --install` writes a user unit, a LaunchAgent or a crontab line named for the run
  (`crates/podssh-cli/src/flags/serve.rs:203`), by `pod-unit` (`crates/podssh-cli/src/node_install/mod.rs`).
- Read: the cover site is a flag of the role, `--cover DIR` (`crates/podssh-cli/src/flags/relay.rs:115`), off by
  default; the default relay's hostname and `/` are the deployment's, which podcrates owns under its ruling "Relays"
  (PodUtils/podcrates#312). A neutral hostname and a cover page there are asks to it, not changes here.
- The process title is T-1157; the client's shape and ECH are T-1173.

## Approach

1. The unit's name and description are neutral by default (`pod-agent` and the label), `--unit-name` changes them; the
   files that the manual lists (FILES) are renamed in one table and the old names are read for an upgrade.
2. `doctor --probe HOST` makes one request as a prober would, with no token: the HTTP status, the headers, the first
   line of the body, the ALPN and whether ECH was offered, and prints them; it says in one line that a TLS-terminating
   box still sees what the edge sees.
3. A COORD issue `(to podcrates)` asks for the neutral relay hostname (the current name kept as an alias) and the cover
   page at `/` by default for the deployment.
4. The docs say plainly that none of this is invisibility.

## Decision

Items 2 and 4 are done in the change of 2026-12-09; item 1 is drafted (UNVERIFIED, below); item 3 is not, and the entry
stays open for it.

- Item 1, the names. The neutral stem is `pod-agent`, the word of a detached run's default process title (T-1157):
  the unit `pod-agent-VERB-NAME`, the label `dev.pod-agent.VERB.NAME`, the description `pod-agent VERB NAME`, one
  table in `crates/podssh-cli/src/node_install/names.rs` that the code, the manual's FILES and the tests read.
  Alternatives that lost: `podssh-VERB-NAME` kept (the owner asked neutral names); a name with no stem at all, as
  `node-NAME` (it meets a unit of another program more often, and says less of what the unit is to its own user).
- The mark in the unit's first comment (`# Written by podssh VERB.`) and the binary's path in its command stay: the mark
  is how `--install` and `--uninstall` know a unit of their own and refuse another's (`pod-unit`), and the manual says
  that a neutral name hides nothing from one who reads the file. Alternative that lost: a neutral mark, which would
  need each older mark kept beside it and would claim more than it gives.
- `--unit-name UNIT` is taken by `node` and `serve`, with `--install`, `--uninstall` and `--print-unit` (64 with
  none of them), for the unit, the label, the task and the description. Alternatives that lost: all four verbs (`ssh`
  and `pipe` parse through `SshArgs`, whose table is OpenSSH's, and they carry the typed words into the service's
  command, so a second flag would have to be stripped there too; they keep the neutral names, which is what the owner
  asked); `up` (a thin verb over serve: it keeps the default); a setting of the settings file (a name is one service's,
  not the host's).
- The state directory of a system unit is `/var/lib/pod-agent-VERB-NAME` whatever `--unit-name` says: root makes that
  directory the user's (`chown`, 0700), and a name of one's own could name another program's (`--unit-name dpkg`).
- A name that a unit of another has where this one would hide it is refused (78) before anything is written: a user
  unit beside `/usr/lib/systemd/user/NAME.service` and the other places of systemd's user units, a system unit beside
  `/usr/lib/systemd/system/NAME.service` and its kin, a LaunchAgent beside `/Library/LaunchAgents/LABEL.plist`. A
  unit file of another program in the unit's own place was refused already (`pod-unit`, 78).
- `--install` first removes the units of the other names of the same service: the old names (`podssh-VERB-NAME`,
  `dev.podssh.VERB.NAME`, and for a system unit `/var/lib/podssh-VERB-NAME`) and, under `--unit-name`, the neutral
  ones; beside the new unit, either would start the same run. `--uninstall` removes the unit of its names and each
  other. A unit of an earlier `--unit-name A` installed again as `B` is not found: `--uninstall --unit-name A` first.
  Alternative that lost: a record of the name in the file of variables, read by `--uninstall` (a second meaning in a
  file that `--env-file` parses; a later entry if a tester asks).
- Item 3 is a COORD issue `(to podcrates)`, opened by the lead, not by a draft: the neutral relay hostname (the
  current name kept as an alias) and the cover page at `/` by default for the deployment, GitHub #400 and COORD-170
  ask 3.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test node_install
cargo test -p podssh-cli --lib doctor
cargo test -p podssh-cli --lib node_install::
cargo test -p podssh-cli --lib serve_service
cargo test -p podssh-cli --test serve_install --test serve_service --test man_page --test flag_table
```

- The unit that `--install` writes holds no `ssh` in its name, its description or its command line's title; a table
  test of the probe's report on a stand-in with a cover and one without.
- A unit of the old name is removed by `--install` (`serve_install`, `the_units_of_the_other_names_go_...`), a name of
  `--unit-name` names the unit and is removed by `--uninstall` with it, and a name that would hide another's unit is
  refused (78).

## Correction

The Decision of 2026-12-09 said that `podssh update` and a reload find a node's unit by its name in
`crates/podssh-cli/src/node_upgrade/state.rs`. They do not: `state.rs` holds the bytes that a node hands to the binary
after it, `podssh update` signals the runs of `--detach` by their records, a unit's node takes the new binary by a
`systemctl kill` of its user (`crates/podssh-cli/src/man/notes_upgrade.rs`), and `serve reload NAME` finds its run by
the lock `serve/NAME.lock`. No code but `--install`, `--uninstall` and `--print-unit` reads a unit's name, so no
reader of the old name is needed there.

## Done

Done 2026-12-09, Linux x86_64. Item 2: `podssh doctor --probe HOST[:PORT]` (`crates/podssh-cli/src/doctor/
probe.rs`): one request for `/` with no token through `HTTPS_PROXY`; the lines `probe`, `probe headers`, `probe
body`, `probe tls` (ALPN, offered `http/1.1` alone) and `probe ech`, and `probe note` that says a TLS-terminating box
sees what the edge sees and that nothing here is invisibility. It is a mode of its own after this host's section, as
`--hop` is, and is 64 with `--hop`, `--stream` or `--tier`. The flag row is in `DOCTOR_FLAGS`, the manual's note is
`DOCTOR_PROBE` (`crates/podssh-cli/src/man/notes_doctor.rs`). Tests: `doctor::probe::tests::
a_target_is_a_host_and_a_port`, `the_report_names_the_status_the_headers_and_the_first_line` (a stand-in with a
cover, one with the markdown page, and a non-HTTP answer), `a_long_value_is_cut_and_a_missing_head_end_gives_no_body`.
Measured: `cargo test -p podssh-cli --lib doctor::probe` (the three tests above), `--test doctor`, `--test
man_page`, `--test flag_table`, clippy: passed. Not run: `--probe` against the live relay. Item 2 of the Approach says the report holds
"whether ECH was offered": the line `probe ech` reuses the verdict of `ech.rs`, which says it from what the process
kept, so it is `off` unless `PODSSH_ECH` asks.
Item 1, drafted 2026-12-09 and merged, built and run the same day: `crates/podssh-cli/src/node_install/names.rs` (the names, the
check of `--unit-name`, the places that a unit would hide); `text::base_unit` takes the names; `ways.rs` and
`system_install.rs` remove the units of the other names first and on `--uninstall`; `system_text.rs` names the state
directory `pod-agent-VERB-NAME`; the row `--unit-name` (`UNIT_NAME`, of `node` and `serve`); the manual's note
`notes_unit::NAMES` and the FILES row of the units; `docs/cli.md`; `service-live.yml`. Tests:
`names::tests::the_names_are_neutral_by_default_and_the_old_ones_are_kept`, `a_name_of_one_s_own_is_checked`,
`a_name_that_would_hide_another_s_unit_is_refused`; `tests::a_unit_has_the_neutral_names_or_those_of_unit_name`;
`system_tests::a_system_unit_of_a_name_of_one_s_own_keeps_the_neutral_state_directory`; the upgrade test of
`pod_unit_tests` on the old name and the new;
`serve_install::the_units_of_the_other_names_go_and_a_name_of_one_s_own_is_taken`; a printed unit's description and
`--unit-name` in `node_install`; the names in the existing tests moved. Found at the merge: the flag row's sentence
over 25 words, split. Measured 2026-12-09: `cargo test -p podssh-cli --test node_install` 6, `--test
serve_install` 9, `--test serve_service` 6, `--test man_page` 12, `--test flag_table`
9, `--lib` 1652 (`doctor`, `node_install::`, `serve_service` among them), clippy and `cargo fmt --check`:
passed; `service-live.yml` is dispatched at the push. Item 3 is podcrates' part, asked in COORD-170's ask 3 (#406); item 4
is in the manual's note of `--probe`.

Found by the gate's `windows` job (a build of `056a79c`, COORD-183, #422): the test of a hidden unit wanted a path with
`/`, and Windows joins with `\`; it now joins the expected path as the platform does (`node_install::names` 3 passed).
`lease_file_tests.rs` (T-1202) is compiled on Unix alone, as its one test sets a file's mode.

# T-1181: `podssh up` with no NAME takes the member whose key is this host's node key

**Source:** the merge of T-1162 (the lead, 2026-12-09): its drafter's finding; NAME is required today
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh up` refuses a run with no NAME (`crates/podssh-cli/src/up.rs:56`, `name_of`). The owner's `podssh net add NAME
KEY` already bound a name to this host's key, so the host could find its own name in the net's document.

## Premise

- Read: the refusal "up needs NAME, ..." (`crates/podssh-cli/src/up.rs:66`).
- The node's key is read at the serve's start, after the net; `up` would read it first.

## Approach

1. With no NAME, `up` reads this host's node key (the key `serve` uses, never a new one), reads the net's document,
   and takes the one member with that key. None: the line says so and names `podssh net add NAME KEY` with this key's
   hex (64). A key named twice cannot be, as the document refuses it.
2. NAME given keeps today's path.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib up::
cargo test -p podssh-cli --test up
```

- A document that names this host's key gives its name; a document that does not refuses with the key's hex.

## Correction

The node's key is not one key for the host: `serve NAME` keeps it in `node-NAME.key` of the cache
(`crates/podssh-cli/src/channel.rs:273`, `node_place`), so with no NAME there is no one file to read, and the key
is made only at the first start. `up` therefore reads each `node-LABEL.key` of the cache, makes none, and takes the
member whose name is LABEL and whose key is the file's (`crates/podssh-cli/src/up_name.rs`). The refusal with no
match shows the hex of up to three keys found (64 digits each), or says that the host has no key yet and that
`podssh up NAME` makes one.

## Done

2026-12-09, Linux x86_64: `podssh up` with no NAME takes the member that this host's key names.
`up_name.rs` holds `kept_in` (the keys of the cache), `pick` (one rule, a table) and `from_net` (the document held);
`up.rs` takes the finder as an argument so that its tests need no host. Tests: `up_name::tests::
a_name_comes_from_the_key_kept_here`, `up_name::tests::the_keys_of_a_directory_are_read_by_their_file_names`,
`up::tests::no_name_is_the_name_that_the_host_s_key_gives`; the line of `up` with no net held in
`tests/up.rs`. Measured: `cargo test -p podssh-cli --lib` (the three tests above), `--test up`, `--test man_page`, `--test
flag_table`, clippy: passed.

# T-1188: `podssh ssh NAME` finds no road to a node that `podssh up` started, until the owner adds its DERP ticket by hand

**Source:** T-1164's run on a test machine of the fleet (#407), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** blocked

## Problem

`podssh up worker-1 --service` serves the DERP road alone, and the client finds a member's DERP road only from a ticket
in the net's document (`crates/podssh-cli/src/net/lookup.rs:132-136`). Neither `up` nor `net join --token-file` puts
one there, so `podssh ssh worker-1` from another host tried the relay pair's roads and the last-resort carriers, and
ended in 43 s with 255. It reached the node in 1.3 s once the owner ran `podssh net add worker-1 KEY --derp-ticket
derp:...` with the ticket from the node's log. The issue's bar is one command on the node.

## Premise

- Read: `crates/podssh-cli/src/ssh/derp.rs:176-190` (`Race::road`): with no ticket on the command line, the ticket is the
  member's from the document or a kept one; with neither, no DERP road.
- A DERP ticket is the node's key and a server; the client already has the fallback servers (`servers::for_client_in`).

## Approach

1. With no ticket for a member, the client makes one from the member's key (the document's) and races it on the
   default DERP servers, as a ticket with no server would be; the e2e channel checks the key as it does for a ticket.
2. Else, or also: `up` and `net join` print the ticket line that the owner's `podssh net add NAME KEY --derp-ticket` takes.
3. A test: a member with no ticket in the document is reached over a stand-in DERP server.

## Decision

Approach 2 alone: each node of the DERP road (`podssh node`, `serve NAME`, and so `up`) says, after its ticket line,
`for the net's owner: podssh net add NAME KEY --derp-ticket TICKET` (`net::lookup::add_line_unless_held`; not said
when the net held already names this very ticket). Lost: a client-side road made from the key (impossible, above);
a ticket that the node puts in the document itself (the owner's key alone signs the document, Q63). What would
close the bar of "one command on the node": a derivation of the DERP key from the node's public key (an
Ed25519 to X25519 map, as `crypto_sign_ed25519_pk_to_curve25519` does), or the node's DERP key in its signed
join request; both change `pod-derp` and the ticket, so they are PodUtils/podcrates' (COORD `(to podcrates)`).

Done in part, 2026-12-09 (merged by the lead; drafted by a worker): approach 2 of the Decision. `net/lookup.rs`: `add_line`,
`add_line_unless_held` and the test `the_owner_s_line_is_one_line_that_net_add_reads_back`; the line is written in
`node_derp.rs` and `node_serve_roads.rs` after the ticket line. At the merge the lead removed a `clone` of a `Copy` key
and put a host of `example.com` in the test's ticket.

- `cargo test -p podssh-cli --lib net::lookup`: 3 passed. `--test serve_openssh` 9, `--test man_page` 12: passed.
  clippy `-D warnings` of the workspace's packages and `cargo fmt --check`: clean.
- The rest (a client that reaches a member with no ticket) is blocked: see the Blocker.

## Prove

`cargo test -p podssh-cli --lib derp`: a member with no ticket gets a road on the default servers; a run on the test
machine as T-1164 did, with no `--derp-ticket`.

## Blocker

PodUtils/podcrates: a DERP key that a client can compute from a node's public key, or the node's DERP key in its
signed join request; both change `pod-derp` and the ticket. Asked by COORD-172 (GitHub #409). When a tag has it,
podssh takes it and tries the default DERP servers for a member with no ticket (approach 1).

## Correction

The Premise's second line is wrong for the DERP road. A ticket is the node's key, its DERP key and a server
(`Ticket` of `pod-derp`, `ticket.rs:24`), and the node's DERP key is derived from the seed of its identity
(`key.rs`, `Secret::of_node`, an HKDF of the secret seed). A client that has only the member's public key cannot
compute the DERP public key, and a DERP server sends only to a key that it knows. So approach 1 cannot be done in
podssh, and a ticket cannot be made from a key and no server: the server is the smaller part.

# T-1189: A key added to `authorized_keys` after serve started is refused with no word of SIGHUP

**Source:** T-1164's run on a test machine of the fleet (#407), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

serve reads `~/.ssh/authorized_keys` at its start and again on SIGHUP (`crates/podssh-cli/src/serve_keys.rs:1-5`). A key
added later is refused with "not an authorized key", as one never added would be; sshd reads the file for each
connection, so a user who knows sshd adds the key and is refused with no hint.

## Premise

- Read: `crates/podssh-cli/src/serve_keys.rs:115` (`read_at`): the read at the start and at a SIGHUP.

## Approach

1. At a refused key, read the file's modification time: when the file changed since the read, read it again once
   (bounded: at most once a second), as sshd's reading for each connection would see it; else the refusal line says
   that the keys were read at the start and SIGHUP reads them again.
2. A test: a key added to the file after the start logs in.

## Decision

The hook sits in `Keys` (`podssh-ssh`, `server/stop.rs`) and is given by the cli (`serve_keys_watch.rs`): the handler
asks it only at `Admission::Unlisted`, so a key that a line names and refuses is not read for. The hook reads the
sources as a SIGHUP does and takes the set with `live::reload`, so `--revoke-ends-sessions` still ends the sessions
of a key that the file dropped, each said. One `Mutex` holds the last look and the time seen: sessions that come
at once take one read. Lost: reading for each connection (sshd's way: costly for a busy server, and a changed
mtime is the cheaper sign); a hash of the content (a file changed in the same mtime tick is missed until SIGHUP).
A change between the start's read and the baseline stat is left to SIGHUP.

## Prove

`cargo test -p podssh-cli --lib serve_keys`: a key added after the start logs in; a file that did not change is not read again.

## Done

2026-12-09 (merged by the lead; drafted by a worker). `serve_keys_watch.rs` (`Watch`, `watched`),
`Keys::with_again`, `rereads` and `refresh` (`crates/podssh-ssh/src/server/stop.rs`), `Served::admit` in
`handler/auth.rs`, the refusal line's hint, one manual sentence in `man/notes_serve.rs`. At the merge the lead moved the
tests' module inside `serve_keys_watch.rs` (the draft declared it at the crate's root, where `super::*` named the root)
and removed an unused import.

- `cargo test -p podssh-cli --lib serve_keys`: 7 passed, among them the table of `Watch::due`, a key added after the
  start logs in while an unchanged file is not read again, and no hook for keys of no file.
- `cargo test -p podssh-ssh --lib server::`: 209 passed. `cargo test -p podssh-ssh --test serve_options`: 12 passed
  (the refusal line's hint). clippy `-D warnings` and `cargo fmt --check`: clean.
- Waits for T-251: a planted defect (a `Watch` that never reads) in the build image.

# T-1207: `podssh up --service` leaves lingering off, so the node stops at the user's last logout and does not start at boot

**Source:** T-1164's run on a VM of the fleet (#418), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The bar of `podssh up` (GitHub #396) is one command that installs a service which survives a reboot. On a fresh Debian
13 VM, `podssh up worker-1 --service` as `user` enabled and started `pod-agent-serve-worker-1.service`, a user unit,
and printed "lingering is off for user: ... loginctl enable-linger user, where this host allows it, keeps it running
at boot and after logout". When the user's last SSH session ended, systemd stopped the unit (journal, 13:26:40:
`Stopping pod-agent-serve-worker-1.service`): the node was down while nobody was logged in, and would not have started
at boot. `loginctl enable-linger user`, run as `user` with no sudo, answered 0 and `Linger=yes`; after it, the unit came
back at boot before any login.

## Premise

- `crates/podssh-cli/src/node_install/ways.rs:161-177`: `linger()` reads `/var/lib/systemd/linger/USER` and only
  words the state; nothing turns it on.

## Approach

1. Where `up --service` installs a systemd user unit and lingering is off: probe for `loginctl` on `PATH` (rule 3:
   a program that a probe found), run `loginctl enable-linger` for the current user with a time limit, read its exit
   code, and read `/var/lib/systemd/linger/USER` again. Say what happened in one line: "lingering is on for USER (podssh
   turned it on)", or the refusal's line with the command to run where the host allows it.
2. A plain `node --install --user` keeps today's line, unless the Decision finds that it should do the same.
3. A refusal (polkit, no logind, a container) is not a failure of the install: the unit stays installed and started,
   exit 0, and the line says that the node runs only while the user has a session.

## Decision

Only `podssh up --service` turns lingering on (`ServeArgs::up_linger`, set by `up.rs` for a user unit, never with
`--system` or `--print-unit`); `node --install --user` and `serve --install` keep today's line. Lost: (a) all three
verbs turn it on: lingering is a change of the host's logind state that outlives the unit and `--uninstall`, and `up`
is the verb whose promise is one command that survives a reboot, while the other two say what they do and nothing
more; (b) a new flag `--linger`: a second step for the one command that must have none. `up` leaves lingering on at
`--uninstall`: other units of the user may rely on it, and `up` cannot know. `loginctl` is found by running it (a
spawn that fails is "no loginctl", as `pod-unit` does for `systemctl`), through the `Host` of the install, so a
test needs no `PATH`; the linger directory is a parameter of `linger::line`, so a test touches no `/var/lib`.

## Prove

```sh
cargo test -p podssh-cli --lib node_install
```

- A stand-in `loginctl` on `PATH` (answers 0 and writes the linger file, answers 1, is missing): the line of each case.
- Live, on a VM of the fleet: `up --service` as a user, then log out; the unit stays active, and survives a reboot.

## Done

Done 2026-12-09 (drafted, merged, built and run the same day). `crates/podssh-cli/src/node_install/linger.rs` (new) holds the line of each outcome:
on already, off and not asked (today's line), on after `loginctl enable-linger USER` (exit 0 and the file there: "podssh
turned it on"), answered 0 but no file, refused (the last line of its stderr, 160 characters, or "exit N"; the command
to run as root), no `loginctl` (today's line), no `USER`/`LOGNAME` (no attempt), a name with a leading dash (no
attempt). `ways.rs` takes `install_with(.., up_linger, ..)` (`install` keeps its signature); a refusal never changes
the exit (0). Manual: `up` notes and the node/serve note; `docs/cli.md`, `docs/mesh.md`. Tests:
`node_install::linger::tests::lingering_is_turned_on_only_where_asked_and_each_outcome_is_one_line` (table of nine
cases with a stand-in `Host`); `up::tests::the_unit_flags_become_the_flags_of_serve` now pins `up_linger`.
Found at the merge: a sentence of the node/serve note had 30 words (split), and the test's table wanted a type alias
(clippy). Measured 2026-12-09, Linux x86_64: `cargo test -p podssh-cli --lib` 1659 passed (the nine cases among them),
`--test node_install` 6, `--test serve_install` 9, `--test serve_service` 6, `--test flag_table` 9, `--test man_page` 12;
clippy `-D warnings` and `cargo fmt --check`: passed; `cargo check -p podssh-cli --target x86_64-pc-windows-gnu`: no
warning. Live, 2026-12-09, a VM of the fleet (#421: Debian 13, systemd 257.13; a release build of `4e85d0a`): `podssh
up worker-1 --service` as `user` said "lingering is on for user: podssh turned it on, so the service runs at boot and
after logout" (`Linger` no before, yes after, no step by hand); with every session of the user ended, the unit stayed
active (`State: lingering`); after the fleet's reboot it was active 6 s after the boot with no session (`NRestarts=0`),
and `podssh ssh user@worker-1 -- 'echo ok'` took 1383, 1243 and 916 ms.

# T-1208: `podssh ssh NAME` to a node that is offline waits on the DERP road with no limit and says nothing

**Source:** T-1164's run on a VM of the fleet (#418), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

With the node's unit stopped and its DERP ticket in the net's document, `podssh ssh user@worker-1 -- 'echo ok'`
printed nothing for 110 s and was ended by `timeout` (124). With `-v` its last line was `connecting to node://worker-1:
the DERP road first, the Serveo road when each road before it failed ...`; it never left the DERP road in 40 s. A road
whose peer never answers never fails, so the next road is never tried, and the user gets no line (rule 4 of section 6 of
`AGENTS.md`: a time limit on each network wait).

## Premise

- `crates/podssh-cli/src/ssh/derp.rs:262-361`: `connect` joins the SSH client with `derp::client::carry_heard` of
  `pod-derp` (a taken crate) and has no bound of its own on the first word from the node.

## Approach

1. Bound the wait for the node's first bytes on the DERP road (podssh's side, in `derp.rs` and the order of the node's
   roads): when the node says nothing within a limit (about 15 s, a constant with a reason), end the road with a true line
   ("worker-1 did not answer on the DERP road through SERVER in 15 s: it may be offline") and try the next road of the
   order, or end with the documented exit when it was the last.
2. If the bound belongs inside `pod-derp` (a hello from the peer that the crate already waits for), ask podcrates by a
   COORD issue and keep podssh's bound meanwhile.

## Decision

- **Where the time went.** `pod-derp` at `v0.91.0` already bounds each step: DERP's handshake 10 s, and a link's `OPEN`
  6 s at one server (`link::OPEN_LIMIT`), after which `Dialer::link` tries the next server of the list. The list of a
  ticket of tailcat's fleet is the ticket's server, the other three of tailcat's, then Tailscale's main fleet, so an
  offline node costs 6 s and a connection for each of them, with no line for a server missed. No signal of the crate
  ends the wait sooner: derper's `PeerGone` of a key it does not know fails one server's link, and `link` moves on.
- **Chosen: podssh's bound on the first link, 15 s in all** (`wait::FIRST_ANSWER`,
  `crates/podssh-cli/src/ssh/derp_wait.rs`): the home server keeps its whole 6 s and a second server most of its own; a
  live node's whole login took 0.9 to 1.4 s in T-1164's runs. A link after a loss keeps the crate's bounds (a resume of
  `node://NAME` has its 6 s for each attempt already, `road_resume.rs`).
- Lost: a bound inside `pod-derp` alone. It is the better home (each consumer has the same wait), but it is a taken
  crate: the ask goes to podcrates by a COORD issue (below), and podssh's bound stays until a tag has it.
- Lost: a bound on the whole `carry_heard`. It would cut a live session too; the first link is the only wait with no
  end. So `derp:TICKET` and the stream form take the first link themselves, then carry from it (`wait::carry`, the steps
  of `carry_heard` after its first link).
- Lost: a line at once at the bound inside the race of `node://NAME`. The race says each road's reason in its last line,
  "no road reached the node: the DERP road: ..."; a line for each road that failed would be the first of its kind.
- Exit codes: `derp:TICKET` ends with 255, as it does for each other carriage that fails and as `iroh:TICKET` does; the
  stream of `each`, `job` and `run` is not reached (69), as the iroh road's stream is; `node://NAME` keeps its 69 when
  no road reached the node.
- The ask for podcrates (a COORD issue `(to podcrates)`, for the lead to file): `pod-derp`'s `Dialer::link` takes a
  bound for the whole attempt across servers (or a `Dialer` setting of it), says each server missed as a
  `pod_core::Event` (so `-v` names it, as `podssh ssh -v` promises), and a `PeerGone` of `NOT_HERE` at the ticket's own
  server, after the node was there, ends the attempt at that server at once.

## Prove

```sh
cargo test -p podssh-cli --lib ssh::derp
```

- A stand-in DERP server with no peer behind the ticket: the road ends within the limit with its line, and the next road
  is tried.
- Live: with the node stopped, `podssh ssh NAME` ends with the line within the limit.

## Done

Done 2026-12-09 (drafted, merged, built and run the same day):

- `crates/podssh-cli/src/ssh/derp_wait.rs` (new, `derp::wait`): `FIRST_ANSWER` (15 s), `silent` (the line: "the node did
  not answer through SERVER [or the servers after it] in 15 s: it may be offline"), `within` (a future in a limit),
  `first_link` (the seam with the limit), `first`, and `carry` (the session from a first link).
- `crates/podssh-cli/src/ssh/derp.rs`: `connect` (`derp:TICKET`) takes the first link in the bound before SSH starts; at
  the bound one line, "derp:KEY: the DERP road: the node did not answer ...", and 255. `reach` does the same and returns
  `NotReached` with 69.
- `crates/podssh-cli/src/ssh/roads.rs`: the DERP road of the race of `node://NAME` is `wait::first`: at the bound it
  fails with the line, and the next road of the order starts. `crates/podssh-cli/src/ssh/iroh/record.rs`: the same for
  the DERP road of a member's record.
- Tests, `crates/podssh-cli/src/ssh/derp_wait_tests.rs`:
  `the_first_answer_is_bounded_and_an_answer_or_a_refusal_in_time_is_kept` (table: answers at once, at 1 s, at 14 s,
  refused first, never), `an_offline_node_at_a_stand_in_server_ends_the_derp_road_at_the_bound` (pod-derp's stand-in
  with no node behind the ticket, three servers, a limit of 2 s: the line, under 6 s),
  `the_next_road_is_asked_once_the_derp_road_s_bound_ran_out` (`in_turn` with a fallback after the DERP road: the
  fallback carries it, at the bound): passed.
- The manual: `crates/podssh-cli/src/man/notes_ssh.rs`, a sentence on the 15 s in the paragraphs of `derp:TICKET` and of
  `--derp-ticket` (the paragraphs reflowed, the file's length kept). `llms-full.txt` waits for a build.
- `docs/STATUS.md`: a row marked UNVERIFIED after T-1164's; `docs/cli.md`: the 15 s in the two bullets of the DERP road.
- Found at the merge: two findings of clippy in the tests (a type alias for the table; `Link` has no `Debug`, so a
  `let ... else` in place of `expect_err`). A planted defect (the bound removed) made the three tests hang, never pass.
- Measured 2026-12-09, Linux x86_64: `cargo test -p podssh-cli --lib` 1662 passed (the three among them), `--test
  derp_road` 13; clippy `-D warnings`, `cargo fmt --check` and `cargo check --target x86_64-pc-windows-gnu`: passed.
- Live, this cloud session's host and Tailscale's tailcat fleet: a node `podssh node NAME HOST:PORT --derp --allow KEY`
  came online at `tc301a.ipn.dev`; once it stopped, `podssh ssh -i KEY u@derp:TICKET -- true` ended in 15,076 ms with
  255 and "the DERP road: the node did not answer through tc301a.ipn.dev or the servers after it in 15 s: it may be
  offline". Before, the same case waited 110 s with no line (T-1164's run).
- Live through the net, the same VM (#421): with the node's unit stopped, `podssh ssh -v user@worker-1 -- 'echo ok'`
  left the DERP road at 15 s with that line, tried the Serveo, ssh-j, localtunnel and bore roads in turn, and ended in
  57.4 s with 255 and "no road reached the node: the DERP road: ...; the Serveo road: ...; ..." (each road's failure).
- Asked of podcrates (COORD-182): a bound for `Dialer::link` across its servers, an event for each server missed, and a
  `NOT_HERE` of the ticket's own server ending the attempt there; podssh keeps its bound until a tag has them.

# T-1220: Which key of the client a net's member is, and whether `authorized_keys` is needed beside it, differ between two runs

**Source:** the live checks of T-1207 and T-1208 on a VM of the fleet (#421), 2026-12-09, beside T-1164's run (#418)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The bar of `podssh up` (GitHub #396) is a node that a member of the net reaches with no other step. Two runs on fresh
VMs, with the same flow (`net init`, `net mint-token`, `net join --token-file`, `up NAME --service`, the owner's `net
add NAME KEY --derp-ticket ...` of T-1188), gave two answers:

- T-1164's run (#418): `net add laptop` of the client's key, the document moved to the node, and the login worked with
  no line in the node's `~/.ssh/authorized_keys`.
- The run of #421: `net add laptop` of the fingerprint of the client's SSH key was refused at the node ("not in its
  allowlist"); the client's podssh node key (`client.key` in the cache, made at its first `podssh ssh`) had to be added
  instead, the document moved with `net take`; then the node still refused the SSH login ("key SHA256:... refused: not
  an authorized key") until the SSH key was in `authorized_keys`.

A user cannot tell from the lines which key the net wants, nor whether a member's key opens the login or only the node's
door.

## Premise

- To read: the node's door of the net's members (`podssh net` in the manual, "the net's members are then the door alone,
  on each road of the node"), and serve's check of a login's key (`authorized_keys`, and any rule that takes a member's
  key there).

## Approach

1. Find what the code does: which key a member is (the podssh identity of the end-to-end channel, the SSH key, or
   either), and whether serve takes a member's key for the login.
2. Make it one rule, and say it where the user meets it: the refusal at the node names the key it wanted and the command
   that adds it (`podssh net add NAME SHA256:...` of the right key); `up`'s and `join`'s lines, and the manual, say what
   a member adds. If a member's key should open the login too, serve takes it; else the line says that a login still
   needs `authorized_keys`.
3. A test of each refusal's line, and the flow of the manual's example run once more on a VM.

## Decision

One rule, two keys: **a member of the net is the client's podssh key of the end-to-end channel, and it opens the
node's door, never its login.** `podssh serve`, and so `podssh up`, logs an SSH key in only by its authorized keys (a
line of `~/.ssh/authorized_keys`, of `--authorized-keys`, or a CA), as today. What changes is what the user reads: each
refusal names the key that it saw and the command that adds that very key, and the owner's and the node's commands say
which key a client's member key is.

Lost:

- **serve logs a member in by the channel's identity** (as Tailscale SSH takes the tailnet's identity). It meets the bar
  of #396 in full, but it is a change of the security model: today a member reaches the node's TARGET, which "only its
  own login guards" (the node's warning of `--allow`, `crates/podssh-cli/src/channel.rs`), and SECURITY.md has the
  owner's key decide who *reaches* the nodes, not who gets a shell as the node's user. Even Tailscale keeps the
  network's ACLs apart from its SSH rules (`ssh` rules with users). The change belongs to the owner, and it needs the
  channel's peer key carried from each road (the pair's, DERP, iroh) to serve's per-connection auth (`serve_routed`
  gives it, `piped` drops it today) and a word of the policy for logins. Recommended to the owner: a policy rule `ssh`
  (from a member or a tag, to a node, with the login users), which serve on a node would read beside `authorized_keys`;
  asked of the lead as a question for `TODO/PROGRESS.md`, not done here.
- **The SSH key of `-i` as the member key.** A pod-identity key is a 32-byte Ed25519 seed in a hex file; an OpenSSH
  private key, a key in the agent or a security key cannot run the channel's Noise handshake, so the channel cannot
  prove it.
- **`up` writes the owner's SSH key into `authorized_keys`.** It writes a login file that nobody asked for, and gives
  the owner's key a shell on each node whether the owner is the client or not.
- **Refuse `net add` of an SSH key.** The match is a guess from this host's `~/.ssh`, and the owner may mean it; a
  refusal by a guess blocks a real use, so `add` warns instead.

## Prove

```sh
cargo test -p podssh-cli --lib net
```

- The two refusals of the run of #421 each name the key that would be let in and the command.
- Live: the manual's flow on a fresh VM reaches the node with the steps that the manual names, and no other.

## Correction

The Premise was "to read". What the code does (read 2026-12-09 at `18978d4`):

1. **Which key the node's door checks.** The door is the end-to-end channel's admission (pod-e2e's `serve_asked`, which
   calls the node's `Admit` with the peer's channel key): `crates/podssh-cli/src/net/admit.rs` (`verdict`, `doors`,
   `members_only`) lets in a peer whose channel key the net's document names (`Doc::member_of_key`), and else the keys
   of `--allow`. On a refusal the node says "refused the operator key SHA256:...: it is not a member of the net NET
   (serial N)", already with the key, but with no command; the client hears pod-e2e's `NotAllowed` with no reason, and
   `crate::channel::judged` said "not in its allowlist ... nor a member", with its key's fingerprint but no command.
2. **Which key the client brings.** `crate::channel::Ask::operator` calls `client_identity(--client-key)`: the file of
   `--client-key` (or `--iroh-key`), else `client.key` in the cache, made at the first run with the line "a new key for
   this client ...". `-i`, the agent and ssh_config's `IdentityFile` never reach it: they are SSH's keys, used after the
   door. The key file is pod-identity's 32-byte seed in hex, so an OpenSSH private key cannot be it.
3. **Why `net add laptop SHA256:<SSH key>` passed and then refused.** `podssh net add` takes any fingerprint
   `SHA256:...` as a member's key name (`KeyName::Fingerprint`), and an Ed25519 SSH key's fingerprint has the same form
   as a pod-identity key's, so the document named a key that no channel ever proves.
4. **What serve's login accepts.** `crates/podssh-ssh/src/server/handler/auth.rs` (`admit`) asks `Authorized`: lines of
   `--authorized-key`, `--authorized-keys FILE`, else `~/.ssh/authorized_keys` (`crate::serve_keys::Sources::of`), a
   user CA (`--trusted-user-ca-keys`, `cert-authority`), a gateway's routes. No path takes a net member, and podssh-ssh
   knows nothing of the net.
5. **Why the two runs differed.** In T-1164's run on #418, `net add laptop` named the client's podssh key (the key
   that the client's first run printed), so the door let it in; the login passed because the SSH key was already in the
   user's `~/.ssh/authorized_keys`, which serve reads by default: most likely the key by which the session reached the
   fleet's VM through the VM's own sshd (the run's note "no line in `authorized_keys` was needed" read the membership
   as the cause, which the code cannot do). In the run of #421 the SSH key's fingerprint went to `net add` (item 3), and
   the SSH key was not in `authorized_keys`. To confirm at the next run on a VM: `ssh-keygen -lf
   ~/.ssh/authorized_keys` as the node's user before the first login.

## Done

Done 2026-12-09 (drafted in the worktree `w-t1220`, merged, built and run the same day).

- `crates/podssh-cli/src/channel_said.rs` (new): `WHICH` (the podssh key, client.key or `--client-key`, never the SSH
  key of `-i` or the agent), `adds` (`podssh net add NAME SHA256:...` of that key, or `--allow`; KEY and `podssh status
  --keys` where the key is not known), `not_allowed` (the channel's refusal, used by `crate::channel::judged`) and
  `not_allowed_at_door` (the iroh road's door, `ssh::iroh::dial::why_failed`). Both keep "the node refused this
  client's key SHA256:..." first, which doctor's exit and the roads' tests read.
- `crates/podssh-cli/src/net/admit.rs`: `not_member`, the node's words "it is not a member of the net NET (serial N): a
  member is a client's podssh key ..., never its SSH key; the net's owner adds this one with podssh net add NAME
  SHA256:..., and this node takes the newer document from that client's channel or by podssh net take".
- `crates/podssh-ssh/src/server/mod.rs`: `Settings::unlisted_hint`; `handler/auth.rs`: `unlisted_line` (the reread's
  hint, then the CLI's words; the audit log keeps "not an authorized key"). `crates/podssh-cli/src/serve_node.rs`:
  `unlisted_hint` for serve NAME (not a gateway, not `--no-e2e`): "the node's door let this client in by its podssh key,
  as a member of the net or a key of --allow, but a login takes an SSH key that FILE lists: add this key's public line
  there"; `serve.rs` sets it.
- `crates/podssh-cli/src/net/member_key.rs` (new): `client_line` (this host's client key, read and never made, and
  whether the net names it; `net mint-token` says it), `NODE_LINE` (`podssh up`'s third line: which key the net names,
  and that a login takes `~/.ssh/authorized_keys`), and `warn_ssh_key` (`net add NAME KEY` with KEY one of this host's
  `~/.ssh/*.pub` keys warns, one line; `status::keys::SSH_NAMES` is now `pub(crate)`).
- The manual: `notes_net.rs` (a paragraph: which key a member is, and that the net opens the door, never the login),
  `notes_up.rs` (a paragraph on the door's key and the login; "the keys of FILE may log in" of `--allow` corrected to
  "pass that door"; the third line of stderr). `docs/cli.md` (`podssh net`, a bullet), `docs/mesh.md` (after T-1181's
  bullet). `llms-full.txt` waits for a build.
- Tests: `channel::said::tests::each_refusal_of_this_client_s_key_names_the_key_and_the_command_that_adds_it`,
  `net::admit::tests::a_peer_that_the_net_does_not_name_is_refused_with_its_key_and_the_command_that_adds_it`,
  `net::member_key::tests::the_line_of_this_host_s_client_key_names_it_and_the_command_that_adds_it`,
  `net::member_key::tests::add_of_this_host_s_ssh_key_is_said_and_any_other_key_is_not`,
  `serve_node::tests::a_node_s_refusal_of_an_unlisted_key_says_that_its_door_s_key_is_no_login` (podssh-cli lib);
  `server::handler::auth::tests::the_line_of_an_unlisted_key_adds_the_reread_and_the_cli_s_words_in_turn`
  (podssh-ssh lib); `tests/net.rs` (the removed member's refusal names `podssh net add NAME SHA256:` at the node and
  `never the SSH key` at the client) and `tests/net_join_token.rs` (`mint` sees "this host has no client key yet").
- Found at the merge: `cloudflare::layer`'s test of a refused key wanted the old remedy's words ("adds the key to the
  file of --allow"); it now pins the new line, `podssh net add NAME SHA256:...` among it. Two tables of tests wanted a
  type alias (clippy).
- Measured 2026-12-09, Linux x86_64: `cargo test -p podssh-cli --lib` 1669 passed (the five among them), `-p podssh-ssh
  --lib auth` 15, `-p podssh-ssh --test serve_options` 12, `-p podssh-cli --test net` 14, `--test net_join_token` 4,
  `--test status` 14, `--test derp_road` 13, `--test node_ask` 4, `--test node_routes` 2, `--test node_unix_route` 4,
  `--features iroh-test --test iroh_road` 6 and `--test chat_iroh` 1, `--test flag_table` 9, `--test man_page` 12;
  clippy `-D warnings` (default and `iroh-test`), `cargo fmt --check` and `cargo check --target
  x86_64-pc-windows-gnu`: passed. Waits: a live run of the manual's flow on a fresh VM with each refusal's line read.
- Settled by the owner on 2026-12-09 (`docs/decisions.md`): a login by a rule `ssh` of the net's policy; T-1228 makes it.

# T-1227: `podssh serve --privsep auto` by default, as the owner ruled

**Source:** the owner's ruling on T-1074 (`docs/decisions.md`, 2026-12-09)
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The owner ruled that sudo, su and newuidmap work in a session of `podssh serve` out of the box: `--privsep auto` is the
default. Today the default is `no` (each session under NoNewPrivs).

## Premise

- `crates/podssh-cli/src/serve_privsep.rs:60-67`: `Ask::of` maps `None` to `Ask::No`.
- `crates/podssh-cli/src/flags/serve.rs:129-130`: the flag's text ends "(default: no)".

## Approach

1. `Ask::of(None)` is `Ask::Auto`; `no` and `require` keep their meaning. Where no helper can start (serve as root, or
   started with NoNewPrivs), `auto` already runs in serve and says so in one line.
2. The flag's text, the manual's notes of serve (`privsep`), `docs/cli.md` and SECURITY.md say the default and its cost:
   a fault of serve before a login could ask the helper for an exec without NoNewPrivs; `--privsep no` keeps each
   session under NoNewPrivs.
3. The units of `serve --install` and `up --service` and the upgrade of `serve NAME`: check that `auto` by default
   needs nothing of them (a unit that names `--privsep` keeps its word); the notes of the release say the change, as
   the owner's ruling "No legacy baggage before stable" asks.

## Decision

- No helper where none can start: `crates/podssh-ssh/src/server/privsep/fork.rs:29-42` returns `Err` as root and under
  NoNewPrivs, and `choose` (`serve_privsep.rs`) turns that `Err` under `Ask::Auto` into `Mode::Confined` with the line
  `privsep_mode confined: no helper (WHY): each session keeps NoNewPrivs ...`; only `require` refuses (78). Nothing to
  fix there; a new table test pins `Ask::of(None)` on both outcomes.
- Units: `node_install/print.rs:166-175` (`serve_words`) writes `--privsep VALUE` only when given, and
  `node_install/serve_tests.rs:73` pins that a unit without it has none; `serve_service.rs:129` only validates the
  word. So a unit written before this change has no `--privsep`, and after the upgrade it runs `auto`: it needs no
  change, and a unit that names `--privsep` keeps its word. A system unit that sets `NoNewPrivileges=yes` makes serve
  start confined, said (the case of the test of `setpriv --no-new-privs`). The upgrade of `serve NAME` under the
  default says what it loses (`upgrade_note`), as it did under `auto`.
- Release notes: `docs/releases/` holds `v1.1.0-beta.3.md` as the newest; no file for `v1.1.0-beta.4` exists yet, so
  no line is added. The main session adds one ("`podssh serve` starts each session's program from a helper by default:
  sudo, su and newuidmap work; `--privsep no` keeps NoNewPrivs") when it writes that file.

## Prove

```sh
cargo test -p podssh-cli --lib serve_privsep
cargo test -p podssh-cli --test serve_service --test serve_install --test flag_table --test man_page
```

- With no `--privsep`, a session's `sudo -n true` runs (or says the host's own refusal), and `/proc/self/status` of the
  session shows `NoNewPrivs: 0`; with `--privsep no`, `NoNewPrivs: 1`.

## Done

Partial, 2026-12-09, Linux x86_64 as root: `Ask::of(None)` is `Auto` (`crates/podssh-cli/src/serve_privsep.rs`); the
flag's text, the manual (`notes_serve.rs`), `docs/cli.md` and SECURITY.md say the default and its cost. No unit needed a
change: `node_install/print.rs` writes `--privsep` only when it was given, and `serve_tests.rs` pins it (the Decision).
`cargo test -p podssh-cli --lib` (1680 passed), `--test serve_privsep` (5 passed; its helper tests skip as root, as this
host runs), `serve_service` (6), `serve_install` (9), `flag_table` (9), `man_page` (12); clippy and fmt of the gate clean.
Waits: the helper's tests as a user who is not root, `no_flag_runs_the_helper_as_auto_does` among them, in `gate (ssh)` of
a gate on `draft/gate-*`; the live check (`sudo -n true`, `NoNewPrivs` in a session, with and without `--privsep no`) on a
VM of the fleet.

2026-12-09: `gate (ssh)` passed at `4ab9b50` (run 48366707027), but it proves nothing here: the gate runs in a container
as root, where the helper's tests skip. The proof moved to `suite-repeat.yml` on the runner of `ubuntu-24.04`, as its
own user, with the new choice `show_output`, so that a test that skips says why in the log.

2026-12-09, closed: `suite-repeat.yml` on `ubuntu-24.04` as the runner's own user (not root), `package=podssh-cli`,
`test=serve_privsep`, `show_output=yes`, at `main` `2ef8308` (run 48381525334): 2 runs of 2 passed, each with its 5
tests run and no "did not run" line (`no_flag_runs_the_helper_as_auto_does`: a session with no `--privsep` reads
`NoNewPrivs: 0`; `each_confined_mode_keeps_no_new_privs_and_says_its_mode`: `1` under the modes that keep it). Not run:
a session's own `sudo -n true`; `NoNewPrivs: 0` is what lets it run, and the host's sudo rules are the host's.

# T-1231: `podssh serve --pty no` still gives a session a real pty

**Source:** the seventh outside black-box pass of T-809 (a tester with a debug binary of `main` at `146d055`, the documents alone; OpenSSH's `ssh` against `podssh serve` on the loopback), 2026-12-09; reproduced by the lead
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`serve --listen P --host-key hk --authorized-keys ak --pty no`, then `ssh -tt -p P u@127.0.0.1 tty`: `/dev/pts/0`, exit 0. The
manual: `--pty no` refuses a pty request with its answer, and OpenSSH with `-tt` ends with "PTY allocation request failed".
`--pty line` and `--pty notify` behave as written; `no` behaves as `auto`. An operator who turns ptys off gets them.

## Premise

- UNVERIFIED: the pty request's handler (`crates/podssh-ssh/src/server/`) reads the mode `line` and `notify`, and treats
  `no` as the default.

## Approach

1. A pty request under `--pty no` is answered with failure, and the session runs with no pty, as sshd's `PermitTTY no`.
2. A table test of the four modes against a pty request: `no` refused; `auto`, `line`, `notify` as the manual says.

## Decision

- `no` refuses each pty request (`grant_pty` returns false before any pty opens, and the handler answers
  `channel_failure`), so OpenSSH with `-tt` says "PTY allocation request failed" and the command or the shell runs on
  pipes, as sshd's `PermitTTY no`. The old meaning of `no` (a real pty or a devpts instance, nothing of serve's own)
  stays as a new value, `kernel`: the tests of the kernel's pty (`kept_harness`, `share_harness`, `serve_motd`,
  `serve_marks`, `serve_scope`) used it under the name `no`, and an operator who wants no emulated tty keeps it.
- Lost: keep `no` as it was and only reword the manual. The word `no` reads as "no pty"; a tester read it so, and
  the flag's own line ("no, the request refused") says it for each request.
- Lost: drop the old meaning. It is the one way to forbid serve's own ttys (notify, ptrace, the line discipline)
  and keep a real one; the tests above need it.

## Prove

`cargo test -p podssh-ssh --test serve_pty` (or the target of serve's ptys); OpenSSH `ssh -tt` gets "PTY allocation request failed".

## Correction

The Premise was close but not exact: `no` was not the default. At `origin/main` `9bc5e7fc` the enum's doc said `No` is
"a real pty or a devpts instance; else the request is refused", and `crates/podssh-ssh/src/server/pty_grant.rs` tried
the host's pty for each mode but `line` and `notify`, and refused only after that failed (its arm `No`). So `no`
was `auto` without serve's own ttys, and on a host with `/dev/ptmx` it was `auto` in each way a client saw.

## Done

Merged 2026-12-09, Linux x86_64: `PtyMode::No` refuses each pty request first (`crates/podssh-ssh/src/server/pty_grant.rs`),
and `PtyMode::Kernel` (`--pty kernel`) keeps the old meaning (`pty_mode.rs`); the tests that wanted the kernel's pty take
`Kernel`. The flag's line, the manual (`notes_serve.rs`, whose sentence the merge corrected: OpenSSH with `-t` or `-tt`
ends at the refusal, as against sshd), `docs/cli.md` and the usage line ("--pty takes auto, notify, line, kernel or no")
say it. `cargo test -p podssh-ssh --lib` 725 passed, `--test serve_pty` 9 (with
`each_pty_mode_answers_a_pty_request_as_the_manual_says`), `serve_motd` 6, `serve_marks` 6, `serve_scope` 5, and the
kept and share tests (`attach_screen`, `serve_agent`, `serve_attach_ticket`, `serve_keep`, `serve_keep_frames`,
`serve_predict_kept`, `serve_predict_share`, `serve_share`, `serve_share_frames`) passed; `cargo test -p podssh-cli
--test serve_tty` 3, `input_order` 2, `flag_table` 9, `man_page` 12, `serve_service` 6; clippy `-D warnings` clean.
Live against OpenSSH 10: `podssh serve --pty no` and `sshd -o PermitTTY=no` answer alike: `ssh -tt ... tty` says `PTY
allocation request failed on channel 0` and ends with 255 under both (OpenSSH's client makes a refused pty fatal under
`-t`), and `ssh -T ... 'tty; echo exec-ok'` prints `not a tty` and `exec-ok` with 0; `--pty kernel` gives `/dev/pts/0`.

# T-1232: `podssh serve --login-timeout` does not close a client that sent its version line and then nothing

**Source:** the seventh outside black-box pass of T-809 (a tester with a debug binary of `main` at `146d055`, the documents alone; OpenSSH's `ssh` against `podssh serve` on the loopback), 2026-12-09; reproduced by the lead
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`serve --max-connections 2 --login-timeout 3`; a client sends `SSH-2.0-test` and then nothing: the connection is still
open after 12 s, it holds a place of `--max-connections` (a real `ssh` then gets "2 connections at once already"), and
serve's line "no login within 3 s of the connection (--login-timeout): closed" is said, but the socket is not closed. A
client that sends no version line is closed at 3 s. Idle clients so hold every place of a server.

## Premise

- UNVERIFIED: at the timeout serve sends a disconnect through the SSH session, which waits for the key exchange that the
  client never answers, and drops the socket only after it.

## Approach

1. At the login timeout, the connection's socket is closed whatever the state of the key exchange (a disconnect is sent
   only where it can go at once), and its place is freed.
2. A test: a raw client that sends its version line and then nothing is closed within the timeout and a second; a real
   client then gets in under `--max-connections`.

## Decision

- The stream of each connection goes through a wrapper that serve can close from outside the session's task
  (`crates/podssh-ssh/src/server/cut.rs`): the cut takes the socket out under a lock and drops it, whatever the task
  waits for, and wakes the task, whose next read then fails, so russh's task ends too. At the login deadline
  `drive` asks for the disconnect and waits for the session's end for 0.5 s at most (`AT_ONCE`), then cuts; each other end (a stop, a
  revoke, the client's own) cuts last as well, so no socket outlives serve's part in it.
- Lost: abort russh's task. `RunningSession` keeps its `JoinHandle` private and has no abort, so it needs a patch of
  `vendor/russh`; the cut needs none, and closes the socket on the caller's own call.
- Lost: a shorter grace in `stop::wind_down` alone. The task still holds the socket after the grace (dropping a
  `JoinHandle` does not end its task), so the place would come back while the socket stays open.

## Prove

`cargo test -p podssh-ssh --test serve_login_timeout` (or the target of serve's limits).

## Correction

The Premise is half right. At `origin/main` `9bc5e7fc`, the deadline's arm of `drive` called `stop::wind_down`, which
says the disconnect on a task of its own and then waits for the session up to `GRACE`, 5 s
(`crates/podssh-ssh/src/server/stop.rs:34`); a session held in the key exchange never ends, so the arm returned after
5 s and only then were serve's line said and the place of `--max-connections` given back (`drop(all)`,
`crates/podssh-ssh/src/server/mod.rs:418`). The socket did not close even then: `run_stream` runs the session on a task
of its own (`vendor/russh/src/server/mod.rs:1237`), and dropping `RunningSession` drops its `JoinHandle`, which does
not end that task; the task kept the socket until russh's keepalive gave up on it. The place is freed when
`serve_admitted` returns, as the Problem supposed; the fault was that it returned late and left the socket behind.

- The test target: serve's login limits are tested in `crates/podssh-ssh/tests/serve_listen.rs`; the Prove's
  `serve_login_timeout` is no target, and the test is `serve_listen`'s.

## Done

Merged 2026-12-09, Linux x86_64: `crates/podssh-ssh/src/server/cut.rs` (a stream closable from outside russh's task,
with its unit test); `drive.rs` cuts at the deadline after at most 0.5 s for the disconnect, and last at each other end.
The manual (`notes_serve_listen.rs`) and `docs/cli.md` say the close. `cargo test -p podssh-ssh --lib` 725 passed (the
cut's test among them), `--test serve_listen` 7 (with `a_client_silent_after_its_version_line_is_closed_and_its_place_freed`
and `the_deadline_ends_a_handshake_with_no_login_and_spares_a_login`), `serve_lifecycle` 8, `serve_auth` 9;
`cargo test -p podssh-cli --test man_page` 12; clippy clean. Live: `podssh serve --max-connections 2 --login-timeout 3`,
a raw client (a Python socket) that sends `SSH-2.0-test` and then nothing reads EOF 3.50 s after it connected, serve
says `127.0.0.1:P: no login within 3 s of the connection (--login-timeout): closed`, and two OpenSSH logins then get in.

# T-1233: `serve NAME` with no pair, and `up` with no node key, say what the manual does not

**Source:** the seventh outside black-box pass of T-809 (a tester with a debug binary of `main` at `146d055`, the documents alone; OpenSSH's `ssh` against `podssh serve` on the loopback), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

1. `podssh serve nosuchpair`: three lines of serve's start, then "no pair is stored under ..." exit 78. The manual says
   both "refused (64) before serve says a line of its start" and "refused (78) before a host key is made": two statements
   that disagree, and the run matches neither fully.
2. `podssh up` with a net and no node key: "give NAME (podssh up NAME makes the key and shows it)", where the manual says
   "Up makes no key"; and `up lab` with no `--allow` stops at "podssh node: --derp needs --allow FILE", a line of another
   verb, where the manual says the net's policy is the door.

## Premise

- Verified in the code (draft, no build). Item 1: `crates/podssh-cli/src/serve.rs` ran `serve_node::before_key`
  (which holds the pair check, `node_serve::no_road`) only after serve's three start lines (privsep, capabilities,
  cgroup). `pairs::stored` gives 78 for a missing pair, `pairs::check_label` 64 for a label the store cannot take;
  `src/man/notes_serve.rs` said 64 in one note and 78 in another.
- Item 2: `node_derp::door_of` (`src/node_derp.rs`) reads the door before the node's key is made, so a fresh `up NAME`
  with no `--allow` stopped at "--derp needs --allow FILE ... (the node has no key yet ...)": the key was never made
  and the line was serve's. `up_name.rs` said "up NAME makes the key and shows it", the manual "Up makes no key": neither
  was true of the run. The net's door (`Door::Net`) is already passed on when the key is a member, so a net held
  needs no `--allow` once the owner has added the key; the failure was the missing key and the wording.

## Approach

1. `serve NAME` checks the pair before any line of its start; one exit code, and the manual says it once.
2. `up`'s lines and the manual agree on who makes the node's key; `up` with a net held needs no `--allow` where the
   policy is the door, or the manual says it does; each line names `up`.

## Decision

1. One code for a missing pair: 78 (a missing configuration, as `pairs::stored` already gives); 64 stays for a label
   the store cannot take, which is a usage error. Alternative, 64 for both: loses, as the pair is a stored fact, not
   a word of the command line. The check moved to `serve_node::pair_first`, called right after `one_mode` and `check`;
   `before_key` still runs it again later (it reads, makes nothing).
2. `up` makes the node key when it is missing (`up NAME makes the key and shows it` is kept as true, `up_name.rs`
   keeps its line) and refuses with one line of `up` (64) that names the key and `podssh net add NAME KEY`, or
   `--allow FILE`. The door passes the net as before: it needs no `--allow` once the net names the key. Alternative,
   up makes no key (the manual's old line): loses, as the owner needs the key to add it and `up` is where the user is.
   Where the net comes by `--net-url`, the node reads it later, so only a key just made is refused early.
   The manual's "Up makes no key" is narrowed to the run with no NAME.

## Prove

`cargo test -p podssh-cli --test serve_node --test up` (or the targets of `serve NAME` and `up`).

## Done

`serve.rs` and `serve_node.rs` (`pair_first`: `serve NAME` with no pair in the net is refused with one line and 78
before any start line or host key), `up.rs` (`door_check`: a missing node key is made, its public line shown, and
the `podssh net add` line to run named, exit 64), `man/notes_serve.rs`, `man/notes_up.rs`. Measured 2026-12-09,
Linux x86_64: `cargo test -p podssh-cli --test serve_node` 6 passed (the new
`name_with_no_pair_is_refused_before_a_host_key_is_made` among them), `--test up` 5 passed
(`up_with_no_node_key_makes_it_and_names_the_line_to_run`), `--test serve_service` 6 and `--test man_page` 12
passed, `--lib` 1683 passed; clippy with `-D warnings` clean.

# T-1234: The smaller lines of the seventh outside pass

**Source:** the seventh outside black-box pass of T-809 (a tester with a debug binary of `main` at `146d055`, the documents alone; OpenSSH's `ssh` against `podssh serve` on the loopback), 2026-12-09
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. `podssh ssh` after serve's policy disconnect: "public key authentication failed: Channel send error"; OpenSSH shows the
   server's reason ("this client's algorithms do not meet the policy ...").
2. `podssh ssh` after a wrong one-time code: "Permission denied (publickey)"; the failing step was keyboard-interactive.
3. `podssh ssh -R` that serve refused: "refused", with no reason, where serve sends one.
4. `mcp -F /dev/null` (and `-F DIR`): "no such file", 78; `ssh -F /dev/null` works.
5. `ping`'s errors begin "ssh USER@HOST:", the wrong verb.
6. A `PAGER` that does not exist, on a terminal: no line, where `PAGER=false` gets one.
7. `play` of a file that is not UTF-8: Rust's words and no line number; a time of `1e999` "not an event", `1e30` "too large".
8. `config import ansible a b`: "give the format and the file" for an unknown format with an extra argument.
9. `mcp --allow-dir ~/.ssh`: "~/.ssh is inside it", which reads backwards for the directory itself.
10. `status >&-` (stdout closed) exits 0; EXIT STATUS gives 74 for an answer that could not be written.
11. A failed `ssh --record FILE` leaves an empty FILE.
12. The manual: each owner command of `net` signs for 365 days by default, so a `net renew --days 400` is undone by the
    next `net policy set`; say it, or keep the document's end.

## Premise

Each item was read at its code in the draft; the lines the testers saw at `146d055` are UNVERIFIED until a run. Item 3
and item 6 are not where the entry puts them (the Correction).

## Approach

Each item: the true line or behaviour, or the manual's sentence; a table test where items share a rule.

## Decision

- Item 12: the manual says it (`notes_net.rs`). Alternative: each command keeps the document's end by default. It lost: a
  renew that nobody asked to shorten would then quietly keep the old end, and `--days` is the one word of the length;
  the sentence is the smaller change and the owner can still pass `--days` each time.
- Item 5: only the failure line of `ping` changes (`ping HOST: why`). The success line `ssh HOST: login N ms` names the
  login leg that it measures, and tests pin it. The cause after the colon is unchanged.
- Item 6: the fix is in podssh's `show` (`crates/podssh-cli/src/pager.rs`), which checks that a `PAGER` program exists
  before it calls `pod_manual::pager::show_with`: that function falls back to its built-in pager with no line when the
  spawn fails. The text then follows with no pager, as for a failing one. Alternative: change `pod-manual` in
  PodUtils/podcrates (Rule Q3: the work on a taken crate is its own). It lost for now; a COORD issue `(to podcrates)` should
  ask for the line in `show_with`, after which the wrapper's check is removed.
- Item 10: in `output::deliver`, which every command of an answer on stdout already uses, so that no command checks
  its own way. It says so only where the command wrote a byte and `F_GETFD` of fd 1 fails (what `run --dry-run` already
  did, T-983; `stdout_closed` moved to `output.rs`).
- Item 11: a guard (`recording::Discard`) removes the file at the end of the run when it is empty. The header is the first
  write of a session, so empty means no session began. It acts only on a file that this run made (`create` makes none over
  one that exists).

## Prove

`cargo test -p podssh-cli` of the targets of these commands.

## Correction

- Item 3: the server's reason is not in the refusal. RFC 4254 REQUEST_FAILURE has no data; `podssh serve` sends the reason
  as an SSH_MSG_DEBUG with always-display (`gateway/handler_forward.rs`, `refuse_remote`), and russh dropped each DEBUG
  message. The change is a russh patch (`vendor/patches/russh/0022-server-debug.patch`: a `Handler::server_debug` with an
  empty default), the handler keeps the last such text (`outcome.rs`), and `remote::ask` ties it to the forward it refused;
  `failed` ends the line with it: `Error: remote port forwarding failed for listen port N: REASON`. Any server that
  sends a debug message to show before a refusal is read the same way; one that sends none gives the line as before.
  At the merge (2026-12-09), plain `serve` (not the gateway) sent no reason at all: `remote_forward.rs` `Forwards::ask`
  now returns the refusal's line, and `handler_forward.rs` sends it as a debug message to show, as the gateway does.
- Item 10: Rust's runtime puts /dev/null on a closed descriptor 1 before `main`, so the draft's `F_GETFD` in `deliver`
  never saw `>&-` on Unix. The binary reads descriptor 1 in a constructor that the loader runs first (`main.rs`,
  `.init_array` and Mach-O's `__mod_init_func`, calling `output::note_stdout_at_start`); `stdout_closed` asks that state.
- Item 1: the disconnect text was already kept by the handler for the handshake (`run.rs`, `login`); the auth path did not
  read it. It now does for an `AuthError::Broke`.
- Item 2: the final line names the methods the server still lists, not the one that failed. A note now says
  `keyboard-interactive was refused: the server did not take the answers` when answers were sent and refused (not for a
  partial success).
- Item 4: `mcp -F` took `Path::is_file`; `/dev/null`, `none` and `NUL` now read nothing as `ssh -F` does
  (`client_config::config_file`, which uses `ssh::config::file`), and a directory says `-F DIR: a directory, not a file`
  (78 as a missing file is).
- Item 7: `1e999` does not parse as JSON, so it was "not an event"; the first element of such a line is read as a time of
  infinity and falls to the rule of `1e30` ("a time too large to wait for"). `inf` is shown by `{:e}`. A line that is not
  UTF-8 says `:N: not valid UTF-8, which a recording is` (N the file's line, the header being 1).
- Item 9: the directory that is itself the keys' directory says `it holds this user's keys, and a copy would hand them to
  the agent`; "is inside it" stays for a keys directory below the one named.
- Item 8: an unknown FORMAT with extra arguments is `import FORMAT: not a format; give ...`; a known one with extra
  arguments is `give one file after the format`.

## Done

Merged 2026-12-09, Linux x86_64. Changed: `crates/podssh-ssh/src/{run,auth,handler,outcome,remote}.rs` and
`remote_tests.rs`; `server/{remote_forward,handler_forward}.rs` (plain serve sends its refusal's reason);
`vendor/russh/src/client/mod.rs` with `vendor/patches/russh/0022-server-debug.patch` (twenty-two patches;
`git apply --check` against the tree before it passed); `crates/podssh-cli/src/{main,pager,output,play}.rs`,
`ping/mod.rs`, `mcp/`, `config_import/mod.rs`, `run_cmd/dry.rs`, `ssh/{mod,recording}.rs`, `man/notes_net.rs`.
Measured: `cargo test -p podssh-ssh --lib` 724 passed (`a_refused_forward_says_the_servers_reason` among them),
`--test serve_remote_forward` 2 and `serve_forward` 6; `cargo test -p podssh-cli --lib` 1687 passed, `--test
config_import` 5 and `config_import_files` 8 (the file split at 500 lines), `output_full` 2, `ssh_record` 5, `mcp_client_config` 3, `man_page` 12, `ping` 17 (its pin of the
failure line moved to `ping HOST:`), `serve_remote_forward` 6, `serve_forward_openssh` 5; clippy `-D warnings` clean.
Live: `podssh ssh -R 0:127.0.0.1:22` against `podssh serve --no-forwarding` says `Error: remote port forwarding failed
for listen port 0: podssh serve: -R localhost:0 refused: --no-forwarding` (OpenSSH's `ssh` shows the old line, as it
shows a debug message at `-v` alone); `PAGER=nonexistent-pager-x podssh man doctor` on a terminal (`script`) says
`The pager nonexistent-pager-x was not found. The text follows with no pager.` and the text; `podssh status >&-` says
`podssh status: the output could not be written: stdout is closed` and exits 74, while `>/dev/null` and `| head -c0`
stay 0. Items 1 and 2 (a policy disconnect, a wrong one-time code) were read at their code and not run live. The line
for a pager that cannot start belongs in `pod-manual`'s `show_with`: asked of podcrates by COORD-186.

# T-1263: The DERP road's first link takes pod-derp's own bound, and `-v` names each server missed

**Source:** the take of podcrates `v0.93.0` (PodUtils/podcrates#335; podssh's ask COORD-182, #420, from T-1208), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

T-1208 bounded the first link of the DERP road with podssh's own timer, `FIRST_ANSWER` (15 s), because pod-derp's
`Dialer::link` had no bound across its servers. `v0.93.0` gives `Dialer::with_bound` and `Dialer::link_within`, an
event `pod_derp::client::MISSED` for each server that did not answer, and the class `NotFound` for a `NOT_HERE` of the
ticket's own server. podssh keeps a second copy of the bound and says no server missed.

## Premise

`crates/podssh-cli/src/ssh/derp_wait.rs:29` (`FIRST_ANSWER`) and `crates/podssh-cli/src/ssh/derp_wait.rs:117`
(`first_link`, a `tokio::time::timeout` around `link`); the hand-off of `v0.93.0` names both.

## Approach

Call `with_bound(FIRST_ANSWER)` where podssh makes the dialer, and drop the timer of `derp_wait.rs` and its own line
(`silent`) where pod-derp's failure says the same. Show each `MISSED` event at `-v`. A `NotFound` ends the road with
one line that says the node is not at its home server, and the code that the manual gives. The test of T-1208 still
passes: an offline node ends within the bound with a true line.

## Decision

- **Chosen: the bound is the dialer's** (`wait::bounded`, called by `derp::dialer`, the one place where podssh makes a
  dialer of the DERP road: `derp:TICKET`, its stream, the race of `node://NAME`, the road of a member's record and
  `road_probe.rs`). `wait::first` is `Dialer::link` and pod-derp's line; podssh's `silent`, `within` and `first_link`
  are gone. pod-derp's line of the bound is the one of T-1208 ("the node did not answer through SERVER or the servers
  after it in 15 s: it may be offline"); with one server it now says "or the servers after it" too.
- **A link after a loss has the bound too.** `with_bound` holds for each `link`, so `wait::carry`'s new links end in
  15 s as well, where T-1208 left them pod-derp's 6 s at each server with no end. The layer asks again after its
  backoff (`Next::Retry`) while its window lasts, and each attempt starts at the server of the last connection, so the
  servers are still tried in turn across attempts. A resume of `node://NAME` had the bound already (`wait::first` in
  each race).
- Lost: `link_within(FIRST_ANSWER)` for the first link alone, with `link` unbounded after a loss. It keeps T-1208's
  rule word for word, but a link after a loss could then wait 6 s at each server of both fleets (over a minute) before
  the layer's next try or its end; the bound is the same promise for each wait.
- Lost: keeping podssh's timer beside pod-derp's. Two copies of one bound.
- **Each `MISSED` event at `-v`:** podssh's glue (`podssh_relay::derp::events`) passes each event of pod-derp to the
  dialer's `say`, which is `-v` under the node's name; no filter is needed, and a test pins that the glue keeps it.
- **`NotFound`:** pod-derp's text is the line ("the node is not connected to its DERP server SERVER (NOT_HERE): it is
  offline, and the other servers cannot reach it"), with podssh's prefix "the DERP road: ". The exit code stays the
  road's: 255 for `derp:TICKET` (each carriage that fails), 69 for the stream of `each`, `job` and `run`; in the race of
  `node://NAME` the road fails and the next road starts, as the node may be reached on another road. Lost: pod-core's
  66 for the class `NotFound`: the manual gives 255 for each end of `derp:TICKET`, and 66 is a missing input file.

## Prove

`cargo test -p podssh-cli --lib derp_wait` and the test of T-1208 (`--test derp_offline`, or the test that its Done
names); by hand, `podssh ssh -v NAME` to an offline node: one `MISSED` line for each server, then the end.

## Correction

The test of T-1208's offline node is `--test derp_road` and `derp_wait_tests`; no target `derp_offline` exists.

## Done

2026-12-10, Linux x86_64. `derp::dialer` makes each DERP dialer with pod-derp's `with_bound(FIRST_ANSWER)`; podssh's
own timer and its line are gone; each `MISSED` event reaches `-v`; a `NOT_HERE` of the ticket's home server ends the
road at once with pod-derp's words. Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1263, T-1265, T-1266 and T-1228: 5,241 passed; of the 6 that failed, four are T-1226's and two were the manual's rules, repaired before the push (`cargo test -p podssh-cli --lib`, 1,716 passed); among them `derp_wait_tests` (the bound, an offline stand-in at 2 s
with `-v` hearing the server cut, a `NOT_HERE` at home ending at once, the next road after the bound) and
`--test derp_road`. Not run: `podssh ssh -v` to a stopped node of a live DERP server, and the planted defect (T-251).

# T-1264: The manual's pager leaves the missing program to pod-manual

**Source:** the take of podcrates `v0.93.0` (PodUtils/podcrates#335; podssh's ask COORD-186, #425, from T-1234), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-1234 added a check in podssh's wrapper that the program of `PAGER` exists, with its own line, because
`pod_manual::pager::show_with` fell back to the built-in pager without a word. `v0.93.0` says one line on stderr and
shows the text with no pager for a `PAGER` that cannot start, whether it is missing or fails. Two copies of one rule.

## Premise

`crates/podssh-cli/src/pager.rs:19` (the check), `crates/podssh-cli/src/pager.rs:31` (`missing_words`) and
`crates/podssh-cli/src/pager.rs:38` (`exists`).

## Approach

Drop `exists`, `missing_words` and the check, and let `show_with` say it. The tests of T-1234 take pod-manual's words:
"The pager X was not found. The text follows with no pager." and "The pager X did not start (CAUSE). ...". Check that
a `PAGER` that podssh found by its probe (`less`) still pages on a terminal.

## Decision

`show` is now the crate's `show_with` under the old name (`pub use ... show_with as show`), so the callers in
`man/mod.rs` stay as they are. Lost: a wrapper that calls `show_with` and does nothing else (a layer with no rule of its
own); renaming each caller to `show_with` (a wider diff for no gain). The probe's `less` needs no code: `choose` gives
`Program` for it, and `show_with` starts it as before. The manual (`notes.rs`, the MAN section) and `docs/cli.md` said
nothing of a `PAGER` that cannot start; each now says it in one sentence, as the crate does.

## Prove

`cargo test -p podssh-cli --lib pager` and the CLI tests of `podssh man` with a missing `PAGER`.

## Done

2026-12-10, Linux x86_64. podssh's check of the `PAGER` program and its words are gone; `crate::pager::show` is
pod-manual's `show_with`, which says one line on stderr and the text with no pager for a `PAGER` that cannot start.
Measured: `cargo test -p podssh-cli --lib` (1,709 passed, `pager` among them, with `a_pager_found_by_the_probe_is_started`)
and `--test man_page` (12). By hand on a terminal (`script`), `PAGER=nonexistent-pager-x podssh man doctor`: "The pager
nonexistent-pager-x was not found. The text follows with no pager.", then the page's 600 lines, exit 0.

# T-1265: The cover's credential is pod-relay's `cover`, not podssh-ws's own copy

**Source:** the take of podcrates `v0.93.0` (PodUtils/podcrates#335; PodUtils/podcrates@T-3368 and PodUtils/podcrates@T-3674), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podssh-ws holds the client's side of a cover relay's credential: `delegated::request_and_verify` and
`client::connect_with_cover`. `v0.93.0` gives the same in `pod_cover::delegate` and `pod_relay::cover` (feature
`cover`: `request_and_verify`, `exporter`, `connect`). Two copies of one check of a credential, a part of the security
model, can drift.

## Premise

`crates/podssh-ws/src/delegated.rs` (`request_and_verify`, which the Done removed; 211 lines in the file then), `crates/podssh-ws/src/client.rs:131`
(`connect_with_cover`); callers `crates/podssh-cli/src/doctor/cover.rs:46` and `crates/podssh-cli/src/h2_road.rs:74`.

## Approach

Take `pod_relay::cover` (turn on its feature `cover`), call it from the two callers, and drop podssh-ws's copies, with
their tests where pod-relay's test the same rule. Keep podssh's lines and exit codes of a refused credential (the
manual's). Compare the two checks first: a rule that podssh's copy has and pod-relay's lacks is a COORD ask, and
podssh keeps its copy until the tag that has it.

## Decision

The two checks compared rule by rule (podssh-ws at `a72c5d41`, pod-relay's `cover` and `pod_cover::delegate` at
`v0.93.0`):

| Rule | podssh-ws | pod-relay `cover` |
| --- | --- | --- |
| The path's query holds the relay's knobs alone | `config.validate()` | the same |
| A token with a line break is refused before any connection | yes | yes, and `delegate::request` refuses a name or a token with CR, LF or NUL |
| The caller's headers checked before anything connects | `way.extra` | the same |
| TLS through podssh's way out, ECH and Access's headers | `way(&config.proxy)` | `config.way`, which `WsClientConfig::pod` makes by the same `way` |
| A leaf certificate and a TLS exporter, else no request | `NoExporter`, `NoLeaf` | the same (the leaf is checked first) |
| The request: `POST /v1/delegate`, the token in `X-Relay-Token` alone, keep-alive | yes | the same bytes |
| The answer: a head of 64 KiB at most, a `Content-Length`, a body of 64 KiB at most, read to its length and no further | yes | the same (`delegate::answer`) |
| A refusal's body with the token taken out | yes (an empty token would mangle it) | yes, and an empty token is left alone |
| The credential decoded with its issuer, checked against the name, the time and the exporter | yes | the same (`delegate::verified`) |
| The credential names the subject key asked for | yes | `delegate::for_subject`, the same words |
| A bound on the credential's exchange | none: a server that never answered held the run | `config.timeout` |
| The upgrade on the same connection, the credential in its header after the caller's, in `config.timeout` | yes | the same |
| The session's limits | `Limits::RELAY` | `config.limits`, `Limits::RELAY` from `pod()` |

pod-relay's has each check of podssh's, and three more. Its words differ in one place: an answer that ends before its
head says "the answer ended before its body" where podssh said "no end of the head". No COORD ask is needed.

- **Chosen:** podssh-relay gets a feature `cover` (`pod-relay/cover`) and re-exports `pod_relay::cover`, as it does each
  module of pod-relay (podssh-cli takes no pod-relay of its own); podssh-cli turns it on. `h2_road.rs` calls
  `cover::connect(&config.pod(), ..)` and keeps its mapping: a refused credential is `ConnectError::Http` with "the
  cover credential: ...", so its line and its code are as before. `doctor`'s line calls `cover::request_and_verify` and
  `cover::exporter`, in the doctor's bound of 10 s (`relay_checks::TIMEOUT`), which it lacked too: a server that never
  answers gives a FAIL line, "NAME did not answer the delegate request in 10 s".
- podssh-ws drops `request_and_verify`, `read_answer`, `DelegatedError`, `MOST_ANSWER`, `CoverError` and
  `connect_with_cover`. It keeps `verify`, `server_exporter`, `client_exporter` and the re-exports of `pod_cover::wire`:
  the relay role and its tests use them, and the role is podcrates' to port (COORD-169). podssh-ws's tests
  (`delegated_tests.rs`) test `verify` and the wire forms alone, so none goes; pod-cover's `delegate_tests.rs` tests the
  rules of the request, the answer, the refusal and the subject.
- `crates/podssh-relay/tests/relay_serve_cover.rs` asked a credential with podssh-ws's `request_and_verify`; it takes
  pod-relay's now (a dev-dependency of pod-relay with `cover`, so the test needs no feature of its own). It is then a
  test of pod-relay's client against podssh's role.
- Lost: podssh-cli takes pod-relay itself with `cover`. One more direct dependency of a podcrates crate in podssh-cli,
  where podssh-relay is the one place of pod-relay's glue.
- Lost: podssh-ws re-exports pod-relay's `cover`. podssh-ws is under pod-relay (pod-relay builds on pod-ws, and
  podssh-relay on podssh-ws); the re-export would turn the layers round.
- Lost: keep `client_exporter` out and move the role's tests to `cover::exporter`. The tests are the role's, which
  podssh changes for fixes only; the function is three lines and goes with the role's port.

## Prove

`cargo test -p podssh-cli --test cover_refusal` and the tests of `doctor`'s line cover; `cargo test -p podssh-ws`.

## Done

2026-12-10, Linux x86_64. podssh-relay re-exports pod-relay's `cover` (feature `cover`), which `h2_road.rs` and
`doctor/cover.rs` call; podssh-ws's `request_and_verify`, `DelegatedError`, `CoverError` and `connect_with_cover` are
gone. pod-relay's has each check that podssh's had, and three more (the Decision's table), so no COORD ask. Measured:
`cargo test --workspace --no-fail-fast` on the batch of T-1263, T-1265, T-1266 and T-1228: 5,241 passed; of the 6 that failed, four are T-1226's and two were the manual's rules, repaired before the push (`cargo test -p podssh-cli --lib`, 1,716 passed); among them `--test cover_credential`, `--test doctor_cover`, `--test cover_refusal`, and `cargo test -p podssh-relay
--features serve,plain-ws --test relay_serve_cover` (8 passed) and `--test relay_serve_cover_credential` (5).

# T-1266: The ECH cache is kept across runs by `pod_tls::ech::Store`

**Source:** the take of podcrates `v0.93.0` (PodUtils/podcrates#335; podssh's ask COORD-178, #416, ask 3, from T-1173), 2026-12-10
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Each run of podssh reads a relay host's HTTPS record again before its first connection (up to 1.5 s), as the ECH
cache lives in the process. `v0.93.0` gives `pod_tls::ech::Store` (`load`, `save`, `forget`) and
`Cache::with_store`: the caller writes `Lookup::to_text()` and its wall-clock end to a private file, and reads them
back with `Lookup::from_text` and `left_until`, which refuses an end in the past or past the ceiling.

## Premise

The cache is pod-tls's, made in podssh's context (`crates/podssh-ws/src/tls.rs:33`, `context`); no file of podssh
keeps it.

## Approach

A `Store` of podssh's: one private file (0600, a unique temporary name and a rename, a lock) in podssh's cache
directory beside `relay-rank.json`, read at the context's start and written after a lookup. A failed read is not kept;
a miss is kept for 300 s at least, as pod-tls says. `PODSSH_ECH=no` reads and writes no file. The manual says where the file is, and that removing it clears the
cache.

## Decision

(2026-12-10, a drafting agent.) The store is podssh-ws's (`crates/podssh-ws/src/ech_store.rs`), a `pod_tls::ech::Store`
over `pod_core::files` (`load_file_from`, `store_file_in_first`, `private_dir`, `MAX_FILE`): those give the 0600 mode, the
refusal of a link, of another user's file and of one that others can read, the size limit, and a write under a random
temporary name and a rename, which the cache's other files use already. A lock file (`ech-lists.lock`, `pod_core::lock`,
200 ms at most) covers each read-edit-write, so that two runs at once lose no entry; a lock that is not taken loses the
write, as the cache stays in memory.

- **Where it is wired.** pod-tls v0.93.0 gives `Cache::with_store(self)` but `Ech::new()` builds the context's cache with no
  store and has no setter, so the context's own cache cannot take one. podssh-ws holds a cache of its own (`ech::lists`)
  and `ech::open` goes through `pod_tls::ech::open_with(context, lists(), mode(), route)`. The directories come from podssh's
  cache (`podssh_relay::cache::candidate_dirs()`, which podssh-ws cannot call: podssh-relay depends on it), given once by
  `podssh_ws::ech::keep_in` from `pins::apply`, as the groups' file is given (`tls_groups`). A library's caller that
  never calls `keep_in` keeps the lists in memory, as before. The alternatives that lost: (1) a store in podssh-relay and
  a callback into podssh-ws, a second hook for no gain; (2) moving the cache's directory choice into podssh-ws, a copy of
  `candidate_dirs`; (3) asking podcrates for `Ech::with_store` first, which would also give the lists of each other
  consumer of the context (pod-proxy's GET client) the file; it is the better end, and is left as a COORD ask to make if
  the hand run below shows a second reader of the context's cache (see Done).
- **The file.** One line for each name, `NAME TAB END TAB TEXT` (`TEXT` is `Lookup::to_text`), a header line. At most 64
  names, and at most 64 KiB (`MAX_FILE`), the entries that end first going first. A line that does not parse, an end in
  the past or past the ceiling (`left_until`), and a last line with no newline are dropped when read. The alternative
  of JSON lost: one line for each name needs no parser to be bounded, and a torn tail is cut at a newline.
- **`PODSSH_ECH=no`** (the mode off, also from the settings file) reads and writes no file: each call of the store
  asks the context's mode. `PODSSH_CACHE_DIR=none` gives no directory, so no store.
- **A miss** is saved by pod-tls for 300 s at least, a failed read and a cooled name are not saved (`to_text` gives
  none), as pod-tls says.

## Prove

A table test of the store (a hit, a miss, an end in the past, a file of another user, a torn file); by hand, two runs
of `podssh ssh` to a relay that publishes a list: the second reads no record.

## Done

2026-12-10, Linux x86_64. `podssh_ws::ech_store::FileStore` keeps pod-tls's ECH lookups in `ech-lists.txt` of the
cache (0600, a unique name and a rename, a lock; another user's file, a link, a torn line or one over 64 KiB is passed
over), read through `open_with` with podssh's own cache; nothing is read or written under `PODSSH_ECH=no`. Measured:
`cargo test --workspace --no-fail-fast` on the batch of T-1263, T-1265, T-1266 and T-1228: 5,241 passed; of the 6 that failed, four are T-1226's and two were the manual's rules, repaired before the push (`cargo test -p podssh-cli --lib`, 1,716 passed); among them the table of `ech_store_tests` (14 kinds of file), the link, a file open to others, and the round trip
with its bound. Not run here: two runs to a host that publishes a list, as this host's proxy answers the resolvers of
DNS over HTTPS with its own certificate, so no record is read; the next outside pass on an open network runs it.

# T-1267: The DNS road's zone is checked by pod-link, and a TXT answer with other records says their types

**Source:** the take of podcrates `v0.93.0` (PodUtils/podcrates#335; podssh's ask COORD-139, #349, asks 7 and 9), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh checks the zone of `--carrier dns:FILE` itself (letters, digits, `-` and `_`, no empty label), as pod-link did
not. `v0.93.0` refuses such a zone in `pod-link` (kind `Usage`, naming the byte and its label), and `pod_dns::txt`
gives `Answer::others()`, the types of the records that it does not decode: a TXT question answered with an `A`
record (a resolver that rewrites) can now be said as such.

## Premise

`crates/podssh-cli/src/carrier_dns_file.rs:153` (`zone_of`) holds podssh's check; `podssh doctor --dns-zone` reads a
TXT answer (T-875).

## Approach

Keep the check at the file's read (it gives the line of the file's words before any connection, and 78), and have it
agree with pod-link's rule by one test over pod-link's refusals; or drop it where pod-link's line is as good. Where
`doctor --dns-zone` gets no TXT and `others()` is not empty, its line says the record types that came instead (a
resolver that rewrites the answer).

## Decision

- **The check stays at the file's read** (`zone_of`), and pod-link's is its second path. It names the line in the
  file's words and exits 78 before any connection; pod-link's `Usage` refusal comes later and says no line. `zone_of`
  already calls `Dns::address`, which runs pod-link's check (`wire::payload_mtu`, a public path that needs no
  connection), so the room under the zone is pod-link's own and no second copy of that rule exists.
- **One table test** (`the_zone_check_agrees_with_pod_links`, `carrier_dns_tests.rs`) runs each zone through both: a zone
  that pod-link refuses is refused here; a zone taken here is taken there as the same name. The three places where
  this check is stricter (a label that starts or ends with `-`, one label) are named in the test, so a change of
  pod-link's rule in a later take fails it and is read, not missed.
- Lost: *dropping `zone_of` for pod-link's line.* Its line has no file line and no 78, a label with `-` at an end
  would pass to a resolver that may refuse it, and the zone is read before the key file, so the order of the file's
  errors would change. Lost: *a copy of pod-link's letters rule only.* It is what the entry removes.
- `doctor --dns-zone` names the types by `Answer::others()` (the type of each class IN record that pod-dns does not
  decode), replacing the count from the header, which was 0 for a cut answer. `A`, `AAAA` and `CNAME` have names; any
  other number reads `type N`. Lost: *a table of all IANA types.* The probe needs no more than the three that a
  rewriting resolver gives, and a wrong name is worse than a number.
- The line says `no TXT record, and instead` where no TXT came, and `and besides them` where one did; both stay FAIL
  as before.

## Prove

`cargo test -p podssh-cli --lib carrier_dns_file` (a table of zones against pod-link's own check), and the test of
`doctor --dns-zone` with a stand-in resolver that answers an `A` record.

## Done

2026-12-10, Linux x86_64, merged with the take of podcrates `v0.93.0`, which it repairs: at that tag `answer.records`
holds the records that pod-dns does not decode (`Record::Other`), so podssh's count of the others from the header gave
0 and `doctor_dns`'s stand-in of a portal failed. `Facts::others` is now `Answer::others()`, and the line names the
types that came (`1 A`; `2 A, 1 AAAA, 1 type 99`). The zone's check stays at the read of the file (its line and 78
before any connection), pinned against pod-link's own by the table `the_zone_check_agrees_with_pod_links`; three zones
podssh refuses where pod-link takes them (a label that begins or ends with `-`, a zone of one label). Measured:
`cargo test -p podssh-cli --lib` (1,707 passed; the one failure, `llms-full.txt` against the manual, gone once it was
written again); `--test doctor_dns` (4, the portal among them), `--test carrier_dns` (6), `--test carrier_dns_faults`
(2), `--test carrier_dns_https` (2), `--test man_page` (12); clippy of `podssh-cli` with `-D warnings` clean.

# T-1278: `ConnectTimeout` does not bound the DERP road or the DNS carrier; `ssh`'s help names a `--timeout` it does not take

**Source:** the eleventh outside black-box pass of T-809 (two testers with the debug binary of `main` at `23d31a7`; the documents alone; `relay serve` (with `--quic yes`, `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own and a stand-in relay with no reverse road, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh ssh -o ConnectTimeout=1 derp:TICKET true` to a node that is not running ends in 6 s with 255 and the DERP
road's line, the same with no option or 5; `--carrier dns:FILE` with `ConnectTimeout=3` ends after 20 s (the carrier's
handshake), 255. The manual says ConnectTimeout bounds the time to the session's open, past which one line names the
step and the exit is 69. The `--carrier` block of `ssh`'s help lists `--timeout` as another name of `--ConnectTimeout`;
`ssh --timeout` is an unknown flag (64). Also: the node's line prints its ticket as `derp:...`, and a user who pastes it
after `derp:` gets 64.

## Premise

The tester's runs; how `ConnectTimeout` reaches the race of the roads, and the DERP road's own 15 s bound (T-1263).

## Approach

ConnectTimeout bounds each road's open, the DERP road and the carriers among them, with the manual's line and 69; the
help's block says the flags of the command it is in; `derp:derp:` is taken, or refused with a line that says to drop
the prefix.

## Decision

- **Chosen: the bound is the smaller of the road's own and `ConnectTimeout`.** `wait::Bound::of(connect)` (DERP) and
  `carrier_dns::connect_limit` (the carrier) give it; a tie is the road's own. A table pins both. The DERP road takes
  it where podssh makes each dialer (`derp::dialer`), so `derp:TICKET`, its stream (`each`, `job`, `run`), the race of
  `node://NAME` and `ping`'s measure all have it. The race's `ConnectTimeout` comes from the settings merged with the
  file (`Ask.connect_timeout`, then `Race.connect`, then `Road.connect`); `derp:TICKET` and the stream take
  `Options.connect_timeout`. The carrier's handshake is wrapped in `tokio::time::timeout` when `ConnectTimeout` is the
  smaller; `carried::connect` and `carried::reach` hand it over (one carrier a process, as `CLIENT_END` already is).
- **Chosen: the exit stays 255, the line says which bound ended the wait.** `ConnectTimeout` of `ssh` is OpenSSH's
  option and its handshake bound ends with 255 (`architecture.md`); the 69 belongs to the commands that watch the whole
  open. The line: "... in 2 s: it may be offline (ConnectTimeout)" when `ConnectTimeout` is the smaller, and "(the
  road's own bound of 15 s; ConnectTimeout is 60 s)" when the road's is and its bound ended the wait (the class
  `Timeout`, so a `NOT_HERE` and a server that refused say nothing of it). The carrier says "the handshake did not
  finish within 3 s (ConnectTimeout)", and past its own 20 s "(the carrier's own limit of 20 s; ConnectTimeout is 60
  s)". Lost: 69 for `ssh`, which would make the same bound end two ways by the command that asked, and break
  scripts that take 255 for `ssh`'s failure to connect.
- **Chosen: `derp:derp:TICKET` is taken as `derp:TICKET`** (`derp::parse_ticket`, for the destination and for
  `--derp-ticket`; one repeat only). The node's line prints the ticket whole, scheme included, and a user pastes the
  whole word; the meaning is clear, and a refusal would only ask for the same ticket again. Lost: a refusal that says
  to drop the prefix: it costs a run and adds a rule to a document for a case with one reading.
- **Not changed: the help of `ssh`** (see the Correction). The `--ConnectTimeout` row of `ssh` and the manual's
  paragraph say what the flag now bounds.
- **Not done here: the record's DERP legs** (`iroh/record.rs`, a member's record) keep the road's own bound
  (`Bound::OWN`): the record's ask is built far from the options, and the roads of a record are the last of the race.
  And `--exit NAME` (`exit_road.rs`) builds its `Race` with no `ConnectTimeout`.

## Prove

`cargo test -p podssh-cli --test derp_road` with ConnectTimeout to a stopped node, and the DNS carrier with a silent resolver: the line, 69, within the bound.

## Correction

Three things of the Premise were read at the lines and are not as the tester wrote them.

- The manual's bound "on the time to the session's open, past which one line names the step and the exit is 69" is that
  of `operator`, `proxy` and `pipe` (`connect_bound.rs`, a watch on a thread), where each road reports its step. For
  `ssh` the manual (`notes_ssh_more.rs`, "ConnectTimeout bounds the SSH handshake") and `docs/architecture.md` give the
  handshake's bound, which starts once the stream is open, and the exit 255 of OpenSSH; no road of `ssh` read it before
  the stream (the relay's roads keep `podssh_relay::open::CONNECT_TIMEOUT`). So the road's wait for the node had no
  bound of the run's own, and 69 is not `ssh`'s code for a bound that passed.
- `podssh ssh --help` does not list `--timeout`: `SSH_FLAGS` has no such row, and the `--carrier` block of `ssh` (row
  `SSH_CARRIER`) says nothing of it. The block that holds `--carrier`, `--ConnectTimeout` and `--timeout` together is
  that of `proxy` and `operator` (`llms-full.txt`, `podssh proxy`), where `--timeout` is taken. Nothing in the help of
  `ssh` was wrong; a test now pins that a row that says it is another name of `--X` sits in a command that takes it.
- The DNS carrier's own bound is pod-link's `HANDSHAKE_TIMEOUT` (20 s), a field `Dns::handshake_timeout`; the DERP
  road's is podssh's `FIRST_ANSWER` (15 s) through pod-derp's `with_bound`, with 6 s at each server inside it.

## Done

2026-12-10, Linux x86_64. ConnectTimeout bounds the DERP road's wait (`derp_wait::Bound`, the smaller of it and the
road's 15 s) and the DNS carrier's handshake (the smaller of it and 20 s), and the line says which bound ended it; the
exit of `ssh` stays 255, ConnectTimeout's code there (the Correction); `derp:derp:TICKET` is taken as `derp:TICKET`.
Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1272 to T-1275, T-1278 and T-1282: 5,274 passed, and the 4 that failed are T-1226's; clippy of the workspace, of `podssh-relay` with `serve,plain-ws,quick,quic` and of `podssh-cli` with `iroh-test`, `-D warnings`, clean (after the merge's repairs: a `shown` hidden by a parameter in `open.rs`, one `derp::race` with the timeout in `ssh/node.rs`, `Bound::OWN` of the iroh road's record); among them `derp_wait_tests`, the bounds of `carrier_dns_tests`, `--test derp_road` with `derp_bound` (a
stopped node with ConnectTimeout=2: 255 within 6 s, the line), and `--test carrier_dns` with a silent resolver.

# T-1280: `serve` writes the node's key under `./.podssh` of the working directory, though the cache is writable

**Source:** the eleventh outside black-box pass of T-809 (two testers with the debug binary of `main` at `23d31a7`; the documents alone; `relay serve` (with `--quic yes`, `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own and a stand-in relay with no reverse road, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

As uid 65534 with `PODSSH_CACHE_DIR=/opt/pt/c` (writable: the pair and the host key went there) and the working
directory a tree of root's, `podssh serve lab2 --authorized-key K` ended with `the node's key:
/workspace/podssh/.work/pass11/b/.podssh/node-lab2.key: Permission denied`: it chose `./.podssh`, the last candidate of
the cache's places, relative to the working directory. From a working directory of its own it used the cache.

## Premise

The tester's run; where `serve` picks the file of the node's key against the cache's candidates (`status` lists `./.podssh` last).

## Approach

The node's key goes where the pair and the host key went (the first writable place of the cache), never a relative
place before an absolute one that works; a test with a cache that works and a working directory that does not.

## Decision

podssh does not edit pod-identity (Q3). `podssh_relay::identity::file::load` and `existing` now look for the key only
in the directories of the places where the path can be looked at (`file::reachable`): a directory that answers
"permission denied" for the key's name has no key that can be read, and is left out of the search; a file that is
there and refused (mode, link, not a key) still stops it. The key is then made where it always was, in the first
writable directory of `places.dirs`, never a relative place before an absolute one that works.

Lost: skip every `PermissionDenied` of the read (a file of mode 000 would then be passed and a new identity made);
drop `./.podssh` from the read list (a key kept there by an earlier run is lost); ask podcrates to change
`load_split` (the fix is wanted now; a COORD issue may follow, with this as the ask: a read that cannot be looked at
is not a refusal).

## Prove

`cargo test -p podssh-cli --test serve_keys` (or the test that names the node's key) with a cache that works and a working directory that does not.

## Correction

The Premise is right that the file went to the working directory's place, but the cause is the read, not the choice
of a place to write. The error is `PATH: Permission denied`, the form of a failed read (`pod_core::files::read_own`),
not of a failed make (`no directory would take ...`). `pod_identity::file::load_split` reads each directory of
`places.read()` first, and a refusal other than "none there" stops the search with `?`, as a file that is there and
refused must (a new key is a new identity). The last directory, `./.podssh`, was in another user's tree: its path
cannot be looked at (`symlink_metadata` says `EACCES` for a name in a directory that cannot be entered), so the read
failed before the make, which would have used `PODSSH_CACHE_DIR` (`create_file_in_first`, the first writable one).


The test is `cargo test -p podssh-relay --test identity_file`, at the function that each road calls; no target
`serve_keys` exists.

## Done

2026-12-10, Linux x86_64. `podssh_relay::identity::file::load` and `existing` read only the places that the user may
enter (`file::reachable`), so a directory that answers "permission denied" (the working directory's `.podssh` in root's
tree) no longer stops the search, and the key is made in the first writable place of the cache. Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1276, T-1277, T-1279, T-1280 and T-1281: 5,251 passed; of the 6 that failed, four are T-1226's and two were repaired before the push (a sentence of the manual, a line of `io_error_lines`' table), then `cargo test -p podssh-cli --lib` (1,722) and `--test io_error_lines` (6) passed; clippy of the workspace with `-D warnings` clean;
`cargo test -p podssh-relay --test identity_file` (12 passed; the draft's table expected `/shut2` out, which a path's
components keep in: repaired). As uid 65534 (`setpriv`), the test binary passed whole, its directory of mode 000 among
them; planted (the filter taken out), that test fails as uid 65534. The cause is pod-identity's `load_split`, which
stops at any refusal of a read: its ask is in the COORD issue of this batch.

# T-1289: The DERP road waits 6 s for a stopped node, where the manual says 15 s, and no answer of "not here" comes

**Source:** the twelfth outside black-box pass of T-809 (two testers with the debug binary of `main` at `d33169ed`; the documents alone; `relay serve` (with `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own (a chain that reads each ClientHello, refusals of CONNECT, a TLS-ending page) and a stand-in with no reverse road, on the loopback; the default relay briefly), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`podssh ssh --derp-server relay.test:PORT root@derp:TICKET` to a stopped node ends in 6 s, with `ConnectTimeout=30`
too, where the manual says the road waits 15 s; the DERP server knew the node was down (`derp: the node key ... is
down`), but no "not there" answer came, so the client waited.

## Premise

The tester's run; pod-derp's limit of 6 s for each server beside T-1263's bound of 15 s, and the relay role's DERP server's answer to a packet for a node that is down.

## Approach

The manual says what the code does (6 s for each server, 15 s across them), or the code takes the 15 s; the relay
role's DERP server answers "not here" for a node it knows is down, so the client ends at once (a fix of the role, told
to COORD-169).

## Prove

`cargo test -p podssh-cli --test derp_road` (`derp_bound`): a stopped node with one server, the time and the line.

# T-1313: `podssh console`: a browser terminal over the tailnet, behind `tailscale serve`

**Source:** GitHub #442 (2026-12-10)
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** open

## Problem

Nothing in podssh serves a terminal to a browser. The owner asks for SSH in a browser over the tailnet, with no
client install, sessions that survive a browser crash, and no public listener or TLS code of podssh's own.

## Premise

- `pipe ws-listen:` refuses each request with an `Origin` (`crates/podssh-cli/src/man/notes_pipe.rs:72`); that stays right for it.
- `--cover` refuses a file over 1 MiB (`crates/podssh-cli/src/pipe/cover.rs:22`).

## Approach

As the issue gives it: a listener on a Unix socket or loopback behind `tailscale serve`; identity from its headers
checked by `whois`; an exact `Origin` check; single-use tickets; a `/term` WebSocket to tmux, ConPTY or a kept session
of `podssh serve`, resumed by byte count; static files with pinned hashes and no 1 MiB cap. The shared wire pieces are
asked of podcrates (PodUtils/podcrates#337). The issue lists the edge cases and the docs.

## Prove

As the issue's acceptance: a forged identity header, a replayed ticket, a foreign `Origin` and a tagged source are
refused; after a killed browser the tmux screen is back within 2 s; a live run against real `tailscale serve`.

# T-1314: `podssh console /rdp`: browser RDP through RDCleanPath to the machine's own RDP server

**Source:** GitHub #443 (2026-12-10)
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** open

## Problem

The browser console has no RDP. The owner asks for RDP in the browser to the machine's own RDP server over the
tailnet, with nothing typed.

## Premise

- No crate or command of podssh speaks RDCleanPath.
- The console that it extends is not built (T-1313).

## Approach

As the issue gives it: `/rdp` of the console reads the RDCleanPath request, ignores the client's destination, dials
only the local port, terminates TLS with a pinned certificate, and splices. A one-time credential for each attach. The
codec crate is asked of podcrates (PodUtils/podcrates#336). Frame pacing is optional and measured before a default.

## Prove

As the issue's acceptance, after T-1313: a request with a foreign destination dials the local port only; a changed
server certificate is refused; a live run against Windows Server and xrdp. Run with `cargo test -p podssh-cli`.

# T-1431: serve cannot take away a key without a signal, or from a command of the operator

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A program that lends a machine takes its key out of the file and must also send SIGHUP to each serve. Windows has no SIGHUP.

## Premise

- Read: `crates/podssh-cli/src/serve_keys_watch.rs:3` reads the files again at a refused key only, for a key that was added. A removal
  is read at SIGHUP, as `docs/cli.md` says.

## Approach

`--authorized-keys-command COMMAND` (as sshd's `AuthorizedKeysCommand`), asked at each login, and a switch that reads the files again at
each login when their time changed. A file or a command that fails keeps no key of a removed line, and says one line.

## Prove

A test: remove a line, and the next login with that key is refused with no signal. Run with `cargo test -p podssh-cli`.

# T-1432: No one command makes a restricted server from a list of members, with a folder for the receiver

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

A program writes keys, forced commands, names, renewals and a folder with `ssh_config` and a key by itself, to let machines reach each
other or to lend one.

## Premise

- Read: `podssh serve` has the parts (`authorized_keys` options, `--revoke-ends-sessions`,
  `crates/podssh-cli/src/flags/serve.rs`). No command takes a list of members and applies it.

## Approach

`serve --roster FILE`: a JSON list of members with key, end date and forced command; the file is read again when it changes, and a
member that left loses its sessions. `serve --receiver DIR` writes the folder for the other side: `ssh_config`, key, short text. T-1320
holds the fixed name that stock `ssh` uses; the relay codes are `podnet`'s.

## Prove

A roster with two members and one end date: each logs in, the ended one not, and a removed one loses its session. The folder works with
stock `ssh`. Run with `cargo test -p podssh-cli`.

# T-1441: serve records no session, so what was typed at a server is lost

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

A person or a team cannot read later what a session at a server showed. `tailscale ssh` can record.

## Premise

- Read: `crates/podssh-ssh/src/server/audit/mod.rs:55` and `:56` decline `pty.in` and `pty.out`.

## Approach

An opt-in of `serve` writes asciicast v2 files with the client's writer of T-033, with a limit of size, mode 0600, and a line at login
that says that the session is recorded.

## Prove

A session with the switch gives a file that `podssh play` plays; without it no file exists. Run with `cargo test -p podssh-cli`.
