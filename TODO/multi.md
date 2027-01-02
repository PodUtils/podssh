The backlog of work on many hosts and sessions at once: one command on many
hosts, host lists, broadcast, a control surface for agents, snippets, a host
picker, the facts and the jobs of the far host, a queue of jobs, and a hook
that hands an error report to a program that the user names. podssh stays a
CLI, with no GUI and no TUI (the operator's ruling of 2026-10-08,
`docs/decisions.md`). Most sources are the reports in GitHub #18 to #24
(`TODO/issues.md`).

# T-183: Run one command on many hosts

**Source:** GitHub #24 (fan-out with fail-fast and require-all-success, from
the bssh report); GitHub #18 (the bssh report, item 10: output modes and
`lablup/bssh:src/hostlist/`). Read in the reports, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

An operator runs one command on ten hosts with a shell loop. The outputs mix,
a slow host blocks the others, and no exit status says whether each host
succeeded. `podssh ssh` takes one destination, as OpenSSH does.

## Premise

- Measured: `podssh each a,b -- true` exits 64 (`unknown subcommand 'each'`),
  and `podssh ssh 'web1,web2' true` exits 64 (`',' is not allowed`).
- Read: remote output goes straight to the stdout and stderr of the process
  (`crates/podssh-ssh/src/io/msg.rs:156-173`), and podssh's own messages go to
  stderr with one `podssh: ` prefix (`crates/podssh-ssh/src/log.rs:139-171`).
  Two hosts cannot be told apart.
- Read: a host-key prompt waits for the user
  (`crates/podssh-ssh/src/hostkey.rs:213-264`); N prompts at once cannot
  work. `known_hosts` is appended under a lock since T-029
  (`crates/podssh-ssh/src/known_hosts.rs:349-426`).
- Read: with no cached token, each session mints one
  (`PodUtils/podssh:crates/podssh-relay/src/token.rs:135-180`); the relay allows 120 attempts
  with no token for each minute and address (`docs/relay.md:701`).

## Approach

1. A verb `each`: `podssh each [OPTIONS] HOSTS -- COMMAND`, HOSTS a comma
   list (T-184 adds braces and groups). The options: those of `ssh` that make
   sense for many hosts (`-p`, `-l`, `-i`, `-o`, `--direct`, the relay
   flags), and `--parallel N` (default 8, 64 at most), `--fail-fast`,
   `--output-dir DIR`.
2. One runtime, one task for each host, each on the existing path: the relay
   open and `podssh_ssh::run` (`crates/podssh-cli/src/ssh/mod.rs:362-456`,
   `crates/podssh-ssh/src/run.rs:44-94`). Invariant: no second SSH client.
3. Sinks: give `crates/podssh-ssh/src/io.rs:213-468` (and `crates/podssh-ssh/src/io/msg.rs:11-173`) a sink for stdout and
   stderr in place of the streams of the process, and give `Log` a prefix
   (`crates/podssh-ssh/src/log.rs:35-44`). Each line gets `HOST: `. With
   `--output-dir`, the bytes go unchanged to `HOST.out` and `HOST.err`, and
   the status to `HOST.status`.
4. No prompts: BatchMode is on (`crates/podssh-cli/src/ssh/login.rs:99`).
   An unknown host key refuses that host and gives its fingerprint and
   `-o StrictHostKeyChecking=accept-new`. stdin is not read
   (`crates/podssh-cli/src/ssh/resolve.rs:415`).
5. Get the token once, before the fan-out. Serialize `known_hosts::append`
   in the process with a mutex; T-029 covers two processes.
6. The exit status: the largest status of the hosts, and 255 for a host that
   could not connect or log in; 0 only when each host gave 0. `--fail-fast`
   starts no new host after a failure, and the running ones finish. A
   summary on stderr gives each host and its status.
7. In the same commit: `crates/podssh-cli/src/flags.rs:415-495`,
   `crates/podssh-cli/src/positionals.rs:7-351`, a `Parsed` variant,
   `crates/podssh-cli/tests/flag_table.rs:110-153`, the notes, an example,
   `docs/cli.md`, `docs/STATUS.md`. T-013 can then group the commands.

## Decision

Recommendation: a new verb, because `podssh ssh` keeps the command line and
the exit codes of OpenSSH for one host (`docs/cli.md:8396-8399`), and a list
of hosts changes both. The alternative, `podssh ssh --hosts LIST`, lost: one
flag would change what the exit status means.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test each   # the exit rule, --fail-fast, the refusals (64)
sh scripts/dev.sh check                # interop.sh: the hosts below
```

The test gives the statuses 0, 3 and 255 in each order. In
`scripts/interop.sh`, `each` with `podtest@127.0.0.1:2201,podtest@127.0.0.1:2203`
and `exit 3` exits 3, with one prefixed line for each host; a closed port
adds 255 and is named. Plant: return the status of the first host; the order
0, 3 must fail.

## Done

2026-10-12. Written as a draft, then merged over T-148 and T-181.
`crates/podssh-cli/src/each/` (`mod.rs`: the command line, the plan of each
host before anything connects, the summary and the exit; `fan.rs`: the
fan-out, the rule of the exit status and the summary's lines, plain
functions of the hosts' ends; `host.rs`: one host on the road and the SSH
client of `podssh ssh`, `transport::reach` and `podssh_ssh::run::run_outcome`,
and the token before the hosts; `out.rs`: the lines with their label, the one
writer, and the files of `--output-dir`), the rows of
`crates/podssh-cli/src/flags/each.rs`, and the notes of
`crates/podssh-cli/src/man/notes_each.rs`. In `podssh-ssh`: `io::Sink`, a
channel that takes a session's output in place of the process's streams,
carried by `Options::output` (the bytes unchanged, with no console's
conversion, which the writer does for a line); `Log::with_prefix`, which
puts the prefix on each line of a message; and a mutex of the process around
`known_hosts::append`. The calls made: the command line is `podssh each
[OPTIONS] HOSTS [--] COMMAND...`, the command's words joined as `ssh` joins
them; the flags are those of the Approach, and `-F`, `-J`, `-v`, `-q` and
`--relay-failover` too, with `-p` and `-l` as on `ssh`; a far line is
`HOST: LINE`, and podssh's own lines of a host are `podssh: HOST: ...`, each
line of a message, so that the rule that podssh's lines start with
`podssh: ` holds; the label is the host as the list writes it; a host named
twice runs once; a note or a warning that each host has is said once; one
writer task puts each whole line, through tokio's stdout and stderr, so that
a slow reader holds no host's session; a line of more than 64 KiB comes in
pieces, and a last line with no newline gets one; with `--output-dir` the
files are made before anything connects (73), their names have `%XX` for
each byte but a letter, a digit, `.`, `_`, `-` and `@`, two hosts whose
files differ only in case are refused (64), a status file of an earlier
run is removed, and a host that never ran has none; the token before the
hosts is `token::obtain` at the first relay host, skipped offline, with
`--direct` and with `PODSSH_CACHE_DIR=none` (then each host mints, as each
run does); a `SessionType` that asks for no command and a `node://` or
`iroh:` destination are refused (64), and the forwards, X11 and the control
socket of `ssh_config` are not used (said with `-v`); a host is not tried
again after a drop of the relay (T-025), as the phase of a try
(`podssh_ssh::retry`) is the process's; a host that never started adds
nothing to the exit, which a failure already made non-zero; `-q` leaves the
summary out. `cargo test -p podssh-cli --test each` (the statuses 0, 3 and
255 in each order and the plant's order 0, 3; `--fail-fast` on a paused
clock; the refusals, 64, offline; each host named with 255 offline; against
the test's server on the loopback, 0, 127 and 255 in each order, one line of
known_hosts after two sessions that met the key at once, the lines and the
files of `exit 3`, `--fail-fast` with one at once, and an unknown host key):
8 passed here (Windows 11). The unit tests of `each::` (the comma list,
`--parallel`, the names of the files, the lines): 5 passed; the lib suite,
283. The plant of the Prove, the first host's status as the exit: the
orders failed (`the_exit_is_the_largest_status_in_each_order` and
`each_order_of_0_127_and_255_exits_255_and_each_host_is_named`), and it was
taken out. In the merge: `io::Sink` also takes ZMODEM's screen (T-148); the
run's input moved from `crates/podssh-ssh/src/io.rs` to its own module,
`crates/podssh-ssh/src/io/input.rs`, so that the file keeps under 500
lines; and the note of `--output-dir` names the dot, the underscore and the
hyphen in words, as the check of the notes reads `_` as a variable. The
code has no Unix-only branch. The gate's checks
(`scripts/interop-each.sh`, sourced by `scripts/interop.sh`: OpenSSH and
Dropbear at once with `exit 3`, the orders 0, 3 and 3, 0, a closed port, the
bytes of `--output-dir`, an unknown host key, `--fail-fast`) passed in CI
(cad2885, the step `release`: `each.lines`, `each.order.0_3`,
`each.order.3_0`, `each.closed`, `each.output_dir`, `each.host_key` and
`each.fail_fast`); the planted defect in the gate, the first host's status,
waits for T-251. Each host's session
takes the process's records (`podssh_ssh::outcome`, `retry`, and the
handler's last error): a lost session's words may name another host's
error, and `podssh each` writes no `--result-file` and no line of the
session log.

# T-184: Host groups and brace expansion of host names

**Source:** GitHub #24 (csshw: cluster tags and `host{1..3}`; RustConn:
groups, and settings for each host); GitHub #18 (bssh:
`lablup/bssh:src/hostlist/`). Read in the reports, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

To reach `web1` to `web12`, a user types twelve names or relies on the
shell. dash, cmd and PowerShell do not expand `{1..12}`, and a settings file
is not a shell. A set of hosts has no name.

## Premise

- Measured: `podssh ssh 'web{1..3}' true` exits 64 (`'{' is not allowed`),
  and `podssh ssh '@web' true` exits 64 (`"@web": empty user name`). Thus
  `{` and a leading `@` are free.
- Read: each host is checked before a connection
  (`crates/podssh-cli/src/ssh/hop.rs:30-103`,
  `crates/podssh-ws/src/names.rs:10-32`).
- Read: the `Host` lines of ssh_config are patterns, not lists
  (`docs/cli.md:9285-9400`); they cannot define a group.

## Approach

1. A new module crates/podssh-cli/src/hosts.rs expands `PREFIX{A..B}SUFFIX`
   (a zero padding of A is kept: `{01..12}`), `{a,b,c}`, and nesting, as
   bash does. More than 1000 hosts, an empty list or a reversed range exits
   64.
2. `@NAME` reads the `[groups]` table of the settings file (T-048). A group
   can name groups; a cycle exits 78.
3. Expand first, then check each name with `parse_hop` and `check_host`, so
   that a bad name fails before anything connects.
4. The users: `each` (T-183) and the broadcast (T-185). `podssh ssh` refuses
   a pattern that gives more than one host, with 64 and the hint
   `podssh each`.
5. The settings for each host stay in the `Host` blocks of ssh_config
   (T-043).
6. In the same commit: `docs/cli.md` (the grammar), the notes of `each`,
   `docs/STATUS.md`.

## Decision

Recommendation: the braces of bash, because users know them and csshw uses
them. The alternative, ranges in brackets as in pdsh and bssh (`web[1-3]`),
lost: brackets already mean an IPv6 literal (`docs/cli.md:189-192`, T-007).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli hosts::
```

The cases: `web{1..3}`, `{01..10}` with its padding, `a{b,c}d`, nesting,
1001 hosts refused, `@group` from a fixture file, and a cycle refused.
Plant: drop the zero padding; the case `{01..10}` must fail.

## Done

2026-10-12. Written as a draft over T-183.
`crates/podssh-cli/src/hosts.rs` expands a word: the items at each comma
outside braces, the braces of each item in bash's order, the first pair
first and each result again, and `@NAME` from the table of groups; its
tests are in `crates/podssh-cli/src/hosts_tests.rs`, with the fixture
`crates/podssh-cli/tests/fixtures/groups.settings`. `settings.rs` reads the
table: after a line `[groups]`, each line is `NAME HOSTS`, into
`Defaults::groups`, and the whole table is expanded once as the file is
read, so that a fault of a group is the file's (78, with its line), refused
by each command that checks the settings (`pins::apply`), as each bad line
of the file is. `podssh each` expands its word with it before any host is
resolved, and `resolve_or_refuse` takes `hosts::one` of the destination.
The calls made: a range of letters (`{a..c}`) and a step (`{A..B..N}`, N
at least 1) are taken, as bash takes them; the padding is bash's, the width
of the wider of A and B when either starts with a 0 (`{1..010}` gives
`001`); an empty item of a list gives the rest alone, as in bash
(`w{,1}`), and an empty host is refused; blanks outside braces part hosts
as commas do, for the lines of the table, and a blank inside braces is
refused; braces that hold nothing, or neither a list nor a range, are
refused where bash would keep them as text, as no host name holds a brace;
a host given twice runs once; the limit of 1000 counts the hosts after
that, and a range is refused before it is made; a group that the command
line names and the table lacks is 64 and names the groups that there are,
while one that a group names is the file's (78); a group's name has
letters, digits, `.`, `_` and `-`, not first a `.` or a `-`, and a name
that is a setting's keyword, a group given twice and a table other than
`[groups]` are refused, so that a setting put after the table is not taken
for a group; a pattern that gives one host is that host for `podssh ssh`
and each command that resolves a destination as it does, so that a group
of one names a bastion, and one that gives more is refused (64), naming
`podssh each`. `cargo test -p podssh-cli hosts::` (`web{1..3}`, `{01..10}`
with its padding, letters and a step, `a{b,c}d`, nesting, `h{1..1001}`
and three other ways past 1000 refused, the other refusals, `@group` from
the fixture, `podssh ssh`'s pattern of one host and of three, and a cycle
of two groups and of one refused with its line, 78 also at run time):
5 passed here (Windows 11). `cargo test -p podssh-cli --test each --
braces_and_groups` (through the binary, offline: a group and a range give
five hosts, each named; the refusals of `each` and of `ssh`, 64; a group
of one for `ssh`; a cycle in the file, 78): passed, with the 8 tests of
T-183, 9 in all; the lib suite, 287; `--test flag_table` and `--test
man_flag_parity`, 8 and 5; clippy clean. The plant of the Prove, the
padding dropped: `a_range_gives_each_number_and_keeps_a_zero_padding` and
`a_group_of_the_settings_file_names_hosts_and_groups` failed, and it was
taken out. The broadcast of T-185 is not built: it will
take the same word.

# T-185: Interactive broadcast to several sessions, with an emergency stop

**Source:** GitHub #24 (csshw: a daemon and N clients,
`whme/csshw:src/daemon/grid.rs`; MobaRust: a broadcast with an emergency
disable; rssh: a workbench of sessions); GitHub #21 (meatshell: quick
commands to each session). Read in the reports, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

To type the same commands on several hosts, a user needs csshw, the
`synchronize-panes` of tmux, or a GUI. A broadcast mistake costs N times, so
a broadcast needs a stop that works at once.

## Premise

- Read: a session reads stdin on its own task and sends each chunk to one
  channel (`crates/podssh-ssh/src/io/input.rs:102-122`,
  `crates/podssh-ssh/src/io.rs:279-356`).
- Read: escapes work only at the start of a line, and only with a pty
  (`crates/podssh-ssh/src/escape.rs:1-8`).
- Read: each session can live in one process, so a broadcast needs no
  listener (`docs/target-environment.md:99-103`).

## Approach

1. Line mode: `podssh each --interactive HOSTS` opens a shell with no pty on
   each host (T-183, T-184). Each output line has its `HOST: ` prefix. The
   local terminal keeps its normal mode, so that its own line discipline
   edits the line.
2. Each line goes to the selected hosts. A line that starts with `:` is for
   podssh: `:only HOST...`, `:all`, `:none`, `:list`.
3. The emergency stop is a key that the terminal turns into a signal:
   Ctrl-\ (SIGQUIT) on Unix, Ctrl-Break on Windows. It clears the selection
   and the queued input at once, also while a line is half typed, and says
   "broadcast stopped; :all starts it again".
4. With `--confirm`, a line for more than one host waits for a second Enter.
   Ctrl-C goes to no host; `:intr` sends the `signal` request to the
   selected hosts (T-131 measures which servers honour it).
5. Each host has a queue of 64 KiB. A host whose queue is full leaves the
   selection with a message; typed input is never dropped silently.
6. No panes and no full-screen view: podssh has no TUI (the operator's
   ruling of 2026-10-08). Line mode is the whole feature.
7. In the same commit: the notes of `each`, `docs/cli.md`, `docs/STATUS.md`.

## Decision

- **The queue is the session's input, which the caller can take back.**
  `podssh_ssh::io::Feed` (`crates/podssh-ssh/src/io/feed.rs`) is a
  session's input in place of stdin (`Options::feed`, `Input::fed`): the
  hub puts each line in, and the session takes one line only when it can
  send it, so each line that waits for a slow host is in the feed, where
  the stop takes it back. Lost: a channel of tokio for each host and a task
  that passes the lines on, as `io::Input` reads stdin; the task and the
  channel would hold up to three lines that the stop can no longer reach.
- **`:intr` goes through the same feed.** The loop of the session
  (`Termination`, `crates/podssh-ssh/src/terminal/termination.rs`) sends
  `signal INT` when the feed asks, and goes on. Lost: a second channel
  in `Options`, and a new arm in the loop of `io.rs`, which several drafts
  change.
- **A full queue refuses the line for that host alone.** The line goes to
  the other hosts; the full host leaves the selection, podssh names it, and
  the summary counts the lines that did not reach it. Lost: dropping the
  queue (typed input dropped), waiting for the slow host (one host would
  stop the broadcast for each host), and a part of a line.
- **The stop drops what waits, and ends no session.** It selects no host,
  and drops each queue, a line that waits for `--confirm`, the start of a
  line, and what podssh read and did not act on yet. A line that a session
  has taken is in the SSH channel, or is the one line that it sends now:
  that goes. Lost: closing each session at the stop, which would cost once
  for each host, as the mistake that the stop is for; `exit` and the end of
  the input remain.
- **The stop is armed before anything connects, and always.** Where
  tokio cannot set the handler, podssh exits 78 (`Fault::Capability`: a
  probe that the mode needs failed). A SIGQUIT that was ignored at the
  start (`&` in a script leaves it so) is armed too, unlike the SIGINT of
  T-293: a stop that is off in some runs is no stop. Lost: a broadcast with
  no stop, and keeping an ignored SIGQUIT ignored.
- **Ctrl-C goes to no host, and cuts only after the end of the input.**
  While the input goes on, it says what to type; after the end of the
  input, it ends the wait for the shells that still run, each with 130 (as
  T-293's `End::Interrupted`). Lost: Ctrl-C that ends podssh at once
  (OpenSSH's way for `-T`): one key cuts each shell; `signal INT` to each
  selected host at Ctrl-C (T-293's way for one host): a key typed by habit
  would signal many hosts, so `:intr` asks for it by name. Ctrl-C is armed
  even when SIGINT was ignored at the start: it ends nothing while the
  input goes on.
- **`:only` names a host by its label, or by its label without `USER@`**,
  and a word takes the braces and the groups of HOSTS
  (`crates/podssh-cli/src/hosts.rs`); a word that names no host changes
  nothing. Lost: a part of a name, which can select a host that the user
  did not mean. A line that starts with `::` goes to the hosts with one `:`
  less: `:` is a command of the shell (`: > file`).
- **`--confirm`: an empty line is the second Enter.** Another line drops
  the line that waits, with a word, and is read as a new line; an empty
  line is never held. Lost: an answer `y`, which is also a command that a
  host could run.
- **64 hosts at most with `--interactive`**, the most of `--parallel`:
  each host is open at once. `--parallel`, `--fail-fast` and `--output-dir`
  are refused (64), as they are for a command. A `RemoteCommand` of
  `ssh_config` is not used, with a note of `-v`; a `SessionType` that asks
  for no shell is refused (64).
- **The exit status is the shells'**, the largest, as for a command; a
  host whose queue was full keeps its status, and the words at the time and
  in the summary say what it missed. Lost: a status of its own for a missed
  line: no code of sysexits fits, and 1 is a remote status.
- **The banner and the note at the end of the input are left out with
  `-q`**; the answers to the commands and the stop's words are not.
- **The tests' server is the test's own**
  (`crates/podssh-cli/tests/each_interactive/shell.rs`), with a shell that
  reads lines, as a shell on a pipe does; the server of
  `crates/podssh-cli/tests/ssh_harness/mod.rs` runs commands and gives no
  shell, and the file is at 494 lines, which four drafts change. The stop
  is tested by SIGQUIT through a pipe on Unix; by `Ctrl-\` typed into a
  pty that is podssh's controlling terminal on Linux (the pty of
  `pty_harness` is no controlling terminal, so the test gives one with
  `setsid` and `TIOCSCTTY`); and on Windows by Ctrl-Break typed into a
  pseudo console,
  as a key of the win32 input mode (VK_CANCEL with Ctrl), since no byte is
  Ctrl-Break: the keys that `crates/podssh-cli/tests/console.rs` types for
  T-295.
- **The gate's check is `scripts/interop-broadcast.sh`**, sourced at the
  end of `scripts/interop-each.sh`, as `scripts/interop.sh` has 500 lines;
  its file is `/tmp/podssh-after-stop`, the name of the Prove with
  podssh's prefix. After the stop it also types `:all`, which must start
  the broadcast again: a planted stop that ends podssh (no handler, so
  SIGQUIT's default action) then fails too.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test each -- interactive   # the selection, the queue limit, SIGQUIT
sh scripts/dev.sh check                               # interop.sh: the lines below
```

In `scripts/interop.sh`, lines from a pipe go to the ports 2201 and 2203.
After `:only 127.0.0.1:2203`, `echo only` reaches one host. After
`kill -QUIT`, the line `touch /tmp/after-stop` makes no file. Plant: ignore
SIGQUIT; the check of `/tmp/after-stop` must fail.

## Done

2026-10-13, written as a draft; merged in `d1c5bd1` with no run. Each
result below was measured on 2026-10-30: natively on Linux (a Claude Code
cloud container, Rust 1.99.0), and in CI at `d1c5bd1` (run 41040124516:
each job green, the Windows tests and the gate's steps in the build image).

- **The SSH client** (`crates/podssh-ssh`): `io::Feed`
  (`crates/podssh-ssh/src/io/feed.rs`), lines in, taken back, the end, and
  `signal INT` requests; `Options::feed`; `Input::fed`, which reads the
  feed and never stdin; `session::run` takes the feed when the options give
  one; `Termination::fed` sends the feed's `signal INT` on the channel, and
  the session goes on.
- **The command** (`crates/podssh-cli/src/each/broadcast/`): `--interactive`
  and `--confirm` (the rows of `crates/podssh-cli/src/flags/each.rs`,
  routed in `dispatch.rs`); `host::shell_plan`, the plan of `each` with a
  shell, no `RemoteCommand` and no `signal INT` at Ctrl-C; `hub.rs`, the
  lines and the commands `:all`, `:none`, `:only`, `:list`, `:intr`,
  `:help` and `::`, `--confirm`, the queue of 64 KiB, the stop, the end and
  the end of a host; `keys.rs`, the stop key and Ctrl-C, armed before
  anything connects; `mod.rs`, the refusals (64), the shells on `each`'s
  road and writer, stdin, and the summary.
- **The manual**: the two rows, two notes of `each`
  (`crates/podssh-cli/src/man/notes_each.rs`), an example, the exit codes
  78 and the remote status, and the help of COMMAND. `docs/cli.md` ("The
  broadcast: `--interactive`") and `docs/terminal.md` ("What podssh reads
  from the terminal") say it.
- **The tests**: `cargo test -p podssh-ssh io::feed` (5 tests: the order
  and the end, a reader that waits, a take with the signals, each signal
  once, an input that is fed): 5 passed;
  `cargo test -p podssh-cli broadcast::` (9 tests of the hub): 9 passed;
  `cargo test -p podssh-cli --test each -- interactive` (on each system:
  the refusals, the lines and the selection, `--confirm`, `:intr`, a full
  queue; on Unix: SIGQUIT, and Ctrl-C after the end of the input; on Linux:
  `Ctrl-\` in a pty; on Windows: Ctrl-Break in a pseudo console): on
  Linux 8 passed, the 3 of Unix among them; on Windows, CI's job `windows`
  passed with the default tests, Ctrl-Break in a pseudo console among them.
  The Windows test types Ctrl-Break as the test of T-295 types it, where the
  pseudo console gave a CTRL_BREAK_EVENT.
- **The planted defects**, natively, each alone: the stop ignored
  (`Key::Stop => {}` in `crates/podssh-cli/src/each/broadcast/mod.rs`) failed
  `interactive_sigquit_stops_the_broadcast_and_drops_what_waits` and the
  test of `Ctrl-\` in a pty; the stop that does not take the queues back (no
  `feed.take()` in `Hub::stop`) failed
  `the_stop_clears_the_selection_what_waits_and_a_half_line_at_once` and
  the SIGQUIT test; no limit of the queue (no check of `QUEUE` in
  `Hub::send`) failed `a_host_whose_queue_is_full_leaves_the_selection_with_a_word`
  and `interactive_a_full_queue_takes_its_host_out_of_the_selection`.
- **In the build image** (CI at `d1c5bd1`): lint (clippy 1.99 and fmt)
  green; `scripts/interop-broadcast.sh` against OpenSSH and Dropbear:
  `score broadcast 3 0 0 0 0 3` (`broadcast.both`, `broadcast.only`,
  `broadcast.stop`), and 587 ids of 41 harnesses met
  `scripts/interop-baseline.txt`.
- **What waits for T-251**: the plant of `scripts/interop-broadcast.sh`
  (SIGQUIT ignored) in the image, and the planted pseudo console on Windows.
- **Later** (the research of 2026-10-30): dtach and abduco take `Ctrl-\` as
  their key to detach, so a user of either beside podssh may want another
  stop key; a setting for it is a small follow-up, not a defect of this
  entry.

# T-186: A control surface for agents on live sessions

**Source:** GitHub #24 and GitHub #20 (tty7: `run`, `split`, `send`,
`wait --until free` and `capture`,
`l0ng-ai/tty7:crates/tty7-cli/src/commands.rs`); GitHub #19 (fux: a command
prompt for each command of the multiplexer). Read in the reports, not
verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

An agent wants to open a shell once, send keys, wait until the output stops,
and read the screen, over several of its own calls. Each run of
`podssh ssh` is one connection that ends with the process.

## Premise

- Read: a session that outlives the call of the agent lives in another
  process, and that process needs a local endpoint for requests: a
  listener. The operator ruled on 2026-10-08 (`docs/decisions.md`): a local
  listener is allowed when the user asks for it and a probe at run time
  allows the bind; loopback and AF_UNIX by default; the user can configure
  the address and can turn listening off.
- Read: `-M`, `-O` and `-S` are refused by name
  (`crates/podssh-cli/src/flags.rs`, lines 240-245 at `5fb9c1e`); `ControlMaster` is ignored
  (`crates/podssh-cli/src/ssh/keywords.rs`, line 78 at `5fb9c1e`).
- Read: with no listener, T-055 (`podssh mcp` over stdin and stdout) gives
  an agent tools for the life of one process.

## Approach

1. The probe first, with the listener code of T-177: socket, bind and listen
   on an AF_UNIX path in a state directory of mode 0700 (the chain of
   `crates/podssh-relay/src/cache.rs`). `--socket PATH` sets another path. A
   refusal exits 77 with the errno; with listening turned off
   (`PODSSH_LISTEN=no`, T-177), `session start` exits 78 before the probe.
2. `podssh session start NAME [ssh options] HOST` starts a background
   podssh that holds one SSH session with a remote pty. Then
   `session send NAME TEXT`; `session wait NAME --idle 2s` or `--match TEXT`
   (with a time limit); `session capture NAME` (the last 64 KiB, or the
   screen after T-161); `session stop NAME`; `session list`.
3. The socket has mode 0600, and the uid of each peer is checked. No TCP: a
   TCP peer cannot be checked, and a request runs commands. Windows: a named
   pipe, in a later step.
4. One JSON line for each request and each answer, with a version first.
5. The background podssh ends with its session, after `stop`, or after 1 h
   with no request, and removes its socket. Credentials never cross it.
6. In the same commit: `docs/cli.md`, the notes, `SECURITY.md:303-338` (a
   local socket that runs commands), `docs/STATUS.md`. T-039 can use the
   same background process.

## Decision

Decided in the work (2026-10-13):

- The background podssh is this binary again. `start` runs `podssh session
  serve --detach` with the words of its own command line, and `serve` is a
  subcommand that the manual names, for a program that keeps the daemon
  itself. The child leaves the session of its starter (`setsid`; on
  Windows a process with no console, in a group of its own, which inherits
  none of the starter's standard handles). After its line of ready
  (`--detach`) it writes nothing more on stdout and stderr. `start` passes
  on what the child says until then, and gives the child's exit code when
  the child ends first. Lost: a daemon that the user starts with `&`, as
  `podssh agent`: the call of an agent that runs `CMD &` often waits for
  the pipes that the job holds, and a login that fails would show only at
  the next call. Lost: a fork before the runtime: Windows has none, and one
  road for both systems is tested once. Lost: a variable of the
  environment that makes `start` the daemon: a hidden switch, which the
  checks of the manual do not see.
- `start` returns when the session's request went to the server
  (`podssh_ssh::retry::phase` is `Requested`): after the login and the pty,
  so that a host key or a login that fails gives `start` its 255 and its
  lines. Lost: ready at the bind, which hides a failed login until the next
  call.
- The session runs on `connect_and_run` of `podssh ssh`, now `pub(crate)`,
  on each road of `podssh ssh`. A pty is forced; there is no escape
  character, no forward, no X11 and no control socket. Its output goes
  into a sink (`io::Sink` of T-183), and its input comes from a new
  `io::Feed` of `podssh-ssh` (`Options::input`). The feed is taken at the
  first read, so that a try after a drop of the relay before the request
  (T-025) still finds it. Lost: a second SSH client (the invariant of
  T-183); a feed taken when the session starts, which such a try loses.
  No `BatchMode` is forced: the daemon has no terminal (its stdin is the
  null device, and `setsid` left the controlling terminal), so a prompt
  goes to `podssh agent` or to `SSH_ASKPASS`, the user's own program, or is
  refused as with no terminal.
- `capture` gives the screen, not the bytes. A model of a terminal in the
  session's podssh reads each byte of the session's output from the
  first: `vt100` 0.15, the model of the oracle of T-200, which becomes a
  dependency of the binary (pure Rust over vte, in the lock already). Its
  rows come with no blank at their ends, as `tmux capture-pane` gives them.
  `--raw` gives the last 64 KiB through the ring of T-221, from a
  boundary. Lost: the bytes alone, as step 2 planned: an agent must then
  read a terminal's sequences. Lost: the snapshot of T-161, which is the
  model of a far end that keeps a shell, and waits for `podssh serve`
  (Q32); this side reads the whole stream already. The cost: a new
  dependency of the binary, and a model of 80 by 24 cells for each session.
- `wait --idle` counts the quiet from the later of the last output and the
  last send. Output that stops inside a sequence or a character has not
  stopped until `Tracker::open` (T-221, now public) is false, or 10 s
  passed. Lost: the quiet from the last output alone: a wait right after a
  send then returns before the command answers (the plant of
  `quiet_counts_from_the_last_output_or_the_last_send`).
- `--match` reads the text since the last send, with each sequence and
  each control byte but LF and TAB taken out, by the states of the
  grammar. Lost: the raw bytes, where a colour between two letters hides a
  match. Lost: the screen, where the text of an earlier command matches at
  once. The echo of the typed line is output too; the manual says so.
- The daemon stays 60 s after its session ended, so that the last screen
  and the status can be read; `wait` and `send` then give 69 and the
  status. Lost: the end at once (step 5), which loses what a program
  printed before it exited.
- `send TEXT` adds Enter (CR; `--no-enter` leaves it out), and reads `\r`,
  `\n`, `\t`, `\e`, `\xNN` and `\\`, as `--send` of T-191 reads its
  escapes; each other `\` is refused. With no TEXT, stdin goes as it is,
  so that a password never stands in a command line. Lost: keys by name, as
  tmux has them (`Enter`, `C-c`): a table of names, where an escape names
  each byte.
- The protocol: one connection can carry several requests, each a JSON line
  with the version first (`"schema":1`, as the other JSON of podssh names
  its version), the session's name and its operation. A request for
  another name is refused (64). Each answer has the exit code that the
  client gives. Text goes as a string, or as base64 when it is not UTF-8.
- The socket: `NAME.sock` in `sessions/` of the first directory of the
  cache's chain that podssh can make private and whose path fits the
  address of a socket; a client looks in each, in order.
  `PODSSH_CACHE_DIR=none` keeps no file, so `start` then needs `--socket`
  (78). On Windows it is an AF_UNIX socket there too (Windows 10 1803 and
  later), through the listener of T-177, which checks the user of the
  client's token; `--socket \\.\pipe\NAME` takes a named pipe, and a
  refused bind names it. Lost: a named pipe by default, as `podssh agent`:
  `list` would need a second way to find the sessions, where one directory
  serves both systems. So the later step of step 3 is done here: the
  listener of T-177 serves both kinds.
- A name has letters, digits, `_` and `-`, 32 at most, as `--persist-name`
  has: it names the socket's file. The subcommand comes first, so that
  `start` can give `serve` its words unchanged.
- The master of T-039 is not used for this. Its clients pass their
  descriptors (SCM_RIGHTS), so the master has no copy of the output to
  model, and Windows has no such master.

## Prove

```sh
export CARGO_BUILD_JOBS=4
sh scripts/dev.sh check
sh scripts/test_in_box.sh target/x86_64-unknown-linux-musl/release/podssh
```

In the gate: start, send `echo hi`, wait for 2 s of silence, the capture
holds `hi`, stop; the socket has mode 0600; a client of another uid is
closed; with `PODSSH_LISTEN=no`, `session start` exits 78. In the box, which
refuses `bind`, `session start` exits 77 and names the probe. Plant: skip
the check of the uid; the check of the other uid must fail.

## Correction

2026-10-11, T-039: `-M`, `-S`, `-O`, `ControlMaster`, `ControlPath` and
`ControlPersist` work now, on Unix, with OpenSSH's control protocol
(`crates/podssh-cli/src/ssh/control.rs`, `crates/podssh-ssh/src/mux/`):
a control surface can speak to a master's socket as `-O` does.

## Done

2026-10-13, written as a draft; merged on 2026-10-30, when the main session
built it and ran each check below.

- `crates/podssh-cli/src/session/`: `mod.rs` (the command line, checked
  before anything runs, 64; the text of `send`), `start.rs` (the child,
  its line of ready, and the standard handles of a daemon), `daemon.rs`
  (`serve`: the refusals before the bind, the bind through the listener of
  `podssh pipe`, the session through `connect_and_run`, the requests),
  `model.rs` (the screen, the ring, the text of a match, the quiet),
  `wire.rs` (the protocol), `place.rs` (the place of the socket) and
  `client.rs` (`send`, `wait`, `capture`, `stop`, `list`). The flag rows
  are in `crates/podssh-cli/src/flags/session.rs`, the notes in
  `crates/podssh-cli/src/man/notes_session.rs`; an example, the exit codes
  and a row of FILES are in the manual.
- `podssh-ssh`: nothing, at the merge. The draft added its own `io::Feed`
  (a channel of 64 pieces, on which a send waited 30 s) and
  `Options::input`; `main` had T-185's `io::Feed` and `Options::feed` since
  `d1c5bd1`, so the merge kept those, and the daemon puts each text that
  `send` gives into the feed, which holds it until the session reads it, as
  keys typed ahead. `podssh-terminal`: `Tracker::open` is public. `podssh-cli` depends on `podssh-terminal` and
  `vt100` (their lines in `Cargo.lock` written by hand), and on the
  console's feature of `windows-sys`, which `podssh-ssh` builds already.
  `scripts/check-repo.py` allows the bind of
  `crates/podssh-cli/src/session/daemon.rs`.
- The documents: `docs/cli.md` (a section, and its exit codes),
  `SECURITY.md` (a session's socket types into its shell), `README.md`,
  `docs/architecture.md`, `docs/target-environment.md`, `docs/terminal.md`
  and `docs/STATUS.md`.
- `cargo test -p podssh-cli session::`: the command line and its refusals,
  the escapes of `send`, the protocol both ways, the place of the socket;
  and the model: the text of a match, the quiet after a send, a pause
  inside a sequence, the screen and the raw bytes: 13 passed.
- `cargo test -p podssh-cli --test session`, against the test's server
  with a pty: start, the modes on Unix, send, wait, capture and `--raw`,
  `--match`, 75 at the limit, list, a second start refused (69), stop and
  the socket gone; a command that exited 3 (69 with the status, and the
  screen still read); the refusals before anything listens (64, 69, and 78
  with nothing made); a closed port (255, and no socket): 4 passed, in
  2.6 s. `--test flag_table` 8, `--test man_flag_parity` 6 and `--test
  man_page` 10 passed. The lib suite found one defect of the draft: the note
  of the socket said `AF_UNIX`, which the check of the names in the notes
  reads as a variable that ENVIRONMENT must list; the note says "a
  Unix-domain socket" now, and the lib suite passed, 385. In all,
  `podssh-cli` and `podssh-terminal` passed 1131 of 1132, the one the note.
  clippy `-D warnings` clean; rustfmt expanded two variants of an enum.
  With the draft, `crates/podssh-cli/src/flags.rs` reached 501 lines; the
  rows of `ts` and `man` moved to `flags/ts.rs` and `flags/man.rs` (467
  lines left), and the tests of the flags, the manual and the tree passed
  again.
- Planted, to run: `Model::idle_left` with no `last_send` must fail
  `quiet_counts_from_the_last_output_or_the_last_send`, and with no
  `Tracker::open` must fail
  `output_that_pauses_inside_a_sequence_has_not_stopped`. Each plant failed
  its test, and no other.
- Waits for T-251: `scripts/interop-session.sh`, sourced by
  `scripts/interop-each.sh` (OpenSSH and Dropbear; the modes; a client of
  another user at `@NAME`; `PODSSH_LISTEN=no`; 12 ids in
  `scripts/interop-baseline.txt`), with the Prove's plant: the check of the
  user skipped in `crates/podssh-cli/src/pipe/listen.rs` must fail
  `session.other_user`. And the box's step in `scripts/sandbox-check.sh`
  (`session start exit=77`).

# T-187: Snippets and argument templates, shown before they run

**Source:** GitHub #24 (MobaRust: macros reviewed before they run; rssh:
snippets; csshw: argument templates such as `{{USERNAME_AT_HOST}}`). Read in
the reports, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

An operator repeats long commands, and edits host names into them by hand. A
typo, or a value with a quote in it, runs the wrong command. A stored
command must be shown, with its values in it, before it runs.

## Premise

- Read: the remote command is the words of the command line joined with
  spaces, as OpenSSH joins them
  (`crates/podssh-cli/src/ssh/hop.rs:131-132`); podssh quotes nothing.
- Read: podssh can ask on the controlling terminal or through `SSH_ASKPASS`,
  and refuses when nobody can answer (`crates/podssh-ssh/src/prompt.rs:51-93`).
- Read: no settings file exists yet; T-048 adds it.

## Approach

1. Snippets in the `[snippets]` table of the file of T-048:
   `NAME = "COMMAND"`. The placeholders: `{{host}}`, `{{user}}`, `{{port}}`,
   and `{{1}}` to `{{9}}`. An unknown placeholder exits 78.
2. `podssh ssh --snippet NAME HOST [ARGS]`, and the same flag on `each`
   (T-183). A snippet and a command together exit 64.
3. Quote each value for a POSIX shell (`'` becomes `'\''`): a value is one
   word and runs nothing. The manual says that a template for another shell
   must not put a placeholder inside its own quotes.
4. Show the whole command on stderr, then ask `Run it? [y/N]`
   (`crates/podssh-ssh/src/prompt.rs:51-73`). With no terminal, exit 64
   unless `--yes` is given. For `each`, ask once and list the hosts.
5. In the same commit: `docs/cli.md`, the notes, an example,
   `docs/STATUS.md`.

## Decision

- **The words after the host are the values.** `podssh ssh --snippet NAME
  HOST [WORD...]`: the words must be as many as the highest `{{N}}` of the
  command, and a word that no placeholder takes is refused (64), as it
  would be a command of its own: this is the refusal of "a snippet and a
  command together". Lost: `--arg N=VALUE` flags, which double the typing
  for each value; and `--` between the values and a command, for which
  OpenSSH's command line has no place.
- **`{{host}}` is the host that podssh connects to**, after `HostName`, as
  OpenSSH's `%h`; the label that the question shows is the host as the
  command line names it. Lost: the alias as typed (`%n`), a name of this
  host's `ssh_config` that the far host does not know.
- **POSIX quotes, and a plain value as it is.** A value of letters, digits
  and `@%+:,./_-` goes in bare, so that the command that the question
  shows reads as one would type it; any other value goes in single quotes.
  `=` and `~` are quoted (zsh and each shell read them first). Lost:
  quotes on each value (a noisier question); quotes for the far shell
  found by a probe, which would need a connection before the question.
- **A placeholder inside the command's own quotes is the file's fault**,
  in single and in double quotes (78), and so is a quote that does not
  close, which also finds a `#` that the file read as a comment. Lost:
  quotes of another kind inside double quotes (`\$`, `` \` ``, `\"`), a
  second rule to get right; and a warning alone, which runs the command.
- **The values go in after the resolve.** The command line goes through
  the resolve with the command as written, so that `Match command`, the
  request and the checks of `--persist`, `--attach` and `--sudo` see a
  command; `Chosen::apply` then puts the values in, once the user, the host
  and the port of `ssh_config` are known. Lost: the values before the
  resolve (the user and the port of `ssh_config` are not known then); and
  a second resolve with the values in, which reads `ssh_config` twice.
- **The question goes where the answer comes from.** It holds the whole
  command, on the terminal or to `SSH_ASKPASS`, as stderr can go
  elsewhere; with `--yes` the command goes to stderr, and `-q` (or a
  `LogLevel` below `INFO`) leaves it out. With nobody to ask, the command
  is shown on stderr before the refusal, so that a script's log shows what
  did not run. `-G` asks nothing and runs nothing.
- **`BatchMode` forbids the question**, as it forbids each prompt (the
  Approach does not say): a script with `BatchMode=yes` and a terminal
  that nobody watches would wait 60 s. For `podssh each`, which turns
  `BatchMode` on for its hosts, the value of `-o` and `ssh_config` before
  that is kept in `Plan::batch_mode`, and one host with it is enough.
- **Each end that does not run is 64**: no, Ctrl-D, a failed askpass
  program, nobody to ask. Lost: 255, which tells a script that a
  connection failed; 1, a status of the remote command; 130, a signal.
- **`podssh each` asks once**, after each host is resolved and before a
  file of `--output-dir` is made, and shows the command once when each
  host has the same.
- **The gate's check takes two values.** The Prove's value
  `a'b; touch /tmp/inj`, put in with no quotes, leaves a quote open: `sh`
  refuses the line, and the `touch` does not run, so the plant would fail
  the check by its output alone. `scripts/interop-snippets.sh` gives `a'b`,
  which must come back unchanged, and `x; touch MARK`, which must come
  back unchanged with no MARK: the plant fails each. It is sourced at the
  end of `scripts/interop-each.sh`, as `scripts/interop.sh` has 500 lines,
  and uses its `e()`.
- **The askpass test runs on Unix.** On Windows a batch file cannot take
  the question as an argument: the standard library refuses a line break
  in the arguments of a `.cmd` (`batch file arguments are invalid`). The
  host-key question has the same lines; Windows gets `confirm` with a
  test's answers, and the runs with `--yes` and with nobody to ask.
- The rows of `--snippet` and `--yes` are in
  `crates/podssh-cli/src/flags/snippet.rs`, the same on `ssh` and `each`,
  so that `flags.rs` stays under 500 lines.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test snippets   # the expansion, the quoting, the refusal with no terminal (64)
sh scripts/dev.sh check                    # interop.sh: the injection check below
```

In `scripts/interop.sh`, the snippet `printf %s {{1}}` with the value
`a'b; touch /tmp/inj` prints the value unchanged, and `/tmp/inj` does not
exist on the server. Plant: insert the values with no quotes; `/tmp/inj`
then exists, and the check must fail.

## Correction

2026-10-13: the premise "no settings file exists yet; T-048 adds it" is
gone: T-048 is done, and `crates/podssh-cli/src/settings.rs` reads the
file, with the table `[groups]` of T-184 after its settings. `[snippets]`
is a second table of it.

## Done

2026-10-13. Finished from the start that an earlier agent left
(`snippets.rs` alone). `crates/podssh-cli/src/snippets.rs`: the pieces of
a command (text and placeholders, the refusals of a template), the
quoting, the expansion, the line of the table, `choose` (the command
line), `shown`, `confirm` with an `Asker` (the terminal or `SSH_ASKPASS`
through `podssh_ssh::prompt`, or a test's answers) and `settle`, which
fills the snippet in for each resolved connection and asks once.
`settings.rs` reads `[snippets]` beside `[groups]`, in either order, into
`Defaults::snippets`, and refuses a third table; `hosts::is_group_name`
names a snippet too. `SshArgs` has `snippet` and `yes`, and a second
`--snippet` is refused as a second `-J` is. `ssh::run` and `each::run_each`
choose the snippet before the resolve and settle it after, before
anything connects; `each::host::Plan` keeps `batch_mode`. The manual: the
rows of `crates/podssh-cli/src/flags/snippet.rs` on `ssh` and `each`, a
note of each, FILES, and an example; `docs/cli.md` has the section
"Snippets", and the settings file and `podssh each` name it. The gate:
`scripts/interop-snippets.sh` (OpenSSH and Dropbear: `a'b` and
`x; touch MARK` each come back unchanged and MARK is never made; the
question answered y and n by an askpass program; `each --snippet` with the
user, host and port of each host) and its 7 lines in
`scripts/interop-baseline.txt`. `crates/podssh-cli/tests/snippets.rs`,
with the fixture `crates/podssh-cli/tests/fixtures/snippets.settings`: the
values quoted (the exact command of the Prove's value), and on Unix each
hostile value through `sh -c`, back unchanged and its command never run;
the refusals of a template and of the table (78, with the line); the
command line (64); `confirm` with a test's answers (only y or yes runs it,
a cancel and nobody to ask refuse, `BatchMode` refuses, `--yes` and `-q`);
through the binary with no terminal, the refusals before anything connects
(64, the command shown, no file of `--output-dir`) and a bad table (78);
against the test's SSH server on the loopback, `ssh` and `each` with
`--yes` (exit 3 of `exit {{1}}`, the command shown once), and with no
`--yes` no connection; on Unix, the answers y and n of an askpass program.
`cargo test -p podssh-cli --test snippets`: 7 passed on Windows 11 and 9
in the build image (with the tests of Unix). `cargo test -p podssh-cli
--lib`, 292 passed (the settings, the hosts, the notes and the examples of
the manual), and `--test flag_table`, `--test man_flag_parity`, `--test
each` and `--test settings`: passed; `cargo test -p podssh-cli`, 795
passed. Clippy and rustfmt: clean. The plant of the Prove, the values in
with no quotes (`expand` with no `quote`): `each_value_is_one_quoted_word`
failed; restored, it passed. In the build image (the steps `lint` and
`release`, green; interop 533 passed, 0 failed),
`scripts/interop-snippets.sh` against OpenSSH 10.3p1 and Dropbear: 7 of
7, the value `a'b` back as one word and a command in a value back
unchanged and not run on each server, the question through `SSH_ASKPASS`
answered y and n, and `each --snippet` on each host. Planted in the image, the values with no
quotes: the four checks `snippets.quote.*` and `snippets.injection.*`
failed (the quote broke the line, exit 2; the injected command ran), and no
other.

# T-188: A host picker when `podssh ssh` gets no destination

**Source:** GitHub #24 (the csshw report, item 10: a host picker when it
starts with no hosts). Read in the report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

On a terminal, `podssh ssh` with no destination only says that one is
missing. A user with a long ssh_config must remember each `Host` name. A
short numbered list helps a person; a script must still get the usage error.

## Premise

- Measured: `podssh ssh </dev/null` exits 64 with "missing destination"
  (`crates/podssh-cli/src/ssh/resolve.rs:89`).
- Read: `run_ssh` gets no terminal state
  (`crates/podssh-cli/src/dispatch.rs:442-444`), and the entry point of the
  tests has none on purpose (`crates/podssh-cli/src/dispatch.rs:30-38`,
  `PodUtils/podcrates:crates/pod-manual/src/pager.rs`, its `Tty`).
- Read: the names can come only from the `Host` lines of ssh_config (T-043,
  M8); hashed `known_hosts` names cannot be listed.

## Approach

1. Pass `Tty` from `crates/podssh-cli/src/dispatch.rs:58` into `run_ssh`.
   With stdin and stdout both terminals and no destination, show the
   picker. In each other case, keep exit 64.
2. The list: the literal `Host` names of the files that T-043 reads (no
   patterns, no negations), in the order of the files. With no names, keep
   exit 64.
3. Read a number, or a text that filters the list, with `read_line`
   (`crates/podssh-ssh/src/terminal/mod.rs:28`). Empty input or Ctrl-D exits
   64. The prompt has the limit of a terminal that nobody watches
   (`crates/podssh-ssh/src/terminal/mod.rs:104-115`).
4. The chosen name takes the normal path, as if the user typed it.
5. In the same commit: the notes of ssh, `docs/cli.md`, `docs/STATUS.md`.
   This entry depends on T-043.

## Decision

- **A number picks; text only narrows.** Text keeps the names that hold
  it, case set aside, and the list comes again; a list of one name still
  takes its number. Lost: a pick when one name is left, which logs in to a
  host that the person did not see in the list. A number outside the list
  and a text that no name holds are said in the next question; 20 answers
  at most, then 64.
- **The list is the one that the reader gives with no host.** The
  `Host` lines of the files that a run reads, in their order, each name
  once, and each `Include` whose block holds for any host (outside each
  block, or after `Host *`), read by the reader of T-043 with a list of
  names (`config::host_names`). Lost: each `Include` whatever its block,
  as the reader never reads an `Include` of a block that does not apply: a
  bad file under one host must not stop each run.
- **A file that cannot be read shows no picker**: the run refuses with
  64, `missing destination`, and the reason. Lost: 78, as the resolve
  gives for the same file: the fault of the run is still its missing
  destination, and the picker only helps.
- **`BatchMode` does not apply.** The picker comes before a connection,
  and it needs stdin and stdout on a terminal: a script has neither. Lost:
  `BatchMode` first, which needs the `ssh_config` of a host not known yet.
- **The list goes to the terminal**, in the question of
  `podssh_ssh::terminal::read_line`, not to stdout, which stays the data of
  the command; the answer is echoed. With stdin and stdout on a terminal,
  no time limit applies, as a person is there.
- **The tests are a module of `crates/podssh-cli/tests/ssh_args.rs`**
  (`tests/ssh_picker/mod.rs`), as that file is near 500 lines; the Prove's
  filter `picker` matches the module's path. They answer through `Keys`,
  and a test that must read nothing has no answer: with the plant, `pick`
  asks, and the test fails at once, also where the test runs on a
  terminal.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_args -- picker   # no terminal, or stdout alone: exit 64, nothing read
sh scripts/dev.sh check                              # interop-pty.py: the choice below
```

`scripts/interop-pty.py` gives a fixture ssh_config with three `Host` lines;
typing 2 logs in to the second host, with exit 0. Plant: show the picker
when only stdout is a terminal; that case must fail.

## Done

2026-10-13.
`crates/podssh-cli/src/ssh/picker.rs`: `wanted` (no destination, stdin and
stdout terminals), `names` (the literal `Host` names, through
`config::host_names` in `crates/podssh-cli/src/ssh/config.rs`, whose
reader keeps the names of each `Host` line it reads when asked), `choose`
(a number, or a text that narrows) and `pick`, with `Keys` for the
terminal (`Terminal`, through `read_line`) or a test's answers.
`dispatch::run_with` passes its `Tty` to `run_ssh`, which picks before
anything else is resolved; `dispatch::run`, which the tests call, has no
terminal and shows none. The note of `ssh` in the manual, the section "The
host picker" of `docs/cli.md`, and `docs/STATUS.md`. The gate:
`scripts/interop-pty.py` writes a file of `-F` with the hosts one, two and
three, sees the list on a pty, types 2, and two's `RemoteCommand` prints
`PICKED-42` with exit 0 (`pty.picker.choose`); with stdin from /dev/null
and stdout on the pty, no list, no question, and 64
(`pty.picker.stdout_alone`); its floor in `scripts/interop-baseline.txt`
is 15. `cargo test -p podssh-cli --test ssh_args -- picker` (no terminal,
stdout alone and stdin alone: nothing read, and 64 from the resolve; a
destination given and no name: nothing read; the names of a home with an
`Include`, a pattern, a negated name, a name twice and an `Include` of a
block for one host; `-F` and `-F none`; a number, a text that narrows, a
number outside the list, a text that no name holds; an empty line, blanks
and a failed terminal, 64; the name picked with the command kept, and its
`Host` block applied): 4 passed on Windows 11. The plant of the Prove,
`wanted` true with stdout alone a terminal:
`no_terminal_or_stdout_alone_reads_nothing_and_exits_64` failed; restored,
it passed. The tests of `ssh_config` and `ssh_config_file` (the reader's
change) passed; `cargo test -p podssh-cli`, 799 passed; clippy clean,
rustfmt after one line it reflowed. In the build image (the steps `lint`
and `release`, green; interop 535 passed, 0 failed),
`scripts/interop-pty.py` 17 of 17 with `pty.picker.choose` (a pty with no
destination lists the three `Host` names, and 2 logs in to the second,
whose `RemoteCommand` ran) and `pty.picker.stdout_alone` (no list, no
question, exit 64). The plant in the gate waits for T-251.

# T-189: The health of the far host over the session

**Source:** GitHub #21 (meatshell: CPU, memory, swap, network, disk and
processes); GitHub #24 (RustConn: a bar of metrics with no agent); GitHub #19
(slingshot `health`); GitHub #23 (SSHub: the state reported by the remote
end). Read in the reports, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Before work on a host, an operator checks its load, memory and disk. With
podssh, that is a typed command that differs for each host, and needs tools
that can be missing. `podssh doctor` checks only this host.

## Premise

- Read: an exec request runs one command through the shell of the server
  (`crates/podssh-ssh/src/session.rs:159-174`), and its output goes to stdout
  (`crates/podssh-ssh/src/io/msg.rs:87-161`); podssh cannot read it.
- Read: on Linux, `/proc/loadavg`, `/proc/meminfo`, `/proc/uptime` and
  `/proc/net/dev` hold the facts, and a POSIX shell reads them with `read`,
  with no other tool.

## Approach

1. A verb `health`: `podssh health [ssh options] [user@]host [--json]`. It
   only reads: it never stops or changes a process.
2. One exec runs a fixed script that the binary holds, as `sh -c '...'`, so
   that a login shell of fish or csh does not matter. The script uses the
   built-ins of the shell, and `df -P` only when `command -v df` finds it.
   No text of the user goes into the script.
3. Read the output with the sink of T-183
   (`crates/podssh-ssh/src/io.rs:213-468`), parse it, and print one line for
   each fact: load, memory and swap, uptime, network bytes (two samples,
   1 s apart), disk, processes. `--json` gives one object, in the shape of
   T-049.
4. No `/proc`: print the output of `uname -s` and "no facts for this
   system". No `sh`: exit 255 with "the server has no sh".
5. The exit codes of `podssh ssh`: 0, or 255 for a failure.
6. In the same commit: the rows, the notes, an example, `docs/cli.md`,
   `docs/STATUS.md`. T-013 can then group the command.

## Decision

2026-10-13, the draft. The answer is read with `exec::capture`
(`crates/podssh-ssh/src/exec.rs:61-81`), as `podssh ping` reads its
measures and the copy by exec its steps: one command with no pty and no
input, its own limit (30 s) and cap (1 MiB), its status and its stderr.
The sink of T-183 lost: it carries a session of `podssh_ssh::run` with the
request of the command line, and needs a task to drain it, for nothing that
the capture lacks.

The facts are more than the Approach names: the CPUs and their busy share,
from a second read of `/proc/stat` (GitHub #21 asks for the CPU), and the
seconds between the two samples from a second read of `/proc/uptime`, in
place of a second that is assumed. `sleep` and `uname` run only where
`command -v` finds them, as `df` does. `read -t 1` as the wait lost: dash
has no `-t`. `df -P -k` reads the root and the home, one line for each
mount; each mount of the host lost, as most of them (`tmpfs`, `proc`, the
overlays of a container) are noise for this check.

The script is one line with no single quote, no `!` and no line break, so
that fish, csh and each POSIX shell read `sh -c '...'` the same way. Its
first line, `podssh-health 1`, is the number of its form; what a login
prints before it is not read. A section is a line `@ NAME`, which no line
of `/proc` starts with.

Facts go to stdout, a failure to stderr (`podssh: health HOST: ...`); with
`--json` stdout holds one object also after a failure, as for
`podssh ping`, so that a script reads `error` and `exit`. Each failure
after the command line is 255, as `podssh ssh` gives it, a relay out of
reach too (where `podssh proxy` gives 69); a target that the relay cannot
carry is 64. The whole run has 120 s. The verb is in the group "Check this
host and the path" (T-013), with `doctor`, `status` and `ping`.

The Prove's fixtures could not be captured here (no container may run in a
draft): `tests/fixtures/health/` holds two answers written by hand in the
form of the kernel's `/proc` and of `df -P`, as Debian 12 and Alpine 3.20
give them, each one saying so on its first lines. T-251 captures both in
the build image. The test's SSH server answers the script with the Debian
one, so that the whole road is tested natively. The gate's check is in
`scripts/interop-health.sh`, sourced by `scripts/interop-each.sh`, as
`scripts/interop.sh` has 500 lines; `scripts/interop-ping.sh` is sourced
the same way.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli health::   # the parser, on /proc text captured from Alpine and Debian
sh scripts/dev.sh check             # interop.sh: the comparison below
```

In `scripts/interop.sh`, `health --json` runs against OpenSSH and Dropbear,
and its available memory is within 5 % of `MemAvailable` read over exec.
Plant: read `MemFree` in place of `MemAvailable`; the comparison must fail.

## Correction

The first premise is wrong in its last words: podssh reads the output of a
command with `exec::capture` (`crates/podssh-ssh/src/exec.rs:61-81`), as
`podssh ping` does for its measures (`crates/podssh-cli/src/ping/far.rs`),
and since T-183 a session's output can go to a sink (`io::Sink` in
`crates/podssh-ssh/src/io.rs`). The Approach takes the capture
(Decision).

## Done

2026-10-13. `crates/podssh-cli/src/health/`:
`mod.rs` (the command line, the road and the login of `podssh ssh`, one
capture, the exit codes), `script.rs` (the script and its command),
`parse.rs` with `parse_tests.rs` (the sections, and the load, CPUs, busy
share, memory and swap, uptime, interfaces with their rates, disks and
processes; a host with no `/proc`, one with no `sleep`, a kernel with no
`MemAvailable`, no `sh`, hostile names), and `show.rs` (one line for each
fact, the JSON object). The rows of `crates/podssh-cli/src/flags/health.rs`,
the verb and its group in `crates/podssh-cli/src/flags.rs`, its argument,
its `Parsed` variant, its dispatch, its usage, the notes of
`crates/podssh-cli/src/man/notes_health.rs`, an example, and the exit codes
0 and 255 in EXIT STATUS. `docs/cli.md` ("`podssh health`"),
`docs/STATUS.md`, `README.md` and `AGENTS.md` name the command. The test's
SSH server answers the script (`crates/podssh-cli/tests/ssh_harness/health.rs`),
and `crates/podssh-cli/tests/health.rs` runs the binary against it: one
line for each fact, the JSON with the available memory of `MemAvailable`,
255 at a closed port with the error in the JSON, and 64 with no host.
`cargo test -p podssh-cli health::` (the reader, the script's form, the
lines and the JSON), 13 passed, and `cargo test -p podssh-cli --test
health`, 3 passed, on Windows 11. `cargo test -p podssh-cli --test
flag_table --test man_flag_parity` and `cargo test -p podssh-cli man::`:
passed; `cargo test -p podssh-cli`, 830 passed. Planted, `MemFree` in
place of `MemAvailable`: three tests of the reader and two of the binary
failed; restored, they passed. `scripts/interop-health.sh` gives
`health.openssh.memory`, `health.dropbear.memory` and
`health.openssh.lines`, `health.dropbear.lines`, in
`scripts/interop-baseline.txt` with the floor 4. In the build image (the
steps `lint` and `release`, green; interop 542 passed, 0 failed), against
OpenSSH 10.3p1 and Dropbear on the box's real `/proc`: 4 of 4. The gate's
plant first passed: in the build image `MemFree` is within 5 % of
`MemAvailable` (31,194,108 and 31,579,848 kB), so the check that the merge
received could not fail on it. The check now also wants the value nearer
`MemAvailable` than `MemFree` (unless the two are within 16 MiB): the code
passed it, and the plant failed both servers. The answers of Debian and
Alpine in the unit tests stay written by hand in the kernel's form; the
gate reads a real `/proc`. The code has no branch for one system.

# T-190: Containers and pods as destinations

**Source:** GitHub #24 (the rssh report, item 6: Docker containers and
Kubernetes pods found through the local tools, then exec terminals). Read in
the report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

To enter a container on a remote host, a user logs in, lists the containers,
and types `docker exec -it NAME sh`. Each step is done by hand, and each
name is copied by hand.

## Premise

- Read: `podssh ssh -t HOST -- docker exec -it NAME sh` works today, as a
  remote command with a pty (`crates/podssh-cli/src/ssh/resolve.rs:242-250`,
  `crates/podssh-cli/src/ssh/hop.rs:131-148`). Only the list is missing.
- Read: podssh starts a program only when the user names it or a probe
  finds it (`AGENTS.md:463-469`). Here the programs run on the server, for a
  request of the user.

## Approach

1. A verb `containers`: `podssh containers [ssh options] HOST`. One exec
   runs a fixed script: `command -v docker podman kubectl`, then the list of
   each tool that it finds: `docker ps --format '{{.Names}}'`,
   `podman ps --format '{{.Names}}'`, `kubectl get pods -o name` (the
   current context only).
2. Print one line for each container: the tool, the name, and the command
   that enters it: `podssh ssh -t HOST -- docker exec -it NAME sh`.
   `--exec NAME` runs that command (the shell `sh`; `--shell PROG` changes
   it).
3. Check each name (letters, digits, `_`, `.` and `-`, and `pod/` for
   kubectl), and quote it for a POSIX shell, as T-187 does.
4. A tool that fails (no access to the socket of Docker) gives its stderr
   line; the other tools go on.
5. The Docker contexts of the client are not used: they connect with
   OpenSSH, not with podssh.
6. In the same commit: the rows, the notes, an example, `docs/cli.md`,
   `docs/STATUS.md`. `pipe exec:` (T-174) already carries the streams of
   `docker exec -i`.

## Decision

Recommendation: a verb that lists, and prints the `podssh ssh` command. The
alternative, a destination such as `docker:NAME@HOST`, lost: `podssh ssh`
takes the destinations of OpenSSH, and a new form in
`crates/podssh-cli/src/ssh/hop.rs:30-103` breaks that parity.

The draft (2026-10-13) keeps the verb. `podssh ssh` now takes `node://`,
`iroh:` and `cf://` too (T-084, T-163, T-264), so parity alone does not
decide; but each of those names a road to an SSH server, and a container is
a command on a server, which `podssh ssh -t HOST -- docker exec -it NAME sh`
already says in OpenSSH's words. The calls of the draft:

- **`--exec` on the connection of the list**, not a second `podssh ssh`:
  the login (`podssh_ssh::upgrade::login`) runs the list with
  `exec::capture`, then the session on the same handles
  (`podssh_ssh::upgrade::request`), as `--upgrade` does (T-167). A
  password is asked once. The alternative, the printed command run as a new
  process, lost: two logins, two questions, and the list can change between
  them.
- **The script** is one line with no `'`, under `sh -c '...'`, as the copy
  by exec runs its steps (T-135): a login shell that is not POSIX (csh,
  fish) only starts `sh`. Marks before and after each tool's list, on stdout
  and on stderr, and one at the end, tell a login's banner from a list and
  a cut list from a whole one. kubectl gets `--request-timeout=20s`, and
  the whole list 60 s, as rule 4 of section 6 of AGENTS.md wants a limit on
  each wait.
- **Names, and no quoting of them**: a name of letters, digits, `_`, `.`
  and `-`, a letter or a digit first, 253 bytes at most (`pod/` first for
  kubectl), is one word to each shell, csh and fish included, so it goes
  bare; a listed name of another form is left out and named (65). Each
  other word of a shown command (a flag's value, the host) goes through
  `list::word`, bare when plain, else `exec::shell_word`. The alternative,
  quoting each name as T-187 would, lost: T-187 is not done, and a quoted
  `a;b` would still reach the far tool as a name that no tool gave.
- **`--tool TOOL`**, a flag the Approach does not name: docker and podman
  can list the same name (a host with both, or podman-docker, whose
  `docker` runs podman). `--exec` takes the first tool in the order
  docker, podman, kubectl, says so, and `--tool` takes another.
- **The pty**: with a terminal here, or with `-tt` (the row `-t` of
  `containers`), the session has a pty and the tool gets `-it`; with none,
  `-i` alone, as docker refuses `-t` when its input is not a terminal. A
  line always shows `podssh ssh -t ... -it`, for a person at a terminal.
- **Exit codes**: 0, 65 (a name left out), 69 (no tool, a tool that
  failed, a cut list, or no container NAME), 255 (no connection, no login,
  a list that did not end in time), 64 before anything connects; with
  `--exec`, the session's status. A `node://` or `iroh:` destination is
  refused (64), as `podssh each` refuses it: its road has its own runner,
  and `transport::reach` does not reach it.
- **The fixtures** (`crates/podssh-cli/tests/fixtures/containers/`) are
  written in the formats that `docker ps --format`, `podman ps --format`
  and `kubectl get pods -o name` give: no runtime is on this machine, and
  none was captured.
- **The gate's harness** is `scripts/interop-containers.sh`, sourced at the
  end of `scripts/interop-each.sh`, as `scripts/interop.sh` is at its 500
  lines. Its stand-ins go into the first directory of the `PATH` that each
  server gives a command. A run against a real runtime is there too:
  podman, rootless as the test user, with an image made from the build
  image's own busybox (no registry); the gate's container has no
  privileges, so the id `containers.podman` may say env, and the baseline
  allows it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli containers::   # the parser, on committed output of docker, podman and kubectl
sh scripts/dev.sh check                 # interop.sh: the stand-ins below
```

In `scripts/interop.sh`, stand-ins for `docker` and `kubectl` on the `PATH`
of the server print the captured output; the list and `--exec` reach them.
Plant: skip the check of the names; the fixture with `a;b` must fail.

## Done

2026-10-13. `crates/podssh-cli/src/containers/` (`mod.rs`: the command line, the plan
before anything connects, the run on one connection, the lines and the
exit; `list.rs`: the script, its parse, the check of the names, the command
that enters a container, the shown flags), the rows of
`crates/podssh-cli/src/flags/containers.rs`, the verb in the table, the
group "Connect", the parser and the dispatch, the notes of
`crates/podssh-cli/src/man/notes_containers.rs`, two examples, the exit
codes 65, 69, 255 and the remote status in the manual, `docs/cli.md`
(section "`podssh containers`"), README.md and AGENTS.md (section 1). The
test's SSH server answers the list and the exec for a user
`containers-...` (`crates/podssh-cli/tests/ssh_harness/containers.rs`) and
grants such a user a pty.

- Windows 11: `cargo test -p podssh-cli containers::` (the script, the
  parse of the fixtures, a failed tool, the names and the plant's `a;b`, a
  cut list, `--exec` and `--shell`, the holders and the command, the
  quoting, the shown flags): 9 passed; `cargo test -p podssh-cli --test
  containers` (the refusals, 64, offline; offline 255; against the test's
  server: five lines whose commands parse as `podssh ssh` with the exec of
  their container, `--tool kubectl`, a refused docker beside kubectl (69),
  `a;b` left out (65), no tool (69), and `--exec` on one connection with
  `-i`, with `-tt` and `-it`, and a name that no list has): 7 passed; the
  manual's tests passed; `cargo test -p podssh-cli`, 846 passed.
- The merge found two defects of the draft: a word with `=` inside
  (`StrictHostKeyChecking=accept-new`) was quoted in the shown command,
  against its own tests, and is plain now, as `=` means nothing inside a
  word of a POSIX shell (a word that starts with `=` stays quoted); and the
  manual's note wrote `_` alone, which the manual's check reads as a
  variable, so it says "underscores".
- Planted, `list::valid_name` true: `a_name_that_a_shell_would_read_is_left_out`
  and `a_name_that_a_shell_would_read_is_left_out_with_65` failed; restored,
  they passed. In the build image, the same
  plant failed `containers.bad_name` (exit 0, where 65 is due), and no
  other check.
- In the build image (the steps `lint` and `release`, green; interop 550
  passed, 0 failed): `scripts/interop-containers.sh` 8 of 8 against
  OpenSSH 10.3p1 and Dropbear, with stand-ins of docker and kubectl.
- The draft's check of a real runtime, a rootless podman inside the gate's
  container, stopped the WSL distribution that runs the build image during
  its first run: the job ended mid-interop, and the next run could not
  start a container until `wsl-toolkit base ensure --repair` cleared the
  engine's run state. The harness runs no real runtime now, and
  `containers.podman` is gone from the baseline; the run without it kept
  the distribution up. A real runtime (docker, podman or kubectl on a far
  host) waits for a host that has one, at T-251.

# T-191: Expect rules, and tasks before and after a connection

**Source:** GitHub #24 (the RustConn report, item 8: expect rules, key
sequences, and tasks before and after a connection). Read in the report, not
verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Some hosts need keys after the login: a menu, a banner to confirm, a second
shell. Some users need a local command after the connection opens, as the
`LocalCommand` of OpenSSH. podssh ignores `LocalCommand`, and it has no
expect rule.

## Premise

- Measured, at `61e55d1`: `podssh ssh -o LocalCommand=true -o PermitLocalCommand=yes -v user@host.invalid true`
  prints `-o LocalCommand has no effect in podssh`, and the same for
  `PermitLocalCommand` (`crates/podssh-cli/src/ssh/keywords.rs` lines 93-94 at `61e55d1`).
- Read: remote output arrives at `crates/podssh-ssh/src/io/msg.rs:11-36`, and
  input leaves at `crates/podssh-ssh/src/io.rs:279-340`. An expect rule goes
  between them.
- Read from memory, to verify against OpenSSH 10.3p1: OpenSSH runs
  `LocalCommand` after the connection, with the user's shell, only with
  `PermitLocalCommand yes`, and expands tokens such as `%h` and `%p`.

## Approach

1. `LocalCommand`: move it and `PermitLocalCommand` from IGNORED to
   HONOURED (`crates/podssh-cli/src/ssh/keywords.rs:25-102`), with fields in
   `crates/podssh-cli/src/ssh/options.rs:25-114`. Run it when OpenSSH runs it
   (check the order in the container). Expand the tokens with `Tokens::expand`
   (`crates/podssh-cli/src/ssh/tokens.rs:69-157`), which has `%p` and `%n`
   since T-238.
   The shell: `SHELL`, else `/bin/sh` when it exists, else exit 78.
2. Expect: `--expect TEXT --send TEXT` pairs, in order, only in a session
   with a pty. Match a literal text in the last 64 KiB of output. `--send`
   reads `\r`, `\n`, `\t` and `\xNN`. Each rule waits `--expect-timeout`
   (default 30 s); a miss ends the session with 255 and names the rule.
3. No secrets: `--send` is on the command line, which each process can read
   (`docs/architecture.md:341-343`). The manual says so; passwords come
   through `SSH_ASKPASS`.
4. Tasks before and after the connection: the shell does them
   (`cmd && podssh ssh host; cmd`). Only `LocalCommand` needs podssh,
   because it runs between the login and the session.
5. In the same commit: the keyword tables (the manual reads them), the
   notes, `docs/cli.md`, `docs/STATUS.md`. T-032 can use the expect rules.

## Decision

Recommendation: the `LocalCommand` of OpenSSH, and no flags of podssh for
other tasks, because the shell already orders commands. The alternative,
`--before CMD` and `--after CMD`, lost: they copy the shell, and add a
second way to start a program.

The draft (2026-10-13) follows it. The calls of the draft:

- **Where LocalCommand runs**: in `podssh_ssh::run`'s request step, after
  each hop's login and before the session channel opens. OpenSSH, as read
  in its `ssh.c` from memory, runs it after it sends the open of the
  session channel and before its client loop, so that no output of the
  session comes before the command's; the two orders show the same. The
  gate's `expect.local_order` compares the order with OpenSSH's own `ssh`.
  `--persist` runs it after its first login alone. A try after a drop of
  the relay (T-025) would run it twice, so the run's phase becomes
  "requested" before it starts, and no try follows.
- **Only `podssh ssh` runs it**, and chooses its shell, before anything
  connects: `SHELL`, else `/bin/sh`, else 78. The alternative, the shell
  chosen as `resolve` reads `ssh_config`, lost: `cp`, `pipe ssh:` and the
  others read the same file, run no LocalCommand (OpenSSH's `scp` and
  `sftp` pass `PermitLocalCommand=no`), and would refuse with 78 on a
  Windows host whose `ssh_config` names one. `podssh each` and `podssh
  containers` drop it, with a note: its output would have no host's label.
- **Its tokens** are those of `RemoteCommand` (`Tokens::text`), not of a
  file name (`Tokens::expand`, which the Approach names, adds `~` and
  `${NAME}`, which OpenSSH does not read in LocalCommand), and `%T` is
  `NONE`. They are expanded only with `PermitLocalCommand yes`. `-G` prints
  `permitlocalcommand` and `localcommand` as given, in the order of
  OpenSSH's `dump_client_config` as read from memory; the gate's
  `ssh.config.g.*` checks each line that podssh prints against `ssh -G`.
- **Its input is none**, where OpenSSH gives it the terminal: the
  session's reader takes stdin next, and a command that read it would take
  the session's first keys. With `-W`, its stdout goes to stderr, as stdout
  carries the stream (OpenSSH would write it into the stream). podssh waits
  for its end with no limit, as OpenSSH does: the user names the program,
  and Ctrl-C stops it.
- **An option can now start a program**, as in OpenSSH: `-o
  PermitLocalCommand=yes -o LocalCommand=...` in words that a script did
  not write would run here. T-011's rule stays the defence: a script puts
  `--` before a host that it did not write (`docs/cli.md`, "Options of
  `podssh ssh`"). T-011's reading that no option starts a program now says
  that it read the tree at `61e55d1`.
- **The expect rules** hold the session's own input until the last rule
  sent its keys: a key typed here would come between the rules' keys. Each
  rule reads only what came after the match before it, so that the echo of
  an old line does not match; several rules can match in one piece of
  output, in their order. `--send` reads `\\` too, for a backslash; an
  empty `--send` waits and sends nothing; `--expect` is a literal text of 1
  byte to 64 KiB. A rule's time starts with the session or at the match
  before it. A miss ends the session as one with no exit status (255,
  `no-status` in `--result-file`), and its line names the rule. A session
  with no pty ends with 255 before its request goes out.
- **What cannot go with the rules** (64): `-T`, `-N`, `-W`, `-s`, `--sudo`
  and `--su` (each makes its own use of the input), and `--persist` (its
  sessions follow one another). Such a run drops `ControlPath`, as
  `--record` does: a master's session would not read the rules.
- **The gate's harness** is `scripts/interop-expect.sh`, sourced at the end
  of `scripts/interop-each.sh`, as `scripts/interop.sh` is at its 500 lines.
  The test server gets `prompt` (`crates/podssh-cli/tests/ssh_harness/prompt.rs`);
  its `append` moved to `crates/podssh-cli/tests/ssh_harness/ends.rs`, so
  that `crates/podssh-cli/tests/ssh_harness/mod.rs` keeps under 500 lines,
  and the tests of `crates/podssh-cli/src/ssh/options.rs` moved to
  `crates/podssh-cli/src/ssh/options_tests.rs` for the same reason.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli ssh::keywords   # each HONOURED keyword is applied, LocalCommand included
sh scripts/dev.sh check                  # interop.sh: the cases below
```

In `scripts/interop.sh`: `-o PermitLocalCommand=yes -o LocalCommand='touch /tmp/lc-%h'`
makes `/tmp/lc-127.0.0.1`, and with `PermitLocalCommand=no` it does not.
`-tt` with `--expect '$ ' --send 'echo EXP\r' --expect EXP --send 'exit 4\r'`
exits 4. `--expect NEVER --expect-timeout 2s` exits 255 within 5 s. Plant:
run `LocalCommand` with no `PermitLocalCommand`; the case `=no` must fail.

## Done

2026-10-13.
`LocalCommand` and `PermitLocalCommand` are HONOURED keywords
(`crates/podssh-cli/src/ssh/keywords.rs`), read into `Settings`, planned in
`crates/podssh-cli/src/ssh/local_command.rs` (the permit, the tokens with
`%T`, `-W`, and the shell), and run by `crates/podssh-ssh/src/local_command.rs`
from the request step of `podssh_ssh::run` and from the first login of
`--persist`. The expect rules are the rows of
`crates/podssh-cli/src/flags/expect.rs`, read in their order into
`SshArgs`, checked in `crates/podssh-cli/src/ssh/expect.rs`, and run by
`crates/podssh-ssh/src/expect.rs` in the session's pump, which holds its
input until the last rule. The manual: the notes of `ssh`, the variable
`SHELL`, an example; `docs/cli.md`, README.md. Tests: `cargo test -p
podssh-ssh --lib -- expect local_command` (a text cut between two pieces,
the order of the rules, the window, the time of a rule; the shell runs the
line, on Unix): 5 passed; `cargo test -p podssh-cli --lib -- ssh::expect
ssh::local_command ssh::keywords ssh::options` (the escapes of `--send`,
the pairs, the refusals through `resolve`; the permit and the plant, the
tokens and `%T`, the shell or 78; the keyword tables, `PermitLocalCommand`
no by default): 18 passed; `cargo test -p podssh-cli --test ssh_expect`
(against the test's server: `echo EXP` then `exit 4` gives 4, a miss is
255 within 10 s and named, no pty is 255; on Unix `LocalCommand` with
`=no`, with none and with `=yes`, and its output before the session's; on
Windows 78 with no shell): 3 passed on Windows 11, 3 in the build image
with the tests of Unix; `cargo test -p podssh-cli --test
ssh_config --test ssh_config_file` (the lines of `-G`, written, not
captured): 14 and 4 passed; the manual's tests passed; podssh-cli and
podssh-ssh together, 1121 passed. The plant of the Prove
(`local_command::plan` takes no permit): `the_command_runs_only_with_permit_local_command_yes`
failed; restored, it passed. In the build image the same plant failed
`expect.local_command_no` (the command ran with `PermitLocalCommand=no`),
and no other check. In the build image (the steps
`lint` and `release`, green; interop 556 passed, 0 failed): the Unix test
of `LocalCommand` passed; `scripts/interop-expect.sh` 6 of 6 against
OpenSSH 10.3p1 and Dropbear, the order of OpenSSH's own `ssh` among them;
and the gate's `ssh.config.g.*` found each line of `-G` that podssh prints
equal to `ssh -G`'s, the new `permitlocalcommand` and `localcommand`
among them.

The merge found a defect of the draft: the first run of the gate failed
`expect.rules.dropbear`, 129 where `exit 4` gives 4. With stdin at its end,
podssh sent the channel's EOF just after the last rule's keys, and Dropbear
closed the pty and hung up the shell before it had read them; OpenSSH's
sshd kept the order. The end of input of a session with expect rules is
now the terminal's end of file, Ctrl-D, in the pty's own stream after the
keys (`crates/podssh-ssh/src/io.rs`), as a person at a terminal ends it:
the next run gave 4 on both servers.

# T-192: Copy, then run: `podssh run`

**Source:** GitHub #19 (the slingshot report, item 10: `slingshot run`
copies the changes, then runs them,
`ado11231/slingshot:crates/slingshot-cli/src/commands/run.rs`). Read in the
report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

To test code on a stronger host, a user copies the project, logs in, and
runs it: two commands, two connections, and the build output copied each
time. One command should copy what changed, run, and exit with the status
of the command.

## Premise

- Measured: `podssh run host -- true` exits 64 (`unknown subcommand 'run'`).
- Read: the copy is work of M5: `cp` over SFTP (T-134), directories and an
  ignore file (T-143), and a new relay session before the limits (T-137).
  `cp` exits 70 today (`crates/podssh-cli/src/flags.rs` lines 434-437 at
  `6483366`).

## Approach

1. A verb `run`: `podssh run [OPTIONS] [user@]host[:DIR] -- COMMAND`. DIR is
   `~/.podssh/run/NAME` by default, NAME the last part of the local
   directory.
2. Copy the working directory (or `--from DIR`) with the engine of T-134 and
   T-143: its ignore file, and the default excludes `target/`,
   `node_modules/` and `.git/`. Copy only the files whose size or time
   changed.
3. Then one exec on the same SSH connection: `cd DIR && COMMAND`, with DIR
   quoted for a POSIX shell (T-187). When the copy used most of the 64 MiB
   (`docs/relay.md:695`), run the exec on a new session (T-137).
4. The exit status: the command's, with the rules of `podssh ssh`
   (`docs/cli.md:8396-8399`). A failed copy exits 255 and runs nothing.
5. In the same commit: the rows, the notes, an example, `docs/cli.md`,
   `docs/STATUS.md`. This entry depends on T-134 and T-143.

## Decision

2026-10-13 (the draft): the calls of the work.

- **The project's ignore file is `.podsshignore`**, at its root, read when
  it is there, with the patterns of `--exclude-from` (T-143); `--exclude`
  and `--exclude-from` add to it, and the file itself goes with the
  project. `.gitignore` lost: its rules (`!`, `**`, anchors, a file in
  each directory) are more than the patterns of T-143, and a part of them
  would copy what git leaves out or leave out what it keeps.
- **A file is unchanged when its size and its time of change, to the
  second, are the far file's**, and each copy keeps the times, as
  `cp -p`. A digest of each file at each run lost: it reads each file on
  both sides each time, and a project of many files would then cost as
  much as a full copy.
- **The copy goes onto the far directory itself**, also when it is there;
  `cp -r` would copy into it, as `DIR/NAME`, the second time.
- **Nothing on the far side is removed.** A file removed here stays there.
  A mirror with `--delete` (T-144) lost: what the command makes in the far
  directory, outside `target/`, would go at the next run.
- **The far directory is never the home directory or the root** (64): the
  project would be mixed with what is there. `~` and `~/` name the home
  directory, where a relative DIR starts for SFTP and for the login shell
  alike.
- **The command runs on a new session when the relay session has less
  than 16 MiB left**, of the budget of 60 MiB that `cp` keeps below the
  relay's 64 MiB; a command with much output would else meet the limit.
- **Exit codes:** the command's, with the rules of `podssh ssh`, and 255
  for a copy that failed, as the Approach says. The sysexits of `cp` lost:
  a script that runs `podssh run` reads the status of its command, as with
  `podssh ssh`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
sh scripts/dev.sh check   # interop.sh: the project below
```

In `scripts/interop.sh`, a fixture project holds `run.sh` (`exit 6`) and
`target/big.bin`. `run` to the port 2201 exits 6; `target/` is not on the
server; a second run copies no file. Plant: drop the default excludes; the
check of `target/` must fail.

## Correction

2026-10-09 (T-134): `podssh cp` copies files now; it is no longer
in `VERB_OWNER`, and this entry can call its engine.

## Done

2026-10-13, a draft (DRAFT T-192); merged on 2026-10-30, when the main
session built it and ran each check below.

- `podssh run [user@]host[:DIR] [--] COMMAND...`
  (`crates/podssh-cli/src/run_cmd/`), its rows
  (`crates/podssh-cli/src/flags/run.rs`: `--from`, `--exclude`,
  `--exclude-from` and the connection flags of `ssh`), its arguments, its
  synopsis and its place in the group "Work on a host", the notes
  (`crates/podssh-cli/src/man/notes_run.rs`), an example, and the rows 255
  and of the remote status of EXIT STATUS. The copy is
  `crates/podssh-cli/src/cp/sync.rs` over `cp`'s copy of a directory, with
  two fields more in `tree::Tree`: `onto` and `changed_only`.
  `docs/cli.md` (section "`podssh run`"), README.md and AGENTS.md name it.
- `cargo test -p podssh-cli --lib run_cmd::` (the target, the far
  directory, the excludes with `.podsshignore`, the command, the
  refusals): passed, in the lib suite's 404. `cargo test -p podssh-cli
  --test run` (the refusals, 64, and a host out of reach, 255, offline): 7
  passed.
  `cargo test -p podssh-cli --test run_far` (Unix, with `sftp-server`:
  through the test's server, whose commands run in sh, a run that exits 6,
  with no `target/` and no `x.tmp` on the server, then a second run with
  no file sent, and a third with one): failed as drafted, which named the
  host as `a@127.0.0.1:PORT`, the form of the job's harness; `run` reads
  `[user@]host[:DIR]`, as `cp` does, so the port became the directory and
  the dial went to port 22. The test now passes the port with `-p`, as a
  user does, and passed. The merge moved the draft's copy onto the
  `Conn` of `crates/podssh-cli/src/cp/tree_conn.rs`, which `main` gained
  since the draft (T-298): `sync.rs` copies through a `Conn::Again`, and
  the check of a file that did not change asks `conn.sftp()`. The tests of
  `cp` with the two new fields of `tree::Tree` (`--lib cp::`, `--test
  cp_tree`): passed.
- `scripts/interop-run.sh`, sourced by `scripts/interop-each.sh`: 3 checks
  against OpenSSH, in `scripts/interop-baseline.txt`. UNVERIFIED: waits for
  T-251.
- The planted defect: no default excludes (`DEFAULT_EXCLUDES` empty). The
  test `a_run_copies_what_changed_leaves_out_target_and_gives_the_status`
  failed with it, at `crates/podssh-cli/tests/run_far.rs:75` (`target/`
  went to the server), and passed again without it. The check
  `run.excludes` of the interop waits for T-251.

# T-193: Jobs on the far host: start, list, stop

**Source:** GitHub #19 (the slingshot report, item 7: `ps` and `stop`,
`ado11231/slingshot:crates/slingshot-agent/src/jobs.rs`). Read in the
report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A long build on a remote host stops with the connection, unless the user
starts it under `nohup` or tmux by hand. podssh cannot start a command that
outlives the session, show it later, or stop it.

## Premise

- Read: a session ends with its connection (`docs/design.md:522`), and `-f`
  is refused (`crates/podssh-cli/src/flags.rs:282-283`).
- Read: tmux is never assumed; T-178 probes it with `command -v tmux`.
- Read: `podssh serve` (T-107, M5) runs on the far end only where the user
  starts it.

## Approach

1. A verb `job`: `podssh job start HOST -- COMMAND`, `job list HOST`,
   `job log HOST ID`, `job stop HOST ID`. ID: 8 random hex characters.
2. tmux first, with the probe of T-178. `start` runs
   `tmux new-session -d -s podssh-job-ID` with COMMAND quoted for a POSIX
   shell. `list` reads `tmux list-sessions -F '#{session_name}'` and keeps
   the `podssh-job-` names. `log` runs `tmux capture-pane -p -S - -t NAME`.
   `stop` runs `tmux kill-session -t NAME` for that exact name.
3. No tmux, and a `podssh serve` at the far end: the same verbs as requests
   to serve, in a step with T-107.
4. Neither: exit 255 with "the server has no tmux; job needs tmux or podssh
   serve".
5. The exit codes of `podssh ssh`. In the same commit: the rows, the notes,
   `docs/cli.md`, `docs/STATUS.md`. T-197 adds a queue on top of this.

## Decision

Recommendation: tmux or `podssh serve` only. The alternative, `nohup` or a
background `sh` with a PID file, lost: a `stop` by PID can kill another
process after the system gives the PID again, and the output has no safe
place on a host that podssh does not know.

2026-10-13 (the draft): the calls of the work.

- **The output and the status go to files, not to tmux's pane.** Each job
  is a directory `~/.podssh/jobs/MILLIS-ID` of mode 0700, with `cmd`,
  `state`, `out` and `status`. tmux runs the command and holds it, and
  `stop` ends the session of that exact name, as the recommendation says.
  The `capture-pane` of the Approach lost: it keeps only the pane's history
  (2000 lines by default), cuts each long line at the pane's width, and
  loses the output and the status when the session ends. `remain-on-exit`
  lost too: it is set after the session starts, and a short command can
  end first. A file in a directory of the user's alone is the safe place
  that the queue of T-197 uses too.
- **`list` reads the directories, and tmux for the state.** A job is
  `running` while its session is there, `done` with its status, and `lost`
  with neither (a restart of the host or of tmux's server). A list of
  tmux's sessions alone, as in the Approach, lost: it shows no job that
  ended.
- **`stop` removes the job with its output.** It ends the session when it
  runs, with `tmux kill-session -t =podssh-job-ID` (`=` asks for the exact
  name; a bare name also matches a longer one), then removes the
  directory. A `stop` that keeps a record lost: a fifth verb would then
  remove it.
- **The far side is one script, sent with each call.** `far.sh` goes on
  the stdin of `sh -c 'INSTALL' sh MARKER ACTION ARG...` and is kept as
  `~/.podssh/jobs/jobs.sh`, which tmux runs for each job; the answer comes
  after a marker, as the copy by exec of `cp` reads it. A script that an
  earlier call left lost: a host would then run another version than the
  binary, and nothing would show it.
- **The command runs in sh, in the home directory, with no input**, as a
  command of `podssh ssh` runs in the login shell there. The login shell
  lost: it is tmux's shell too, and may not be POSIX, and the job's status
  is read in sh.
- **`--` before the command is required** (64 without it). Without it, a
  word such as the `-l` of `ls -l` would be read as podssh's `-l`, with no
  error.
- **Step 3, a `podssh serve` at the far end, waits for T-107**, which the
  operator holds (Q32). No host runs one, so the refusal with no tmux
  names tmux alone: "HOST has no tmux on PATH; podssh job runs each job in
  the host's tmux, and starts none without it".

## Prove

```sh
export CARGO_BUILD_JOBS=4
sh scripts/dev.sh check   # interop.sh, with tmux in the image: the jobs below
```

The image of `scripts/interop.sh` gets tmux (`scripts/interop.sh:24-25`).
Two jobs `sleep 300` start; `list` shows two IDs; a `stop` of one leaves the
other in `list`; `log` shows the output of a job that prints. With tmux off
`PATH`, `start` exits 255 and names tmux. Plant: stop by the prefix
`podssh-job-`; the check that the second job remains must fail.

## Done

2026-10-13, a draft (DRAFT T-193); merged on 2026-10-30, when the main
session built it and ran each check below.

- `podssh job start|list|log|stop` (`crates/podssh-cli/src/job/`): the
  rows (`crates/podssh-cli/src/flags/job.rs`), the arguments, the synopsis
  and the group "Work on a host" of `--help` and the manual, the notes
  (`crates/podssh-cli/src/man/notes_job.rs`), an example, and `podssh job`
  in the row 255 of EXIT STATUS. The far script is
  `crates/podssh-cli/src/job/far.sh`; `docs/cli.md` (section
  "`podssh job`"), README.md and AGENTS.md name the command.
- `cargo test -p podssh-cli --lib job::` (the command line, the answers of
  the far script, the list): passed, in the lib suite's 394.
  `cargo test -p podssh-cli --test job` (the refusals, 64, and a host out
  of reach, 255, offline; the help and the manual): 3 passed.
  `cargo test -p podssh-cli --test job_far`
  (Unix: the far script in sh through the test's server, which
  `ssh_harness::start_shell` gives; two jobs, a stop of one, the log and
  the status of a job that ended, with tmux from `PODSSH_TEST_TMUX` or
  PATH; with no tmux on PATH, 255 and no job made): 2 passed, on Linux
  with tmux 3.4. The tests of the flag table and of the manual with the new
  verb (`--test flag_table` 8, `--test man_flag_parity` 6, `--test
  man_page` 10, `--test man_json` 4, and the lib suite) passed; clippy `-D
  warnings` clean, and rustfmt reformatted three of the draft's files. The
  merge put the draft's `shell` field into `Far` of
  `crates/podssh-cli/tests/ssh_harness/far.rs`, where `main` keeps it now,
  and its verb beside those of T-186 and T-190.
- `scripts/interop-job.sh`, sourced by `scripts/interop-each.sh` so that
  `scripts/interop.sh` stays at 500 lines: 7 checks against OpenSSH and
  Dropbear, in `scripts/interop-baseline.txt`. UNVERIFIED: waits for T-251.
- The planted defect: `stop` ends each tmux session whose name starts
  with `podssh-job-`. The test
  `two_jobs_run_and_a_stop_of_one_leaves_the_other` failed with it, at
  `crates/podssh-cli/tests/job_far.rs:116`, and passed again without it. The checks `job.openssh.stop` and
  `job.dropbear.stop` of the interop wait for T-251.

# T-195: Hand an error report to a program that the user names, for triage by an AI or a script

**Source:** GitHub #24 (the rssh report, item 5: AI triage of the terminal,
`rssh-org/rssh:src-tauri/src/ai/`; read in the report, not verified here);
the operator's ruling of 2026-10-08 (`docs/decisions.md`): a CLI hook, and
podssh never calls an AI service itself.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

When podssh fails, a user or an agent copies its messages into another tool
to find the cause. A failure in a script is seen late, or never. podssh
cannot hand a failure to a program that the user chose: a script that files
a ticket, or a tool that asks an AI.

## Premise

- Read: podssh starts another program only when the user names it
  (`AGENTS.md:463-469`), as it runs `SSH_ASKPASS`: the program, no shell, and
  its first line read back (`crates/podssh-ssh/src/prompt.rs:137-156`).
- Read: credentials never go to output, logs, URLs or argv
  (`docs/architecture.md:341-343`). The token type never shows itself
  (`PodUtils/podssh:crates/podssh-relay/src/token.rs:28-57`), and doctor never shows proxy
  credentials or tokens (`docs/cli.md` lines 1345-1347 at `48a8744`).
- Read: podssh's messages leave through two writers: `Streams.err` in the
  command line (`crates/podssh-cli/src/dispatch.rs:25-28`), and `Log`, which
  writes to the stderr of the process itself
  (`crates/podssh-ssh/src/log.rs:139-171`). The exit code leaves through
  `crates/podssh-cli/src/dispatch.rs:438-493`.
- Read: for `podssh ssh`, an exit that is not 0 can be the remote command's
  status (`docs/cli.md:8396-8399`), which is not a failure of podssh.

## Approach

1. A variable `PODSSH_ERROR_PROGRAM`: one program, with no shell and no
   arguments, as `SSH_ASKPASS`. Add it to `VARIABLES`
   (`crates/podssh-cli/src/man/facts.rs:46-293`).
2. When: only when podssh itself fails: a usage error (64), a configuration
   error (78), 69, 70, 77, or 255 for a failure of podssh. Never after a
   success, and never for the status of a remote command or of an `exec:`
   child. The code path decides, not the number.
3. The report: one JSON object on the program's stdin, with `version`, the
   podssh version, the operating system, the verb, the exit code, the last
   64 lines (16 KiB at most) of podssh's own messages, and the relay host
   with its close code and reason when there is one. `Streams.err` and
   `Log` both feed one bounded buffer.
4. Never in the report: a token, a proxy URL, a key, a password, the
   environment, the command line as typed, or the bytes of a session. The
   messages pass through the same masking as doctor's.
5. Start the program with no shell: stdin is the report; its stdout and
   stderr go to podssh's stderr (stdout is data); a limit of 30 s, then it
   is stopped. Its status is ignored, and podssh's exit code does not
   change. A program that does not start gives one line on stderr.
6. podssh calls no AI service and no network address for this: the program
   decides what to do with the report.
7. In the same commit: `docs/cli.md` (the hook), the notes of the manual,
   `SECURITY.md:215-223` (what the report holds), `docs/STATUS.md`.

## Decision

Recommendation: a variable, as `SSH_ASKPASS`, because it reaches each verb,
also `podssh proxy` under the `ProxyCommand` of OpenSSH, with no new row in
each flag table. The alternative, a flag `--on-error PROG` on each verb,
lost: a row for each verb, and each `ProxyCommand` line must change.

When (2026-10-13, the draft): each exit code that is not 0 is a failure of
podssh, but a status that a code path passes on and 130 and 143. A path
that gives another program's status says so
(`crates/podssh-cli/src/error_program/mod.rs`, `not_a_failure`): `ssh` when
the result of T-054 has no `failure` (the remote status, 255 too, and an
end with no status, by the same rule as `--result-file`), `each` when each
host had a session, `ping` for a remote program's status, `pipe` for a
child's, `edit` for the editor's. The list of the Approach (64, 78, 69, 70,
77, 255) lost: it leaves out 1 (`doctor`'s FAIL, `keygen`), 65, 66, 73 and
75 (`cp`, `chat`, `agent`), which are failures of podssh too, and a list of
numbers is what "the code path decides" warns against. A mark at each
failure path in place of each status path lost: there are many more of
them, and a new path that forgot its mark would give no report, where a new
status path that forgets gives one too many. 130 and 143 are read by their
number: podssh gives them only after the user's SIGINT and SIGTERM, which
are no failure, and a mark in each of the five places lost to the number.

The report names its form `schema` (1), and podssh's version `podssh`, as
each JSON object of podssh does (T-049, T-054); the Approach's `version`
is read as the form's number. `-q` hides an error from the screen, not
from the report: the program is there for a failure's cause, and a script
that runs with `-q` needs it most. The last messages are kept in
`podssh-ssh` (`crates/podssh-ssh/src/said.rs`), where `Log` is, and the
stderr of the command line feeds them through a tee in `main_with_args`,
only when the variable is set: a run with none keeps nothing. A server's
banner is not kept: it is not podssh's message.

The mask is a second guard, as podssh's messages hold no credential: the
value of each credential variable (`PODSSH_RELAY_TOKEN` and the three of
Cloudflare Access) and of each proxy variable, whole and as its
`user:password`, its user and its password (3 bytes at least, the longest
first), and the user and password of each URL, become `<hidden>`; then
`podssh_ws::text::one_line`, as for the lines of `podssh doctor`. Doctor has
no mask to reuse: it never builds a string with a credential. The program's
environment has no `PODSSH_ERROR_PROGRAM` (a podssh that it runs would
start it again) and no credential variable; the proxy variables stay. A
clean environment lost: the program needs `PATH`, the home and the proxy to
reach its own service. The relay comes from the record of the SSH client
(`podssh_ssh::outcome`), else from the session log's record of `proxy`
(`relay_seen`). A panic (101) gives no report: it ends the run inside
`main_with_args`; a `catch_unwind` there lost, as the state after a panic
is not known.

The test's program is the test binary run with no argument, as the
variable takes none: each test of `crates/podssh-cli/tests/error_program.rs`
first acts as the program when `PODSSH_TEST_REPORT_TO` is set. The Prove's
"a helper test, run with `--exact`" needs arguments; the limit's test runs
the ignored test `sleeper` with them, through `error_program::give`. The
gate's check is in `scripts/interop-result.sh`, the harness of the same
code path (the failure class of T-054), as `scripts/interop.sh` has 500
lines.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test error_program   # the cases below
cargo test -p podssh-cli man::facts             # the variable is documented
sh scripts/dev.sh check                         # interop.sh: a remote 'exit 3' starts no program
```

The test names the test binary itself as the program: a helper test, run
with `--exact`, copies its stdin to a file. `podssh ssh -o NoSuchKeyword=1 host`
gives a report with exit 64 and the refusal; `PODSSH_OFFLINE=1 podssh proxy example.org 80`
gives exit 69 and a report; `podssh --version` gives none. With a token of
the right form in `PODSSH_RELAY_TOKEN`, and a proxy URL with a user and a
password in `https_proxy`, the report holds neither. Plant: start the
program for each exit that is not 0; the remote `exit 3` check must fail.

## Correction

The premise of two writers is not whole. `Log` writes to the file of `-E`
in place of stderr when it is given (`crates/podssh-ssh/src/log.rs:139-171`),
and `podssh node`, `operator`, `chat`, `pipe` and `agent` write their lines
while they serve with `eprintln!`, which is neither writer
(`crates/podssh-cli/src/node.rs:356`). The report keeps what goes through
the two writers, the file of `-E` too; the lines of `eprintln!` are not
kept, and `docs/cli.md` says so.

## Done

2026-10-13. In `podssh-ssh`:
`crates/podssh-ssh/src/said.rs`, the last 64 lines of podssh's own
messages, 16 KiB at most, each cut at 2048 bytes, kept only after
`said::start`; `Log` keeps each message that it writes with `podssh: `,
and each error that `-q` hides. In `podssh-cli`:
`crates/podssh-cli/src/error_program/` (`mod.rs`: the hook of
`main_with_args`, the rule of a failure, `not_a_failure`, the tee of the
command line's stderr, and `give`, which runs the program with the report on
its stdin from a thread, its stdout and stderr on stderr, and stops it
after 30 s; `report.rs`: the object, the secrets and the mask; `tests.rs`),
`main_with_args` in `crates/podssh-cli/src/dispatch.rs`, the marks of
`ssh`, `each`, `ping`, `pipe` and `edit`, `session_log::relay_seen`, the
row of `PODSSH_ERROR_PROGRAM` in ENVIRONMENT and an example in EXAMPLES.
`docs/cli.md` ("The report of a failure"), `SECURITY.md`, `README.md` and
`docs/STATUS.md` say what the report holds. `scripts/interop-result.sh`
gives `result.error_program.openssh`, `result.error_program.dropbear` (a
remote `exit 3` starts no program) and `result.error_program.failure` (a
login that no key opens gives one report), in
`scripts/interop-baseline.txt` with the floor of `result` at 13.
`cargo test -p podssh-cli --test error_program` (a usage error and an
offline `proxy` give a report; `--version` and the manual give none; no
credential in the report or in the program's environment; a program that
does not start is one line; the limit stops a program; on the test's
server a remote `exit 3`, `kill TERM` and `exit 255` start no program and a
closed port does): 7 passed on Windows 11 (and one ignored, the program of
the limit's test). The unit tests,
`cargo test -p podssh-cli --lib error_program::` (the rule, the mask, the
secrets, the object, the tee, the manual's row) and
`cargo test -p podssh-ssh --lib said::`: 8 and 3 passed.
`cargo test -p podssh-cli man::`: 35 passed; podssh-cli and podssh-ssh
together, 1073 passed. Planted, a program for each exit that is not 0:
`a_remote_status_starts_no_program` failed; restored, it passed. In the
build image (the steps `lint` and `release`, green; interop 538 passed,
0 failed), `scripts/interop-result.sh` 13 of 13 with
`result.error_program.openssh` and `.dropbear` (a remote `exit 3` starts no
program) and `result.error_program.failure` (a login that no key opens:
255, and one report with its messages). Planted in the image, a program for each
exit that is not 0: the three checks `result.error_program.*` failed (a
report of the remote's `exit 3`), and no other. The code has no branch for one system.

# T-197: A queue of detached remote jobs: submit, list, wait and fetch the output, with no GPU logic

**Source:** GitHub #18 (the GPU-Share report, item 8: groups and a scheduler
of Docker GPU jobs, `arjun988/GPU-Share:crates/gpumesh-core/src/scheduler.rs`;
read in the report, not verified here); the operator's ruling of 2026-10-08
that devices and workloads are streams (`docs/decisions.md`).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A user has more jobs than hosts: builds, tests, long runs. Each job must
wait for a free slot, run detached from the client, and give its status and
its output later. T-193 starts, lists and stops single jobs: it has no
queue, no wait for a result, and no way to get the output back.

## Premise

- Read: T-193 runs a detached job under tmux, probed with the function of
  T-178, or under `podssh serve` (T-107).
- Read: the client can stop at any time: a sandbox ends, a laptop sleeps. A
  queue on the client dies with it, and a client that waits must not need a
  listener (`docs/target-environment.md:89-93`).
- Read: the output comes back with `cp` (T-134), within 64 MiB for each
  relay session (`docs/relay.md:695`); T-137 opens a new session.
- Read in the report: GPU-Share places jobs by idle time and free VRAM. No
  such logic here: a count of slots is the only limit.

## Approach

1. The queue lives on the far host, in `~/.podssh/queue/` (mode 0700): one
   directory for each job, named by the time of the submit and 8 random hex
   characters, so that a sorted list gives the order. Each holds `cmd`,
   `state` (`queued`, `running` or `done`), `status` and `out`.
2. `podssh job submit HOST [--slots N] -- COMMAND` writes the job as
   `queued`. Then it makes sure that one runner runs: a fixed POSIX-sh
   script that the binary holds, under `tmux new-session -d -s podssh-runner`.
   A second runner cannot start: the name of the tmux session is the lock.
   The runner starts the oldest queued job when fewer than N run (default
   1), and writes `state` and `status` when a job ends.
3. `job list HOST` prints each job with its state and status; `--json`
   gives one object.
4. `job wait HOST ID [--timeout D]` reads `state` every 5 s until it is
   `done`, and exits with the job's status. When the limit passes first, it
   exits 75; add the code to `crates/podssh-cli/src/man/data.rs:17-234`.
5. `job fetch HOST ID [DIR]` copies `out`, and the files that `--files GLOB`
   names, with the engine of T-134; DIR is `./podssh-job-ID` by default.
6. With a list of hosts (T-184), `submit` picks the host with the fewest
   queued and running jobs, read with one `job list` for each host.
7. No GPU logic and no list of devices. No tmux: exit 255 with the reason,
   as T-193. In the same commit: the rows, the notes, `docs/cli.md`,
   `docs/STATUS.md`. This entry depends on T-193 and T-134.

## Decision

Recommendation: the queue lives on the far host, because the client can
stop at any time, and must not listen to wait. The alternative, a queue in
a process on the client, lost: it dies with the client, and each later
command needs a local endpoint to reach it.

2026-10-13 (the draft): the calls of the work.

- **One directory for the jobs of `start` and of the queue**,
  `~/.podssh/jobs/`, in place of the Approach's `~/.podssh/queue/`: a
  queued job is a job of T-193 whose state is `queued`, so that `list`,
  `log`, `stop`, `wait` and `fetch` read each kind. Two directories lost:
  each verb would then read two, and an ID could be in both.
- **The job's wrapper writes its status and its state**, in tmux, as for
  `start`; the runner starts the wrapper, and writes nothing at a job's
  end. A runner that waits for each job lost: it would need a process for
  each job that runs, and could not end while one runs.
- **The jobs of `start` count against the slots.** The slots say how many
  jobs of podssh run on the host at once. A count of the queue's jobs alone
  lost: a host given 1 slot would run more than one.
- **The runner gives its name up before it ends**, looks once more, then
  ends; with a job queued meanwhile it takes the name back, or ends when a
  new runner has it. A runner that ends at once lost: a submit between its
  last look and its end would find a runner and start none, and its job
  would wait for the next submit. `list` and `state` start a runner too
  when they find a queued job and none, as after a restart of tmux's
  server.
- **`--slots` stays for the next submits**, in the file `slots` of the
  host. Slots for each submit lost: two submits with different slots would
  give the runner no single rule.
- **`fetch` waits for the end, with 75.** A job that is queued or running
  has no whole output, and a copy whose source grows fails its digest. 75
  (`EX_TEMPFAIL`) is the code of "a later try can work", as for `cp`'s
  `--timeout`. The files of `--files` go under `DIR/files` by their paths,
  so that no name of the host takes the place of `DIR/out`; a pattern with
  an absolute path or `..` is refused (64), and a failed copy is 255, as
  the other failures of `podssh job`.
- **`wait` connects again after a loss**, 5 times in a row at most, with
  the relay opener's backoff, as `cp` does: the job runs on the host, and
  a lost link must not end the wait. A host that does not answer the first
  connection is 255 at once.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli job::   # the choice of the host from the counts of each host
sh scripts/dev.sh check          # interop.sh, with tmux in the image: the queue below
```

In `scripts/interop.sh`: three jobs with one slot, `sleep 2; echo J` twice,
then `exit 5`. Right after the submits, `list` shows one job running and
two queued; `wait` on the last exits 5 within 30 s; `fetch` gets an `out`
that holds `J`. Plant: the runner ignores the count of slots; the check of
one running and two queued must fail.

## Correction

2026-10-09 (T-134): 75 (`EX_TEMPFAIL`) is in the table of exit codes
already (`crates/podssh-cli/src/man/data.rs:17-234`), for a `--timeout` of
`cp` that passed; this entry adds its sentence for `job wait`.

2026-10-13 (the draft of T-197): T-193 runs a job under tmux only; the
road through `podssh serve` waits for T-107, which the operator holds
(Q32). So does the queue.

## Done

2026-10-13, a draft (DRAFT T-197); merged on 2026-10-30, when the main
session built it and ran each check below.

- `podssh job submit|wait|fetch`, `--slots`, `--timeout`, `--files` and
  `list --json` (`crates/podssh-cli/src/job/args.rs`,
  `crates/podssh-cli/src/job/queue.rs`, `crates/podssh-cli/src/job/fetch.rs`),
  and the actions `submit`, `runner`, `state` and `files` of
  `crates/podssh-cli/src/job/far.sh`. The rows, the notes, an example, the
  rows 75, 255 and the remote status of EXIT STATUS, `docs/cli.md`
  (section "`podssh job`") and `docs/STATUS.md`.
- `cargo test -p podssh-cli --lib job::` (the choice of the host from the
  counts of each host, the state lines, the flags of the queue, the
  answer of `files` and the places of the files, the JSON list): passed,
  in the lib suite's 401. `cargo test -p podssh-cli --test job` (the flags
  of the queue refused with 64, a list of hosts for `submit` alone, and the
  queue's calls offline with 255): 3 passed.
  `cargo test -p podssh-cli --test job_queue` (Unix, with tmux: three jobs
  with one slot, `wait` with 5, `fetch` with `out` and `--files`, `--json`,
  and a submit to a list of two hosts): 3 passed, on Linux with tmux 3.4,
  five runs of five. The merge set `node: false` in the remote operand of
  `fetch`, a field that `main` gained since the draft (T-296), and repaired
  `main`'s manual once more, where lost continuations put runs of spaces
  into the text of the remote status; clippy `-D warnings` clean, and
  rustfmt reformatted `args.rs` and `fetch.rs`.
- `scripts/interop-job.sh`: 4 checks more, `job.queue.*`, in
  `scripts/interop-baseline.txt`. In CI's gate, step release (run
  41103062568, at `d0dbb59`, 2026-10-30), `job.queue.choose` failed: the
  harness runs OpenSSH and Dropbear as one user, podtest, so both servers
  read one queue in one home, their counts tie, and the tie goes to the
  first host of the list; the check's premise, a Dropbear with no job,
  could not hold. The check now submits to podtest on OpenSSH, which holds
  a job, and to a second user, podjob, on Dropbear, with the same keys and
  an empty queue. Run by hand against this host's OpenSSH 9.6p1 and
  Dropbear 2022.83, set up as `scripts/interop.sh` sets them up: the 11
  checks of `job` passed, and the choice went to `podjob@127.0.0.1:2203`.
  Planted, a choice of the first host of the list: `job.queue.choose`
  failed, the job on `podtest@127.0.0.1:2201`, and passed again without it.
  The run in the build image is the gate's.
- The planted defect: the runner ignores the slots (its test of `$busy`
  against `$k` taken out). The test
  `three_jobs_with_one_slot_run_one_at_a_time_and_the_last_gives_5`
  passed with it, as drafted: it stopped looking at the first list that
  showed one job running and two queued, which the planted runner shows
  too. It now looks until the last job ended, and asks that the two jobs
  of 3 s took 5.5 s at least; with the plant it failed at its check of
  one slot (`crates/podssh-cli/tests/job_queue.rs:51`), and it passed again
  without it. The check `job.queue.slots` of the interop waits for T-251.

# T-322: The emergency stop of the broadcast has a key that the user chooses

**Source:** the follow-up that T-185's Done names ("Later", the research of 2026-10-30):
dtach and abduco take Ctrl-\ as their key to detach, so a user of either beside podssh may want
another stop key.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The stop of `podssh each --interactive` is Ctrl-\ on Unix and Ctrl-Break on Windows, and nothing
else. A user who runs podssh in dtach or abduco (which eat Ctrl-\ for their detach) cannot reach the
stop. Many laptops have no Break key, and some non-US keyboard layouts need AltGr for the backslash
(both Inferred, not checked). A broadcast mistake costs N times, so the stop must be a key that the
user can type at once.

## Premise

- Read: the stop is a key that the terminal turns into a signal, SIGQUIT on Unix and a break event on
  Windows (`crates/podssh-cli/src/each/broadcast/keys.rs:1-4`), and the name that the banner and the
  notes print is a constant (`crates/podssh-cli/src/each/broadcast/hub.rs:20` says "pub const
  STOP_KEY").
- Read (POSIX, https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap11.html): the QUIT
  character, with `ISIG` set, raises SIGQUIT and is discarded; the queues are flushed unless
  `NOFLSH`. Which character is the QUIT character is a setting of the terminal (`stty quit`), so it
  can be changed for one run. Inferred: that podssh can set it by `tcsetattr` on the terminal that
  it already puts in and out of raw mode on Unix (`crates/podssh-ssh/src/terminal/unix.rs`).
- Read in their documents: dtach and abduco use Ctrl-\ as the key to detach. clusterssh makes its
  own quit key a setting (`key_quit`, default Control-q); csshX reaches its functions by an action
  key, Ctrl-A, and a submenu.
- Read: a Windows console has Ctrl-C and Ctrl-Break as control events, and "CTRL+BREAK is always
  treated as a signal"
  (https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler). Inferred: it has no
  quit character to change.

## Approach

1. A setting that names the stop key as a control character: a flag of `each --interactive`, whose
   spelling this entry decides (for example `--stop-key ^X`); whether a keyword and a variable also
   exist follows the other settings of `each`.
2. On Unix, when stdin is a terminal: set its `VQUIT` to that character for the run, and restore the
   old one on each way out (the guard of the raw mode does it for the other settings). The kernel then
   still raises SIGQUIT, `keys.rs` is unchanged, and the terminal still drops the half-typed line.
   When stdin is not a terminal there is no key, and the stop stays `kill -QUIT`, as now.
3. Refuse by name (64) a character that the terminal already uses for INTR, EOF, SUSP, ERASE, KILL
   or the end of a line, and anything that is not a single control character.
4. On Windows the setting is refused (64), naming Ctrl-Break: an ignored key would be no stop.
5. The banner, the note of `each` in the manual and `docs/terminal.md` name the key that is in effect.
6. In the same commit: the rows of the manual, `docs/cli.md`, `docs/STATUS.md`.

## Decision

Recommendation: change the terminal's QUIT character, not read the key from stdin. The terminal
keeps its normal mode in this feature, so that its own line discipline edits the line (T-185); a key
that podssh read itself would need the raw mode, which T-185 left out, and would no longer drop a
half-typed line at the key. Lost: reading the key in raw mode; and a second, softer key for
`:none`: the stop is the one key that must always work.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test each -- interactive
```

In a pty that is podssh's controlling terminal (as the test of `Ctrl-\` in T-185 gives one), with
`--stop-key ^X`: typing Ctrl-X stops the broadcast and drops the line that is half typed, and
Ctrl-\ no longer does; after podssh exits, the pty's QUIT character is Ctrl-\ again. A character that
the terminal uses (Ctrl-C), and the setting on Windows, are refused with 64. Planted defect: leave
the QUIT character changed at the exit; the check of the restored character fails.

## Done

2026-10-30. `podssh each --interactive --stop-key KEY` takes one control
key, as `^X`, `Ctrl-X` or `C-x`, and on Unix makes it the terminal's QUIT
character for the run when stdin is a terminal, with a guard that puts the
old character back on each way out
(`crates/podssh-cli/src/each/broadcast/stop_key.rs`); the terminal still
raises SIGQUIT and drops the half line, and `keys.rs` is unchanged. A key
that a terminal keeps by default (INTR, EOF, SUSP, ERASE, KILL, the ends of
a line), one that this terminal uses for another of its characters, and
anything but one control key are refused (64); so is the flag on Windows,
which names Ctrl-Break; so is `--stop-key` without `--interactive`. The
banner, `:help` and the word at Ctrl-C name the key in effect. The manual's
note of `each`, `docs/cli.md` and `docs/terminal.md` say it.

- Linux, 2026-10-30: `cargo test -p podssh-cli --test each -- interactive`,
  10 passed: in a pty that is podssh's controlling terminal, with
  `--stop-key ^X`, the banner names Ctrl-X, Ctrl-X stops the broadcast and
  drops the half line, and the pty's QUIT character is Ctrl-\ after podssh;
  `--stop-key ^C` is refused with 64 and names INTR. `--lib`, 350 passed
  (the parse and each refusal); clippy and rustfmt clean.
- Planted: the old character not put back at the exit; the last check
  failed ("the terminal's QUIT character after podssh"); restored, it
  passed.
- Waiting for CI's job `windows`: the refusal of the flag on Windows.

# T-475: `podssh run` has no `--dry-run`, and its help names neither `.podsshignore` nor the paths that never go

**Source:** GitHub #103 (Nemo-010, 2026-11-02, verified with `podssh 1.0.0 (35a0d19d)`), and its
comment of the same day, which corrects its first ask. The report of the operator's testing agents
of the same day (T-500's Source), its ledger's L-20: `run --exclude '*.log'` leaves `skip.log` out
of the copy, and a later `run` still finds the copy that an earlier one sent: "exclude" reads as
more than it does.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh run` leaves out `target/`, `node_modules/`, `.git/` and what the project's
`.podsshignore` names, but `podssh run --help` says neither, so a user who reads it cannot tell an
ignore from a defect of the sync. Nothing says how many paths the ignores left out, nothing turns
them off, and `run` has no dry run, though it is the verb where a plan matters most: it also runs
a command.

## Premise

- Read: `run` leaves out the default excludes, and reads `.podsshignore` at the project's root
  when it is there (`crates/podssh-cli/src/run_cmd/mod.rs:44-48`, `:180-202`; lines 141-149 at
  `b02d8c4`), as the manual's note says (`crates/podssh-cli/src/man/notes_run.rs:14-23`). So the
  issue's first ask, a `.podsshignore` read by default, is met, as its comment found.
- Read, at `b02d8c4`: the rows of `run`, which `--help` shows, name neither the defaults nor the
  file, and hold no `--dry-run` and no way to turn the excludes off
  (`crates/podssh-cli/src/flags/run.rs`, lines 10-47 and 13-16 there).
- Read, at `b02d8c4`: the walk drops each excluded path with no count
  (`crates/podssh-cli/src/cp/tree.rs`, lines 291-293 there), and the run says its files sent and
  unchanged at `-v` alone (`crates/podssh-cli/src/run_cmd/mod.rs`, line 226 at `010abe1`; T-472
  makes it a summary at the default level).
- Read, at `b02d8c4`: `cp -r --dry-run` says each action and changes nothing
  (`crates/podssh-cli/src/cp/report.rs`, lines 18-35 there), but a dry run passes over the check
  of a file that did not change (`crates/podssh-cli/src/cp/tree_copy.rs`, line 194 there), so a
  dry run of `run` built on it as it is would list each file.
- Read: `cp -r` has no default excludes, and reads no ignore file that `--exclude-from` does not
  name (T-143's Decision), where `run` reads `.podsshignore` (T-192's Decision). One project
  copied by the two verbs lands differently, as the comment says, and neither manual says so.

## Approach

1. `run --dry-run`: the copy's plan on stdout, as `cp -r --dry-run` gives it, with only the files
   that changed (the check of an unchanged file only reads, so it runs in a dry run too), then the
   line `run cd DIR && COMMAND`. Nothing changes on either side and nothing runs; the exit is 0,
   or 255 when the far side cannot be read.
2. `--no-ignore`: neither the default excludes nor `.podsshignore`; `--exclude` and
   `--exclude-from` still apply.
3. When the excludes left paths out, one line at the default level: "N paths left out by
   target/, node_modules/, .git/ and .podsshignore", from a count that the walk keeps; in T-472's
   summary once that entry is done.
4. The row of `--exclude` names the defaults and `.podsshignore`; `--dry-run` and `--no-ignore`
   are rows. The notes of `run` and of `cp` say that `cp -r` has no default excludes and reads no
   `.podsshignore`, and that `run` does. `docs/cli.md` and `docs/STATUS.md`.
5. (L-20.) The row of `--exclude` and the notes of `run` say that an exclude leaves a path out of
   the copy and removes nothing: what an earlier run sent stays on the far side. `run` has no
   `--delete`, which `cp -r` has (`crates/podssh-cli/src/flags/copy.rs:69-70`); the notes say so.

## Decision

- Each verb keeps its rule, and both manuals say it: `cp -r` copies what its command line names
  (T-143's Decision: a fixed file read on each run changes what is copied with no word on the
  command line), and `run` is a loop of work on a project, which reads its ignore file (T-192).
  Lost: `cp -r` that reads `.podsshignore` too (a tree that holds one would copy otherwise, with
  no word on its command line); `.gitignore` (T-192's Decision: its rules are more than T-143's
  patterns).
- The dry run connects, as `cp -r --dry-run` does: what changed is known on the far side alone.
- 2026-11-03, the draft: step 3's count joins T-472's summary, done since, as `, 2 left out`
  between the skips and the failures, for `cp`, `mv` and `run` alike (`left_out` in `--jsonl`'s
  `summary` object), and `-v` names each path with the pattern that left it out
  (`PROJ/target: left out by target/`); `run --help` names the defaults and `.podsshignore`, so
  the count needs no list of them. A path counts once, the top of what it left out (`target`, not
  each file under it), as the walk does not go into it. Lost: a second line that names the
  sources (two lines where T-472 made one, and the sources differ with `--no-ignore` and
  `--exclude`); a count for `run` alone (the walk is `cp -r`'s too, whose `--exclude` would then
  leave paths out with no word); the count of the files under an excluded directory, which needs
  a walk of what the copy never reads.
- 2026-11-03, the draft: the dry run of `run` plans only what its copy would change: no `mkdir`
  for a far directory that is there, no `copy` for a file of the same size and time, no `link` for
  a link that names the same path already; each parent of the far directory that the run would
  make is a `mkdir` line, and none is made (`sync::parents` made them before the copy). Lost:
  `cp -r --dry-run`'s plan as it is, which lists each directory and file and so hides the one
  change.
- 2026-11-03, the draft: a dry run gives its plan only when the far side answered to its end: a
  look that failed reads as a file to copy, so one more look (`realpath .`) follows the plan, and
  a far side that did not answer gives 255 and no plan. A far parent that is a file is 255, as for
  the run, which fails there before any copy. No summary comes for a dry run (T-472's Decision),
  but one line on stderr counts the paths left out (`2 paths left out by the excludes; -v names
  each`). Lost: half a plan; a summary of a run that copied nothing.
- 2026-11-03, the draft: the tests of `crates/podssh-cli/src/cp/tree.rs` move to
  `crates/podssh-cli/src/cp/tree_tests.rs`, as `clobber.rs`'s are apart, so that the walk's list
  of the paths left out keeps the file under 500 lines.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib run_cmd::
cargo test -p podssh-cli --test run
cargo test -p podssh-cli --test run_far
```

`run_far` gains: on the project of its test, `--dry-run` prints `copy` for each file and the line
of the command, leaves the server's directory absent, and runs nothing (the command's output does
not come, and the exit is 0); after a run and one change, `--dry-run` lists that file alone;
`--no-ignore` copies `target/` and `x.tmp`; a run with no `-v` says that 2 paths were left out.
`run`: `--help` names `.podsshignore`, and `--no-ignore` and `--dry-run` parse offline. Planted
defect: the dry run runs the command; the check that nothing ran fails.

## Done

2026-11-03, drafted by an agent and merged, built and run the same day.

- `crates/podssh-cli/src/run_cmd/mod.rs`: `--no-ignore` (neither the defaults nor
  `.podsshignore`; `--exclude` and `--exclude-from` still apply) and `--dry-run`, which makes the
  copy's looks alone and gives its answer before the command; `crates/podssh-cli/src/run_cmd/dry.rs`,
  new: the plan on stdout (the far parents to make, the copy's actions, then `run cd DIR &&
  COMMAND`), the count of the paths left out on stderr, and 0 or 255. `crates/podssh-cli/src/dispatch.rs`
  gives `run` its stdout.
- The copy: `crates/podssh-cli/src/cp/sync.rs` (the far parents planned, not made, in a dry run;
  the plan's lines; one more look after a dry run's plan), `crates/podssh-cli/src/cp/tree_copy.rs`
  (the check of an unchanged file in a dry run too; no `mkdir` of a far directory that is there,
  no `link` that is there as it is here, with `changed_only`; each path left out named at `-v`
  and counted), `crates/podssh-cli/src/cp/tree_items.rs` (`far_dir`, `same_link`),
  `crates/podssh-cli/src/cp/tree.rs` (each walk gives the paths that the excludes left out, and
  `Tree::excluded_by` the pattern; the tests in `crates/podssh-cli/src/cp/tree_tests.rs`),
  `crates/podssh-cli/src/cp/outcome.rs` and `crates/podssh-cli/src/cp/summary.rs` (`left out` in
  the line, `left_out` in the object), `crates/podssh-cli/src/cp/report.rs` (the line of a planned
  action, one function for `cp` and `run`).
- The rows of `--exclude` (the defaults, `.podsshignore`, and that it removes nothing on the host),
  `--no-ignore` and `--dry-run` (`crates/podssh-cli/src/flags/run.rs`); `run --help`'s notes
  (`crates/podssh-cli/src/help/notes.rs`); the manual's notes of `run` and `cp`
  (`crates/podssh-cli/src/man/notes_run.rs`, `crates/podssh-cli/src/man/notes.rs`) and an example
  of `run --dry-run` (`crates/podssh-cli/src/man/examples.rs`); `docs/cli.md` (`run`, the summary,
  `cp -r`) and a row of `docs/STATUS.md`.
- Tests: `cargo test -p podssh-cli --lib run_cmd::`, 6 passed (`--no-ignore` drops the defaults
  and the file and keeps `--exclude-from` and `--exclude`; the flags parse; the text of a plan and
  of the count); `--lib cp::`, 105 passed (the summary's `left out` and `left_out`; a walk's paths
  left out and `excluded_by`); `--lib help`, 13 passed (`run --help` names the defaults, the file,
  both flags and that an exclude removes nothing); `--lib man::examples`, 4 passed (the example
  of `--dry-run` parses); `--test run`, 3 passed (`--help` names them; each new flag parses
  offline, 255 with nothing on stdout); `--test run_far`, 4 passed (against the test's server
  and OpenSSH's `sftp-server`: the summary's `2 left out`; a dry run of a new project, a `copy` for
  each of its 3 files and the `mkdir` lines, the command last, `.podssh` absent on the server, and
  `2 paths left out` on stderr; after a run and one change, that file alone and the command, the
  far file as it was, and after one more run the command alone; `--no-ignore`, `target/big.bin`
  and `x.tmp` sent, and with `--exclude '*.log'` one path left out).
- Planted, a dry run that says its plan and then runs its command
  (`scripts/plants/t475-dry-run-runs.plant`): caught, both tests of a dry run failed, at the
  command's output. The copy tests that read the summary (`copy_pipeline`, `cp_args`, `cp_delta`,
  `cp_exec`, `cp_inplace`, `cp_meta`, `cp_parallel`, `cp_progress`, `cp_tree`, `scp_args`):
  each passed.
- Waiting for the build image: `scripts/interop-run.sh`'s `run.again` (now `1 left out`) and its
  new `run.dry_run` against OpenSSH (`scripts/interop-baseline.txt`: the floor of `run` is 4); the
  gate's interop. clippy `-p podssh-cli --all-targets -D warnings`: clean.

# T-480: `health` gives the host's CPUs and memory where a container's cgroup allows fewer

**Source:** GitHub #88 (Nemo-010, 2026-11-02), measured by the reporter with `podssh 1.0.0
(35a0d19d)` on Ubuntu 26.04 in a cgroup of 4 GiB and 4 CPUs, on a host of 48 CPUs and 188 GiB.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

In a container, `podssh health` says `48 CPUs` and `118.2 GiB available of 188.7 GiB`, where the
container's cgroup gives it 4 CPUs and 4 GiB. A script or an agent that plans work from those
lines asks the host for twelve times what it can have, and the cgroup's out-of-memory killer ends
that work. The load averages are the whole host's too, and the line does not say so. The hosts of
podssh are often containers and the sandboxes of agents, where these numbers differ most.

## Premise

- Read, before this entry's change: the script read `/proc/loadavg`, `/proc/uptime`,
  `/proc/meminfo`, `/proc/stat` and `/proc/net/dev`, and nothing of `/sys/fs/cgroup`
  (`crates/podssh-cli/src/health/script.rs:35-36`, `:50-52`).
- Read: the CPUs are the count of the `cpuN` lines of `/proc/stat`
  (`crates/podssh-cli/src/health/parse.rs:176-189`), and the memory is `MemTotal` and
  `MemAvailable` of `/proc/meminfo` (`crates/podssh-cli/src/health/parse.rs:191-214`). The kernel
  gives these files for the whole host, not for a cgroup (Known: proc(5)); the reporter's
  measurement agrees (`memory.max` 4294967296, `cpu.max` `400000 100000`, `nproc` 48).
- Read, before this entry's change: the line of the load named the CPUs and not whose they are
  (`crates/podssh-cli/src/health/show.rs:25-30`), and the line of the memory gave the total of
  `/proc/meminfo` (`crates/podssh-cli/src/health/show.rs:43-53`); the JSON had `cpus` and `memory`
  with no source (`crates/podssh-cli/src/health/show.rs:81-138`).
- Read, before this entry's change: the notes of the manual said that `health` reads those files
  of `/proc` (`crates/podssh-cli/src/man/notes_health.rs:5-10`): the numbers are what the page
  says, and not what a user of a container needs.
- Read: a reader of the answer finds each section by its name, so a section that it does not use
  is no fault (`crates/podssh-cli/src/health/parse.rs:92-116`); the script is one line with no
  single quote and no `!`, which a test holds (`crates/podssh-cli/src/health/script.rs:99-108`).

## Approach

1. The script reads its own shell's cgroup, after the files of `/proc`, each file only where
   `[ -r ]` finds it and with the shell's `read`, in the form that the test of the script holds:
   `/proc/self/cgroup`, then the files of that cgroup under `/sys/fs/cgroup` (at the mount's root
   where a cgroup namespace shows the container's own cgroup as `/`).
   - cgroup v2: `memory.max`, `memory.current`, `memory.swap.max`, the `inactive_file` line of
     `memory.stat`, `cpu.max`, `cpuset.cpus.effective`, `cpu.stat` (twice, around the `sleep 1`
     that is there already), `io.max`, `pids.max`, and `cpu.pressure` and `memory.pressure` where
     the kernel has PSI.
   - cgroup v1: `memory.limit_in_bytes` and `memory.usage_in_bytes` of the `memory` hierarchy,
     `cpu.cfs_quota_us` and `cpu.cfs_period_us` of `cpu`, `cpuset.effective_cpus` (else
     `cpuset.cpus`) of `cpuset`, and `cpuacct.usage` twice.
   They come in a section `@ cgroup` of their own, with the version and each value as read; the
   number of the form (`podssh-health 1`) stays, as a reader takes each section by its name.
2. The effective facts. CPUs: the least of the quota over the period (none for `max`), the count
   of the effective cpuset, and the host's. Memory: `memory.max` (none for `max`), with the
   available memory `max - (current - inactive_file)`, the working set as the kubelet and
   `docker stats` count it (Known), never above the host's `MemAvailable`. The cgroup's busy share
   from `usage_usec` of `cpu.stat` over the two samples, against its CPUs. A cgroup with no limit
   gives the host's facts, with the source `host`.
3. The lines: `cpus 4 (cgroup v2 cpu.max), 48 on the host`; `memory 3.1 GiB available of 4.0 GiB
   (cgroup v2 memory.max); the host: 118.2 GiB of 188.7 GiB`; the line of the load says that it is
   the whole host's where a cgroup limits CPUs or memory, and the cgroup's pressure, where PSI
   gives it, follows as the container's own measure of waiting; an `io.max` that is not empty and
   a `pids.max` that is not `max` get a line each.
4. The JSON keeps each key with its meaning, the host's (`cpus`, `memory`, `load`), and adds
   `effective` (`cpus`, a number such as 4.0 or 1.5; `cpus_from`, as `cgroup v2 cpu.max`, `cgroup
   v2 cpuset`, `cgroup v1 cfs_quota_us` or `host`; `memory_total_kib`, `memory_available_kib`,
   `memory_from`) and `cgroup` (the version, the path, and each value as read). A program reads
   `effective` on any host.
5. The notes of `health`, `docs/cli.md` (the section of `podssh health`) and `docs/STATUS.md`.

## Decision

- The working set, not `memory.current`: the current counts the page cache, which the kernel takes
  back before the killer runs, so a container with a warm cache would read as full. `max -
  current` lost for the same reason.
- The JSON adds keys and changes none. A schema 2 whose `cpus` is the cgroup's lost: a reader of
  schema 1 that does not check the number would get another fact under the same name. `effective`
  is the fact to plan from.
- A host where `/sys/fs/cgroup` cannot be read (a cage that hides it, a BSD) gives the host's facts
  as now, with the source `host`: a fact that the answer lacks is absent, never a guess
  (`crates/podssh-cli/src/health/parse.rs:1-6`). A host whose `/proc/meminfo` is already the
  container's (LXCFS) gives equal numbers from both, and nothing is counted twice.
- (The draft, 2026-11-02.) The limits of each parent up to the mount's root are read too (`upN`
  lines), and the least binds: a limit of a systemd slice above a login's scope binds the login as
  its own would, and the kernel's `memory.max` and `cpu.max` of a cgroup do not show a parent's.
  Lost: the cgroup's own files alone, the Approach's words, which miss a slice's limit on a host
  with no container. A limit at or above the host's memory limits nothing (cgroup v1 writes its
  "none" as 9223372036854771712, and LXCFS's `/proc/meminfo` is the limit already); a cpuset of
  each CPU limits nothing; of a quota and a cpuset of the same count, the quota names it.
- (The draft.) Where a limit's use was not read (no `memory.current`), the available memory is
  absent rather than the limit, which would be a guess; the limit stays.
- (The draft.) The lines of a host with no limit are those of before, but for the line of the
  CPUs, which adds the cgroup's share of the CPUs where a cgroup was read: a script that reads the
  lines keeps its patterns (the gate's `^load .* CPUs`), and the share is the container's own
  measure. The pressure, `io.max` and `pids.max` lines come only where they hold something.
- (The draft.) The script grew from about 900 bytes to about 3,300, one word still: Dropbear
  refuses a command longer than its `MAX_CMD_LEN`, 9000 bytes (`mkj/dropbear:src/sysoptions.h`),
  and a test holds the command under half of it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib health::   # the reader: answers of cgroup v2, of v1, with max, and with none
cargo test -p podssh-cli --test health    # the binary against the test server's answer of a container
```

New fixtures in `crates/podssh-cli/tests/fixtures/health/`: the answer of a container run with
`--memory 4g --cpus 4` under cgroup v2 and under cgroup v1, and of one with no limit, each
captured with `docker run` or `podman run` in the build image; the reader gives 4 CPUs and 4 GiB
with their sources, and the host's facts beside them. In `scripts/interop-health.sh`, the OpenSSH
container of the interop run with `--cpus 2 --memory 1g`: `effective.cpus` 2 and
`effective.memory_total_kib` 1048576. Planted (new, t480-host-cpus): the effective CPUs from
`/proc/stat` alone; the reader's test of the v2 answer and the interop check fail.

## Correction

(The draft, 2026-11-02.) The Prove's interop check named "the OpenSSH container of the interop
run with `--cpus 2 --memory 1g`": the interop's OpenSSH is a process in the gate's own container
(`scripts/interop.sh:77`), started by the script, and neither the gate nor a workflow gives that
container a limit (no `--cpus` and no `--memory` in `scripts/` or `.github/workflows/`). So the
check is in two parts. In the gate, `health.openssh.effective` and `health.dropbear.effective`
(`scripts/interop-health.sh`) compare `effective` and `cgroup` of `--json` with what
`scripts/cgroup-effective.py` reads, apart from podssh's code, of the cgroup that `cat
/proc/self/cgroup` names in a session of the same server: the version, the directory, the least
quota and cpuset, and the least limit of memory. The limits are measured by a harness of its
own, `scripts/interop-cgroup.sh`, in containers of the runner's Docker
(`.github/workflows/cgroup-interop.yml`, by hand and on a push that changes `health`; the release
check's row `actions.cgroup`): `--cpus 1.5 --memory 1g` (1.5, not 2: a quota of 2 on a runner of 2
CPUs would limit nothing, and the line then shows a part), `--cpuset-cpus 0`, no limit, and
`--cgroupns host`. The fixtures of the Prove are written by hand in the kernel's forms
(`Documentation/admin-guide/cgroup-v2.rst`, `cgroup-v1/memory.rst`, `cgroup-v1/cpusets.rst`,
`scheduler/sched-bwc.rst`, `accounting/psi.rst`, read on 2026-11-02 through
`read.web.pkgforge.dev`), on a host of 16 CPUs, as the fixture of Alpine is; the main session
captures one of each version (Done). The plant fails the reader's test; the interop check of a
limit is `cgroup.limited`, which the plant fails too, on a runner.

## Done

Drafted 2026-11-02 by an agent in a worktree, which built nothing; merged and measured by the main
session on 2026-11-03.

- The script (`crates/podssh-cli/src/health/script.rs`): after `@ processes`, a section `@
  cgroup` with each line of `/proc/self/cgroup`; on cgroup v2 (`/sys/fs/cgroup/cgroup.controllers`
  readable) the directory of the `0::` path, else the mount's root, its `memory.max`,
  `memory.current`, `memory.swap.max`, `cpu.max`, `cpuset.cpus.effective`, `cpu.stat`, `io.max`,
  `pids.max`, `pids.current`, `cpu.pressure`, `memory.pressure`, the `inactive_file` of
  `memory.stat`, then `upN` lines of each parent's `memory.max`, `memory.current`, `inactive_file`
  and `cpu.max`; on v1, each controller's directory (`v1 CONTROLLER DIR`) and its files; after the
  `sleep 1`, `@ cgroup 2` with `cpu.stat` (v2) or `cpuacct.usage` (v1). Each file only where `[ -r
  ]` finds it, with the shell's `read`; one word with no `'`, `!` or line break; the mark stays
  `podssh-health 1`.
- The reader (`crates/podssh-cli/src/health/cgroup.rs`, its tests in
  `crates/podssh-cli/src/health/cgroup_tests.rs`): `Cgroup`, its levels, and `Effective` (`cpus`,
  `cpus_from`, `memory_total_kib`, `memory_available_kib`, `memory_from`, `cpu_used`,
  `cpu_busy`, `throttled`); `Facts::cgroup` (`crates/podssh-cli/src/health/parse.rs`).
- The lines and the JSON (`crates/podssh-cli/src/health/show.rs`): `cpus 4 (cgroup v2 cpu.max),
  16 on the host`; `memory 3.3 GiB available of 4.0 GiB (82 %, cgroup v2 memory.max); the host:
  ...`; the load line ends with ": the whole host's" where a cgroup limits; the cpu line adds `the
  cgroup's 62.5 % of 4 CPUs, throttled in 4 of 10 periods`; `pressure cpu 1.20 %, memory 0.00 %
  of the last 10 s waiting (the cgroup's)`; `io ...` and `pids N of M` where they limit. The JSON
  keeps each key, the host's, and adds `effective` and `cgroup`; the schema stays 1.
- The manual: the notes of `health` (`crates/podssh-cli/src/man/notes_health.rs`, a paragraph
  CONTAINERS and the JSON's keys), `--json`'s row (`crates/podssh-cli/src/flags/health.rs`);
  `docs/cli.md` ("podssh health", four bullets).
- Tests: `health::script` (the cgroup read as `/proc` is, both versions, the second sample after
  the sleep; the command under half of Dropbear's bound), `health::cgroup::tests` (v2, v1, no
  limit and no cgroup, a parent's limit, a cpuset, LXCFS and v1's huge "none", the bounded room,
  a hidden cgroup, the count of a CPU list), `health::show::tests` (the lines of the three
  containers, `io` and `pids`, the JSON); in `crates/podssh-cli/tests/health.rs`,
  `a_container_gives_its_cgroup_s_cpus_and_memory` against the test's server, which answers a
  user `health-v2-...`, `health-v1-...` or `health-free-...` with that container's answer
  (`crates/podssh-cli/tests/ssh_harness/health.rs`, `Far::named` in
  `crates/podssh-cli/tests/ssh_harness/far.rs`; `ssh_harness/mod.rs` keeps its 499 lines).
  `cargo test -p podssh-cli --lib health::`: 26 passed; `cargo test -p podssh-cli --test
  health`: 4 passed; `--test containers`, 7, and `--test copy_pipeline`, 4, with the harness's
  `Far::named`.
- The fixtures `crates/podssh-cli/tests/fixtures/health/container-v2.txt`, `container-v1.txt` and
  `container-free.txt`, written by hand on a host of 16 CPUs and 62.8 GiB (Correction).
  Measured in their place on 2026-11-03, on this host, which Docker
  did not run: a cloud container of hybrid cgroups (v1 controllers, a v2 mount), whose memory
  cgroup is a nested one of its own, through OpenSSH's sshd and `podssh health --direct`: "memory
  11.4 GiB available of 13.4 GiB (85 %, cgroup v1 memory.limit_in_bytes); the host: 15.1 GiB
  available of 15.7 GiB", the limit 14341885952 bytes as the file of that path says, and 4 CPUs
  from the host, as `cpu.cfs_quota_us` is -1; `--json`'s `effective` and `cgroup` the same. The
  containers of v2: `cgroup-interop.yml` at `a003af3` (run 41560466473), 5 of 5: `--cpus 1.5
  --memory 1g` gives effective 1.5 CPUs and 1048576 KiB, the host's 4 CPUs in `cpus`; the lines
  of the limits; `--cpuset-cpus 0`, 1 CPU of the cpuset; no limit, the host's; `--cgroupns host`,
  the limits read at the container's path in the host's tree.
- The interop: `scripts/interop-health.sh` (`health.openssh.effective`,
  `health.dropbear.effective`; the load line's pattern is `^load .* CPUs`, as a limited host's
  line ends with whose they are), `scripts/cgroup-effective.py`, `scripts/interop-cgroup.sh`
  (`cgroup.limited`, `cgroup.lines`, `cgroup.cpuset`, `cgroup.free`, `cgroup.hostns`),
  `scripts/interop-baseline.txt` (the floor of `health` 6, the harness `cgroup` 5),
  `.github/workflows/cgroup-interop.yml`, and the rows `actions.cgroup` of
  `scripts/release-check-catalog.sh`. Waiting: the gate's step `release` at the push (its interop's `health.*` and `cargo todo
  interop`); `cgroup-interop.yml`: passed, as above (`cgroup.hostns` found the path).
- Planted: `scripts/plants/t480-host-cpus.plant` (the effective CPUs from `/proc/stat` alone):
  `sh scripts/plant-each.sh --here t480-host-cpus`: caught, the test of the v2
  answer failed.
- The merge: clippy found a type too complex (`Cgroup::periods`), now `(Option<Periods>,
  Option<Periods>)`; the harness's `Far::named` beside T-471's `Mangle`; `cargo todo remap` from
  the tree before the draft; rustfmt and clippy of `podssh-cli` with `-D warnings`, all targets:
  clean.

# T-481: `job` and `--persist` on a host with no tmux: the command that installs it, and jobs with no tmux when asked

**Source:** GitHub #91 (Nemo-010, 2026-11-02), with `podssh 1.0.0 (35a0d19d)` on Ubuntu 26.04 with
no tmux: `job start`, `job submit` and `--persist` exit 255 until `apt-get install tmux`.
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A fresh container has no tmux, and `podssh job` and `ssh --persist` refuse there (255). The
refusal names tmux, and leaves the user to find the package and the command of the host's
system. Where tmux cannot be installed (no root, no package manager, no network for one), `job`
gives nothing at all, though a job that outlives the connection needs no terminal. The README does
not say that `job` and `--persist` need tmux on the far host.

## Premise

- Read: the far script says `missing tmux` when `command -v` does not find it, for `start` and
  `submit` (`crates/podssh-cli/src/job/far.sh`, lines 29-37 and 139-140 at `477b47c`), and the
  client makes of it "HOST has no tmux on PATH; podssh job runs each job in the host's tmux, and
  starts none without it" (`crates/podssh-cli/src/job/far.rs`, lines 195-200 at `477b47c`).
- Read: `--persist` probes `command -v tmux`, and refuses with "the server has no tmux on PATH;
  --persist needs it" (`crates/podssh-ssh/src/persist.rs`, lines 195-199 at `477b47c`).
- Read: tmux runs each job (`crates/podssh-cli/src/job/far.sh`, lines 97-102 at `477b47c`) and
  the queue's runner (lines 111-117 at `477b47c`), and `stop` ends the job's tmux session by its
  exact name (lines 256-272 at `477b47c`).
- Read: T-193's Decision chose tmux and set aside `nohup` with a file of the PID, as a `stop` by a
  PID can kill another process once the system gives the PID again, and the output had no safe
  place. Since T-193 the output and the status are files of the job's private directory
  (`crates/podssh-cli/src/job/far.sh`, lines 1-10 at `477b47c`).
- Read: "First steps on a new host" (`README.md`, line 60 at `477b47c`) names `doctor`, `man` and
  `keygen`; no part of the README says that the far host needs tmux.

## Approach

1. The hint. Where tmux is missing, the far script says what can install it: `missing tmux PM ID
   ROOT`, with PM the first package manager that `command -v` finds (`apk`, `apt-get`, `dnf`,
   `yum`, `zypper`, `pacman`, `brew`, `pkg`), ID the `ID=` of `/etc/os-release` where it can be
   read, and ROOT `root`, `sudo` (on PATH) or `user`. The client adds one sentence, "to install
   it: apt-get install -y tmux", with `sudo` first for a login that is not root where sudo is
   there, and for `user` that the install needs root. A host with no package manager found gets
   the refusal as now. `--persist`'s probe asks the same, and its refusal ends with the same
   sentence; one table of the commands serves both.
2. Jobs with no tmux, when the user asks: `podssh job start --no-tmux` and `job submit --no-tmux`.
   Where tmux is missing and the flag is not given, the refusal names the flag after the hint.
   - The far script starts the job's runner as `nohup sh jobs.sh - job NAME`, with no input and its
     output to the null device, in the background, in a session of its own with `setsid` where
     `command -v` finds it. The runner writes the kind of the job (`plain`) and its own PID into
     the job's directory.
   - **The runner is the command's parent, and it alone signals it**: it starts `sh -c CMD` in the
     background, keeps `$!`, and each second looks for a file `stop` in the job's directory; then
     it sends TERM, and 10 s later KILL to the child. The system does not give again the PID of a
     child that its parent has not waited for (Known: wait(2)), so no other process gets the
     signal. TERM goes to the runner's process group (`kill -TERM 0`, the runner's own TERM
     ignored) only where the runner leads that group: it was started by `setsid`, and on Linux
     `/proc/self/stat` shows its group as its PID; else to the child alone. `stop` writes the file
     `stop`, and sends no signal itself.
   - `list` and `state`: `done` with the status; `running` while the PID that the runner wrote is
     alive and its `/proc/PID/cmdline` holds `jobs.sh` (with no `/proc`, while it is alive); else
     `lost`.
   - `stop` of a plain job writes `stop`, waits up to 15 s for the status, then removes the
     directory; a job that has not ended by then is said, and its directory stays.
   - The queue's runner with `--no-tmux` starts the same way; its lock is a directory
     `runner.lock`, made with `mkdir` (atomic), with its PID; a lock whose PID is not alive is
     taken over.
   - `log`, `wait` and `fetch` read the files, as now, for both kinds.
3. `--persist` keeps tmux: a shell that comes back after a loss needs a terminal that outlives the
   connection, which `nohup` does not keep. Its refusal gets the hint of step 1.
4. The README: in "First steps on a new host", a step for the far hosts: `podssh job` and
   `ssh --persist` need tmux there, with the command of step 1 for the common systems, and
   `--no-tmux` for jobs. The notes of `job` and of `--persist`, `docs/cli.md` (the section of
   `podssh job`) and `docs/STATUS.md`.

## Decision

- The hint names a command and runs none: a package manager would change the far host, which the
  user did not ask for. A command from `ID=` alone lost: a probe of the managers on PATH finds what
  the host has, where an ID names what it was built from.
- **The fallback takes T-193's lost alternative, with the reason that it lost removed**: no `stop`
  sends a signal to a PID read from a file, and the runner signals only its own child, which it
  has not waited for. The safe place of the output is there since T-193 (the job's directory, of
  mode 0700). What the fallback loses, which the notes say: the job stays in the login's scope of
  systemd, so logind's `KillUserProcesses`, where it is on, ends it at the logout, as it ends a
  tmux built with no systemd support (Known); and a stop ends the runner's group at most, not a
  process that the command put in another group.
- The group is signalled only where the runner leads it. An SSH server that starts each command in
  the server's own process group, with no new session (a server built on Go's `os/exec`, which
  makes none by default, Inferred), would else get the signal itself. `set -m` lost: dash turns
  job control off with no terminal, so it makes no group. With no `setsid`, a stop ends the
  command's own process, and what it started in the background stays, which the notes say.
- `--no-tmux` is the user's choice, never the default, as the issue asks: with tmux there, jobs
  stay in tmux. The fallback by default lost: a host where tmux comes and goes would mix two kinds
  of jobs with no word.
- GNU screen as a second terminal for `--persist` lost for now: no tester asked for it, and its
  detach and its attach differ from tmux's.
- 2026-11-03, as drafted: **the table of the commands is T-590's**
  (`crates/podssh-cli/src/install_hint.rs`, copied byte for byte from its draft, with a hunk of
  T-481's own: `TMUX`, `managers` and `far_command`), at the main session's word, so that the two
  drafts name one command for one system. Its rule of who runs the manager comes with it: `sudo`
  first only for a login that is neither root nor the owner of the manager's file (Homebrew's,
  Termux's), so the probe's WHO has a fourth value, `own` (`[ -O FILE ]`); a `user` gets the
  command with `(as root)` after it. Lost: a table of T-481's own in podssh-ssh, which drafted
  first and was removed.
- 2026-11-03, as drafted: `--persist`'s refusal is podssh-cli's (`Attempt::NoTmux` carries what
  the probe found), as the table is podssh-cli's and podssh-ssh cannot read it; the probe, one line
  of sh for the login shell, stays in podssh-ssh (`crates/podssh-ssh/src/missing.rs`), and a test
  holds its list of managers, and the far script's, to the table's. A login that runs no sh gets
  `command -v tmux` itself, as before, and a refusal with no command.
- 2026-11-03, as drafted: the far script is two files sent as one (`far_notmux.sh`, the functions
  of the jobs with no tmux, then `far.sh`), so that each stays under 500 lines; the plants of T-193
  and T-197 move with the lines that they patch.
- 2026-11-03, as drafted: `start` writes `kind` before the runner starts, and the PID of `$!` to
  `pid.start` until the runner writes its own to `pid`, so that a `list` right after a start finds
  a running job and not a lost one; the runner's action is `plain`, beside tmux's `job`. Each
  second a watcher of the runner's (a subshell that ignores TERM) sends it USR1 while the file
  `stop` is there, which ends its `wait` for the command: the runner reaps its child only in that
  `wait`, and a command that ended as the stop came gets no signal. `stop` of a job whose runner is
  gone (`lost`) waits 5 s, not 15, and removes it; a lost job's command, if it runs, has no parent
  left to end it, and the words say so.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib job::      # the words of the hint, the answers of the far script
cargo test -p podssh-cli --test job_far   # Unix: the far script in sh, with and without tmux on PATH
cargo test -p podssh-cli --test job
```

With no tmux on PATH and a stand-in `apt-get` on it, `start` exits 255 and names
`apt-get install -y tmux`, and `--persist` the same. With `--no-tmux`, two jobs `sleep 300` start,
`list` shows both running, a `stop` of one ends it and leaves the other running, and a job that
ends has its exit status; a job whose PID file names another process (a `sleep` of the test's)
never signals it; with no `setsid` on PATH, a stop ends the job's command and the test's server
lives. `scripts/interop-job.sh` runs the same against OpenSSH and Dropbear with no tmux on PATH.
Planted (new, t481-stop-by-pid): `stop` sends TERM to the PID of the file; the test of the other
process fails.

## Done

2026-11-03, drafted by an agent that does not build (it ran the far script under dash in a
scratch home); merged and run by the main session the same day.

- `crates/podssh-cli/src/install_hint.rs`: T-590's table, byte for byte from its draft, and
  `pub mod install_hint;` in `crates/podssh-cli/src/lib.rs` at its place; T-481's hunk after
  `may_install`: `TMUX`, `managers()` and `far_command(package, manager, may_install, sudo)`.
- `crates/podssh-ssh/src/missing.rs` (new): the probe `sh -c 'SCRIPT' sh TOOL`, one line with no
  quote and no backslash, which prints `missing TOOL PM ID WHO`; `Found`, its parse (quotes off the
  ID, an odd ID or an unknown manager is `None`), and `read` of the last such line. Two unit tests.
- `crates/podssh-ssh/src/persist.rs`: the first probe runs it; a `missing` line is
  `Attempt::NoTmux(Some(found))`, a status other than 0 with no such line asks `command -v tmux` as
  before (`NoTmux(None)` when it fails). `crates/podssh-cli/src/ssh/persist.rs`: `no_tmux` says the
  refusal, with the command; the loop ends on `NoTmux` as on `Failed`.
  `crates/podssh-cli/tests/tmux_harness/mod.rs`: its doc says that it runs no sh, so the old path
  answers there.
- `crates/podssh-cli/src/job/far_notmux.sh` (new, sent before `far.sh`): `hint`, `kind_of`, `put`,
  `mine` (a PID alive whose `/proc` command line holds `jobs.sh`), `runs`, `away` (nohup, and
  setsid where it is), `loose`, `leads`, `runplain`, `halt`, `held`, `lock`, `release`, `retake`.
  `crates/podssh-cli/src/job/far.sh`: `start` and `submit` take the kind as their fifth word, say
  `missing tmux PM ID WHO`, and write `kind`; `state_of` and `scan` read `runs`; `launch` starts a
  job by its kind (`intmux`, the old one, or `loose`); `runner_up KIND` starts no runner while one
  of either kind holds its lock; the actions `plain` and `runner plain`; `stop` of a plain job
  writes `stop` and waits (`stopped`, `lost`, `stuck`); `plain()` is now `quotable()`.
- `crates/podssh-cli/src/job/far.rs`: `SCRIPT` is the two files; the refusal of `missing tmux ...`
  ends with `install_sentence` and `--no-tmux`; three unit tests (the words, the list of the
  managers against the table, the actions and the order of the two files).
  `crates/podssh-cli/src/job/args.rs`: `--no-tmux` (64 with another subcommand), `Action::Start`
  and `Action::Submit` carry `plain`; `crates/podssh-cli/src/job/mod.rs` and
  `crates/podssh-cli/src/job/queue.rs` send the kind, and say `lost` and `stuck` (255);
  `crates/podssh-cli/src/job/tests.rs`, two tests more.
- The row `--no-tmux` (`crates/podssh-cli/src/flags/job.rs`), the notes of `job`
  (`crates/podssh-cli/src/man/notes_job.rs`) and of `--persist`
  (`crates/podssh-cli/src/man/notes_ssh.rs`), an example (`crates/podssh-cli/src/man/examples.rs`),
  `README.md` (a fifth first step, for the far hosts), `docs/cli.md`, a row of `docs/STATUS.md`.
- Tests: `crates/podssh-cli/tests/job_far.rs`, four new
  (`with_no_tmux_and_apt_get_start_and_persist_name_the_command_that_installs_it`,
  `with_no_tmux_two_jobs_run_and_a_stop_of_one_leaves_the_other`,
  `a_pid_file_that_names_another_process_never_gets_it_signalled`,
  `with_no_setsid_a_stop_ends_the_command_and_the_server_lives`), on `job_harness`'s new
  `bin_of`, `alive`, `job_dir`, `pid_in`, its count of connections, and a stop of each plain job
  at its end; `crates/podssh-cli/tests/job.rs`, the refusal of `--no-tmux` with `list`, and the
  manual's word.
- `scripts/interop-job.sh`: with tmux off PATH, `job.no_tmux` also asks for `apk add tmux` and
  `--no-tmux`; `job.persist_no_tmux`; `job.plain.{openssh,dropbear}.{start,stop,log}`;
  `scripts/interop-baseline.txt` has the seven ids, and its floor is 18.
- Planted: `scripts/plants/t481-stop-by-pid.plant` (group `cli-tests`), a TERM to the PID of the
  file in `stop`; the plants `t193-job-stop-prefix`, `t197-queue-slots` and `t197-runner-slots`
  made again on the new `far.sh` (the same defects; `git apply --check` takes each).
- The run under dash (no build): two jobs and a stop of one, a status of 5, a PID file of another
  process left alone (`state lost`, `stopped`, the other process alive), the queue with one slot
  and no runner left after it, `missing tmux apt-get ubuntu root` with a stand-in and no tmux, with
  no setsid the stop of an `exec sleep`, a command that ignores TERM ended 11 s after its stop,
  and with setsid a stop that ends what the command started in the background.

Measured, 2026-11-03: `cargo test -p podssh-cli --lib job::`, 19 passed; `--lib install_hint`,
3 passed; `cargo test -p podssh-ssh --lib missing`, 2 passed; `--test job_far`, 6 passed; `--test
job`, 3; `--test job_queue`, 3; `--test persist`, 7; the whole lib, 699; `cargo fmt` and `cargo
clippy --all-targets -D warnings`: clean. The merge took the draft's `install_hint.rs` (T-590's,
which `main` held, and the draft's hunk for tmux), and gave `with_no_tmux_start_exits_255_names_tmux_and_starts_nothing`
`sleep` on its PATH, which the far script now needs beside tmux, so that the test reaches the lack
of tmux. Planted: `t481-stop-by-pid` caught; `t197-runner-slots`, made again, caught by hand (its
SETUP installs with `apk`); `t193-job-stop-prefix` and `t197-queue-slots`, made again, apply, and
run in the build image's interop (Q88). `scripts/interop-job.sh` (`job.no_tmux`,
`job.persist_no_tmux`, `job.plain.*`): the gate's interop at the push.

# T-482: `health --preflight`: what the far host allows, from one login, before a long command needs it

**Source:** GitHub #92 (Nemo-010, 2026-11-02), after GitHub #83 to #87 of the same tester (a
keepalive reply that cannot be decoded, the relay's cap of 64 MiB, a refused `tcpip-forward`, no
`direct-tcpip`, no `copy-data`), each triaged on its own.
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

A long command depends on what the far server allows: a keepalive whose reply decodes, the
forwards of `-R` and `-J`, an SFTP server and its extensions, tmux for `job` and `--persist`, the
tools of the copy by exec, the room of the cgroup. Each shows only when the command that needs it
fails, often late (60 s for `-J`) and in the words of a dead link. `podssh doctor` checks this host
and the road, and `--hop` checks a hop as `--direct` reaches it, so it fails a hop that only the
relay reaches; nothing reports the far side.

## Premise

- Read: `doctor --hop` reaches the hop as `--direct` does, through `HTTPS_PROXY`
  (`crates/podssh-cli/src/doctor/hop.rs:1-8`), and logs in with a key made for the check, which
  the server refuses (`crates/podssh-cli/src/doctor/hop.rs:160-183`): no command runs there.
- Read: `doctor` takes no option of `ssh` (`crates/podssh-cli/src/doctor/mod.rs:115-194`), and its
  `--via` is the second proxy of T-439 (`crates/podssh-cli/src/doctor/mod.rs:135-136`), so the
  issue's `doctor --via HOST` names a flag that exists.
- Read: `podssh health` resolves the host as `ssh` does, logs in on the same road, and runs one
  exec (`crates/podssh-cli/src/health/mod.rs:182-232`, the login and the exec as this entry's
  change split them).
- Read: what a preflight asks is in podssh already: the SFTP server's extensions
  (`crates/podssh-ssh/src/sftp/mod.rs:244-247`), the request of a remote forward
  (`crates/podssh-ssh/src/remote.rs:157-171`), a channel `direct-tcpip`
  (`crates/podssh-ssh/src/local.rs:80`), keepalives each 60 s by default
  (`crates/podssh-ssh/src/options.rs:413-414`), and the relay's cap on a session
  (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:23-25`).
- Read in the issue: a Go SSH server's keepalive reply ended each idle session at 60 s (#83); it
  refused `tcpip-forward` (#85) and had no `direct-tcpip` (#86); its SFTP server had no
  `copy-data` (#87).

## Approach

1. `podssh health --preflight [ssh options] [user@]host`: after the facts, a section `preflight`
   of `ok`, `FAIL` and `????` lines in the form of `doctor`, with its report shared, each a probe
   on the one connection with a limit of its own (10 s):
   - `login`: the road (the relay host, `--direct`, the hops), the server's banner, the method
     that let the user in.
   - `road`: the relay's limits for each session (64 MiB both ways, 180 s idle, 12 h, from its
     document, else the built-in ones), or none with `--direct`: `ok` with the fact, and what a
     long `cp` or `ssh` does at the cap.
   - `sftp`: the subsystem, its version and its extensions, and what `cp` does without each
     (`copy-data` for `--delta`, `posix-rename`, `hardlink`, `limits`); no subsystem is `ok`, as
     `cp` then copies by exec.
   - `remote forward`: `tcpip-forward` for 127.0.0.1 port 0, then `cancel-tcpip-forward` at once;
     a refusal is `FAIL` with its words: `-R` cannot work on this host.
   - `jump`: a channel `direct-tcpip` to the server's own loopback, port 22. Opened, or refused as
     `connect failed`, is `ok`: the server opens such channels, and the target was a guess.
     `administratively prohibited` or an unknown channel type is `FAIL`: `-J`, `-L`, `-D` and
     `-W` through this host cannot work. No answer in 10 s is `FAIL`, the case of #86.
   - `exec tools`: one exec of `sh -c 'command -v ...'` for the tools of the copy by exec and of
     `job` (`sh`, `cat`, `mv`, `mkdir`, `sha256sum` or `shasum`, `head`, `dd`, `tmux`, `nohup`);
     each tool missing is named with what it stops.
   - `tmux`: from the same exec, with the hint of T-481.
   - `cgroup`: the effective CPUs and memory of T-480.
   - `keepalive`, last: one global request `keepalive@openssh.com` with a reply wanted. A reply,
     success or failure, is `ok`; a reply that cannot be decoded, or a connection that ends, is
     `FAIL`, with `-o ServerAliveInterval=0` as the way round it.
2. `--json`: the object of `health`, with `preflight`: the checks in the form of `doctor --json`
   (`section`, `check`, `status`, `detail`) and their counts.
3. The exit: 0 when no check failed, 1 when one did (as `doctor`), 255 when the login failed (as
   `health`); 64 and 78 as now.
4. The notes of `health`, an example, `docs/cli.md`, `docs/STATUS.md`; the tool `health` of T-488
   takes `preflight`.

## Decision

- A flag of `health`, not of `doctor`: `health` logs in as `ssh` does, with each of its options
  (the relay, `--direct`, `-J`, `-i`, `ssh_config`), and its answer is the far host's; `doctor`
  checks this host first, the relay's probes among them, for tens of seconds, and takes no option
  of `ssh`. `doctor --via HOST`, as the issue writes it, lost: `--via` is T-439's. A new verb
  `podssh check` lost: a fifth verb in the group "Check this host and the path" for what the login
  of `health` already does. The name is the issue's own word.
- The probe of the remote forward asks the far server to listen on its loopback, on a port that it
  chooses, and cancels at once. Rule 2 of `AGENTS.md` is about this host, which binds nothing
  here; the user asks for the probe with `--preflight`, and `health` alone stays a command that
  only reads.
- The target of the jump's probe is the server's own loopback port 22, as no port of the far side
  is known; RFC 4254 (section 5.1) tells `connect failed` (2) from `administratively prohibited`
  (1), so a refused target still shows a server that opens the channel.
- The keepalive goes last: where its reply cannot be decoded (#83), it ends the connection, and
  each other probe has run by then.
- Once the login is done, the exit with `--preflight` is `doctor`'s: 1 when a check failed or the
  facts did not come, else 0; 255 stays for a login that failed. A failure of the facts as 255
  lost: it would hide the checks, which ran. A tenth line `facts` lost: `error` and the line on
  stderr already say it.
- `exec tools` fails when no sh ran the probe, or when a tool that `job` or the copy by exec cannot
  do without is missing (`cat`, `mv`, `rm`, `mkdir`, `sleep`, `wc`); each other missing tool is
  `ok`, named with what it stops. The list is the union of `TOOLS` of
  `crates/podssh-cli/src/cp/byexec.rs`, the `need` lines of `crates/podssh-cli/src/job/far.sh`,
  `dd` (`cp --delta`) and `head` (`ping` through the host). The Approach's list lost: it named
  `sh`, which is the probe itself, and missed `wc`, `rm` and `sleep`, which `job` needs.
- A missing tmux is `FAIL`: `ssh --persist` has no way round it, and `job` refuses without
  `--no-tmux`. `ok` with a note lost, as `--persist` then does not work.
- "In the form of `doctor`" is doctor's `Verdict`, its labels, the widths of its lines and the keys
  of its JSON (`section`, `check`, `status`, `detail`, `counts`), not its `Report`: that one prints
  each line as its check ends and gives doctor's own object, where the preflight's lines come
  after the facts and its JSON is a key of `health`'s object.
- The server's version line and the method of the login are kept by podssh-ssh in the run's record
  for the destination (`outcome::logged_in`), and `auth::authenticate` gives the method: nothing
  kept them after the login.
- The tool `health` of `podssh mcp` takes `preflight`, a boolean, with 180 s by default then. Its
  `readOnlyHint` stays: nothing that a probe asks stays, and the probes reach only the allowed host,
  its own loopback, so the gate of `--allow-host` holds. `ClearAllForwardings=yes`, which the tools
  force, clears the user's forwards, not a probe.
- In `scripts/interop-health.sh`, OpenSSH as it is runs on port 2202: the `PermitListen 2290` of
  2201 refuses a forward of port 0.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib health::
cargo test -p podssh-cli --test health   # the test server in two modes, as below
```

The test's SSH server (`crates/podssh-cli/tests/ssh_harness/health.rs`) in two modes: one that
allows each probe (each line `ok`, exit 0), and one that refuses `tcpip-forward`, answers
`direct-tcpip` with `administratively prohibited` and has no SFTP subsystem (`remote forward` and
`jump` `FAIL`, `sftp` `ok` with the words of the copy by exec, exit 1). In
`scripts/interop-health.sh`: OpenSSH with `AllowTcpForwarding no`, and Dropbear with `-j -k`,
each `FAIL` on both forwards; OpenSSH as it is, each `ok`. Planted (new, t482-forward-unasked):
the probe of the forward reads a refusal as `ok`; the refusing mode's test fails.

## Done

Drafted 2026-11-03 by a drafting agent, with no build and no run of a test: each step of the
Approach, in one commit.

- `crates/podssh-ssh/src/preflight.rs` (new): the probes on a connection that is logged in, each
  within its limit, each answer `Came`, `Silent` or `Lost`: `remote_forward` (`tcpip-forward` for
  `127.0.0.1`, port 0, then its cancel), `jump` (`direct-tcpip` to `127.0.0.1:22`, closed at once),
  `keepalive` (`keepalive@openssh.com` with a reply wanted, by `send_global_request`, which tells a
  reply from a connection that ended where `send_ping` does not) and `sftp` (the subsystem, its
  extensions and sizes, then closed).
- `crates/podssh-ssh/src/auth.rs`, `crates/podssh-ssh/src/run.rs`,
  `crates/podssh-ssh/src/handshake.rs`, `crates/podssh-ssh/src/outcome.rs`: `authenticate` gives
  the method that let the user in, and the destination's version line and method are kept.
  `crates/podssh-ssh/src/missing.rs`: `script()`, T-481's probe apart from its command, which the
  preflight's exec runs at its end. `crates/podssh-ssh/src/lib.rs`: the module.
- `crates/podssh-cli/src/health/preflight/mod.rs` (new): the road, the checks, their lines and their
  JSON, and the run of each probe in its order, `????` once the connection ended;
  `crates/podssh-cli/src/health/preflight/judge.rs`: the verdict of each answer;
  `crates/podssh-cli/src/health/preflight/tools.rs`: the exec of the tools, its answer, `exec tools`
  and `tmux`; `crates/podssh-cli/src/health/preflight/tests.rs`: unit tests of each verdict, of the
  exec's line and answer, and of the lines and the keys.
- `crates/podssh-cli/src/health/mod.rs`: `--preflight`, the login apart, the checks after the
  facts, the exit, a run's limit 70 s longer, `preflight` in the JSON (null without the flag).
  `crates/podssh-cli/src/health/show.rs`: `count` for the preflight;
  `crates/podssh-cli/src/ssh/mod.rs`: `road` for the preflight.
- `crates/podssh-cli/src/flags/health.rs`: the row of `--preflight`. The manual: three notes
  (`crates/podssh-cli/src/man/notes_health.rs`), an example
  (`crates/podssh-cli/src/man/examples.rs`), and the exits 0, 1 and 255
  (`crates/podssh-cli/src/man/data.rs`).
- `crates/podssh-cli/src/mcp/verbs.rs`, `crates/podssh-cli/src/mcp/verbs_tests.rs`: the tool
  `health` takes `preflight`.
- `crates/podssh-cli/tests/health.rs`: three tests, a server that allows each probe, one that
  refuses both forwards and has no SFTP, and a login that fails. The test's server
  (`crates/podssh-cli/tests/ssh_harness/health.rs`, `crates/podssh-cli/tests/ssh_harness/far.rs`,
  `crates/podssh-cli/tests/ssh_harness/mod.rs`): the users `preflight-ok-...` and
  `preflight-no-...`, and `cancel_tcpip_forward`; the command `x11-probe` moved to
  `crates/podssh-cli/tests/ssh_harness/x11.rs`, so that `mod.rs` keeps under 500 lines.
- `scripts/interop-health.sh`: `health.preflight.openssh` (port 2202), `health.preflight.noforward`
  (a new sshd on 2217 with `AllowTcpForwarding no`) and `health.preflight.dropbear` (a new Dropbear
  on 2218 with `-j -k`); `scripts/interop-baseline.txt`: the three ids, and the floor 9.
- Planted: `scripts/plants/t482-forward-unasked.plant` (group `cli-tests`): a refused
  `tcpip-forward` read as `ok`; `git apply --check` of its patch passed.
- `docs/cli.md` (the section "`health --preflight`", and the tool of `mcp`), `docs/STATUS.md` (a
  row).

Measured here, with no build: the tools' script, rebuilt from the sources, under sh and dash names
each tool after the mark, and gives `missing notmux apt-get ubuntu root` for a tool that is not
there; `rustfmt --check` on each changed Rust file, no difference; `podssh-todo interop`, the
ids meet the baseline.

The merge, 2026-11-03: `cargo test -p podssh-cli --lib health::`, 35 passed; `--test health`, 7
passed (the three of the preflight against the test's servers: the one that allows each, the one
that refuses both forwards, and a failed login); `--lib mcp::`, 35 passed; the lib, 734;
`cargo test -p podssh-ssh --lib missing`, 2 passed, and its lib 285; `man_page` 10, `flag_table`
9, `man_flag_parity` 6, `man_json` 4, `mcp` 6; clippy, all targets, `-D warnings`: clean. Planted,
`t482-forward-unasked` (`sh scripts/plant-each.sh --here`): caught. The interop's
`health.preflight.*` installs its servers with the build image's `apk`: the gate's step `release`
at the push.

# T-484: `each --json` and `each --result-file`: each host's status, failure and streams in one object

**Source:** GitHub #94 (Nemo-010, 2026-11-02), with `podssh 1.0.0 (35a0d19d)` across one host and a
pair of a good and a dead one: `podssh each --json` is an unknown flag.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`podssh each` is the verb whose output a script most needs to read, and it has no form for a
program. The far output comes as lines with the host's label, and each host's status comes in a
summary for people, on stderr. `--output-dir` gives each host's bytes and status in files, and no
failure's words, no signal and no time. The other surfaces give one object (`ssh --result-file`,
`health --json`, `job list --json`, `doctor --json`); `each` is the gap.

## Premise

- Read: the rows of `each` have no `--json` and no `--result-file`
  (`crates/podssh-cli/src/flags/each.rs`); its summary is lines for people on stderr, above the
  level quiet only (`crates/podssh-cli/src/each/mod.rs:256-260`,
  `crates/podssh-cli/src/each/fan.rs:75-101`).
- Read: a host ends with its status, the first line of its failure, or not started
  (`crates/podssh-cli/src/each/fan.rs:10-20`); its signal, its end, the class of its failure, its
  bytes and its time are not kept.
- Read: the record of a run of `ssh`, which `--result-file` writes, is the process's
  (`crates/podssh-ssh/src/outcome.rs`, lines 1-6 at `b02d8c4`), and `run_outcome` gives back a
  code, a retry and lines only (`crates/podssh-ssh/src/run.rs:59-63`). T-183's Done says that
  each host's session takes
  the process's records, so that a lost session's words may name another host's error, and that
  `each` writes no `--result-file`.
- Read: `podssh mcp` runs each call as a child for the same reason
  (`crates/podssh-cli/src/mcp/mod.rs:6-13`).

## Approach

1. The record of a session becomes the session's: `run_outcome` gives back its facts (the status,
   the signal, the end, the failure, the bytes, the relay), counted in a value that the session
   carries; `podssh ssh` fills the process's record of T-054 from it at its end, so that
   `--result-file` of `ssh` stays as it is.
2. `each --result-file FILE`: at the end, one object in FILE, mode 0600, and the lines on stdout
   and stderr as now: `schema` 1, `podssh`, `exit` (the run's), `hosts`, each in the order of the
   list (`host`, the label; `destination`, user@host:port; `exit`, its part, null when it did not
   start; `status`, `signal`, `end`; `failure`, the class of T-054, and `error`, its words;
   `duration_ms`, `bytes`, `relay`), and `counts` (gave 0, failed, not started).
3. `each --json`: the same object on stdout once each host ended. Each host's stdout and stderr go
   into its record (`stdout` and `stderr`, 1 MiB each at most, with `truncated`) in place of the
   lines; no line with a label goes to stdout, and podssh's own lines stay on stderr. With
   `--output-dir` the bytes go into the files as now, and the record names them. `--json` with
   `--interactive` is refused (64).
4. The notes of `each`, `docs/cli.md`, `docs/STATUS.md`.

## Decision

- Each host's facts are its session's own: a record of the process lost, as two hosts at once
  write into one record (T-183's Done).
- `--json` carries the streams, as `ssh_exec` of `podssh mcp` gives them, with the same cap
  (`crates/podssh-cli/src/mcp/tools.rs:21-22`). Bytes that are not UTF-8 go as `stdout_base64`
  (`stderr_base64`), so that no byte changes; text made lossy lost. `--output-dir` keeps each byte
  in its files, for output past the cap.
- One object, as the issue asks, and `--result-file` for a script that wants the lines too. A JSON
  line as each host ends (`--jsonl`) lost for now: a script then needs a reader of a stream for
  what one object gives.
- 2026-11-03, the draft: the record of a session is a scope that its caller opens around it
  (`podssh_ssh::outcome::scoped`, and `outcome::Scope` for work that a deadline may drop), a
  task-local of tokio that each future of the session sees, in place of a value that
  `run_outcome` gives back (step 1). Facts of a session come from outside `run_outcome` too: the
  relay host at `transport::reach`, the relay's close after it, and the server's words from the
  handler, which russh runs in a task of its own; a value of `run_outcome` would miss them, and
  each of the some 40 calls that write the record would need it handed down. With no scope the
  record is the process's, so `podssh ssh` and its `--result-file` read as they did, with nothing
  to fill at the end. Lost: the value of `run_outcome` (it misses what comes before and after
  it); a record handed through each call (each writer changes, and a forgotten one writes
  nowhere).
- 2026-11-03, the draft: the phase of a try (`podssh_ssh::retry`) and the handler's last words go
  into the same record, as T-183's Done names all three: a `Client` takes the record of the
  session that made it (`outcome::here`), and its task writes the server's words there. Lost: the
  facts alone, which leave a lost session free to name another host's error.
- 2026-11-03, the draft: the streams take `ssh_exec`'s form, `stdout_encoding` and
  `stderr_encoding` beside `stdout` and `stderr` (the Correction); `truncated` when either stream
  passed the cap.
- 2026-11-03, the draft: `--result-file` with `--interactive` is refused too (64), as `--json` is:
  the broadcast runs shells, whose ends the record of a command does not give. Lost: a flag taken
  and ignored.
- 2026-11-03, the draft: `counts` has `hosts`, `ok`, `failed` and `not_started`, the summary's
  counts; each host's record has `files`, null without `--output-dir`, so that its keys are the
  same either way, and the keys of the streams only with `--json` and no `--output-dir`. A host
  with no session ends `failed`, with the class `connect` unless its session said another
  (`auth`, `host-key`, `relay`), as `ssh --result-file` gives it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib each::
cargo test -p podssh-cli --test each
cargo test -p podssh-cli --test ssh_result   # unchanged
```

Against the test's servers: `exit 3` on one host, `exit 0` on another, and a closed port: the
records give 3 with status 3, 0, and 255 with the failure `connect` and its words; two hosts that
fail at once in two ways (a refused key and a closed port) each name their own error. `--json`
holds each host's stdout byte for byte, and bytes that are not UTF-8 as base64. In
`scripts/interop-each.sh` (OpenSSH and Dropbear at once): the object of `exit 3` and `exit 0`.
Planted (new, t484-shared-record): the hosts' facts read from the process's record; the test of
the two failures at once fails.

## Correction

- The Decision's `stdout_base64` and `stderr_base64` are not `ssh_exec`'s form: `ssh_exec` gives
  `stdout` with `stdout_encoding` (`utf-8` or `base64`), and `stderr` with `stderr_encoding`
  (`crates/podssh-cli/src/mcp/tools.rs:364`). The record takes that form, which a client of
  `podssh mcp` reads already.
- The Prove's `exit 3` on one host and `exit 0` on another: the test's server runs one command
  on each host, and its hosts differ by their users alone, so `cat` gives 0, and 127 for a user
  `bare-...`, whose host has no `cat` (`crates/podssh-cli/tests/ssh_harness/mod.rs:293`), and
  `exit 3` gives 3 on each host. In `scripts/interop-each.sh` the command by the server's port
  gives 0 from OpenSSH and 3 from Dropbear.

## Done

2026-11-03, drafted by an agent and merged, built and run the same day.

- `crates/podssh-ssh/src/outcome.rs`: the record of a session (`Recorder`: the bytes, the facts,
  the phase of a try, the server's last words and the connection's last error), the process's
  (`PROCESS`) and a task-local of a session (`scoped`, `Scope`); `Here`, the record that a call
  writes now, which a `Client` takes along into russh's task (`crates/podssh-ssh/src/handler.rs`).
  `crates/podssh-ssh/src/retry.rs` keeps its phase there. The tests in
  `crates/podssh-ssh/src/outcome_tests.rs`.
- `crates/podssh-cli/src/each/`: `record.rs`, new (each host's record and the run's object);
  `host.rs` runs each host's session in a scope of its own, keeps the class of a road that failed
  and the relay's close, and gives back what the session did (`Ran`); `out.rs` keeps the streams
  for `--json` (`Place::Kept`, 1 MiB each, as `ssh_exec`) and names a host's files (`paths`);
  `mod.rs` writes the record with `--result-file` and `--json`, refuses `--result-file -` (64),
  and gives `each` its stdout (`crates/podssh-cli/src/dispatch.rs`); `broadcast/mod.rs` refuses
  `--json` and `--result-file` (64). `crates/podssh-cli/src/ssh/result.rs` holds the parts of
  `ssh`'s object that `each` gives too, and the one writer, which names its verb.
  `crates/podssh-cli/src/mcp/mod.rs` gives the crate `text`, `Captured` and `SSH_CAP`, the form of
  the streams and their cap, and keeps its modules its own.
- The rows `--json` and `--result-file` of `each` (`crates/podssh-cli/src/flags/each.rs`), a note
  of the manual (`crates/podssh-cli/src/man/notes_each.rs`), `docs/cli.md` ("`podssh each`") and a
  row of `docs/STATUS.md`.
- Tests: `cargo test -p podssh-ssh --lib outcome`, 3 passed (two sessions at once keep their own
  facts, bytes, phase and words; a task apart writes the record that it took; a scope keeps what
  its dropped work did); `cargo test -p podssh-cli --lib each::`, 26 passed (a host's record with
  a status, with no session and its class, not started; the streams as text and as base64, the
  cap; the counts; the files by name); `cargo test -p podssh-cli --test each`, 23 passed (the
  file of `cat` on a host, a `bare-` host and a closed port: 0, 127, 255 with `connect` and its
  words, in order, mode 0600; a refused key and a closed port at once, in each order, `auth` and
  `connect` with their own words; `--json` of `exit 3` with `out` and `err!` byte for byte and
  the bytes 4 and 5, `bytes ff00` as `/wA=` in base64, the files of `--output-dir` by name; the
  refusals, 64); `cargo test -p podssh-cli --test ssh_result`, unchanged, 5 passed; the library
  of `podssh-cli`, 765 passed; `man_page` 11, `man_flag_parity` 6, `flag_table` 9, `man_json` 4;
  clippy `-p podssh-cli -p podssh-ssh --all-targets -D warnings`: clean.
- The merge also repaired T-475's note of `run`, which named `--delete`, a flag that `run` has
  not (`man::notes::tests::each_name_in_a_note_exists`).
- Planted, `scripts/plants/t484-shared-record.patch` (each host's facts read from the process's
  record): `git apply --check` passes; caught: `two_hosts_that_fail_at_once_each_name_their_own_failure` failed.
- In the gate (`scripts/interop-each.sh`, OpenSSH and Dropbear at once): `each.json` (0 from
  OpenSSH and 3 from Dropbear, each in its record) and `each.result_file` (`exit 3` on both and a
  closed port: the statuses, the bytes, `connect` and its words, and the lines), in
  `scripts/interop-baseline.txt`; the gate's step `release` runs them at the push.

# T-485: `job log --follow`: a job's output as it comes, on one connection, then its status

**Source:** GitHub #96 (Nemo-010, 2026-11-02): with `podssh 1.0.0 (35a0d19d)` `job log --follow` is
an unknown flag, and each poll of `job log` is a new connection through the relay, some 1.4 s of
handshake each (the reporter's measurement).
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh job log HOST ID` prints what the job wrote so far, and exits. To watch a long job, a user
runs it again and again: each run is a new connection, a relay session and a login, and the
output comes in steps.

## Premise

- Read: the far script's `log` prints the file `out` once
  (`crates/podssh-cli/src/job/far.sh:330-342`), and the client streams those bytes as they come
  (`crates/podssh-cli/src/job/far.rs`, lines 121-169 at `477b47c`), in one call
  (`crates/podssh-cli/src/job/mod.rs`, lines 262-272 at `477b47c`).
- Read: `job wait` reads the state over one connection each 5 s until the job ends, and exits with
  its status, or 75 once `--timeout` passed (`crates/podssh-cli/src/job/queue.rs:18`,
  `crates/podssh-cli/src/job/mod.rs:151-166`).
- Read: each step of a call has 30 s, each piece of the answer too
  (`crates/podssh-cli/src/job/far.rs:40-42`), so a call that waits longer for a quiet job's next
  byte fails.
- Read: a call sends the far script on stdin and runs as one exec on the connection
  (`crates/podssh-cli/src/job/far.rs:98-113`): a call is a channel, not a connection.

## Approach

1. A far action `follow ID FROM`: `out`, then the bytes of `out` from the offset FROM, and each
   second the new ones, until the job's status is there and nothing more came, or 20 s passed with
   no byte. Each read is `tail -c +N` into a file of the job's directory, counted with `wc -c`, so
   that each byte goes once.
2. `podssh job log --follow HOST ID`: on one connection, `follow` from the offset that the client
   counted, then `state`: `done N` ends the run with N; `running` or `queued` calls `follow` again;
   `lost` ends with 255, as `wait` does. `--from-end` starts at the size that the first call
   finds. `--timeout` ends it with 75. A reader that went (`| head`) ends the follow.
3. `--jsonl` with `--follow`: one object for each line of the output (`event` `line`, its `text`,
   or `base64` for bytes that are not UTF-8), and a last `event` `end` with the state and the
   status.
4. The notes of `job`, `docs/cli.md` (the section of `podssh job`) and `docs/STATUS.md`.

## Decision

- Calls of 20 s at most, each on the same connection: each keeps the 30 s of a piece of the
  answer, so a dead connection is found as now. A call with no limit lost: a quiet job and a dead
  link would look the same for as long as the job runs. The script goes with each call, some
  8 KiB each 20 s on a quiet job.
- `tail -c +N` and `wc -c` are POSIX (Known). `tail -f` lost: it does not end at the job's end, and
  a kill of it can lose its last bytes.
- The offset is the client's count of the bytes that came, so a call that broke goes on where the
  output stopped, with no byte twice.
- `--follow` alone, with no `-f`: on `ssh`, `-f` is `--detach` (T-380), and `job` takes the
  connection's options of `ssh`; a `-f` with another meaning on `job` lost.
- 2026-11-03, as drafted: the far end names the offset of each call (`out N`), and the client
  counts from it, so that `--from-end` learns the size from the first call, and a call that broke
  after its head goes on from N and the bytes that came. A call ends after 20 s in all, not only
  after 20 s with no byte: so a call keeps the Decision's 20 s at most, also on a job that prints
  without a pause. A call that broke gets a new connection, 5 in a row at most with the backoff of
  the relay's opener, as `wait` does.
- 2026-11-03, as drafted: a reader that went (`| head`) ends the call at once and the run with 0,
  where `log` reads the rest and drops it; with `--jsonl`, a line of more than 1 MiB with no
  newline goes as it is, so that memory stays bounded, and at a `--timeout` the end object gives
  the state last read. `-v` says each call (`N bytes from AT`), which the test of the quiet job
  counts. Lost: an end object for a refusal (no job, no host), whose exit and words say it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib job::
cargo test -p podssh-cli --test job_far   # Unix: the far script in sh, through the test's server
```

A job that prints `tick N` each second for 5 s and exits 3: `log --follow` prints each tick once,
in order, each within 2 s of its write, and exits 3, over one connection (the test's server counts
them). A job quiet for 45 s, then printing, is followed across three calls with no byte lost or
twice. `--from-end` prints only what came after; `--timeout 2s` on `sleep 300` exits 75; a lost
job exits 255. In `scripts/interop-job.sh`, the ticks against OpenSSH and Dropbear. Planted (new,
t485-offset-reset): each call from offset 0; the test of the ticks finds a tick twice, and fails.

## Correction

2026-11-03, read in the draft:

- The Decision's "some 8 KiB each 20 s" was the far script at `477b47c` (7,443 bytes); with the
  jobs with no tmux of T-481 and `follow`, it is some 19 KiB, about 1 KB/s on a quiet job. Still
  small beside a login each poll, which the issue measured at 1.4 s; a call that runs the kept
  `jobs.sh` with no script lost, as a host may keep the script of another version.
- The plant cannot fail the test of the ticks: five ticks in 5 s come in one call, which ends at
  the job's end, so no second call asks from the offset 0. The plant `t485-offset-reset` fails the
  test of the quiet job instead, whose `A` then comes again on each later call.

## Done

2026-11-03, drafted by an agent that does not build (it ran the far action under dash in a
scratch home); merged and run by the main session the same day.

- `crates/podssh-cli/src/job/far.sh`: the action `follow ID FROM` (`FROM` a number or `end`) and
  `size`, a count of `wc -c` with no blanks.
- `crates/podssh-cli/src/job/follow.rs` (new): `Sink` (the bytes, or `--jsonl`'s objects, and the
  count of each call), `line_event`, `Place`, `follow` (the connections, as `wait`) and `watch`
  (the calls of `follow` and of `state`). Three unit tests.
- `crates/podssh-cli/src/job/far.rs`: `stream` gives back the words after its head and, for a
  follow, ends the call when the reader went; `log` passes neither. The test of the actions names
  `follow)`. `crates/podssh-cli/src/job/args.rs`: `--follow`, `--from-end`, `--jsonl`,
  `Action::Follow`, `--timeout` of `wait` and of `log --follow` (one parse), and the refusals (64).
  `crates/podssh-cli/src/job/mod.rs`: the arm of `Action::Follow` with its `--timeout` (75, and
  the end object); `crates/podssh-cli/src/job/tests.rs`, one test more.
- `crates/podssh-cli/src/job/far_notmux.sh`: the watcher of a runner with no tmux (T-481) also
  ends with the job's directory, as a runner killed from outside can stay a zombie where nothing
  reaps it, which the test of the lost job makes.
- The rows (`crates/podssh-cli/src/flags/job.rs`), the notes
  (`crates/podssh-cli/src/man/notes_job.rs`), an example
  (`crates/podssh-cli/src/man/examples.rs`), `docs/cli.md`, a row of `docs/STATUS.md`.
- Tests: `crates/podssh-cli/tests/job_far.rs`, four new
  (`log_follow_gives_each_tick_once_as_it_comes_then_the_status`,
  `log_follow_goes_on_across_calls_with_no_byte_lost_or_twice`,
  `log_follow_from_the_end_and_its_timeout`,
  `log_follow_ends_a_lost_job_with_255_and_jsonl_gives_each_line`), on jobs with no tmux, so that
  they run on a host with no tmux; `job_harness`'s `command` and `job_lines` (each line with the
  time it came); `crates/podssh-cli/tests/job.rs`, the refusals, a host out of reach, the words of
  the manual.
- `scripts/interop-job.sh`: `job.{openssh,dropbear}.follow`, five ticks in tmux, then 3;
  `scripts/interop-baseline.txt`, the two ids, and its floor is 20.
- Planted: `scripts/plants/t485-offset-reset.plant` (group `cli-tests`): each call from the
  offset 0; `git apply --check` takes it, and the four plants of `far.sh`.
- The run under dash (no build): the ticks of a job of 3 s in 3 s, then `state done 3`; from the
  offset 7, the last two ticks; from the end, `out 21` and nothing; `unknown follow x`;
  `no-job 00000000`; a job whose runner was killed ended at once, `state lost -`.

Measured, 2026-11-03: `cargo test -p podssh-cli --lib job::`, 23 passed; `--test job_far`, 10
passed (with T-481's, 47 s); `--test job`, 3 passed, its words of `--follow`, `--from-end` and
`--jsonl` among them; `job_queue` 3, `man_page` 10, `flag_table` 9; the whole lib, 703. `cargo fmt`
and `cargo clippy --all-targets -D warnings`: clean. Planted (`sh scripts/plant-each.sh --here
t485-offset-reset`): caught. `scripts/interop-job.sh` (`job.openssh.follow`, `job.dropbear.follow`):
the gate's interop at the push.

# T-504: `each` splits a host of the command line at a blank, and runs the command on hosts that nobody named

**Source:** the report of the operator's testing agents on `v1.0.0` (`35a0d19`), 2026-11-02 (T-500's
Source): its issue 04 (`04-each-whitespace.md`), the second part, and its ledger's L-18 and L-19.
`podssh each -l agent 'a b' 'echo X'` dialed `a` and `b` as two hosts (255), where `podssh ssh`
refuses `a b` (64); a tab splits too. The manual says: "Each host is checked before anything
connects: a bad one exits 64, and nothing has run anywhere." Read at `01e371e`.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A list of hosts from a variable that kept a blank, or a `"$HOSTS"` meant as one host, becomes more
hosts, and the command runs on each of them. The manual says a comma list, and promises that a bad
host runs nothing anywhere.

## Premise

- Read: an item of a word is split at the blanks outside braces too, "as a group's line may have
  them" (`crates/podssh-cli/src/hosts.rs:167-171`, `crates/podssh-cli/src/hosts.rs:196-199`,
  `crates/podssh-cli/src/hosts.rs:209-229`), for the word of the command line and for a group of
  the settings file alike; `add` knows which of the two it reads
  (`crates/podssh-cli/src/hosts.rs:121-126`).
- Read: the manual says "a comma list" (`crates/podssh-cli/src/man/notes_each.rs:9-17`), and gives
  a group's hosts as "a list of the same kind" (`crates/podssh-cli/src/man/notes_each.rs:14-21`):
  no part of it states the blanks.
- Read: `podssh ssh` takes a word that is no pattern as one host
  (`crates/podssh-cli/src/hosts.rs:29-33`), so `a b` goes to the name check of the road (T-503).
- Read: the hosts are expanded, then each is resolved, before anything connects
  (`crates/podssh-cli/src/each/mod.rs:194-207`); the resolve of the direct road takes `a`, and the
  relay road takes it too, so the blank is the only fault, and it is lost.

## Approach

1. A blank outside braces in the word of the command line is refused (64) before anything
   connects: "\"a b\": a blank parts no hosts on the command line; give a,b". A group's line keeps
   its blanks.
2. The manual of `each`, and of the groups in FILES, says it: commas on the command line, commas or
   blanks in a group's line.
3. Tests in `crates/podssh-cli/src/hosts_tests.rs`: `a b` and `a`, a tab, `b` from the command
   line: refused; a group whose line is `web1 web2`: two hosts. In `crates/podssh-cli/tests/each.rs`,
   `each 'a b' true` exits 64, and nothing is dialed (`PODSSH_OFFLINE` set).

## Decision

Refuse, not part: the manual's word is the rule, and a blank in one word is a mistake of quoting far
more often than a list. Lost: blanks as a separator, said in the manual (the report's other way),
which keeps the report's case. A group's line keeps its blanks: each settings file that has them
goes on.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib hosts
cargo test -p podssh-cli --test each
```

Planted: the command line's word split at blanks again: the test of `a b` fails.

## Done

Drafted 2026-11-02 by an agent in a worktree, which built nothing; merged and measured by the main
session on 2026-11-03.

- `crates/podssh-cli/src/hosts.rs`: `items` takes whether blanks part hosts; `add` lets them in a
  group's line alone (a holder in `within`), so the word of the command line, of `each`, `each
  --interactive` and `job submit`, refuses a blank or a tab that would part two hosts (64), before
  anything connects: `"a b": a blank parts no hosts on the command line; give a,b`, the comma list
  of the same hosts. A blank beside a comma parts nothing and is dropped, as before
  (`u@web{1,2}:2222, db`); a blank inside braces stays refused; `podssh ssh 'a b'` is no pattern and
  goes to its road's check of the name (T-503); `ssh 'a b,c'` is refused as `each` refuses it.
- The manual: the notes of `each` (`crates/podssh-cli/src/man/notes_each.rs`: commas on the command
  line, commas or blanks in a group's line) and FILES (`crates/podssh-cli/src/man/data.rs`, the
  table `[groups]`); `docs/cli.md` ("podssh each" and the table `[groups]`), each paragraph in its
  own lines, so no citation of `docs/cli.md` moves.
- Tests: `crates/podssh-cli/src/hosts_tests.rs`
  (`a_blank_parts_the_hosts_of_a_group_and_none_of_the_command_line`: `a b`, a tab, blanks and a
  tab, `x,a b`, `a b{1,2}` and `@web db` refused with the comma list; `a , b` two hosts; a group
  `web1 web2\tweb3` three; the fixture's `all` six; `one("a b")` the word); in
  `crates/podssh-cli/tests/each.rs`, `each 'a b' -- true`, a tab and `x,a b` exit 64 offline, with
  no host's line and no summary. `cargo test -p podssh-cli --lib hosts`: 11 passed; `cargo test -p
  podssh-cli --test each`: 19 passed.
- Planted: `scripts/plants/t504-blank-parts.plant` (the command line's word split at blanks again):
  `sh scripts/plant-each.sh --here t504-blank-parts`: caught, the test of the hosts failed.
- The citations of `crates/podssh-cli/src/hosts.rs` and `crates/podssh-cli/src/man/notes_each.rs`
  in this entry's Premise were moved by hand; `cargo todo remap` from the tree before the draft
  confirmed them. rustfmt and clippy of `podssh-cli` with `-D warnings`, all targets: clean.

# T-506: `session list` and `detached list` print nothing when there is nothing to list, and `session list` drops a session that does not answer

**Source:** the report of 2026-11-02 (T-500's Source): its issue 06 (`06-empty-list-output.md`) and
its ledger's L-23. Both exit 0 with no byte when nothing runs; with one session, `session list`
prints a line `NAME`, its state and its host, with a tab between them. An empty list and one that
could not be made look alike to a script that reads stdout. Read at `01e371e`.
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A script that reads stdout cannot tell "none" from a list that could not be made. `session list`
also drops, with no word, a session whose server does not answer, and a directory that it cannot
read.

## Premise

- Read, at `582b1bf` (before this entry's change, as at `01e371e`): `session list` returns 0 at
  once with no session (`crates/podssh-cli/src/session/client.rs:136-138`), and skips a session
  whose server does not answer within its wait (`crates/podssh-cli/src/session/client.rs:142`);
  the sockets are found in the directories that it can read, and one that it cannot is skipped
  (`crates/podssh-cli/src/session/place.rs:114-128`, `:117`).
- Read, at `582b1bf`: `detached list` writes a line for each run of its directory, and none for
  none (`crates/podssh-cli/src/detach/control.rs:164-171`); a directory that cannot be read gives
  none (`crates/podssh-cli/src/detach/control.rs:149-160`).
- Read, against the report: `job list` prints no header either
  (`crates/podssh-cli/src/job/list.rs:58-67`), and has `--json` (T-197); `containers` says on
  stderr that a host has none (`crates/podssh-cli/src/containers/mod.rs:314`).

## Approach

1. With nothing to list, one line on stderr, none with `-q`: "podssh session: no session runs (the
   directories read: ...)" and "podssh detached: no run is known in DIR"; stdout stays empty, and
   the exit 0.
2. A session that does not answer within its wait is a line of the list with the state
   `no-answer`; a directory that cannot be read is a line on stderr with its error.
3. `--json` for both lists: one object with the list (`[]` for none) and the directories read.
4. The notes of `session` and `detached`, and `docs/cli.md`.
5. Tests: in `crates/podssh-cli/tests/session.rs`, an empty list gives its line on stderr and
   nothing on stdout, and a socket of the test that takes a connection and never answers is listed
   `no-answer`; in `crates/podssh-cli/tests/detach.rs`, the empty list of `detached`; `--json` of
   each gives `[]`.

## Decision

A line on stderr, not a header on stdout (the report's first way): each parser of the lines keeps
working, and stdout stays the list alone. Lost: a header, which each parser would skip (`job list`
has none either). The state `no-answer` is a new word of the list, not a line on stderr alone: the
session is there, and a script that counts the lines counts it.

(The draft, 2026-11-02.) A socket whose connect fails because nobody serves it (`ECONNREFUSED`, or
its file gone) stays out of the list, as the manual says (the next `start` of its name takes its
place); each other failure after it, or of the connect (a refusal of this user, a podssh that
closes with no answer, an answer that does not parse), is `no-answer`, with why on stderr: the
session is there and cannot be read. Lost: a state of its own for each failure, which a script
would have to learn one by one. With `--json` the line of an empty list is left out: the object's
`[]` is the answer, and stdout stays one object; the lines of a session that did not answer and of
a directory that cannot be read stay, unless `-q`. The exit stays 0 in each case, as `job list`'s:
the list is what was found, and `unreadable` names what was not read. `detached` gains `--json`
and `-q`, for `list` alone (64 with `status` or `stop`).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test session -- list
cargo test -p podssh-cli --test detach -- list
```

Planted: the line of an empty list removed: the test of the empty list fails.

## Done

Drafted 2026-11-02 by an agent in a worktree, which built nothing; merged and measured by the main
session on 2026-11-03.

- `podssh session list` (`crates/podssh-cli/src/session/list.rs`, out of
  `crates/podssh-cli/src/session/client.rs`, whose `ask` is now a connect and `exchange`): with no
  session, stdout stays empty and one line on stderr, "podssh session: no session runs (the
  directories read: ...)", or "no directory of sessions is there yet (the first: DIR)", or that
  `PODSSH_CACHE_DIR` is none; a session that takes the connection and gives no answer within 2 s
  is `NAME\tno-answer\t`, with "podssh session: NAME: no answer within 2 s" on stderr; a socket
  that refuses the connect stays out; a directory that is there and cannot be read is a line on
  stderr (`crates/podssh-cli/src/session/place.rs`, `Found`); `-q` leaves out each line of
  stderr; `--json` (`crates/podssh-cli/src/flags/session.rs`, for `list` alone): `sessions`,
  `read`, `unreadable`.
- `podssh detached list` (`crates/podssh-cli/src/detach/control.rs`): with no run, "podssh
  detached: no run is known in DIR" on stderr, none with `-q`; a directory that cannot be read is
  a line; `--json`: `runs` (`pid` a number or null) and `dir` (null with no cache); `--json` and
  `-q` (`crates/podssh-cli/src/flags/detach.rs`, read in `crates/podssh-cli/src/tree.rs`) are for
  `list` alone, else 64; the usage line is `SUBCOMMAND [OPTIONS] [NAME]`
  (`crates/podssh-cli/src/help.rs`).
- The manual: the notes of `session` (a paragraph of `list`,
  `crates/podssh-cli/src/man/notes_session.rs`) and of `detached`
  (`crates/podssh-cli/src/man/notes_detached.rs`); `docs/cli.md` ("podssh session" and the
  paragraph of `podssh detached`).
- Tests: in `crates/podssh-cli/tests/session.rs`, `an_empty_list_says_so_on_stderr_alone` (one
  line on stderr and nothing on stdout, nothing with `-q`, `[]` with `--json`, 64 for `capture
  --json`) and `list_names_a_session_that_does_not_answer` (Unix: a socket bound and never
  accepted is `mute\tno-answer\t`, with why on stderr; a socket whose listener closed stays out;
  the JSON); in `crates/podssh-cli/tests/detach.rs`, `an_empty_list_of_runs_says_so_on_stderr_alone`
  (the line, `-q`, `--json`'s `[]` and `dir`, 64 for `status --json`); the unit tests of
  `session::list` (the line of an empty list in each case, the JSON, a look that names a
  directory read, one that cannot be read and one not there). `cargo test -p podssh-cli
  --test session -- list`: 3 passed (the file 7); `cargo test -p podssh-cli --test detach --
  list`: 1 (the file 9); `cargo test -p podssh-cli --lib session::list`: 3; `cargo test -p
  podssh-cli --test flag_table`: 9; `--lib session::`, 17; `--lib man`, 66; `--lib help`, 9.
- Planted: `scripts/plants/t506-empty-silent.plant` (the line of an empty list never written):
  `sh scripts/plant-each.sh --here t506-empty-silent`: caught, the test of the empty list failed.
- The Premise reads at `582b1bf`, so its citations stay; `crates/podssh-cli/src/tree.rs:487-491`
  (`TODO/cli.md`) and the citations of `docs/cli.md` were moved by hand; `cargo todo remap` from the
  tree before the draft confirmed them. rustfmt of `podssh-cli` (`exchange` of `session/client.rs`)
  and clippy of `podssh-cli` with `-D warnings`, all targets: clean.
- Not changed: `job list` prints nothing for no job, as the Premise reads; `containers` says so on
  stderr already.

# T-603: On the macOS runner, `job log --follow` once ended with exit 0 after a job's first line, the second never given

**Source:** the gate at `38f424c` (run 41620927795, its job `macos`): `podssh-cli`'s
`job_far::log_follow_goes_on_across_calls_with_no_byte_lost_or_twice` gave `["A"]` where it waits
for `["A", "B"]`, exit 0, and two calls in `-v` ("2 bytes from 0", "0 bytes from 2"), not three.
It passed on macOS at `a4344a7`, on Linux at each gate, and here 4 runs of 4.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A test that fails at random, on macOS alone. The job is `echo A; sleep 45; echo B`. The run
exited 0 with A alone, and its third call said nothing at `-v`. Of the ways that a follow ends
with 0, two fit: the job's status of 0 before its end, which no part of the far script writes
early; or a write of the job's bytes to this end's stdout that failed, which the follow took for
a reader that went away (`| head`), with no word. The second also hid any failure of a write
that was no broken pipe.

## Premise

- Read, at `38f424c`: `crates/podssh-cli/src/job/follow.rs`, `Sink::write` sets `gone` on any
  error of the write, and `watch` returns 0 for `gone` before it says the call's bytes.
- Read: `crates/podssh-cli/src/job/far.sh` and `far_notmux.sh` write a status at the runner's
  end alone (and 255 for a job that did not start).

## Approach

1. A reader that went away is a broken pipe: the follow ends with 0 and says so at `-v`; any
   other failed write is a failure of the follow, which says why (exit 1).
2. The test names what the far end held at its end (the job's `out`, `state` and `status`), so
   that the next failure on macOS says which side stopped.
3. The cause, from that line, on the macOS runner.

## Prove

```sh
cargo test -p podssh-cli --lib job::follow
cargo test -p podssh-cli --test job_far log_follow
```

Each passes; planted, each failed write taken for a reader that went: the new unit test fails.

## Correction

The cause, from the lines of step 2 at the gate of `fe224ea` (run 41640349123, its job `macos`):
the far job held `out "A\nB\n"`, `state done` and `status 0`, and no write had failed. The second
call's 20 s ended just before the job wrote B and its status, which came at once after its last
read; the client then asked the state, heard `done`, and ended with 0, B never read. A runner
slow enough to stretch the call's 20 loops past the job's 45 s meets it; this host never did.

## Done

2026-11-03:

- `crates/podssh-cli/src/job/follow.rs`: a state of `done` ends the follow only after one more call
  of `follow`, which begins after the status and reads to the end at once (the far script reads on
  while the status is there).
- `crates/podssh-cli/tests/job_far.rs`: `log_follow_reads_once_more_after_the_job_ended`, a job
  that ended before the follow: A and B once, in two calls; `--test job_far log_follow`: 5 passed,
  `--lib job::` 24. Planted, no call after the status: the new test failed (one call).

Before it, the same day (steps 1 and 2):

- `crates/podssh-cli/src/job/follow.rs`: the sink keeps the kind and the words of its failed
  write; `gone` gives 0 and a line at `-v` for a broken pipe, else 1 and the error.
- `crates/podssh-cli/tests/job_far.rs`: the follow's test says the far job's `out`, `state` and
  `status` when it fails.
- `cargo test -p podssh-cli --lib job::follow`: 4 passed; `--test job_far log_follow`: 4 passed.
  Planted, the failed write taken for a reader that went (`&& false`): the new unit test failed.

# T-708: `each`, `run` and `job` reach a node, a net name, an `iroh:` or a `derp:` destination

**Source:** PodUtils/podcrates#35, cfb's ask A-S-01 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

cfb runs one command on each node of its fleet. `podssh each`, `podssh run` and `podssh job` refuse
every destination that is not a relay or a `--direct` host, so each node needs a loop of `podssh ssh`
with no result file, no `--json`, no `--parallel` and no job record.

## Premise

- Read: each of the three resolves its host as `podssh ssh` does, so a net name already becomes
  `Transport::Node` (`crates/podssh-cli/src/net/lookup.rs:2`, `crates/podssh-cli/src/ssh/transport_kind.rs:40`),
  and then refuses it (`crates/podssh-cli/src/each/host.rs:67`, `crates/podssh-cli/src/job/mod.rs:64`,
  `crates/podssh-cli/src/run_cmd/mod.rs:296`).
- Read: `transport::reach` cannot reach a node, an `iroh:` or a `derp:` destination
  (`crates/podssh-cli/src/ssh/transport.rs:290-300`). `ssh/node.rs:160` runs the whole session of a node
  and gives no stream, so the sink of `each` (`each/host.rs:140`) has nothing to take.
- Read: `--persist` refuses the same three (`crates/podssh-cli/src/ssh/persist.rs:68`); it stays as it is.
- Not measured: a node whose TARGET is not an sshd. `job` needs the host's own `sh`; a node whose TARGET is a
  `podssh serve` or an sshd has it.

## Approach

1. Give the node runner a function that returns the stream and its layer (`Reached`) for `Node`, `Iroh`
   and `Derp`, from the code of `ssh/node_roads.rs`, `ssh/iroh.rs` and `ssh/derp.rs`. `transport::reach`
   calls it in place of the three refusals. `podssh ssh` keeps its runners.
2. Remove the three refusals. Keep the others of `each` (no forward, no X11, no control socket).
3. `each` opens one connection for each node (rule 2 of AGENTS.md section 5; the race of the roads of a node
   is the allowed one). One resolve of the net for all nodes, and the door of each node as `ssh node://`
   checks it. A node that is not online is `Failed` with the class of `ssh node://` (69).
4. `job` on a node: the job record names the node label; `job log --follow` and `job list` work as on a
   host. A node with no `sh` fails with the words of `job`, not of the road.
5. The manual, `docs/cli.md`, the words of the three refusals in the tests.

## Decision

2026-11-14: nodes first, in this entry: `node://` and a name of the net (which resolves to a node), as cfb's
fleet is reached; `iroh:` and `derp:` go to T-782, as their roads run a whole session of `podssh ssh` and give no
stream, a change of its own on two roads, and a name of the net already reaches the same node over its roads.
Lost: all three here (a larger change, held behind the two roads' runners); `transport::reach` itself taking a
node (persist, upgrade, containers, pipe and health refuse a node before it, and would change unasked).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test each --test run --test job
cargo test -p podssh-cli --lib each:: run_cmd:: job::
```

New tests, against a stand-in node with a real OpenSSH `sshd` as TARGET: `each --json node://a node://b
-- true` gives two results; a net name in `run` and `job start`; a stopped node fails one host and not the
others. The test of the old refusal turns into the test of a node that works. Planted: a `reach` that
returns `Direct` for a node fails the first test.

## Correction

2026-11-14: the Premise's second point was older than the code: `ssh::node_roads::reach` (T-296, T-551) already
gives a `Reached` for a node, over the race of its roads in a task of its own, and the copies and `ping`
took it each with its own `match`. So step 1 is that function shared: `node_roads::reach_any`, which `each`,
`job`, `run` (through the copy's `link::connect` and `job::far::connect`), `cp` and `ping` call.

## Done

Done, 2026-11-14: `crates/podssh-cli/src/ssh/node_roads.rs`, `reach_any`: a node at the end of a carrier, a node
over its roads, else `transport::reach`; `each/host.rs`, `job/far.rs`, `cp/link.rs` and `ping/feel.rs` call it.
The refusals of `each`, `job` and `run` keep `iroh:` and `derp:` alone (64). The manual (`notes_each.rs`,
`notes_job.rs`, `notes_run.rs`) and `docs/cli.md` say so.

- `cargo test -p podssh-cli --test each_node` (new): two nodes of two pairs through the stand-in relay in front of
  the test's server whose commands run in sh, and a third pair with no node: `each --json` gives each running
  node `from-42` and 0, the third fails alone; `run` sends its project and gives 6; `job start --no-tmux`, its
  `log` and `list` on a node. Passed (2.1 s).
- The plant `scripts/plants/t708-node-as-a-host.patch` (a node sent to the road of a host): caught.
- `cargo test -p podssh-cli --test each --test run --test job --test node_copy --test job_far --test run_far`:
  23, 3, 11, 3, 3 and 4 passed; `--lib`: 1,175 passed; `man_page`, `man_json`, `flag_table`, `man_flag_parity`
  and `--lib man::`: passed.
- No real OpenSSH `sshd` was the node's TARGET here: the test's server runs its commands in sh as
  `job_harness` makes it; the run in the build image waits for T-251.

# T-782: `each`, `run` and `job` reach an `iroh:` or a `derp:` destination

**Source:** T-708's Decision (PodUtils/podcrates#35, cfb's ask A-S-01)
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`podssh each`, `run` and `job` reach a node and a name of the net since T-708, but refuse an `iroh:` ticket and
a `derp:` ticket (64): the two roads run a whole session of `podssh ssh` and give no stream to a command whose
SSH runs on one.

## Premise

- `crates/podssh-cli/src/ssh/iroh.rs:183` says "pub(super) async fn connect(": the iroh road's runner, which
  gives an exit code, not a stream.
- `crates/podssh-cli/src/ssh/derp.rs:262` says "pub(super) async fn connect(": the DERP road's, the same.

## Approach

1. Give each road a `reach` that returns the layered stream and its task (`Reached`), as `node_roads::reach`
   does for a node: the road's session in a task of its own, its stream handed over a channel.
2. `node_roads::reach_any` calls them for `Transport::Iroh` and `Transport::Derp`; drop the two refusals of
   `each`, `job` and `run`.
3. The manual and `docs/cli.md`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test derp_road
cargo test -p podssh-cli --features iroh-test --test iroh_cli
```

New: `each --json derp:TICKET -- true` against the DERP road's stand-in, and `iroh:TICKET` in a build with the
road; a plant that keeps the refusal fails each.

## Done

Done, 2026-11-14: `ssh::derp::reach` and `ssh::iroh::reach` (`iroh/dial.rs`; a build with no iroh says so, 70)
give the stream of each road with its session carried in a task, as `connect` carries it, with the iroh road's
settings (no spare link); `node_roads::reach_any` takes them for `Transport::Derp` and `Transport::Iroh`, and the
refusals of `each`, `job` and `run` are gone. The manual and `docs/cli.md` say so, with the variables of the
relays, as these commands take no flag of them.

- `cargo test -p podssh-cli --test derp_road derp_each` (new, `tests/derp_each/`): `each --json` on the node of a
  `derp:` ticket through the two stand-in DERP servers gives `greet`'s output and 0. Passed.
- `cargo test -p podssh-cli --features iroh-test --test iroh_road iroh_each` (new, `tests/iroh_each/`): through
  iroh's relay on the loopback, refused with the client's key named, then let in: `greet` and 0. Passed (12.8 s).
- The plant `scripts/plants/t782-derp-ticket-refused.patch` (a `derp:` ticket sent to the road of a host):
  caught.
- `derp_road` (11), `each` (23), `each_node`, `job`, `run`, `--lib man::` (60), `man_page`, `man_json`,
  `flag_table`, `man_flag_parity`: passed; `cargo check -p podssh-cli --features iroh-test --tests`: clean.

# T-832: `podssh ssh --list-hosts`: one record for each Host alias, and the picker over it

**Source:** the donor study of 2026-11-18, report 02 (trzsz/trzsz-ssh at e8e573b); the tracker issue is PodUtils/podssh#317.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

T-188's picker shows the literal `Host` names and nothing of what each one means. A person who
half-remembers a name cannot see its host, user or jump. A script cannot list the aliases at all.
tssh resolves each alias once and gives two views of the result: a JSON list and a chooser.

## Premise

- Read: the picker takes its names from `config::host_names` (`crates/podssh-cli/src/ssh/picker.rs:63`,
  `crates/podssh-cli/src/ssh/config.rs:129`): names only, no resolved field, and only when `podssh ssh`
  has no destination on a terminal (`crates/podssh-cli/src/ssh/picker.rs:46`).
- Read in the donor report: tssh builds one record for each alias with its host, port, user, identity,
  proxy and labels; wildcard patterns stay out of the list; `--list-hosts` prints the same list as JSON
  (trzsz/trzsz-ssh:tssh/config.go:692, tssh/config.go:735, tssh/tools_list_hosts.go:34).
- Read in the donor report: its multi-select opens one pane or window for each host, with the alias
  token replaced in the argv (trzsz/trzsz-ssh:tssh/tmgr_tmux.go:64); that needs tmux, iTerm2 or Windows Terminal.

## Approach

1. A projection beside T-043's reader: for each literal `Host` alias, the fields that a connection to
   it would resolve (host name, port, user, identity files, proxy jump), through the same code that
   `podssh ssh` uses, so that the two cannot differ. Follow each `Include` as T-188 does.
2. `podssh ssh --list-hosts`: a JSON array on stdout, one record for each alias, no secret and no
   passphrase, exit 0; a file that cannot be read exits 78. Write the field names in the manual.
3. The picker shows the host and user beside each name, and the text of a question narrows on all of
   them. A number still picks (T-188's Decision).
4. Many hosts from the picker: hand the chosen names to `podssh each`, not a loop of dials inside
   the process (the donor re-executes itself for the same reason).
5. Decide in this entry's notes whether a destination that is no alias and does not resolve opens the
   picker with the text as the query (the donor waits 200 ms for DNS and vetoes any text with
   `. : [ ] @`); the lookup already happens for the connection.
6. The expect rules of T-191 (done) are literal text. The donor study (report 02) read tssh's expect engine (trzsz/trzsz-ssh:tssh/expect.go:517), which runs rules in strict order, each with its own buffer, with regex captures that later rules can send (tssh/expect.go:43, 386). Its faults to avoid if podssh moves past literal text: one deadline for the whole list (tssh/expect.go:596), numeric captures that shift when a rule is inserted (tssh/expect.go:386), and a wildcard matched on an escaped buffer but a regex on the raw one (tssh/expect.go:440). Take named captures only, a deadline for each rule (T-191 has it), one buffer form for every kind of match, and a capture that a later `--send` may name but never print or log. That is a new entry when someone asks for it.

## Decision

- **One resolve for the list and the run.** Each record is
  `resolve::resolve_or_refuse` on the alias as the destination, with the
  rest of the command line (`ssh/list_hosts.rs`, `record`), and the fields
  are read from its `Resolved`: `host` is `shown.hostname` (`-G`'s
  `hostname`), `port` and `user` are the options', `identity_files` the
  login's list (OpenSSH's defaults when none is given), `proxy_jump` as
  given. Lost: a second reader of the `Host` blocks beside T-043's, which is
  the drift that this entry exists to prevent; and parsing `-G`'s lines,
  which would tie a JSON format to a text one.
- **A record that resolves nothing keeps its place.** A usage fault of one
  alias's block (64 for a run) is `error` in its record, `null` in the other
  keys, and the list exits 0: one bad alias must not hide the others from a
  script. A fault of a file or a variable (78) is the run's: a list with a
  file that cannot be read is no list, so it exits 78 with nothing on
  stdout. Lost: dropping such an alias silently (a script could not tell
  why it is missing), and failing the whole list on any fault.
- **Every object has the same keys**, `null` where a value is not known, so
  that a script reads one shape. `--list-hosts` with a destination or a
  command is 64: it would use neither.
- **A name of many hosts is not listed.** A name with a comma, a brace or a
  leading `@` is a word of many hosts (T-184) for `podssh ssh` as typed, so
  it can never be one destination; the picker's `names` leaves it out, for
  the picker and the list alike. This also keeps `picker::to_each`
  unambiguous: a comma in the picked destination only comes from several
  picks.
- **Several hosts from the picker go to `podssh each` in this process.**
  `picker::to_each` builds `each`'s arguments (the names as its comma list,
  the command and flags as they are) and `run_each` runs them; its
  `--result-file` stays `ssh`'s, which writes it at the run's end. Lost:
  re-executing the binary as the donor does: `each` is already in this
  binary, and a second process adds a lookup of its own path and an argv to
  quote, for the same fan-out. Several numbers with no command (a shell)
  are said, and the question comes again: a shell needs the terminal alone.
- **Item 5: a destination that is no alias and does not resolve does not
  open the picker.** A destination given is an explicit ask, of a script as
  often as of a person, and a question in its place would change what `podssh
  ssh HOST` does on a terminal. podssh's hosts often have no DNS of their own:
  the relay dials the name, so "does not resolve" is not known before the
  connection, and a lookup here only for this would be a second outbound
  path (rule 2). Lost: tssh's 200 ms DNS wait with its veto of `. : [ ] @`.
- **Item 6** stays as its text says: a new entry when someone asks for regex
  expect rules; nothing is built here.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_list_hosts   # JSON shape, patterns left out, Include, exit 78
cargo test -p podssh-cli --test ssh_args -- picker
```

## Done

Draft, 2026-11-23: items 1 to 5 written; item 6 stays as its text says.

- `crates/podssh-cli/src/ssh/list_hosts.rs` (new): `record`, `records`,
  `json`, `detail` and `run`; `--list-hosts` in `ssh/mod.rs` before the
  picker. The flag row is in `flags.rs` (help and manual from the one
  table), the field in `ssh/args.rs`.
- `ssh/picker.rs`: the user, host, port and jump beside each name, the
  narrowing on them, several numbers with a command handed to `podssh each`
  (`choose_among`, `to_each`), and names of many hosts left out. `choose`
  keeps its signature.
- The manual: the picker's note (`man/notes_ssh.rs`) and a note of
  `--list-hosts` with each key (`man/notes_ssh_more.rs`); `docs/cli.md`,
  "The host picker" and "`--list-hosts`". `llms-full.txt` needs its
  regeneration from the new manual.
- Tests: `ssh::list_hosts::tests` (unit, table-driven: a config with an
  `Include`, wildcard and negated patterns, `%h`, a jump, a block that
  resolves nothing, each row checked against `resolve` of the typed alias;
  the JSON's one shape; 78 for a `-F` directory and a missing `-F` file,
  64 for a destination, `[]` for `-F none`): 3 passed (2026-11-23, merged).
  `tests/ssh_list_hosts.rs` (the binary: the array, patterns left out,
  `Include` followed, the record with `error`, no secret; 78 with nothing
  on stdout for a directory, a missing file and, on Unix, an included file
  of mode 0666; 64 for a destination): 9 passed. `tests/ssh_picker/`
  (the detail column and the narrowing on it; several numbers, with and
  without a command; `to_each`; names of many hosts left out): in
  `--test ssh_args`, 39 passed.
- `cargo test -p podssh-cli --test flag_table --test man_flag_parity --test
  man_page --test man_json --lib man::`: 6, 4, 11, 3 and 69 passed, after two
  sentences of the notes were cut to 25 words or fewer (`pod_model`'s rule)
  and `llms-full.txt` was written again. clippy of podssh-cli, all targets,
  `-D warnings`: clean.

# T-976: `podssh each -p PORT` takes the place of a port that the host names

**Source:** the sixth black-box pass (2026-11-25), against OpenSSH's sshd and `podssh serve`.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh each -p 1 'podtest@127.0.0.1:2201' -- true` dialed port 1, and `-p 2201 'podtest@127.0.0.1:1'` dialed 2201
while the summary still named port 1. The manual and the help say that `-p` is "for each host that names none".

## Premise

- Read, at `07d7d9b`: `each` gives each host to the resolver of `podssh ssh` as its destination, with the command
  line's `-p` kept (line 51 of `crates/podssh-cli/src/each/host.rs`), and the resolver takes `-p` before the
  destination's own port (`crates/podssh-cli/src/ssh/resolve.rs:171`).
- Read: the help row says "port to connect to, for each host that names none" (`crates/podssh-cli/src/flags/each.rs`),
  and so does the manual's note of `each` (`crates/podssh-cli/src/man/notes_each.rs`).

## Approach

1. `each::host::names_port(label)`: whether a host names its own port (`host:PORT`, `[v6]:PORT`, a URI's `:PORT`,
   with or without a user; a bare IPv6 address names none). When it does, the host's plan drops `-p`.
2. A table-driven unit test of `names_port`, and a test of the binary against the test's server: `-p` of a closed
   port with a host that names the server's port gives 0, and a host that names none takes `-p`.

## Decision

The host's own port wins, as the help and the manual say; `ssh`'s own rule (a `-p` over a destination's port) is not
changed, as `ssh` takes one destination and the user typed both. Lost: a way to send every host of a list to one
port; a list whose hosts name none, with `-p`, does that.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib each::host
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test each a_host_s_own_port_wins_over_p
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `names_port` and its use in `planned`
(`crates/podssh-cli/src/each/host.rs`), the unit table `a_host_names_its_port_or_takes_p`, the binary test
`a_host_s_own_port_wins_over_p` (`crates/podssh-cli/tests/each.rs`), and `docs/cli.md` ("`podssh each`", the
options).

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. Live, against this host's sshd: `each -p 1 'podtest@127.0.0.1:2201' -- echo` reached port 2201 and the summary names it. The planted run waits for T-251.


# T-977: `each` and `run` do their work, then cannot write `--result-file`, and exit 0

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh each --result-file /no/such/dir/r.json HOST -- true` and the same of `run` ran the command, then said that
the file could not be written, and exited 0. A script that reads the record finds none, and the exit says that all
went well. `cp` checks the file's directory before anything connects (T-928); `ssh`'s `--result-file` is another
worker's (the SSH client's area).

## Premise

- Read, at `07d7d9b`: `each` and `run` wrote the record at the end and ignored the result of the write (line 206
  of `crates/podssh-cli/src/each/mod.rs`, line 194 of `crates/podssh-cli/src/run_cmd/mod.rs`).
- Read: the check of `cp` is `crate::ssh::result::no_place` (`crates/podssh-cli/src/ssh/result.rs:174`), which
  `cp` calls before it connects and whose refusal is 73.

## Approach

1. `each` and `run` call `no_place` before anything connects: one line, "Nothing has been attempted.", and 73, as
   `cp` says it.
2. A record that could not be written at the end turns an exit of 0 into 73, as `cp` does; another exit stays.
3. A table-driven test of the binary for both verbs, offline: 73 before anything connects (a run that went on would
   end 255).

## Decision

The check is `cp`'s own function, called, not copied. The exit 73 (`EX_CANTCREAT`) is the code of `cp` for the same
fault. Lost: nothing; a FIFO or a device still takes the record, as `write` keeps them.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test run a_result_file_with_no_directory_is_73_before_anything_connects
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): the check and the exit in `run_each`
(`crates/podssh-cli/src/each/mod.rs`) and `run_run` (`crates/podssh-cli/src/run_cmd/mod.rs`), the binary test in
`crates/podssh-cli/tests/run.rs`, and the exit codes of `docs/cli.md`. `ssh --result-file` is the SSH client worker's.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. Live: `each --result-file /nonexistent-dir/r.json` is refused "no such directory" with "Nothing has been attempted." (73). The planted run waits for T-251.


# T-978: `job stop` says "it did not run" of a job that ran to its end

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh job stop HOST ID` of a job that had ended said "removed with its output; it did not run", and so did a stop
of a lost job. The tool `job_stop` of `podssh mcp` returned the same sentence, as it runs this binary.

## Premise

- Read, at `07d7d9b`: the far script answers `removed ID` for each job whose tmux session it did not end: one
  queued, one that had ended, one lost (line 373 of `crates/podssh-cli/src/job/far.sh`); the client reads `removed`
  as "it did not run" (line 304 of `crates/podssh-cli/src/job/mod.rs`).
- Read: `job_stop` returns the stderr of `podssh job stop` (`crates/podssh-cli/src/mcp/verbs.rs`).

## Approach

1. The far script reads the job's state before the stop and answers `ended ID STATUS` for a job that had ended,
   `gone ID` for a lost one, and `removed ID` only for one that was queued.
2. One function of the client, `job::stop_said`, makes the line of each answer; `job_stop` gets it through the
   binary, so both are fixed from one place. A table-driven test of each answer.
3. The manual and `docs/cli.md` say what the line names.

## Decision

The far script is sent with each call, so the new answers need no version. A session left by a job that ended is
"ended", not "stopped". Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib job::tests
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test job_far
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): the stop of `crates/podssh-cli/src/job/far.sh`, `stop_said` in
`crates/podssh-cli/src/job/mod.rs`, the table `a_stop_says_what_the_job_was` in `crates/podssh-cli/src/job/tests.rs`,
the manual's note (`crates/podssh-cli/src/man/notes_job.rs`) and `docs/cli.md` ("`podssh job`"). A test of the binary
against the test's server, a stop of a job that ended, waits for the lead.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. Live, against this host's sshd: `job start ... -- 'exit 3'`, then `job stop` says the job "had ended (status 3); removed with its output" (0). The planted run waits for T-251.


# T-981: Lines of `each`, `run`, `session`, `containers`, `play` and `mcp` that are not one true line

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

- `each` with a user in the host printed "podssh: nobody@127.0.0.1: nobody@127.0.0.1: Permission denied": the host
  twice, as OpenSSH's line names it too.
- An unknown host key of one host made three lines of the summary, two of them with no prefix.
- Lines of `each`, `run`, `session`, `containers` and `play` ended with Rust's "(os error N)" (T-952).
- `mcp`'s `cp_put` with content that is not base64 returned the crate's "Invalid symbol 33, offset 0.".

## Premise

- Read, at `07d7d9b`: each line of a host's failure was logged as it came, and the summary took the first whole
  failure, lines and all (lines 142 to 166 of `crates/podssh-cli/src/each/host.rs`, line 87 of
  `crates/podssh-cli/src/each/fan.rs`); the login's refusal reads `{user}@{host}: Permission denied`
  (`crates/podssh-ssh/src/auth.rs:180`), and a host key's refusal has three lines (`crates/podssh-ssh/src/hostkey.rs`).
- Read, at `07d7d9b`: the base64 errors are shown by their `Display` (line 129 of `crates/podssh-cli/src/mcp/copy.rs`,
  line 149 of `crates/podssh-cli/src/session/wire.rs`).

## Approach

1. `each`: a line that starts with the host that the prefix names already loses it (`unlabeled`); each line of a
   failure of several lines is a line of its own with the prefix; the summary takes the first line only.
2. Each I/O error of these commands is shown with `podssh_ws::text::said` (T-952's helper).
3. `session::wire::not_base64`: "not base64 at byte N", counted from 1, for `cp_put` and the session's protocol.
4. Table-driven tests of `unlabeled`, `first_line` and `not_base64`; a binary test that each line of a host key's
   refusal has the prefix.

## Decision

The byte of base64 is counted from 1, as `cmp` counts. A line of OpenSSH's that names another host than the label
(`-l` with a bare host) keeps it, as it says who logged in. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- each::host session::tests mcp::copy
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test each a_failure_of_several_lines_keeps_the_prefix_on_each
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `unlabeled`, `first_line` and `say_error` in
`crates/podssh-cli/src/each/host.rs`; `said` in `each`, `run_cmd`, `session`, `containers`, `play`, `job`, `detach`
and `mcp/child.rs`; `not_base64` in `crates/podssh-cli/src/session/wire.rs`, used by `crates/podssh-cli/src/mcp/copy.rs`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-982: `each --json`: a host that did not start has no streams in its record

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

With `--json`, a host that did not start (`--fail-fast`, or no session) had no `stdout`, `stderr`,
`stdout_encoding`, `stderr_encoding` or `truncated` in its record, though the manual says that each record has them.

## Premise

- Read, at `07d7d9b`: the record adds the streams only when the session kept some (line 63 of
  `crates/podssh-cli/src/each/record.rs`).

## Approach

`record::host` takes whether the run keeps streams (`--json` and no `--output-dir`); a host that kept none has them
empty, UTF-8, and not truncated. The unit test of a host that did not start asks for them.

## Decision

Empty, not null: a reader that concatenates or decodes them needs no case of its own. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib each::record
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test each each_json
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `crates/podssh-cli/src/each/record.rs` and its tests, the call in
`crates/podssh-cli/src/each/mod.rs`, the manual's note (`crates/podssh-cli/src/man/notes_each.rs`) and `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-983: `run --dry-run` with stdout closed exits 0, and the plan is lost

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh run --dry-run HOST -- make >&-` exited 0 with no plan anywhere.

## Premise

- Read, at `07d7d9b`: the plan's write is checked (line 26 of `crates/podssh-cli/src/run_cmd/dry.rs`), but Rust's
  stdout takes a write to a closed descriptor (EBADF) for done, so no error comes.

## Approach

1. `dry::stdout_closed`: the descriptor asked (`fcntl(F_GETFD)` on Unix, the standard handle on Windows), before
   anything connects and again after the plan's write: one line, and 255, the exit of `ssh --list-hosts` when its
   stdout cannot take the list.
2. A test of the binary on Unix: `sh -c 'exec >&-; ...'`, one line and 255.

## Decision

255 is podssh's own failure in the codes of `podssh ssh`, which `run` uses; 74 (`EX_IOERR`) is no code of `run`.
The check is local to `run`: another worker adds a shared helper for the output failures of the local tools, which
was not on `main` at `07d7d9b`; when it is, this check takes it. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test run a_dry_run_with_stdout_closed_fails_with_one_line
```

## Correction

At the merge (2026-11-25): the exit is 74, not 255, as T-965 (merged first) gives 74 for each output that cannot be
written; `docs/cli.md` says so. And `>&-` cannot be told on Unix: Rust's runtime puts /dev/null on a closed stdout
before `main`, so `stdout_closed`'s `F_GETFD` finds a descriptor, and the draft's test of the binary under `sh -c
'exec >&-; ...'` got 255 from the offline run instead. The check stays for Windows, whose stdout with no handle takes
each write for done; the proof is a unit test of a plan whose write fails (`run_cmd::tests::a_plan_that_cannot_be_written_is_74`).

## Done

Drafted 2026-11-25 (a worker's draft, not built): `stdout_closed` and the two checks in
`crates/podssh-cli/src/run_cmd/dry.rs` and `crates/podssh-cli/src/run_cmd/mod.rs`, the test in
`crates/podssh-cli/tests/run.rs`, and the exit codes of `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The exit is 74 (see the Correction); `run_cmd::tests::a_plan_that_cannot_be_written_is_74` passes. The planted run waits for T-251.


# T-986: `job fetch` of a lost job exits 0 and says nothing

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh job fetch HOST ID` of a lost job copied its output and exited 0 with no word, while `job wait` and `job log
--follow` of the same job exit 255.

## Premise

- Read, at `07d7d9b`: `fetch` refuses a queued or running job (75) and treats every other state as ended (line 92
  of `crates/podssh-cli/src/job/fetch.rs`).

## Approach

A lost job's output is fetched as it is; then one line says that the job is lost and that `DIR/out` holds what it
wrote before, and the exit is 255. The manual and `docs/cli.md` say it.

## Decision

Fetch, then 255: what the job wrote is still worth having, and the exit matches `wait` and `log --follow`, so that a
script that fetches after a wait sees the same verdict. Lost: an exit of 0 for a fetch that copied each byte there
was; the line says that it did.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib job::fetch
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `lost_line` and the end of `fetch` in
`crates/podssh-cli/src/job/fetch.rs`, the unit test `a_lost_job_is_named_with_what_was_fetched`, the manual's note
(`crates/podssh-cli/src/man/notes_job.rs`) and `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-1002: `health` with a refused login names the destination twice

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh health --direct nobody@127.0.0.1` with a refused login said "podssh: health nobody@127.0.0.1:
nobody@127.0.0.1: Permission denied (...)": the destination twice, also in `--json`'s `error` and in the preflight's
line of the login. T-981 repaired the same in `each`.

## Premise

- Read, at `58a21c1`: the login's refusal names `user@host` as OpenSSH's does, and `health` puts the destination
  before it (line 161 of `crates/podssh-cli/src/health/mod.rs`); the failure goes to `--json` and to the preflight as
  it came (line 206).

## Approach

The failure of the login loses the destination where it starts with it, by `each`'s `unlabeled` (re-exported from
`crate::each`, not copied), before the line, the JSON and the preflight take it. A test of the binary against the
test's server, a user that must give a key and has none.

## Decision

At the failure of the login, so that the three places that show it agree. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test health a_refused_login_names_the_destination_once
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Live, against this host's sshd: `health --direct ... nobody@127.0.0.1` says "podssh: health nobody@127.0.0.1: Permission denied (publickey)." (255), the destination once. The planted run waits for T-251.


# T-1003: `containers --exec NAME` that no list has says the tools as if they were the reason

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh containers --exec nonex HOST` said "no container nonex on 127.0.0.1: docker": the tool reads as the reason,
not as the lists that were read.

## Premise

- Read, at `58a21c1`: the line puts the tools that answered after a colon (line 222 of
  `crates/podssh-cli/src/containers/mod.rs`).

## Approach

"no container NAME in the lists of docker and kubectl on HOST"; with no tool at all, the line before ("none of ... is
on the PATH of a command") stays. The test of `containers` asks for the new words.

## Decision

The words of the list's own line ("no container in the lists of ..."). Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test containers
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1004: `containers` checks the environment before the destination, and a road not built is 64 there

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

- `PODSSH_RELAY=... podssh containers node://foo` exited 78, "PODSSH_RELAY does not apply to node://foo"; with no
  variable it is 64, "is for podssh ssh". A destination that `containers` does not take is the command line's fault
  first.
- `containers iroh:abc` in a build with no iroh exited 64, "the iroh road is not in this build", where `AGENTS.md`
  says that a road not built refuses with 70.

## Premise

- Read, at `58a21c1`: `containers` resolves the destination as `ssh` does, the environment in it, and refuses
  node://, iroh: and derp: after (lines 114 and 115 of `crates/podssh-cli/src/containers/mod.rs`). `podssh ssh
  iroh:abc` in a build with no iroh says it before anything else, with 70 (line 180 of
  `crates/podssh-cli/src/ssh/mod.rs`).

## Approach

Before the resolve: a destination of `node://`, `iroh:` or `derp:` is 64, "a node://, iroh: or derp: destination is
for podssh ssh", in each build; after it, the same for a member of the net by its bare name. Rows of `containers`'
table, and `PODSSH_RELAY` set with `node://foo`.

## Decision

64, not 70: `containers` takes none of these roads in any build, so the build is not why it refuses; 70 stays the
code of a command that would take the road (`podssh ssh`), as `AGENTS.md` means it. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test containers a_bad_command_line_is_64
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1059: `run --dry-run` into `head -c0` exits 74 "Broken pipe", where a reader that went away is no failure

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 3.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh run ... --dry-run HOST -- x | head -c0` ended 74, "the plan could not be written to stdout: Broken pipe",
three runs of three. EXIT STATUS's row of 74 says that a reader that went away, as `head` does, is no failure, and
each other command of the pass ended 0 there.

## Premise

- Read, at `40a83e5`: `answer` of `crates/podssh-cli/src/run_cmd/dry.rs` (lines 30 to 33) said each failed write of
  the plan and returned 74, a broken pipe too; `run_run` of `crates/podssh-cli/src/run_cmd/mod.rs` did not go through
  `output::deliver` (`crates/podssh-cli/src/output.rs:142`), the helper of each other command, which passes a broken
  pipe over.

## Approach

1. `run_run` runs the run inside `output::deliver("run", ...)`, before the record of `--result-file` is made, so
   that the record holds the exit; `answer` leaves a failed write to it (one line, 74; a broken pipe 0).
2. T-983's check of a closed descriptor stays, for Windows.
3. `a_plan_that_cannot_be_written_is_74` becomes a table through `deliver`: a full disk 74 with one line, a broken
   pipe 0 with none, and a good write the plan.
4. `docs/cli.md` says so; the manual's row of 74 says it already.

## Decision

- `deliver` around the whole run, not a test of `BrokenPipe` in `answer`: one rule of output for each command
  (T-965). The plan is the one write to `out`, as the command's own output goes to the process's streams (T-472),
  so nothing else of the run changes. Lost: the words "the plan could not be written to stdout"; `deliver`'s line
  "the output could not be written" says the same.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib run_cmd::
cargo test -p podssh-cli --test run
```

Then by hand, against a host of the tests: `podssh run --dry-run HOST -- true | head -c0`, and `PIPESTATUS[0]` is 0
with nothing on stderr.

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0).

- Changed: `crates/podssh-cli/src/run_cmd/mod.rs`, `crates/podssh-cli/src/run_cmd/dry.rs`,
  `crates/podssh-cli/src/run_cmd/tests.rs`, `docs/cli.md`.
- Result: `run_cmd::`, `tests/run.rs` 5 passed, clippy and rustfmt clean.


# T-1061: `each --output-dir ''` writes the hosts' files into the working directory

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 5.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh each --output-dir '' HOST -- 'echo hello'` exited 0 and left `HOST.out`, `HOST.err` and `HOST.status` in
the working directory, which nobody named. An empty DIR is no directory.

## Premise

- Read, at `40a83e5`: `prepare` of `crates/podssh-cli/src/each/out.rs` took any `Some(dir)`, and
  `Path::new("").join("HOST.out")` is `HOST.out`, relative to the working directory; `create_dir_all("")` succeeds.

## Approach

1. `run_each` (`crates/podssh-cli/src/each/mod.rs`) refuses an empty `--output-dir` with the other usage errors,
   before a host is expanded, a snippet asked or a file made: one line, 64, "give . for this one".
2. A row of `a_bad_command_line_is_64_before_anything_connects` (`tests/each.rs`), and no `a.out` in its working
   directory after the table.
3. The note of `each` and `docs/cli.md` say so.

## Decision

- 64, not 73: the value is wrong, not a directory that cannot be made, and nothing was tried; `.` names the working
  directory for whoever wants it. Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test each a_bad_command_line_is_64_before_anything_connects
cargo test -p podssh-cli --test man_page --test man_json
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0).

- Changed: `crates/podssh-cli/src/each/mod.rs`, `crates/podssh-cli/tests/each.rs`,
  `crates/podssh-cli/src/man/notes_each.rs`, `docs/cli.md`.
- Result: `tests/each.rs` 25 passed, `man_page` 11, `man_json` 4, clippy and rustfmt clean.


# T-1065: `job fetch` into a DIR that cannot be made here exits 255, as a host out of reach

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 6.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh job fetch HOST ID /proc/nope` said "podssh: /proc/nope: No such file or directory" and exited 255, and `...
ID /dev/null` said "/dev/null: File exists" with 255: the code of a host that cannot be reached, for a fault here.
`podssh cp` gives 73 for a destination that cannot be written, and the manual says that fetch copies "as podssh cp
copies a file". A remote file of `--files` that cannot be read was 255 too, which the manual did not say.

## Premise

- Read, at `40a83e5`: `fetch` in `crates/podssh-cli/src/job/fetch.rs` makes the directory of each copy with
  `create_dir_all` after the connection and the far script's answer (line 116), says the system's words, and sets
  one flag `failed` for every fault (lines 108, 117 and 128), which ends as `EXIT_FAILURE` (line 145): a fault here
  and a fault of the host are one 255.
- The failure of a copy carries its fault (`crates/podssh-cli/src/cp/transfer.rs:81`): `CantCreate` for a
  destination that cannot be written, which is here for a fetch.

## Approach

1. `prepare` (`crates/podssh-cli/src/job/fetch.rs:83`) makes DIR before anything connects, level by level, and
   remembers the levels that it made; a DIR that is a file, or one that cannot be made, is one line that names the
   place here, and 73. `fetch` (`crates/podssh-cli/src/job/fetch.rs:125`) takes the levels away again, while they
   are empty, when the fetch does not end with 0, so that a fetch of a running job or of a host out of reach leaves
   no empty `podssh-job-ID`.
2. In the copies, a fault here (a directory under DIR, a path with no place, a copy whose fault is `CantCreate`)
   and a fault of the host or the link are kept apart; `exit_of` (`crates/podssh-cli/src/job/fetch.rs:238`) gives
   255 for a fault of the host first, else 73, else 0. A lost job stays 255 (T-986).
3. The manual (`podssh man job`, and the row of 73 in EXIT STATUS) and `docs/cli.md` say both codes, and that a
   file of the host that cannot be read is 255.

## Decision

- 73, as `cp`'s destination and `--result-file`'s (T-1048): a file that cannot be made here, which a script must
  tell from a host out of reach. Lost: nothing; 255 told the two apart from nothing.
- DIR is made before the connection, not checked: only a try of the system tells a `/proc` that takes no
  directory. The levels made go again when empty, so a failed fetch leaves nothing; a directory that holds a file
  stays, also one that another process filled.
- A file of the host that cannot be read stays 255 and is documented: it is the host's fault, as the other 255s of
  `job` are, and not cp's 66 of a source named on the command line. When both come, 255 wins: the host failed.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib job::fetch
cargo test -p podssh-cli --test job
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): `job::fetch` 5 passed, `tests/job.rs` 4 passed, `io_error_lines` 6 passed, clippy and rustfmt clean.


# T-1066: `session start --socket` in a directory that is not there says `unix-listen:` and the hint of `-tt`, with 69

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 7.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh session start s9 --socket DIR/nodir/x.sock HOST` said "podssh session: unix-listen:DIR/nodir/x.sock: No such
file or directory", then "with no listener, podssh ssh -tt HOST COMMAND runs a command with a pty in one call", and
exited 69. `unix-listen:` is a word of `podssh pipe`'s addresses that the user never typed, the second line is a
hint for a host that refuses a listener, and one class of fault had three codes: 69 for a missing directory and a
path too long, 64 for a `--socket` that names a directory.

## Premise

- Read, at `40a83e5`: `place::new` takes the path of `--socket` as it is (line 37 of
  `crates/podssh-cli/src/session/place.rs`); the session's podssh binds it (line 171 of
  `crates/podssh-cli/src/session/daemon.rs`) through `podssh pipe`'s listener, whose line begins with
  `unix-listen:PATH` (line 192 of `crates/podssh-cli/src/pipe/listen.rs`), a file that is no socket is 64 there
  (line 265), and each other failure keeps the code of the error (69, or 77 for a refusal); then the daemon writes
  the hint of `-tt` after each failure (line 181).
- Read, at `40a83e5`: the bind comes before the connection (line 208, `connect_and_run`), so no login comes before
  the failure; the check still belongs before the child starts, where `start` makes `serve`'s other refusals.
- EXIT STATUS gives 73 for a file of a run that cannot be made (T-1048), 77 for a bind that the host refuses, and
  78 for no directory of the cache for the socket.

## Approach

1. `unfit` (`crates/podssh-cli/src/session/place.rs:79`) checks the path of `--socket` in `plan`, so before the
   child starts in `start` and before the bind in `serve`: too long for the address of a socket, a directory that
   is not there or is no directory (`no_place_for` of T-1048), or a file there that is no socket. Each is one line
   that begins with `--socket PATH`, and 73. `@NAME` and a named pipe go on to the bind.
2. A bind that still fails (`/proc`, a file system that refuses it) is said by `unbound_line`
   (`crates/podssh-cli/src/session/daemon.rs:426`): the path, with `--socket` when it was given, never
   `unix-listen:`, and the way with no listener in a session's words only at 77. `unbound_code`
   (`crates/podssh-cli/src/session/daemon.rs:412`) makes it 73, but 77 for a refusal of the host and 69 for a path
   that a program serves.
3. The manual (THE SOCKET, and the row of 73 in EXIT STATUS) and `docs/cli.md` say it.

## Decision

- 73, against 64 and 78. A path of the command line that cannot take the file that the run makes is 73 in each
  other verb (`--result-file`, `-E`, `--record`, `cp`'s destination, `job fetch`'s DIR); 64 would say a flag was
  malformed, and 78 is a setting of the environment (the cache's directories, `PODSSH_LISTEN`), which `--socket`
  is not. Lost: nothing; 69 told a missing directory from no session of that name with nothing.
- 77 keeps its line and the way with no listener: the manual's "where this host refuses it, start exits 77 with the
  reason". 69 stays for a path that a program serves: the place is good, and it is taken.
- The check of a file that is no socket is the bind's own (it never removes one), made earlier; on Windows, whose
  socket file reads as a reparse point, only a directory is refused before the bind.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib session::tests
cargo test -p podssh-cli --test session a_bad_command_line_or_no_listener_refuses_before_anything_listens
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): `session::tests` 12 passed, `tests/session.rs` 8 passed, `io_error_lines` 6 passed, clippy and rustfmt clean.


# T-1067: `session send`, `capture` and `stop` exit 75 at no answer, which EXIT STATUS gives only to `start` and `wait`

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 8.
**Category:** docs
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

With the session's podssh stopped (SIGSTOP), `podssh session send sz hi` and `stop sz` said "podssh session: sz:
no answer within 30 s" and exited 75; the row of 75 in EXIT STATUS names `session start and wait` alone. And `wait
--timeout 3s` of such a session said "no answer within 33 s": the wait's 3 s and the 30 s of its answer as one
number, which reads as a wait longer than the one asked.

## Premise

- Read, at `40a83e5`: each request of `crates/podssh-cli/src/session/client.rs` waits 30 s for its answer
  (`ANSWER_WAIT`, line 20), a wait its `--timeout` first (line 32), and a time that passes is 75 with "no answer
  within N s" of the sum (line 85), for send, wait, capture and stop alike.
- Read, at `40a83e5`: the row of 75 (line 114 of `crates/podssh-cli/src/man/data.rs`) and the exit codes of
  `docs/cli.md`'s section of `podssh session` name only the `--timeout` of start and wait.

## Approach

1. `no_answer` (`crates/podssh-cli/src/session/client.rs:115`) writes the line: "no answer within 30 s after the
   wait's --timeout of 3 s: the session's podssh may be stopped or stuck" for a wait, and "no answer within N s"
   for the others, as before (`list`'s 2 s stays). Each time in `cp`'s words of a bound (`3 s`, `500 ms`).
2. The row of 75, the notes of `podssh man session`, and `docs/cli.md` name send, wait, capture and stop at no
   answer. `list` stays 0: it lists such a session as `no-answer`, as the manual says.

## Decision

Document the 75 and keep it: no answer within a limit is the code of a limit that passed, as for `cp --timeout`, and
a later try can work (a session that was stopped goes on). Lost: 69, which says that there is no session, where one
is there and silent. The line keeps one sentence and names both times, not the sum: the sum is true, and the user
asked for neither of its parts alone.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib session::tests
cargo test -p podssh-cli --test session
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): `session::tests` 12 passed, `tests/session.rs` 8 passed, `tests/man_page.rs` 11 passed, clippy and rustfmt clean.


# T-1068: The manual says that a session's podssh holds `NAME.sock.lock` for its life, and not that the file stays

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 9.
**Category:** docs
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

After `session stop`, and after a `session start` that failed to log in, `NAME.sock` is gone and `NAME.sock.lock`
stays; ten such files after one pass, also one beside a `--socket` outside the cache. FILES says only that the
session's podssh holds the file for its life, which reads as if it went with that life.

## Premise

- Read, at `40a83e5`: `socket_lock` (line 416 of `crates/podssh-cli/src/session/daemon.rs`) takes
  `PATH.lock` with `try_hold` of `crates/podssh-cli/src/node_install/lock.rs`, and nothing removes the file; the
  kernel lets the lock go when the process ends (T-392).
- Read, at `40a83e5`: `list` takes a session from a name that ends in `.sock` alone (line 103 of
  `crates/podssh-cli/src/session/place.rs`), so a stale lock's file is never listed.
- Read, at `40a83e5`: FILES (line 335 of `crates/podssh-cli/src/man/data_files.rs`) and the paragraph of T-392 in
  `docs/cli.md` say "holds for its life".

## Approach

Keep the file, and say so: FILES, `docs/cli.md` and the comment of `socket_lock` say that the file stays after its
session ended or failed to start, that the kernel's lock and not the file holds the name, and that the next start of
the name takes the file again. The unit test of the lock asks that the file stays after its holder, that a second
holder takes the file that the first left, and that `list` takes no session from it.

## Decision

Keep and document, against a removal when the daemon ends. A removal is not safe with a lock that is a file's: a
start that opened `NAME.sock.lock` before it was removed takes the lock of a file with no name once its holder ends,
while a later start makes a new file and takes its lock, and two daemons of one name are the fault that T-392 closed
(the second's failed bind removes the first's socket). A safe removal needs a check, after each lock, that the path
still names the file locked, in `pod-core`'s `FileLock` (PodUtils/podcrates); the lock of the detached runs keeps
its files too. Lost: a file of a few bytes for each name, which the next start of the name uses.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib session::tests::a_second_daemon_of_a_socket_is_refused_while_the_first_holds_it
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): `session::tests::a_second_daemon_of_a_socket_is_refused_while_the_first_holds_it` passed, `tests/man_page.rs` 11 passed, clippy and rustfmt clean.


# T-1069: `-q` is not honoured by `session stop`, `send`, `capture` and `wait` errors

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 12.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh session stop -q nosuch` writes `podssh session: no session nosuch: podssh session list names each one` on
stderr (exit 69), and `send`, `capture` and `wait` do the same, where `session start -q` on a refused connection,
`job list -q`, `each -q`, `run -q` and `health -q` write nothing. The `-q` flag row of `session` also omitted
"errors included", which every other verb's `-q` row states.

## Premise

- Read, at `40a83e5`: `crates/podssh-cli/src/session/list.rs` read `args.ssh.quiet > 0` before writing stderr lines,
  and `crates/podssh-cli/src/session/daemon.rs` passed `-q` through `LogLevel::Quiet` for SSH logging;
  `crates/podssh-cli/src/session/client.rs`, `start.rs` and `daemon.rs`'s direct `writeln!(err, ...)` calls never
  checked `args.ssh.quiet`.
- Read, at `40a83e5`: `crates/podssh-cli/src/flags/session.rs` said `"quiet: no messages from podssh itself"`,
  whereas `flags/job.rs` and the other verbs say `"quiet: no messages from podssh itself, errors included"`.

## Approach

Add `session::said` in `crates/podssh-cli/src/session/mod.rs` to route `err` to `std::io::sink()` when
`args.ssh.quiet > 0` once command-line and setting checks pass, and use it in `client::request`, `start::run`,
`daemon::run` and `list::list`. Keep command-line and setting refusals before anything runs on stderr even with `-q`,
matching `podssh job`. Align `flags/session.rs`, `man/notes_session.rs` and `docs/cli.md`, and add a table-driven
regression test in `crates/podssh-cli/tests/session.rs` covering `stop`, `send`, `capture` and `wait` with and
without `-q`, plus a usage refusal with `-q`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test session
cargo test -p podssh-cli --test man_flag_parity
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): `tests/session.rs` 8 passed (including `quiet_leaves_out_the_error_lines_and_keeps_the_code`), `tests/man_flag_parity.rs` 7 passed, `tests/man_page.rs` 11 passed, clippy and rustfmt clean.


# T-1070: `job log --follow` of a lost tmux job says "neither its runner nor its status is there"

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 13.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

When a tmux job's session is killed, `podssh job log --follow HOST ID` says
`neither its runner nor its status is there` (naming a runner that a tmux job never had), whereas `job wait` says
`neither its tmux session nor its status is there` (wrong for a `--no-tmux` job), and the manual says
`neither the job's session nor its status is there`. Meanwhile `job fetch` and `job stop` already say
`no status, and nothing runs it` / `ran it`.

## Premise

- Read, at `40a83e5`: `crates/podssh-cli/src/job/follow.rs` formatted `neither its runner nor its status is there`,
  `crates/podssh-cli/src/job/queue.rs` formatted `neither its tmux session nor its status is there`,
  `crates/podssh-cli/src/man/notes_job.rs` said `neither the job's session nor its status is there`, and
  `docs/cli.md` said `neither the job's tmux session nor its status is there`.
- Read, at `40a83e5`: the far script's `state` action (`crates/podssh-cli/src/job/far.sh`) reports `lost` for both
  tmux and `--no-tmux` jobs, so `wait` and `log --follow` do not know which kind the lost job was.

## Approach

Put one helper `queue::lost_line` in `crates/podssh-cli/src/job/queue.rs` returning
`job ID on HOST is lost: no status, and nothing runs it, as after a restart of the host`, matching `fetch::lost_line`
and `stop_said`, and call it from both `queue::wait_once` and `follow`. Align `crates/podssh-cli/src/man/notes_job.rs`
and `docs/cli.md`, add a unit test in `crates/podssh-cli/src/job/tests.rs` pinning the shared wording across `wait`,
`log --follow`, `fetch`, `stop` and the manual, and tighten the lost-job assertion in
`crates/podssh-cli/tests/job_far.rs`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib job::tests::lost_job_wording_matches_across_subcommands_and_manual
cargo test -p podssh-cli --test job_far
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): `job::tests::lost_job_wording_matches_across_subcommands_and_manual` passed, `tests/job_far.rs` 11 passed (on real `/usr/bin/rm`), `tests/man_page.rs` 11 passed, clippy and rustfmt clean.


# T-1071: `session --help` and `--detach-name` help omit "not first a -" that the validators enforce

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 15.
**Category:** docs
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh session start 'bad name' ...` says `a session's name has letters, digits, _ and -, not first a -, 32 at most`,
and `podssh detached status 'bad name'` says `a run's name has letters, digits, _ and -, not first a -, 64 at most`,
yet `podssh session --help` (`NAME`), `--detach-name` in `ssh`/`pipe`/`node` help and manual, and the MCP `session_*`
tool schema omitted `not first a -`.

## Premise

- Read, at `40a83e5`: `crates/podssh-cli/src/session/mod.rs` (`check_name`) and `crates/podssh-cli/src/detach/lock.rs`
  (`check_name`) both reject names starting with `-` and include `not first a -` in their error text.
- Read, at `40a83e5`: `crates/podssh-cli/src/positionals.rs` (`session` `NAME`), `crates/podssh-cli/src/flags/detach.rs`
  (`DETACH_NAME`, rendered into `--help` and `podssh man` for `ssh`, `pipe` and `node`), and
  `crates/podssh-cli/src/mcp/sessions.rs` (`name` schema property) all said `letters, digits, _ and -, 32/64 at most`
  without `not first a -`.

## Approach

Add `not first a -` to `positionals.rs` (`session` `NAME`), `flags/detach.rs` (`DETACH_NAME`) and `mcp/sessions.rs`
(the `session_*` `name` property). Add a table-driven test in `crates/podssh-cli/tests/man_flag_parity.rs` pinning
`session::check_name("-x")` / `session::NAME_MAX` and `detach::lock::check_name("-x")` / `detach::lock::NAME_MAX`
against both `--help` and `podssh man` for `session`, `ssh`, `pipe` and `node`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test man_flag_parity
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): `tests/man_flag_parity.rs` 7 passed (including `help_and_manual_state_leading_hyphen_rule_for_session_and_detach_names`), `tests/man_page.rs` 11 passed, clippy and rustfmt clean.


# T-1082: `podssh mux`: one warm session for each host, held by a daemon, on Windows too

**Source:** GitHub #373 (the owner, 2026-11-28), requirement 1
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

Win32-OpenSSH has no `ControlMaster`, so each command and each tunnel from Windows makes a new handshake.

## Premise

- Read on 2026-12-01: no command of `crates/podssh-cli/src/flags/` is named `mux`.

## Approach

`podssh mux`: a daemon over a named pipe on Windows and a Unix socket elsewhere that keeps one session (SSH and the
end-to-end channel) for each host; `exec` reuses it; `podssh mux forward add` and `rm` change `-L` forwards live
without dropping the others.

## Decision

2026-12-03. One multiplexer, not two (AGENTS.md, "Shared code first"): on
Unix `podssh mux` is a front over the control master of `podssh ssh`
(T-039, `crates/podssh-ssh/src/mux/`). `start` runs `podssh ssh -f -M -N
-S SOCKET -o ControlPersist=TIME` in-process with the connection flags
given (`-f` is T-380's background run, Q61); `exec` is `mux::client`'s
session with this process's descriptors; `forward add|rm` is `-O forward`
and `-O cancel`; `check` and `stop` are `-O check` and `-O exit`. What is
new is the front (the verb, the place of the socket from the host, `list`)
and, on Windows, the transport: OpenSSH's protocol passes the client's
stdin, stdout and stderr (SCM_RIGHTS), which Windows cannot, so there the
daemon is `mux start` itself in the background (the same `--detach`), on a
named pipe made with a security descriptor of one entry (this user), its
first instance with `FILE_FLAG_FIRST_PIPE_INSTANCE`, remote clients
refused, each client's user checked (`listen_win.rs`'s check, made
`pub(crate)`), and the server's user checked by the client
(`GetNamedPipeServerProcessId`); the bytes of `exec` go in frames
(`mux/frame.rs`) with the reply, stdin, stdout, stderr and the status,
over a channel of the one connection, each write beside the channel's
messages (T-780). Alternatives that lost: (1) a second daemon of its own on
Unix too, beside the control master: two multiplexers to keep; (2)
OpenSSH's proxy mode (`MUX_C_PROXY`) on Windows: a whole SSH channel layer
in the client for the bytes of one command; (3) a Windows daemon that
passes handles with `DuplicateHandle`: the daemon would write the
client's console from another process, and a handle of another user's
process needs rights that a user does not have. `--control-persist`
defaults to `yes` (until `stop`), as the issue asks for a session held by a
daemon; a TIME ends it after that long with no client, and a forward is no
client, as for `ControlPersist`. `-t` is Unix only (64 on Windows). The
place: `HOST.sock` in the cache's `mux` directory, or the pipe
`\\.\pipe\podssh-mux-USER-HOST`; a host that is no plain name gets its
plain part and a digest (FNV-1a).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test mux
```

## Correction

2026-12-03: the Premise holds (no verb `mux` in `crates/podssh-cli/src/flags/`
before this entry), but the Approach missed that a multiplexer exists:
`podssh ssh -M/-S/-O` (T-039) is a control master on Unix, refused on
Windows (`crates/podssh-cli/src/ssh/control.rs`, `plan`). The Approach is
now the Decision above: a front over it on Unix, and a named pipe and a
framed transport on Windows only. The end-to-end channel is the master's
own connection's, as `podssh ssh` makes it; nothing in `mux` adds one.

## Done

2026-12-03, drafted (DRAFT T-1082): `crates/podssh-cli/src/mux/` (`mod.rs`
the command line and the dispatch; `place.rs` the place from the host;
`unix.rs` the front over the control master; `frame.rs` the frames of the
pipe; `win_pipe.rs`, `win_daemon.rs`, `win_exec.rs` and `win_client.rs` the
Windows transport), `flags/mux.rs` and the rows of the tree, help, manual
(`man/notes_mux.rs`, two examples), `doctor`'s list of listeners,
`docs/cli.md` ("`podssh mux`", and a line in "Connection sharing"),
README.md and AGENTS.md. Visibility only: `ssh::local_bind`,
`control::fwd_of`, `listen_win::{pipe_pid, same_user, token_user}` and
`pipe::unix::named_pipe` are `pub(crate)`.

Tests: `tests/mux.rs` (Unix): `start` returns 0 with the socket's path and
a second `start` finds it; two `exec ... greet` and one `exec` with status
3 go over one SSH connection (the server counts 1); two `forward add -L`
carry bytes, `forward rm` of one closes it while the other still carries,
a second `rm` gives 255, still one connection; `check`, `list`, `stop`, then
the socket goes and `exec` gives 255; `PODSSH_LISTEN=no` refuses `start`
with 78 and no connection. Unit: `mux::tests` (the command line through the
real parser, one table of asks and one of refusals with 64, the master's
command line), `mux::place::tests` (the key of a host), `mux::frame::tests`
(requests, replies, frames in any pieces, large payloads, an end inside a
frame).

Merged 2026-12-03. At the merge: the type of `place::all` named by two
aliases (clippy); a refusal row of `mux::tests` that wanted `forward rm h -L
SPEC` refused, where the parser takes a flag after the host as `start` does
(the row now pins it as accepted, and `forward rm h SPEC` is the refusal);
four sentences of the manual cut to 25 words or fewer; the note's list of
plain marks spelled out (the check of names read `_` as a variable); a
Windows-only `unused_mut` in `node_install/ways.rs` (T-820's) silenced.

Results (2026-12-03, Linux, rustc 1.99.0): `cargo test -p podssh-cli --test
mux` 2 passed (one connection carries each exec and each forward until
stop; `PODSSH_LISTEN=no` makes no listener); `cargo test -p podssh-cli --lib
mux:: man:: flag` 172 passed; `--test flag_table --test man_flag_parity
--test man_page` 9, 7 and 12 passed; gate clippy over the ten packages
clean; `cargo check --locked --tests --target x86_64-pc-windows-gnu -p
podssh-cli` clean (no warning). Waits: a run of the Windows transport on
Windows (the `windows` job of CI, and T-251's release checks).

# T-1114: `podssh mux`: a lost connection says nothing, `forward add` listens under `PODSSH_LISTEN=no`, `list` names no host

**Source:** the black-box pass of 2026-12-03 (the session's features; the binary and the documents alone)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Each was reproduced twice by the outside pass:
- F1: `mux exec` exits 255 with no line when the mux's connection is lost in the command; `podssh ssh` says the
  connection was lost before the session ended.
- F2: `PODSSH_LISTEN=no podssh mux forward add -L ...` (and `-D`) exits 0 and listens; `podssh ssh -L` refuses
  with 78, and the manual says `PODSSH_LISTEN` set to no turns listening off.
- F5: `mux list`'s first field is the socket's key (`127.0.0.1_22221+acd1...`), not the host as `start` named it;
  that key given back to `check` or `stop` gives 255. A plain name of more than 64 characters gets a digest, where
  the manual says such a host is its place's name; a long path moves the socket to `/tmp/podssh-UID/mux/`, which the
  manual does not say.
- F10: `mux start` with new `-L`/`-D` or another connection flag against a mux that runs exits 0 and drops them, with
  no line.
- F11: `check` writes `pid N` where the manual says the pid; `list`'s rows have 4 fields or 3; `--control-persist no`
  is taken but not documented; ENVIRONMENT's `PODSSH_LISTEN` names no `mux start`.

## Premise

- `crates/podssh-cli/src/mux/` (`mod.rs`, `unix.rs`, `place.rs`, `win_client.rs`), `man/notes_mux.rs`.

## Approach

One line for each end (F1), the listener's refusal for `forward add` as for `start` (F2), the host kept beside its
socket and written by `list` (F5: a file of the host's words beside the socket, or the key's digest and the host),
a line that names what `start` did not take (F10), and the manual matched to each output (F11).

## Decision

- F1, where the line comes from: the master says it. Its session knows whether its connection ended (the channel
  ended with no Close, and the handle is closed within 0.5 s); the client cannot tell a lost link from a master that
  `stop` ended, or from a server that closed the channel with no status. So a client of podssh's asks the extension
  `lost@podssh` in its hello, and the master then sends, after SESSION_OPENED and in place of EXIT_MESSAGE, a
  FAILURE with `podssh ssh`'s own words: "the connection to HOST was lost before the session ended", or the words of
  a cut after the status (T-461). Lost: a probe of the socket or of the master's pid after the end (it races the
  master's exit, and a pid of another PID namespace is no proof); a line on each end with no status (a server that
  closes the channel with no status is no lost link, and `podssh ssh` says nothing there either); a new message type
  (OpenSSH's client stops at an unknown one, so the ask of the hello is needed anyway). `podssh ssh -S` through a
  podssh master gets the same line.
- F2: `forward add` reads `PODSSH_LISTEN` in `mux::run`, before the mux is asked, on Unix and Windows (78). The mux
  read it at its own start; asking the mux to read the client's would change the protocol of OpenSSH's `-O forward`.
  `forward rm` closes a listener and is not refused.
- F5: the host's words are kept beside the socket in `KEY.host` (0600, a new file and a rename), written by the
  `start` that made the master once it is up; `list` takes it only when it is one line whose key is the socket's,
  else it writes the key. `stop` removes it, and `list` removes one with no socket. A key (with its digest) also
  names its mux for `check`, `stop` and the others. On Windows the daemon's `check` reply carries the host. Lost: the
  host inside the master's reply to `check` on Unix (OpenSSH's ALIVE carries a pid only, and a new message would
  not reach an OpenSSH client's `-O check`); a reversible key (a long host would not fit the socket's address). The
  manual now says that a plain host of at most 64 characters is the KEY, and that a path too long for a socket's
  address moves it to the next directory of the cache (the temporary directory, for example), whose place `start`
  writes on stdout.
- F10: a `start` that finds its mux running still exits 0, with its one line on stderr naming each `-L`, `-D`,
  `--control-persist` and connection flag that it gave and the mux did not take, and `podssh mux forward add` where
  a forward was given. Lost: adding the forwards to the running mux, as OpenSSH's client does through a master (a
  script that runs the same `start` twice would then fail at the second bind of each port); a refusal with 64 or 75
  (start's documented 0 when its mux answers, which a script that starts at each run relies on); silence (the
  defect).
- F11: the output is matched to a table, not the manual to the output: `check` writes `running`, the pid and the
  place (no `pid ` word); `list` writes four fields always, `no-answer` and `-` for a mux that does not answer. A
  field with a word in it breaks a reader that splits at the tab. `--control-persist no` is documented (the same as
  `yes`: a mux has no session of its own), and ENVIRONMENT's `PODSSH_LISTEN` and EXIT STATUS's 78 name `mux start`
  and `mux forward add`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test mux
cargo test -p podssh-cli --lib mux::
```

## Done

Drafted 2026-12-03 by a drafting agent; UNVERIFIED (nothing was built or run; `python3 scripts/check-repo.py` only).
Files: `crates/podssh-ssh/src/mux/{proto,client,master,msession}.rs` (F1: the hello's `lost@podssh`, the master's
FAILURE, the client's line), `crates/podssh-cli/src/mux/{mod,unix,place,win_client,win_daemon,tests}.rs`,
`crates/podssh-cli/src/man/{notes_mux,data,data_files,facts}.rs`, `crates/podssh-cli/src/flags/mux.rs`,
`docs/cli.md`, `crates/podssh-cli/tests/mux.rs` (rows for F1, F2, F5, F10, F11), and the harness's `cut-bare N`
(`tests/ssh_harness/cut.rs`: a cut with no status).

To run when merged:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test mux
cargo test -p podssh-cli --lib mux::
cargo test -p podssh-ssh --lib mux::
cargo test -p podssh-cli --lib man::
cargo run -q -p podssh-cli -- man --llms full > llms-full.txt
cargo run -q -p podssh-cli -- man --llms index > llms.txt
cargo todo remap docs/cli.md
cargo todo check
python scripts/check-repo.py
```

UNVERIFIED: that it compiles on Unix and on Windows (`win_client.rs`, `win_daemon.rs`: `pid_of` now gives the pid
and the host; `serve_on` and `client` take the host; `place::is_key` is allowed dead on Windows); that the master's
handle reads closed within 0.5 s of the channel's end on a lost link (`link_lost` in `msession.rs`); that the
detached master of `mux start` serves its client to the end after its connection ends (`alongside` drains it), so
the FAILURE reaches the client before the master exits; that an OpenSSH master passes over the client's
`lost@podssh` (OpenSSH's `mux_master_process_hello` logs an unknown extension at debug); that
`podssh_relay::cache::replace_private` and `read_private_up_to` take these arguments; `llms-full.txt` and the lines
that `TODO/` cites in `docs/cli.md` were not written again.

Merged 2026-12-03 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1), no conflict and no repair. Clippy of the gate's
packages: clean; `cargo check --tests --target x86_64-pc-windows-gnu -p podssh-cli -p podssh-ssh`: clean;
`podssh-ssh --lib` 698 and `podssh-cli --lib` 1,521 passed (`mux::` among them); `--test mux` 4 (F1's line on a cut
with and with no status, F2's 78 with no listener, F5's host in `list` and `check` by host and by key, F10's line),
`--test ssh_control` 4, `--test frames_e2e` 5 (through a master too), `--test man_page` 12, `--test man_flag_parity` 7,
`--test flag_table` 9, `--test io_error_lines` 6: passed. By hand, against a throwaway sshd: OpenSSH's `ssh -S SOCKET
-O check` ("Master running") and `ssh -S SOCKET HOST CMD` work on podssh's master with its new hello, and `mux list`
writes the host. Planted: `forward add` that skips `PODSSH_LISTEN` fails `--test mux` at "forward add -L", and the test
passes on the code. Each UNVERIFIED above holds by these runs.

2026-12-03, the gate of `cc933ad` (run 47097439937), job `macos`: `a_host_that_is_no_plain_name_is_listed_as_start_named_it`
failed with 78, "no directory takes the mux's socket": macOS's TMPDIR (`/var/folders/.../T/`) is long, and with a key
of a digest each place of the cache (the test's cache, `~/.cache`, `$TMPDIR/podssh-UID`, the working directory's
`.podssh`) passed the 104 bytes of a socket's address there. `place::dirs` now ends with `/tmp/podssh-UID/mux`, whose
path stays short, where the cache's places are on (`PODSSH_CACHE_DIR=none` still refuses with 78), and
`private_dir` takes it only as this user's, mode 0700; the manual says so. Test:
`a_deep_cache_puts_the_socket_in_the_short_place` (a deep home, cache, TMPDIR and working directory: the socket in
`/tmp/podssh-UID/mux`, `check` and `stop` find it); `--test mux` 5 passed, `podssh-cli --lib` 1,521; planted, no
short place, fails it with the macOS run's 78. By hand on this host, with each place deep: `start`, `exec` and
`stop` of `ssh://root@127.0.0.1` through `/tmp/podssh-0/mux`. Waits: the next gate's `macos` job.

2026-12-03, the gate of `f05082d` (run 47112924737): the steps `iroh`, `ts` and `ssh` failed at the gate's scratch check
(T-272), "the tests left in the temporary directory: /tmp/podssh-0": the new test left the short place behind. The
test now removes the socket, then `/tmp/podssh-UID/mux` and `/tmp/podssh-UID`, each only when empty, when it ends
(also on a failure). `--test mux` 5 passed, and `/tmp` holds no `podssh-*` after it.

# T-1156: `podssh mux start` takes the flags of a node: `--pair-file`, `--client-key`, `--node-key`, `--no-e2e` and `--no-resume`

**Source:** GitHub #392 (the owner's hostile-network pass of 2026-12-07 on `v1.1.0-beta.3` at `9f6a2aa` (author Azathothas)), required item 1 and the third observation
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh mux start node://lab10 --pair-file op.json` is refused with `unknown flag '--pair-file'`. The mux works only
when the operator's part sits at the cache path of the label, so there is no supported way to point it at a pair
file. The owner saw `mux exec` take 185 to 194 ms for a command, against 1.0 to 2.3 s for a fresh connection (a
console observation; the raw timings were not kept).

## Premise

- Read: the rows of `mux` are a list of its own (`crates/podssh-cli/src/flags/mux.rs:33`): `--relay-host`,
  `--relay-addr`, `--direct` and the connection flags of `ssh`, and none of the node's. The rows of `pair-file`,
  `client-key`, `node-key` and `no-e2e` are in `crates/podssh-cli/src/flags/copy.rs:107`, and the rows of
  `no-resume` in `crates/podssh-cli/src/flags/node.rs:43`; `SshArgs::from_matches` reads them by id.
- Read: `check` refuses a connection flag outside `start` (`crates/podssh-cli/src/mux/mod.rs:322`) and
  `connection_flags` lists what counts as one (`crates/podssh-cli/src/mux/mod.rs:466`); the master's command line is
  made from `args.ssh` (`crates/podssh-cli/src/mux/unix.rs:102`), so a flag that the parser takes reaches the
  master. A mux that runs already keeps the flags of its own start, and `runs_already` names those that a later
  `start` gave and the mux did not take (`crates/podssh-cli/src/mux/mod.rs:297`).
- Not measured here: the 185 to 194 ms. UNVERIFIED.

## Approach

1. Add the five rows to `MUX_FLAGS` (the same ids and words as `ssh`'s, "start: ..."), and put them in
   `connection_flags`, so that `exec`, `check` and `stop` refuse them as they refuse the others.
2. A node's mux keeps the pair file's path in its record, so that `runs_already` can name it.
3. `mux status` (`check`) and `exec -v` print the flags that the mux took at its start.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test mux
cargo test -p podssh-cli --lib mux::
```

- `mux start --pair-file FILE node://NAME` starts a mux with no cache file; `exec` gets the command's output.
- UNVERIFIED: `mux exec` under 250 ms at p50 on the lab path.

## Done

2026-12-09, Linux x86_64. The five rows are in `crates/podssh-cli/src/flags/mux.rs`; `connection_flags` compares the
whole `SshArgs`, so `exec`, `check` and `stop` refuse them with no further code. `crates/podssh-cli/src/mux/took.rs`
names the node's flags; on Unix `start` writes `KEY.flags` (0600) beside the socket, `stop` and `list` remove it, and
`check -v` and `exec -v` say it. A key's words are never kept or shown. The Windows daemon keeps no record (its pipe
has no file beside it). Measured: `cargo test -p podssh-cli --lib` (`mux::took::tests`,
`mux::tests::the_node_flags_are_for_start_alone`), `--test mux`, `--test man_page`, `--test man_flag_parity`,
`--test flag_table`: passed. The 185 to 194 ms of the owner's pass is not measured here.

# T-1157: A neutral process title for the child that a detached run leaves, so that a monitor on the process name does not kill it

**Source:** GitHub #392 (the owner's hostile-network pass of 2026-12-07 on `v1.1.0-beta.3` at `9f6a2aa` (author Azathothas)), observation 2 and required item 2; GitHub #400, the first two rows of its table
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A monitor that kills any process whose `comm`, `exe` or argv holds `ssh` killed the mux child. The log of the monitor
reads `comm: "podssh"`, `exe: "/root/lab/agent"` and `argv: ["./agent", "--detach-child", "mux", "start",
"node://lab10", "-i"]`. The reason is the name `podssh`; a rename of the subcommand does not evade it. The owner asks
a neutral title for the holding child, and a neutral process title and argv by default (GitHub #400).

## Premise

- Read: a detached run starts this binary again by `/proc/self/exe` with the first word `--detach-child`, and sets
  only `argv[0]` to the name that started podssh (`crates/podssh-cli/src/detach/mod.rs:215`,
  `crates/podssh-cli/src/detach/child.rs:114`). `comm` is the kernel's name for the executable, and nothing in
  podssh sets it (`grep -rn PR_SET_NAME crates` finds none), so an `exe` of `agent` with a `comm` of `podssh` is
  not explained by this code. UNVERIFIED: how the owner's harness got that pair; read it first.
- Read, in PodUtils/podcrates:crates/pod-enter/src/title.rs (at `v0.88.0`): `hide` points the command line at a short
  title with `prctl(PR_SET_MM, PR_SET_MM_MAP)` and sets `comm` too. podssh does not use `pod-enter`.
- Shared code first (`AGENTS.md`): the title belongs in podcrates, in a crate that podssh can take without
  `pod-enter`'s namespaces.

## Approach

1. Take the title of `pod-enter` (`pod_enter::title::hide`) at the take of `v0.91.0`; see `## Correction`. It sets `comm`
   and the visible command line, and says what it could not do (qemu-user, a kernel with no
   `CONFIG_CHECKPOINT_RESTORE`) as a `Refused`.
2. podssh's glue: each detached child (`mux`, `--detach`, `session start`) sets a neutral title at its start (the
   default `pod-agent`; `PODSSH_TITLE` and the settings file's `Title` change it, `Title off` keeps the name), before
   its first connection. The words of its own options are not in the title.
3. `mux status` and `mux list` print the title of each mux, and `exec -v` the flags that it took (T-1156).
4. Packaging stays the packager's: the binary's own file name is not changed here.

## Decision

A title at run time, not a rename of the subcommand and not a rename of the file: the owner's monitor reads the
process name, which a title answers and a `connect` alias does not. Lost: a second binary name (a packaging choice,
and no help to a run that starts as `podssh`).

- A choice by variable, then settings file, then the default `pod-agent`; a word that is no title falls to the next
  source (a bad word must not leave a run with its old name). Lost: refusing a bad `PODSSH_TITLE` with 64 (a monitored
  host would rather run than stop); the settings file's `Title` is refused at its read, as each keyword is.
- 1 to 15 bytes of `[A-Za-z0-9._-]`: `comm` holds 15, and a space or a non-ASCII byte would make a list of processes
  ambiguous. Lost: any text.
- Linux: `pod_enter::title::hide`, then `prctl(PR_SET_NAME)` for `comm` alone if it refuses. macOS: `argv[0]` only, as
  the kernel gives no safe rewrite of the rest; the words after it stay in `ps`, and the manual says so. Windows: none.
  Lost: a hack of `environ` and `argv` memory by podssh itself (`pod-enter` is the one place that does it).
- `podssh detached status` prints `title:` from the run's record. `list` stays as it is, found by lock and pid. `mux
  list` and `mux status` stay: a mux's own title line waits for T-1156 (its `status`).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib detach
cargo test -p podssh-cli --test mux
```

- A detached child's `/proc/PID/comm` and `/proc/PID/cmdline` hold no `ssh` and no option's value; the SSH session
  still runs. UNVERIFIED: the owner's 50 ms monitor sees no ssh-like process, argv or port for a whole session.

## Correction

Premise, second bullet: wrong. Something does set `comm`: `crates/podssh-cli/src/detach/child.rs` (`unix::prepare`)
called `prctl(PR_SET_NAME, "podssh")`, so that `pgrep podssh` finds the child that `/proc/self/exe` would name `exe`.
That is the pair of the owner's log (`comm: "podssh"` with an `exe` of `agent`). The draft replaces that call by the
neutral title. A node's upgrade, `doctor` and the start of a run read `std::env::args_os()`, which a rewritten command
line changes: they read `detach::title::args_os()`, the words as the process started.

The capability is in PodUtils/podcrates `v0.91.0` and needs no new crate or COORD issue:
PodUtils/podcrates:crates/pod-enter/src/title.rs has `hide(title: &str) -> Result<Saved, Refused>`, `restore(&Saved)`, `blank_in_place`
(unsafe) and `Refused`; the crate is public as `pod_enter::title` and sets `comm` with the command line and the
environment. `pod-enter` is Linux-only (empty elsewhere) and its dependencies are `pod-core`, `pod-hostprobe`,
`pod-confine` and `pod-beneath`, so podssh takes it as a Linux target dependency. `hide` needs one thread: a detached
child calls it before its runtime starts. podssh takes it at the take of `v0.91.0` (podssh task "Take podcrates
v0.91.0"); the glue (the `pod-agent` default, `PODSSH_TITLE`, `Title off`, `mux status`) is podssh's. Not measured:
the size that `pod-enter` adds to the static binary.

## Done

2026-12-09, Linux x86_64, Rust 1.99.0, merged with the batch of 2026-12-09, after the take of podcrates `v0.91.0`:
- `crates/podssh-cli/src/detach/title.rs` (new): the title by `PODSSH_TITLE`, then the settings file's `Title`, then
  `pod-agent`; on Linux `pod_enter::title::hide`, which remaps the command line and leaves this process's own `environ`
  and arguments as they are (`std::env` reads them after), with `prctl(PR_SET_NAME)` for `comm` where it refuses;
  `title::args_os()` for the words the run started with. `child.rs`, `lock.rs`, `control.rs`, `mod.rs`, `settings.rs`
  (`Title`), the manual (`PODSSH_TITLE`, FILES), `docs/cli.md`, and `pod-enter` (Linux only) in `Cargo.toml`.
- At the merge: the `Saved` of `hide` is `Copy`, so the draft's `mem::forget` of it was a no-op that clippy refuses; the
  title is kept by not calling `restore`. Two sentences of the manual split to 25 words.
Measured: the cli lib suite (1615, `detach`'s tests among them), `--test mux`, `--test detach`, `--test detach_scope`,
`--test node_detach`, `--test man_page`, clippy `-D warnings`: passed. Not measured: the owner's 50 ms monitor sees no
ssh-like process, argv or port for a whole session.

Found by the gate's `gate (ssh)` job (COORD-184, #423): `tests/session.rs`'s `daemon_pid` found the daemon by the
words `serve` and its name in `/proc/PID/cmdline`, and the neutral title rewrites the command line and the environment.
It now reads the pid that the socket's lock holds (`NAME.sock.lock`, T-392) and checks `/proc/PID/exe`; `--test session`
8 passed here.

# T-1170: `podssh job events NAME`: JSON lines of a job's states, its child's exit and its forwards

**Source:** GitHub #399 (agent-facing events and an in-session upload and download primitive, part of `podssh up`, P2), required item 1
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`job wait` returns the status, and `--result-file` has `status`, `exit`, `signal`, `end`, `failure`, `bytes` and
`forwards`. An agent that waits for a job has no stream of events: it reads the file or scrapes the output. The owner
asks `podssh job events NAME` as JSON lines: `started`, `status`, `child_exited` with `exit_code`, and each state
change of a forward.

## Premise

- Read: `job log --follow --jsonl` gives one object for each output line and a last `end` with the state and the
  status (`crates/podssh-cli/src/job/follow.rs:116`), and the verbs of `job` are start, submit, list, log, wait, fetch
  and stop (`crates/podssh-cli/src/job/args.rs:12`).
- Read: the forwards and their states are in the result (`crates/podssh-cli/src/ssh/result.rs:44`).

## Approach

1. A subcommand `events` of `job`, built on the follow of T-485: one JSON object for each event, a `schema` field, the
   job's name, a time, and no output lines (`log` has those). It ends with the `child_exited` event and the exit code
   of the command, the same code as `job wait`.
2. The forward events come from the same tally as `--result-file`, so the two cannot disagree.
3. A broken link goes on where it stopped, as `log --follow` does; no event is sent twice.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib job::
```

- A table test of the events of a job that starts, runs, forwards and exits with 3: the lines in order, the code 3 in
  `child_exited`, and a restart of the stream with no repeat.

## Correction

`podssh job` takes `HOST ID`, not a name, so the verb is `podssh job events HOST ID`. A job holds no forward: the
forwards and their states of `crates/podssh-cli/src/ssh/result.rs:44` belong to `podssh ssh --result-file`, and the far
script of a job has none, so the stream gives no forward event (a job that forwards is not in the code). The stream
does not build on `follow` (that one carries the output) but reads `state` each second, as `queue::wait` does each 5 s.

## Done

2026-12-09, Linux x86_64. `crates/podssh-cli/src/job/events.rs`: a pure `Tracker` that gives `status`, `started`,
`child_exited` and `end` once each, and the loop over the far script's `state` with the reconnect of `wait`; the verb
in `job/args.rs` and `job/mod.rs`, the flag row, the help, the manual and `docs/cli.md`. Measured: `cargo test -p
podssh-cli --lib` (`job::events::tests`, `job::tests::events_reads_an_id_and_a_timeout`) and `cargo test -p podssh-cli
--test job_far -- events_` (`events_give_the_states_in_order_and_exit_with_the_status`, against OpenSSH's sshd):
passed.

# T-1171: A notification hook when a job reports `blocked`, and OSC 7501 emitted only when asked

**Source:** GitHub #399 (agent-facing events and an in-session upload and download primitive, part of `podssh up`, P2), required items 2 and the last line of its acceptance
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

An agent that waits for a permission is found hours later. The owner asks an optional hook on `blocked` (a webhook or
an ntfy URL) that fires in under 1 s, and a transport that emits the Program Status Protocol (OSC 7501) only when the
user asks for it.

## Premise

- Read: no hook of a job exists; `job` has `--timeout` for `wait` only (`crates/podssh-cli/src/job/args.rs:232`).
- The sequence OSC 7501 is the terminal's (Rex's); a program reports `state=blocked:kind=permission` and the terminal
  shows it. podssh passes a program's bytes through and reads none of it today.
- A webhook is an outbound connection to a URL that the user names: rule 2 of `AGENTS.md` allows one connection that
  the user asks for; the hook is such a request, and goes through `HTTPS_PROXY`.

## Approach

1. `--notify-url URL` of `job start` and `submit` (and the settings file's `Notify`): a POST of a small JSON object,
   or ntfy's text form for an `ntfy` URL, once for each `blocked` event of T-1170, with a time limit of 5 s and a
   retry once. The URL's credentials are never printed; a failure is one line.
2. `blocked` comes from OSC 7501 in the job's output, read by the job's far script only when the job asked for it
   (`--status-protocol`); the bytes are passed through unchanged, and no other sequence is read.
3. The transport emits OSC 7501 to the client's terminal only with `--status-protocol` too.

## Decision

The two flags go on `podssh job events`, not on `start` and `submit`. `start` and `submit` print the ID and return, so
no process of podssh stays to see the job block; a hook fired from the far host would need `curl` there, which no
rule lets podssh assume (rule 1 of `AGENTS.md`). The client that watches is the one that posts. The far script reads
OSC 7501 only at `state ID osc`, asked by `events --status-protocol`, so that a job that did not ask is never read.
Lost: a hook on a job that nobody watches; `podssh job events --notify-url ... --status-protocol` runs under `--detach`
or in a mux of the user's own for that. The settings file's `Notify` key is not made (a URL with a token in a
settings file is a second place for a secret); say so before adding it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib job::
```

- A stand-in webhook receives the `blocked` event in under 1 s on a loopback test; a failing hook is one line and the
  job goes on; without `--status-protocol` no byte of the output is read as a status.

## Correction

"The transport emits OSC 7501 to the client's terminal" has no transport of a job's output to a terminal here: `events`
writes JSON on stdout. The draft emits the sequence to stderr when it is a terminal, only with `--status-protocol`,
when the job enters or leaves `blocked`. A sequence passed through `podssh ssh` session bytes is not changed, and no
flag to emit one there exists. Whether Rex's terminal wants `kind=permission`: the far script does not parse the
kind, so the sequence has `state=blocked` alone. UNVERIFIED against that terminal.

## Done

2026-12-09, Linux x86_64. `crates/podssh-cli/src/job/notify.rs` (the checks of the URL, the body, the scrub of a
failure, the POST with its second try), `blocked_osc` in `crates/podssh-cli/src/job/far.sh`, the flags
`--status-protocol` and `--notify-url` of `events`, the loop in `job/events.rs`, the manual and `docs/cli.md`.
Measured: `cargo test -p podssh-cli --lib` (`job::notify::tests`, `job::events::tests`) and `cargo test -p
podssh-cli --test job_far -- blocked_` (`a_blocked_job_is_told_by_the_protocol_alone_and_posts_its_hook`, a stand-in
webhook on loopback): passed. The time under 1 s is not asserted (the far read is each second). The URL in argv is
T-1186.

# T-1132: Starts of one mux at once give 255; `status` reads no Host block; health's flag conflict after its file; three texts

**Source:** the second outside black-box pass of 2026-12-04 (a debug build of `25d667a`, the documents alone), findings 6, 9, 15, 17, 19 and the second half of 20
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Each was reproduced twice by the outside pass, against OpenSSH's sshd on loopback (aliases `lh` and `lh2` in ssh_config:
HostName 127.0.0.1, Port 22222):

- Finding 6: two or three `podssh mux start --direct m2` at once: one exits 0, each other says `podssh: ControlMaster:
  .../mux/m2.sock: a program listens on it already` and exits 255. The manual says that start of a mux that runs says
  so in one line and returns 0 at once; 255 is documented for a connection or a login that failed.
- Finding 9: `podssh status lh` gives `"host":{"key_types":[],"known":false,"name":"lh"}` where known_hosts holds
  `[127.0.0.1]:22222`; `status 127.0.0.1:22222` gives known: true. The manual says the destination is read as podssh
  ssh reads it.
- Finding 15: `podssh cp --help` and the manual's Examples of cp start mid-sentence ("or podssh itself on that channel: a
  copy to the node's sshd..."), and no example copies a file up or down.
- Finding 17: `podssh health --policy BADFILE --preflight` gives 78 (the file) before the 64 of the two flags; with a
  file that loads, 64 comes as documented.
- Finding 19: with `--direct`, the warning of a changed host key still says "The relay, or anything between you and the
  server, could be the one doing it."
- Finding 20, second half: scp onto a file that is there gives it the source's mode (600 became 640); OpenSSH's scp
  without -p keeps the existing file's mode. This follows cp's documented rule, but the scp section does not say it.

## Premise

Read at `25d667a`:

- `podssh mux start` on Unix looks for a master that answers (`place::find`, then `alive`), and only then runs `podssh
  ssh -f -M -N -S SOCKET` (`crates/podssh-cli/src/mux/unix.rs`, lines 28 to 46 at `25d667a`). The master makes its
  socket before it connects (`be_master` in `crates/podssh-cli/src/ssh/control_unix.rs`, line 99 at `25d667a`, through
  `crate::pipe::listen::control_socket`), and serves it only once connected. A second start in that window finds the
  socket, gets no hello within `ASK_WAIT`, runs its own master, and the bind's `stale` check finds a socket that accepts:
  "a program listens on it already" (`crates/podssh-cli/src/pipe/listen.rs`, line 270 at `25d667a`), which `be_master`
  maps to 255.
- `podssh status`'s `destination` parses the word with `parse_hop` and looks it up under `host_name(hop.host,
  hop.port)` in the default files only (`crates/podssh-cli/src/status.rs`, lines 237 to 248 at `25d667a`): no
  ssh_config, so no HostName, Port, HostKeyAlias or UserKnownHostsFile.
- The examples of each verb's help are the manual's EXAMPLES whose command runs that verb, in order (the selection is
  `pod-manual`'s, PodUtils/podcrates); the manual's only `podssh cp` example is the carrier's, worded as a sequel of the
  one before it (`crates/podssh-cli/src/man/examples.rs`, line 274 at `25d667a`); scp's only one says "with the same
  file" (line 259 at `25d667a`).
- `podssh health` resolves the command line, which loads the file of `--policy` (78, `crate::policy::load` in
  `crates/podssh-cli/src/ssh/resolve.rs`, line 130 at `25d667a`), before it refuses `--policy` with `--preflight`
  (`crates/podssh-cli/src/health/mod.rs`, line 131 at `25d667a`).
- The changed key's warning is one text for each road (`changed_message`, `crates/podssh-ssh/src/hostkey.rs`, line 372
  at `25d667a`); `hostkey::Policy` knows no road.
- The SCP section of the manual says nothing of the mode of a file that is there (`crates/podssh-cli/src/man/notes.rs`,
  line 209 at `25d667a`).

## Approach

1. Finding 6. Each `start` of a host takes a turn before it looks for a master: an exclusive lock of `KEY.lock` beside
   the socket (`crates/podssh-cli/src/mux/turn.rs:73`), held through the master's start and the host's file
   (`crates/podssh-cli/src/mux/unix.rs:27`, `crates/podssh-cli/src/mux/unix.rs:101`). The next start waits for it, then
   finds the master and says the documented line with 0. The child of `-f` takes none: its parent holds it. The open,
   the pid and the try are `node_install::lock::try_hold`'s; the holder removes the file before it lets the lock go,
   and a waiter whose lock's file is no longer named tries again (`detach::lock::still_named`, now `pub(crate)`,
   `crates/podssh-cli/src/detach/lock.rs:163`), so no file stays and two starts never hold two files of one name.
2. Finding 9. `status` resolves the destination as `podssh ssh` does (`resolve_or_refuse` of an `SshArgs` with the word
   and `-N`), and looks the key up under `podssh_ssh::run::hop_key_name` (now `pub`) in the resolved
   `UserKnownHostsFile` and `GlobalKnownHostsFile` (`crates/podssh-cli/src/status.rs:259`). A line of ssh_config that
   cannot be used is 78, as for `podssh ssh`. It still opens no connection and asks no DNS: `resolve` reads files
   only.
3. Finding 15. Two basic examples of cp (a file up and one down; a tree up) and one of scp come first
   (`crates/podssh-cli/src/man/examples.rs:52`); the carrier's example and scp's node example are worded to stand alone
   (`crates/podssh-cli/src/man/examples.rs:292`). Manual text only: cp's code is T-1128's and T-1129's.
4. Finding 17. The conflict of `--policy` and `--preflight` is refused before anything reads a file
   (`crates/podssh-cli/src/health/mod.rs:119`).
5. Finding 19. `Options::direct_road`, set by `resolve` for `--direct` (`crates/podssh-cli/src/ssh/resolve.rs:394`) and
   by `tries` for the direct road after the relay hosts (`crates/podssh-cli/src/ssh/tries.rs:71`), reaches
   `hostkey::Policy::direct_road` (`crates/podssh-ssh/src/run.rs:377`); the warning then says "Anything between you and
   the server could be the one doing it." (`crates/podssh-ssh/src/hostkey_changed.rs:13`). The warning moved to its own
   file, as `hostkey.rs` would pass 500 lines.
6. Finding 20. The SCP section says that a file that is there takes the source's permission bits, as with podssh cp,
   where OpenSSH's scp without -p keeps its mode (`crates/podssh-cli/src/man/notes.rs:254`). No behaviour changes.
7. The manual: the mux's "STARTS AT ONCE" paragraph (`man/notes_mux.rs`), the 75 and 255 rows of EXIT STATUS for `mux
   start` (`man/data.rs`), status's paragraph (`crates/podssh-cli/src/man/notes.rs:327`); `docs/cli.md` ("`podssh mux`"
   and "`podssh status`").

## Decision

2026-12-04.

- Finding 6, how: a lock of the start, not a check after the bind. The bind's refusal is said by `podssh ssh`'s log
  before `start` sees the code, so a check after it would print two lines; and the winner may still be connecting when
  the loser's bind fails, so a check then finds no answer. Alternatives that lost: (1) the master binds only after its
  login, as OpenSSH does: a change of T-039's master for each `-M`, where `-L`'s rule (bind before anything connects,
  the bind is the probe, rule 2 of `AGENTS.md`) holds; (2) a poll of the socket for a hello until the winner's start
  ends: the loser cannot tell a slow login from a program that is no mux; (3) one lock for the whole directory: a start
  that waits at a password prompt would hold every other host's start.
- Finding 6, the bound: 120 s, then one line that names the holder's pid and the lock, and 75 (`EX_TEMPFAIL`), as
  `--detach` gives 75 for a name that runs: a later try can work. The first start can wait at a prompt or a relay's
  failover, and a start that waits silently for ever breaks rule 4 of section 6.
- Finding 6, a socket held by a program that is no mux: its refusal stays, 255 with its line, as `podssh ssh -M` gives
  it; the manual's mux paragraph and the 255 row now say it. 69 lost: `start` is `podssh ssh -M` here, whose failures
  of the master are 255, and a code of its own would make `mux start`'s 255 row and `ssh -M`'s differ for one fault.
- Finding 6 on Windows: the daemon makes its pipe's first instance before it connects too
  (win_daemon.rs (removed since), `serve`), so the same race is likely there. Not drafted: no Windows run
  here to prove it. The lead decides whether it is a part of this entry or one of its own.
- Finding 9: the whole resolve, not a second reader of ssh_config: one place decides HostName, Port, HostKeyAlias and
  the files, as AGENTS.md's "Shared code first" asks within podssh too.
- Finding 19: a flag of the road in `Options`, worded only for the direct road; other roads keep "The relay, or anything
  between": a node's road has the relay in it, and the others have their own party between (Cloudflare's edge, Tor),
  which the words "anything between" cover.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test mux
cargo test -p podssh-cli --test status
cargo test -p podssh-cli --test health
cargo test -p podssh-cli --lib mux:: man:: status
cargo test -p podssh-ssh --lib hostkey
cargo test -p podssh-ssh --test known_hosts
cargo test -p podssh-cli --test man_page --test man_flag_parity
```

## Done

2026-12-09, merged from the draft of 2026-12-04 (Linux x86_64, Rust 1.99.0):

- `cargo test -p podssh-cli --test mux`: 7 passed, with `starts_at_once_give_one_master_and_each_gives_0` beside
  T-1130's `a_full_stdout_gives_74_where_the_command_gave_0` (the two drafts replaced one place of the file; both
  tests stay). `--test status`: 14 passed. `--test health`: 9 passed. `--lib` (with `mux::turn`, `man::` and
  `status`): 1555 passed. `cargo test -p podssh-ssh --lib hostkey`: 5 passed; `--test known_hosts`: 18 passed.
  `cargo test -p podssh-cli --test man_page --test man_flag_parity`: 12 and 7 passed.
- The checks that the draft asked for: `podssh_ssh::run::hop_key_name` is reached from `podssh-cli` (it builds);
  the status test's `HOME` gives `~/.ssh/config` and `Port nonsense` is 78 (its test passed); the new sentences keep
  the rule of 25 words (`man::`); `llms.txt` and `llms-full.txt` written again; `cargo todo remap` of each edited
  file. The remap read some unchanged lines of `docs/cli.md` as changed; those citations moved by hand, by a line
  diff of the file, and the changed key's warning of `TODO/ssh.md` now cites
  `crates/podssh-ssh/src/hostkey_changed.rs:21-47`.
- Repaired at the merge: the direct road's test in `crates/podssh-cli/src/ssh/tries.rs:71` took each reach of the relay
  transport with no relay leg for the direct road. The split HTTP road (through the relay's host) and a forwarder
  after the relays have no relay leg either. It now asks `then_direct` too, so a run that cannot take the direct road
  keeps "The relay, or anything between". Where `then_direct` holds, the HTTP road and a forwarder still read as
  direct: the words "Anything between you and the server" stay true there, but name no relay. A flag of the road in
  `Reached` would tell them apart; it touches each road's constructor (about 30 files), so it is left for an entry.
- Not repaired: the same race of two starts on Windows, whose daemon makes its pipe's first instance before it
  connects (win_daemon.rs (removed since)). No Windows run here; an entry of its own.
- The planted defects wait for the release checks (Q88).

# T-1182: Two starts of one mux at once on Windows: the second exits 69 where Unix gives 0

**Source:** the merge of T-1132 on 2026-12-09 (a finding of the review)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Two `podssh mux start` of one host at once on Windows: the second's `pid_of` gets no answer from the daemon that the
first started, which made its pipe's first instance but serves it only once connected. The second starts a daemon of its
own, whose `Listener::first` fails with "a pipe of that name is there already", exit 69. The manual says one line and 0.

## Premise

- Read: win_client.rs (removed since) (`start`): `pid_of` at win_client.rs (removed since), then
  `detach::start` at win_client.rs (removed since),
  with no turn around them.
- Read: `crates/podssh-cli/src/mux/turn.rs:73` (`take`): the turn of Unix, `KEY.lock` beside the socket for the whole start
  (T-1132).

## Approach

1. In `win_client.rs::start`, take `mux::turn::take` on the pipe's key in the cache directory before `pid_of`, and hold it
   through `detach::start` until the child says ready, so that the next start finds the daemon and gives 0.
2. A Windows test in CI like `starts_at_once_give_one_master_and_each_gives_0` of `tests/mux.rs`.

## Prove

Windows CI (`cargo test -p podssh-cli --lib mux::turn` (Windows and Linux)): two starts at once each give 0 and one daemon runs.

## Done

2026-12-09: `cargo test -p podssh-cli --lib mux::` and `--test mux` passed on Linux x86_64, and clippy for
`x86_64-pc-windows-gnu` (`--all-targets -p podssh-cli`) is clean; Windows CI runs the turn's tests.

- `crates/podssh-cli/src/mux/turn.rs` is for both systems now (`flock(2)` on Unix, `LockFileEx` through `pod-core`
  on Windows); `wait` moved there from `unix.rs`. On Windows the file stays: a file removed while a waiter opens it
  could give two starts a turn; no pid is read there (the lock's byte is locked).
- `win_client.rs::start` takes the turn on `KEY.pipe` in the first private `mux` directory of the cache before
  `pid_of`, and holds it through `detach::start` (it waits for the child's ready). No directory: the start goes on
  with no turn, said at `-v`.
- Tests: `mux::turn::tests::starts_at_once_start_one_daemon_and_the_others_find_it` (both systems, so Windows CI
  runs it), `a_second_start_waits_for_the_first_and_no_file_stays`. A process test on Windows needs the SSH
  harness of `tests/mux.rs` (Unix only, `libc`) ported; the threads of the lib test stand for the processes.
- The manual's note `STARTS AT ONCE` and `docs/cli.md` no longer say Unix only.

# T-1186: The hook's URL of `job events` from a file or a variable, never only in argv

**Source:** the merge of T-1171 on 2026-12-09 (the lead's review)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh job events --notify-url URL` takes the URL in argv, where `ps` shows it to each user of the host. A webhook's
path and an ntfy topic are secrets: whoever reads one can post to it, or read the topic.

## Premise

- Read: `crates/podssh-cli/src/job/notify.rs` checks and scrubs the URL in lines, but the URL comes from argv
  (`crates/podssh-cli/src/job/args.rs`).
- The rule of the repository: a credential never goes in argv; podssh reads a secret from a file (`--ts-auth-key-file`).

## Approach

1. `--notify-url-file FILE` (the URL on the first line, the file's mode checked as a key's) and `PODSSH_NOTIFY_URL`;
   `--notify-url` stays and the manual says that argv shows it.
2. A table test of the three sources and their refusals.

## Prove

`cargo test -p podssh-cli --lib job::notify`: each source gives the URL; a file readable by others is refused.

## Done

2026-12-09 (merged by the lead; drafted by a worker). `--notify-url-file FILE` (the first line is the URL; read by
`crate::secret_file::read`, the reader of every secret file: a regular file of the user, `mode & 0o077 == 0`, no link)
and `PODSSH_NOTIFY_URL` (counts only with `--status-protocol`, being ambient). Precedence: the flag, the file, the
variable (`notify::resolve`, called by `run_job`); the two flags together are 64; a refused file, an empty file, a bad
URL of the file or the variable are 78 and name the flag, the file or the variable, never the URL. The flag table, the
manual (notes and ENVIRONMENT fact) and `docs/cli.md` say that argv shows `--notify-url`. At the merge the lead gave
the test's table a type alias (clippy's `type_complexity`).

- `cargo test -p podssh-cli --lib job::`: 40 passed, among them
  `job::notify::tests::the_url_comes_from_the_flag_the_file_or_the_variable` and
  `job::tests::the_hook_and_the_protocol_are_for_events_and_go_together`.
- `--test flag_table` 9, `--test man_page` 12, `--test man_flag_parity` 7, `--test man_json` 4, `--test io_error_lines`
  6, `--test job_queue` 3: passed. clippy `-D warnings` of the workspace's packages and `cargo fmt --check`: clean.
- Waits for T-251: a planted defect (a file of mode 0644 taken) in the build image.

# T-1190: The job tests' harness ends the user's own tmux server when the suite runs inside tmux

**Source:** the whole suite on a test machine of the fleet (#407), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The suite at `f0acfb7` ran in a tmux session on the test machine and stopped at `job_far`'s
`two_jobs_run_and_a_stop_of_one_leaves_the_other`: tmux's server, cargo and the run's script ended at that test, with no
result after it. The harness's `kill-server` reached the user's server, not the far host's.

## Premise

- Read: `crates/podssh-cli/tests/job_harness/mod.rs:96-103` (`Drop for Far`) and `has_session` ran tmux with
  `TMUX_TMPDIR` set but `TMUX` kept from the test's environment. Inside a tmux session `TMUX` names that server's
  socket, and tmux takes it before `TMUX_TMPDIR`; the far shell itself clears its environment
  (`crates/podssh-cli/tests/ssh_harness/shell.rs:39`), so only the harness's own calls reached out.

## Approach

1. One helper, `far_tmux`, for each tmux call of the harness: `TMUX_TMPDIR` the far home, `TMUX` and `TMUX_PANE` removed.
2. The planted defect is the old call: a tmux server of the test's own, with `TMUX` naming it, must survive `job_far`.

## Prove

`TMUX=<socket of a server started for the test> cargo test -p podssh-cli --test job_far`: the server still answers
`has-session` after the run.

## Done

2026-12-09: `far_tmux` in `crates/podssh-cli/tests/job_harness/mod.rs` builds each tmux call of the harness with
`TMUX_TMPDIR` the far home and `TMUX`, `TMUX_PANE` removed. With a tmux server of the test's own and `TMUX` naming
it, `cargo test -p podssh-cli --test job_far` left that server answering `has-session`; the planted old harness
(`HEAD~1`'s file) ended it at `two_jobs_run_and_a_stop_of_one_leaves_the_other`. The test of tmux passed; three tests
of jobs with no tmux fail on this host alone, by its guard on `rm` ("to remove ..."), as before.

# T-1225: The lines and leftovers of `mux`, `job`, `detached` and `session` from the sixth outside pass

**Source:** the sixth outside black-box pass of T-809 (a tester with a debug binary of `main` at `5ba2419`, the documents alone, against OpenSSH's sshd on the loopback), 2026-12-09
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. `mux start -p 22002` while a mux of the same host as typed runs (to 22001): "runs already ... took none of the
   connection flags", exit 0; the line does not name `-p` (it names `-L`), and the next `mux exec` reaches 22001.
2. `job` of a job whose tmux session was killed: "lost: no status, and nothing runs it, as after a restart of the host"; the
   cause is a guess.
3. `detached stop` of a run with `--restart` lists it "ended, exit 0" after SIGTERM; without `--restart`, `ended: -`,
   `exit: -`, as the manual says of a killed run.
4. The manual: `detached status` prints `title: pod-agent`, and each background podssh shows as `pod-agent` in `ps`.
5. The manual: the log of `--detach --detach-name NAME` is `detached/VERB-PID.log`, not `NAME.log`.
6. Leftovers: `sessions/NAME.sock.lock` stays after each `session start` that ended; `detached/*.json`, `*.lock` and
   `*.log` gather with no prune; a mux master killed with `-9` leaves `KEY.sock` and `KEY.host` until a later `list`, and
   `mux stop` of it does not remove them.

## Premise

- UNVERIFIED: each as the tester saw it at `5ba2419`.

## Approach

Each item: the true line or behaviour, the manual's sentence, or the removal of what is left; a test where they share a rule.

## Decision

- **Item 1.** `-p` is named, with the running mux's port from `KEY.flags` (`-p` joins the node's flags in `mux/took.rs`, so
  `start` keeps it); where the file holds none the line says "the port of its own start". The same port is not named.
  Lost: asking the master for its port (the control protocol has no such message), and refusing the start (the entry
  says to keep the mux that is used).
- **Item 3.** Keep the exit 0 and say so in the manual. The supervisor of `--restart` ends by its own code on a stop,
  and writes `ended` and `exit 0`, which is true of it; a killed run writes none. Lost: recording a "stopped" mark (a new
  field in the record, in `list`'s state and in `--json`), and writing no `exit` for a stop (it would drop the time of the
  end, which `status` can give).
- **Item 6, `sessions/NAME.sock.lock`.** The daemon removes the file as it ends, on Unix, while it holds the lock; each
  start checks after its lock that the path still names the file that it holds (device and inode), and tries again, 4
  times, else refuses. That closes the race that T-1068 kept the file for. Windows and a killed daemon keep the file.
  Lost: leaving the file and saying so (the tester's leftover stays).
- **Item 6, `mux stop`.** A socket that refuses the connection (`ConnectionRefused`, so no process listens) is removed
  with `KEY.host` and `KEY.flags`, and the line says so; the exit stays 255, as for a mux that is not there. A timeout is
  never swept: a busy master may be alive. A path that is no socket is left.
- **Item 6, `detached/`.** A removal exists: `log::sweep` at each start of a run in the background removes each file
  older than 30 days whose run runs no more, and FILES says so. The manual of `detached` now says it too. No `prune`
  verb: the files that the tester saw were young. Lost: `detached prune`, a new verb, flag rows and a manual page for
  what a start does.

## Prove

`cargo test -p podssh-cli` of the targets of `mux`, `job`, `detached` and `session`.

## Correction

- UNVERIFIED by a build; read in the code at `e2ece038`:
- Item 1: the line named "the connection flags" for `-p`, as the tester says; and the mux does not know its port, so
  the line could not say which one it runs for. Both are changed (Decision).
- Item 2: right; `queue::lost_line` guessed "as after a restart of the host". `fetch::lost_line` already had no cause.
- Item 3: right, as the code writes `ended` and `exit` in `lock::ended` on the supervisor's own exit after a stop.
- Item 4: wrong in part. `PODSSH_TITLE` (`man/facts/title.rs`) and the settings already say the process name, and
  `detached` is named there; only the notes of `detached` lacked it, and `status`'s `title` line.
- Item 5: wrong in part. FILES and `ssh`'s notes say `VERB-PID.log`; no text says `NAME.log`. The notes of `detached` and
  `--detach-name` named no log, so the notes of `detached` now say it.
- Item 6: `detached/` has a prune already (`log::sweep`, 30 days, in FILES); the rest is as seen. The session lock's
  manual and `docs/cli.md` said that podssh never removes the file; changed with the code.

## Done

2026-12-09, Linux x86_64. 1. `mux start` names `-p` among the flags it did not take, and says the port the running mux
serves. 2. `job`'s lost line states no cause: "it left no status, and nothing runs it". 3. `detached stop` of a run with
`--restart` keeps `ended, exit 0`, which is the supervisor's own end, and the manual says so (the Decision). 4 and 5. The
manual (Corrections: the title and the log's name were said). 6. A session's `NAME.sock.lock` is removed by the daemon that
ends while it holds it, each start checking that the path names the file it holds (device and inode); `mux stop` of a
master that does not answer removes its stale socket, `.host` and `.flags`; the records of `detached/` already go after
30 days. `cargo test -p podssh-cli --lib` (1667 passed), `--test mux` (7), `job` (4), `detach` (9), `job_far` (10 of 13:
the 3 of T-1226 fail here as on `origin/main`), `session` (7 of 8: the one of COORD-184, #423, fails as on `origin/main`);
clippy and fmt of the gate clean. Live, against OpenSSH's `sshd` on the loopback: a `mux start`, its master killed with `-9`, then `mux stop`: "the master of root@127.0.0.1 was gone; its stale files are removed", 255, and no `.sock`, `.host` or `.flags` left. Not proved: Windows (`win_client.rs`), which the next gate run tells.

# T-1226: Three tests of `job_far` fail on the second lead's container: the stop's `rm -rf` of the job's directory fails

**Source:** the second lead's run of `cargo test -p podssh-cli --test job_far` at `origin/main` (`e2ece03`), 2026-12-09; they pass in `gate (ssh)` of CI
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`a_pid_file_that_names_another_process_never_gets_it_signalled`, `with_no_setsid_a_stop_ends_the_command_and_the_server_lives`
and `with_no_tmux_two_jobs_run_and_a_stop_of_one_leaves_the_other` fail each run on this host (a cloud container, as root):
`job stop` ends 255 with "a@127.0.0.1:PORT: to remove .../far/.podssh/jobs/ID" (far.sh's "failed to remove"). They pass in
`gate (ssh)`, so the fault is of a host where the timing or the file system differs, and a user's host can be one.

## Premise

- Corrected below: the cause is not a race in `far.sh`.

## Approach

1. Find the cause on this host: run the stop by hand with `sh -x` of the far script, and list what `$d` holds when `rm`
   fails.
2. Wait for the runner to end (its pid) before the removal, or remove again a bounded number of times; the line says what
   was left if it still fails.
3. The three tests pass 20 runs in a row here.

## Prove

`cargo test -p podssh-cli --test job_far` on this host, 20 runs.

## Correction

2026-12-09: no defect of podssh. The far host of these tests is a directory of links to tools that
`job_harness::bin_of` finds on `PATH` (`crates/podssh-cli/tests/job_harness/mod.rs:63`). In this hosted session the
first `rm` on `PATH` is the session's own guard, a stand-in that checks each removal before it runs the next `rm`
(`which -a rm`: the guard first, then `/usr/bin/rm`). The far script's `rm -rf "$d"` of a job's directory meets the
guard, which refuses it, so `job stop` says "failed to remove". The same three tests pass in CI's `gate (ssh)`, where
`rm` is the system's. A test of podssh that runs `rm` through a guard of the host is not a fault of podssh's script, and
the run without the guard was not made: changing the session's `PATH` to go round its own check is not this session's
to do. `docs/development.md` (the notes of a Claude Code cloud session) says so, so that a later session reads these
three failures there for what they are.

## Done

2026-12-09. The cause found and written (the Correction); `docs/development.md` says it for each hosted session. The
three tests pass in `gate (ssh)` of CI (runs 48314105142 and 48330194286 list no failure of `job_far` there).


# T-1229: `podssh forward open` to a macOS (BSD) host says that no process listens, where one does

**Source:** the `macos` job of the gate on `gate/5ba2419` (run 48330194286, job 148399087172), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`forward_open_session::the_list_of_a_real_host_holds_the_port_of_a_listener_here` on macOS: "127.0.0.1: no process
listens on a TCP port that this login can see", with a listener on the port. The line is not true: podssh could not read
the host's listeners.

## Premise

- Read: the far probe (`crates/podssh-cli/src/forward_open/probe.rs:35`) reads `/proc/net/tcp`, then `ss -ltnp`, then
  `netstat -ltn`; macOS has neither of the first two, and BSD's `netstat` takes no `-ltn` (its `-l` is another flag), so
  no row is read, and `show` (`crates/podssh-cli/src/forward_open/mod.rs:313`) says that nothing listens.

## Approach

1. A BSD form: `netstat -an -p tcp` (macOS, FreeBSD), its rows in the state LISTEN, an address `A.B.C.D.PORT`, `*.PORT`
   or an IPv6 one with its port after the last dot; a table test of real rows of macOS's `netstat`.
2. The probe says which source it read; where none was read, or none gave a row it could parse, the line says that
   podssh could read no list of listeners on HOST, and why, not that none listens.

## Decision

- The BSD form is chosen where `uname -s` says Darwin, `*BSD` or DragonFly, and also where `netstat -ltn` printed no
  `LISTEN` (a host with no `uname`, or a BSD whose name is another). Lost: always running both forms (net-tools' `netstat` on Linux
  reads `-p` otherwise, and its listeners were read already);
  only `uname` (a host whose `uname` is missing or says something else would still read nothing).
- A row of the BSD section in Linux's `ADDR:PORT` form is read too, so that a `netstat` that took the BSD flags and
  wrote its own form still gives its ports.
- `*` of a `tcp6` row is IPv6's any address (forwarded to `::1`); of `tcp4` and `tcp46` IPv4's (to `127.0.0.1`,
  which a `tcp46` socket takes).
- "Nothing listens" is said only where a source printed a line and no row of `LISTEN` failed to parse. Else the
  exit is 69 with "podssh could read no list of its listening ports: WHY" (no source; the sources that printed no
  line; or N rows that did not parse). Lost: keeping exit 0 with another line (a script could not tell a host where
  nothing listens from one podssh could not read). The check sits with the others of the probe
  (`probe::unread`), so that `show` keeps one meaning for an empty list.

## Prove

`cargo test -p podssh-cli --lib forward_open`; the gate's `macos` job passes `forward_open_session`.

## Done

Partial, 2026-12-09, Linux x86_64: the form of BSD of `netstat` and its parser, with a table of rows of macOS and FreeBSD; an unread list exits 69 with what was not read, and "no process listens" is said only of a list that was read. `cargo test -p podssh-cli --lib` (1683 passed), `--test forward_open_session` (2), `job` (4), `job_queue` (3), `man_page` (12); `job_far` 10 of 13 here, its 3 of T-1226 behind the session's guard; clippy and fmt of the gate clean. Waits: the gate's `macos` job (`forward_open_session` on a real BSD `netstat`).

2026-12-09, closed: the `macos` job of the gate of `main` at `0f6721b` (run 48378671539, which holds `4ab9b50`) passed
`forward_open_session` 2 of 2, `the_list_of_a_real_host_holds_the_port_of_a_listener_here` (BSD's `netstat -an -p tcp`)
among them; the job passed whole.

# T-1230: `podssh job events` on a macOS host says a job that ended with 3 is lost

**Source:** the `macos` job of the gate on `gate/5ba2419` (run 48330194286, job 148399087172), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`job_far::events_give_the_states_in_order_and_exit_with_the_status` on macOS: "job ID on a@127.0.0.1:PORT is lost: no
status, and nothing runs it", exit 255, where the job ended with 3 (the test wants 3).

## Premise

- UNVERIFIED: the far script (`crates/podssh-cli/src/job/far.sh`) or the runner of `events` uses a tool or a form that
  BSD's userland lacks or reads otherwise (`stat`, `date`, `ps -o`, `kill -0` of a group, `sed -i`), so the status
  is not written or not found, and the job reads as lost.

## Approach

1. Find which step: the job's directory and its `status` on macOS (the gate's logs, or a run in Actions with the
   directory printed on failure).
2. A POSIX form that both userlands take; a test of the far script's own parts where it can run here.

## Decision

- The fix is in the far script's `state_of`, not in each client: one place, and each reader of `state` (`wait`,
  `events`, `log --follow`, `list`, `stop`) gets it.
- A lost job's `state` answer carries `saw FILES state=WORD` after its three words, which each client's
  `parse_state` already ignores; the clients print it as a second line (information) under the one error line, so
  a lost job on a host podssh cannot reach tells why. Lost: listing with `ls` (a tool the script would have to probe;
  the glob of sh needs none).
- Each form of `far.sh` and `far_notmux.sh` was read against BSD's userland: no `stat -c`, `date +%N`, `sed -i`,
  `ps -o`, `readlink -f`, `head -c`, `mktemp` or `timeout`; `tail -c +N`, `wc -c` (its blanks are read away),
  `tr`, `kill -0`, `kill -TERM 0` and `nohup` are POSIX and BSD's take them; `setsid` and `/proc` are probed with a
  path for their lack (`away`, `loose`, `leads`, `mine`, `hint`). So no form was changed for BSD.

## Prove

The gate's `macos` job passes `job_far`.

## Correction

The Premise is wrong, on a reading of the code (2026-12-09): no form of the far script is one that BSD lacks (the
Decision lists each). The log of the failed job (run 48330194286) shows the `lost` 2.4 s after the start of a job of
`sleep 2; exit 3`, that is at the job's end, while each other test of `job_far` with no tmux (stop, follow, two jobs,
no setsid) passed on the same macOS: the runner works there. The cause is a race in `state_of`
(`crates/podssh-cli/src/job/far.sh:89`): it looks for `status` first, and asks whether the runner runs after; the
runner writes `status` and ends between the two looks, so the job reads as lost. Each look forks (`cat`, `kind_of`,
`cat pid`), and a fork on macOS is slow, so the window is wide there; it is there on Linux too. Measured here with
dash, a stand-in runner that writes `status` and ends at 0.3 s and a reader of `state` in a tight loop: the script of
`origin/main` read `lost` in 24 of 60 rounds, the new one in 0 of 60. That macOS's failure is this race is a
hypothesis until its `macos` job passes; if it fails again, the line under the error now says what the job's
directory held.

## Done

Partial, 2026-12-09, Linux x86_64: `state_of` looks for `status` again after the runner was not found, which closes a race on each host (the Correction: 24 lost reads in 60 rounds before, 0 after, measured with dash); a lost job's line now says what its directory held. `cargo test -p podssh-cli --lib` (1683 passed), `--test forward_open_session` (2), `job` (4), `job_queue` (3), `man_page` (12); `job_far` 10 of 13 here, its 3 of T-1226 behind the session's guard; clippy and fmt of the gate clean. Waits: the gate's `macos` job (`job_far::events_give_the_states_in_order_and_exit_with_the_status`).

2026-12-09, closed: the `macos` job of the gate of `main` at `0f6721b` (run 48378671539, which holds `4ab9b50`) passed
`job_far` 13 of 13, `events_give_the_states_in_order_and_exit_with_the_status` among them; the job passed whole.

# T-1241: `forward open` parses `/proc/net/tcp` itself, where `pod_hostprobe::net::listen` parses it

**Source:** podcrates `v0.92.0` (PodUtils/podcrates#328, COORD-183 of podcrates, section "podssh"; its notes, PodUtils/podcrates:docs/releases/v0.92.0.md), at its take, 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** blocked

## Problem

podssh keeps its own parser of the far host's `/proc/net/tcp` and `tcp6` rows; podcrates' `pod_hostprobe::net::listen::{parse, parse_with}` (PodUtils/podcrates@T-3691, PodUtils/podssh#406 ask 1) parses them for each project (the owner's ruling "Shared code first").

## Premise

`crates/podssh-cli/src/forward_open/probe.rs:131` (`proc_address`) and `:158` (`proc_row`) read the rows that the far script prints.

## Approach

Parse the rows with `listen::parse_with`; keep the parsers of `ss` and BSD's `netstat` (T-1229), which the crate does not read. The words of a listener and of an unread list stay.

## Prove

`cargo test -p podssh-cli --lib forward_open`; `--test forward_open_session`.

## Blocker

podcrates: COORD-188 (#427). `pod-hostprobe` builds on Linux alone at `v0.92.0`, and `forward open` reads a far host's
rows on a client of any OS: the crate's parser in a Linux build only would leave two copies of one format. A draft that
takes it on Linux (`draft/w-t1241`, `4dc07064`) waits for the parser on each OS.

# T-1293: `mux exec` on Windows hangs when a command reads and writes much at once

**Source:** GitHub #455 (2026-12-24), need S1
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh mux exec HOST cat` with 3 MB on stdin never ends on Windows. 1 MB passes, and 3 MB in one direction
passes. A pipe such as `tar c . | podssh mux exec HOST gzip` can stop with no message.

## Premise

- The client awaits the write of a stdin frame inside a `select!` arm, so it reads no answer while the pipe is
  full (win_client.rs (removed since)).
- The daemon is the mirror image: it awaits the write of a stdout frame, so it reads no stdin frame
  (win_exec.rs (removed since)).

## Approach

Stdin is a future of its own, polled beside the answers, on each side that writes. In the new engine the client
of `exec` is one code for Linux and Windows (`crates/podssh-cli/src/mux/frame.rs` gives the frames), so most of the test runs on Linux.

## Prove

A test with a time limit sends 3 MB and then 64 MB of random bytes through `cat` on a warm mux and compares
them, on Windows and on Linux. The same for a command that writes much before it reads. It fails without the change.

## Done

2026-12-26, `9561ebfc5`, `fd6f5f037`. `exec` is one engine on Linux and Windows: the client and the daemon read
their other side while a write waits (`crates/podssh-cli/src/mux/engine/exec.rs`).
tests: `much_goes_both_ways_at_once` (3 MB and 64 MB through `cat`, and 5 MB written before the input is read),
`input_goes_on_while_nobody_reads_the_output` (both in `crates/podssh-cli/tests/mux_engine.rs`, Unix only).
Windows Server 2022, build `2459ab570` and the home of this change: `scripts/windows-mux/t18_both.py`, 3 and 64 MiB through
a mirror both ways at once, and 5 MB written before 5 MB are read, equal in 0.2 to 1.5 s; `scripts/windows-mux/t5_bytes.py`, 500 MiB each way.

# T-1294: `mux exec` takes two round trips for each command: session channels are not opened ahead

**Source:** GitHub #456 (2026-12-24), need S3
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On a warm mux, `true` takes two round trips (p50 609 ms at 290 ms of distance, as the issue measured). One of
them is podssh's own.

## Premise

- The daemon opens the session channel when the command arrives, and waits for the answer before the command goes
  (win_exec.rs (removed since)).

## Approach

The engine keeps a few session channels open ahead. A channel that is open counts towards `MaxSessions`, so it
never holds so many that another user of the connection is refused. A refusal while sessions are open is the limit;
any other refusal is said at once and not tried again for 60 s.

## Prove

A test behind a fixed delay: warm `true` takes about one delay, its p50 at most the round trip plus 50 ms.
It fails without the change.

## Done

2026-12-26, `9561ebfc5`, `fd6f5f037`, `72d0638f7`, `a3af72da4`. The engine keeps sessions open ahead (`--ahead`,
default 3); the first opens with the login. A command beside a copy waits behind no queue.
tests: `far_away_a_command_takes_one_round_trip_and_a_copy_fills_the_path`,
`far_away_the_first_command_of_a_mux_takes_one_round_trip`, `an_open_session_costs_no_flight`,
`a_refusal_with_none_open_is_said_at_once`.
Measured, build `2459ab570`, Linux, 290 ms round trip: a warm `true` p50 300 ms, p95 308 ms.
Not asserted by a test: the bound of round trip plus 50 ms. The test asks that the warm command be at least three
quarters of a round trip faster than one with no session ahead.

# T-1295: `mux exec` refuses the eleventh command at once: more commands than `MaxSessions` are not served

**Source:** GitHub #457 (2026-12-24), need S6
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A stock sshd allows 10 sessions for each connection. The eleventh command ends with 255 and the words "open
failed: connect failed", which sound like a network fault.

## Premise

- The daemon opens one session for each command and reports the server's refusal as it is
  (win_exec.rs (removed since)).

## Approach

1. A command waits for a session, and a line on stderr says why.
2. Then the daemon opens a further SSH connection inside the first (`direct-tcpip` to the server's own address), with
   the same key and the same pinned host key.
3. The words name the limit: all sessions of the server are in use.

## Prove

28 commands at once pass against a stock sshd with `MaxSessions 10`. With `MaxSessions 3`, eight commands of two
seconds all pass, and one line says that they waited.

## Correction

2026-12-26: with `MaxSessions 3` nothing waits. The further connections go inside the first one, so the eight commands of the
Prove run beside each other; a wait, and its line, comes only where the server forbids forwards.

## Done

2026-12-26, `ccb292246`, `2f6e36b58`, `ff734e5d4`. Past the server's sessions the mux opens further SSH connections
inside the first, four at most. A command that still waits says each 5 s why, and names `MaxSessions`.
tests: `more_commands_than_sessions_all_run` (28 and 40 at once, `MaxSessions 10`),
`more_commands_than_sessions_run_beside_each_other` (`MaxSessions 3` with 8 of 2 s, the default, no forwarding),
`at_the_limit_a_client_waits_for_a_session_that_ends`.
Measured, build `2459ab570`, Linux: 40 at once all done in 479 ms p50, 100 in 1605 ms, 290 ms round trip.
Not covered: with `MaxSessions 3` the eight run beside each other and none waits; no test reads the line of a wait.

# T-1296: The mux ends with its connection: it does not connect again by itself

**Source:** GitHub #458 (2026-12-24), need S2
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

After a lost link or a restart of the far side the mux is gone, and each later command fails until somebody starts
it again. A link that is silent and not closed is not seen.

## Premise

- The daemon returns when its connection ends (win_daemon.rs (removed since)); the manual says the same
  (`crates/podssh-cli/src/man/notes_mux.rs:11`).

## Approach

The local listener outlives the connection. A link state (connecting, up, silent, down, refused) logs in again
with back-off. A command that was sent is never sent again: it ends with 255 and a line that says it may still run.
A command that was not sent waits and says why; `ConnectTimeout` bounds the wait. "Silent" and "gone" differ: a
keepalive finds a silent link, a second connection is prepared for new commands, and the old one keeps its commands up
to a limit that is a setting for each host (default 10 minutes, 0 for ever). The status shows "silent since".

## Prove

Kill the server's session process during `sleep 30`, then run `echo back`: the first ends with 255 and its line,
the second prints `back`. The same with the far sshd stopped by SIGSTOP (silent, not closed): the status shows
"silent since", and a command that goes on after the stop keeps its result. Both fail without the change.

## Done

2026-12-26, `f85224235`, `bb68401ed`, `25704aeb8`, `460548fd1`, `b01afa8e9`, `4fc5a83a3`, `499c3cb16`. The mux's
link connects again by itself, keeps a silent connection beside a new one, and never sends a sent command again.
tests: `a_killed_connection_ends_its_command_and_the_next_one_runs`,
`a_connection_that_stands_still_keeps_its_command`, `a_command_waits_for_a_machine_that_is_away`,
`silence_begins_with_the_first_late_answer`, `a_command_shortly_after_the_way_stood_still_is_not_sent_into_it`,
`a_silent_connection_ends_at_its_limit_and_never_with_none`; `a_break_of_45_s_loses_no_command` is ignored by
default (needs sudo).
Measured, build `2459ab570`, Linux: the way still for 20 s, the running command ends well. That build could still
send a command of the first seconds into the dead connection; `4fc5a83a3` and `499c3cb16` came after it.
"silent since" is asserted by the link's tests, not from the output of `status`.

# T-1297: On Windows only `mux exec` can use a mux: a local SSH endpoint gives it to stock `ssh`, `scp`, `sftp` and `git`

**Source:** GitHub #459 (2026-12-24), need S4
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

Programs that call `ssh` themselves cannot use a mux on Windows, and a mux there gives no pty. Each of their runs is
a new login.

## Premise

- Connection sharing is refused on Windows (`crates/podssh-cli/src/ssh/control.rs:179`).
- A mux on Windows has no pty (`crates/podssh-cli/src/mux/mod.rs:370`).

## Approach

The daemon speaks SSH on its local stream (a named pipe on Windows, a Unix socket elsewhere), with its own pinned
local key and method `none`; the access list of the stream admits this user alone. A `ProxyCommand` copies stdin and
stdout to it, so one `Host` block is enough. The endpoint passes `session` (env, pty, exec, shell, subsystem, window
change, signal), `direct-tcpip` and `tcpip-forward`. It answers env and pty itself and sends them with the command,
and the end of input never overtakes the command.

## Prove

With only one `Host` block, stock `ssh`, `scp` both ways, `sftp -b`, `git push` and `ssh -tt HOST tty` work, and
`-L`, `-D` and `-R` work through it. `ssh -n HOST cat` 60 times. Exit codes 0, 7 and 255.

## Done

2026-12-26, `4c799182d`, `fd75d6212`, `0c8d63663`, `2ddc3d73c`, `314bf4409`, `3f02f1f96`. The mux is an SSH server on
its local stream; `podssh mux ssh-config` writes the `Host` block, whose `ProxyCommand` is `podssh mux connect`.
tests: `ssh_scp_sftp_and_git_use_the_mux_with_the_block_alone` (exit 0, 7, 255, `-tt`, `scp` both ways, `sftp -b`,
`git push`), `a_far_port_belongs_to_its_stock_client` (`-R`), `the_end_of_stdin_never_overtakes_the_command`
(`ssh -n HOST cat`, 60 times), `a_client_forwards_ports_and_sockets_to_the_far_side` (`-L`, `-D`, `-W`).
`-L` and `-D` are tested against the endpoint (`crates/podssh-ssh/tests/warm_openssh.rs`), not with a `podssh mux`
process and its block. Windows: `scripts/mux-openssh.ps1`; both `ssh` programs passed at `3f02f1f96`.

# T-1298: `mux forward` has no `-R`: no standing reverse tunnels on the one connection

**Source:** GitHub #460 (2026-12-24), need S5
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A mux takes `-L` and `-D` only. Each reverse tunnel needs a process and a connection of its own.

## Premise

- `Spec` has `Local` and `Dynamic` only (`crates/podssh-cli/src/mux/mod.rs:81`).

## Approach

A remote spec for `mux start -R`, `mux forward add -R` and `rm -R`, added and removed while the mux runs.
`mux forward list`, with `--json`: up or waiting, since when, the last error. After a new login each `-R` is asked
again. A far sshd can hold the port of a dead session for long (with `ClientAliveInterval 0`, for good): try again and
say so, in place of giving up.

## Prove

Three `-R` on one mux with a stream on the first: add and remove the others, and the stream ends whole. Kill the
server's session: all come back with no command. The same after dropped packets, when the far sshd still holds the port.

## Done

2026-12-26, `6a0b72827`, `98888fcff`, `3f4176ee8`, `7d6be1cc3`, `3bbbe4dcf`. `-R`, `-L` and `-D` stand until removed,
are asked again after each break, and a port that a dead session of this mux holds is taken back.
tests: `tunnels_come_and_go_beside_a_stream`, `tunnels_are_back_after_their_connection_is_killed`,
`a_port_that_a_dead_session_of_ours_holds_is_taken_back`, `a_port_of_somebody_else_is_waited_for`,
`the_command_line_adds_lists_and_removes` (Linux only, `crates/podssh-cli/tests/mux_tunnels.rs` and
`crates/podssh-cli/tests/mux_tunnels_held.rs`).
Windows, build `3413b9691`: three `-R`, 5 breaks, all back after at most 2.7 s (`scripts/windows-mux/t10_tunnels.py`).
Not measured on Windows: a port that a dead session holds.

# T-1301: The mux does not live as long as the user is signed in: no start at sign-in, no hand-over to a new version

**Source:** dot-bridge's needs, 2026-12-25 (S8), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

A mux starts by hand. It does not start at sign-in, a job object of Windows can end it with its caller, and a new
version of podssh cannot take over without cutting running commands.

## Premise

- `mux start` is the only way a daemon begins (`crates/podssh-cli/src/mux/unix.rs:20`, win_daemon.rs (removed since)).
- A child breaks away from the caller's job only where the job allows it (`crates/podssh-cli/src/detach/child.rs:257`).

## Approach

A registry of the machines of one home folder, a guard that starts a machine's process again, and a start at
sign-in with no window (also for helper programs). The guard is no single point: machines live on without it. A new
version takes each machine over on its own: it connects first, then asks the old one to let go of the name; the old one
keeps its running commands and ends after the last. `--home DIR` or `PODSSH_MUX_HOME` selects the home.

## Prove

An update under load cuts no command and no stream. A crash of the old version in the middle of the hand-over does
not take the machines with it. The mux starts at sign-in with no window, and survives the program that started it. Run with `cargo test -p podssh-cli`.

## Correction

2026-12-25, the lead's decision: one process for all machines of a home is the default, and one process for each machine
is a setting. Measured by a worker the same day with 40 machines: 40 processes 60 MiB private, one process 24, fastssh
10.3. So the registry and the guard keep one process by default: each machine is a task of its own with its own state, a
panic is caught at the edge of that task (it needs `panic = "unwind"` in the release profile; check size, speed and code
that relies on abort), that machine starts again and the others go on, with bounds of memory and queues for each. Nothing
in the engine is a global of the process. The hand-over to a new version takes the machines of one process as a whole or
one by one. The Prove also holds one machine frozen beside 39 that answer, a panic planted in one machine, and a
`kill -9` of the whole process with 40 sessions, saying what is lost.

## Done

2026-12-26, `a1863faa0`, `20ce7cc6f`, `1a89f6d24`, `ca35cd128`. One process has all machines of a home, a guard
starts it again, `restart` hands over to a new program, and `autostart` writes one entry for the sign-in.
tests: `nothing_is_cut_by_a_change_under_load`, `a_tunnel_carries_and_goes_over_to_a_new_process`,
`a_crash_at_any_step_leaves_the_machine_served`, `the_processes_outlive_the_starter_and_hold_nothing_of_it`,
`a_machine_that_stands_still_holds_up_no_other`, `a_fault_in_one_machine_ends_no_other`,
`a_kill_of_the_process_costs_what_runs_and_nothing_else`, `the_unit_starts_and_stops_the_home`; on Windows
`a_home_outlives_the_job_of_its_starter`, `the_entry_of_the_sign_in_is_of_one_home`, and `t14_home.py` to
`t16_many.py` in `scripts/windows-mux/`.
Windows Server 2022, the engine of `ca35cd128`: a change under load takes 0.2 s at most (1106 commands, none lost, none twice),
the old process ends 0.1 s after its last command, and two changes at once are one. 40 machines come up in 1.4 s and take
17.3 MiB of private memory in two processes.
Not covered: no test signs in; the entry is read, not run.

# T-1302: The state of the mux is not readable by a program: no `--json` for status and tunnels

**Source:** dot-bridge's needs, 2026-12-25 (S9), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A program cannot read a mux's state (connected, since, round trip, drops, failed tries, why it waits) or its
tunnels, and cannot add, change or remove hosts while it runs.

## Premise

- `mux` takes no `--json` flag (`crates/podssh-cli/src/flags/mux.rs:36`); its request kinds are check, stop, exec and forward
  (`crates/podssh-cli/src/mux/frame.rs:249`).

## Approach

`mux status --json` and `mux tunnel list --json`, with `schema`, `ok`, `reason_code` and a `kind` of `retry`,
`refused` or `usage`; times in RFC 3339 UTC; a field with no value is `null`, never missing; `status` starts nothing
and answers within a second also when a machine hangs. `mux add`, `change` and `remove` do not touch the connections of
others. Exit codes separate "try again" (75) from "will not work" (77, 78).

## Prove

Tests hold the fields of `status --json` and `tunnel list --json` as a contract, documented. A host is added,
changed and removed while the mux runs, and a command on another host goes on.

## Correction

2026-12-25, the lead's decision (T-1301): one process serves all machines of a home by default. `status --json` and
`tunnel list --json` report each machine on its own within that process, and answer also while one machine's task hangs
or has just started again after a panic; the number of its restarts is a field. Under the setting of one process for each
machine, the same fields come from each process.

## Done

2026-12-26, `cdc2392c9`, `a1863faa0`, `20ce7cc6f`. `mux status --json` and `mux tunnel list --json` give schema 1
with a row for each machine or tunnel; `add`, `change` and `remove` touch one machine.
tests: `the_commands_answer_as_the_contract_says` (fields, `reason_code`, `kind`, exit codes),
`a_row_has_each_field_of_the_contract`, `a_change_of_one_machine_does_not_touch_the_others`,
`a_status_comes_within_a_second_also_when_processes_hang`.
A row has `restarts`, how often a fault of the program ended the machine's tasks (`a_fault_in_one_machine_ends_no_other`).
`docs/cli.md` lists each field of the two documents.

# T-1303: The mux has no second way to a machine when the first one fails

**Source:** dot-bridge's needs, 2026-12-25 (S10), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A machine can have two ways in. When the first fails again and again, the mux does not try the second.

## Premise

- `mux start` takes one host and one set of connection flags (`crates/podssh-cli/src/mux/mod.rs:334`).

## Approach

A machine takes a second way (other connection flags or program). After three failed tries of the first it is
used, the status shows it, and the first way is tried again later, never cutting what runs. Never two dials for one
machine at once.

## Prove

With the first way failing, the fourth try uses the second, `status` shows `fallback`; when the first works
again the mux returns to it, and no running command ends.

## Done

2026-12-26, `25704aeb8`, `a1863faa0`, `20ce7cc6f`. `--fallback` gives a further way. After three failures the next is
tried; the first is tried again after 2 minutes, doubled up to 30, and running commands stay where they are.
tests: `a_further_way_is_taken_after_three_failures` (`way` is `fallback`, `way_name` is `fallback 1`),
`every_third_failure_of_a_way_tries_the_next`, `new_work_goes_back_to_the_first_way_and_old_work_stays`,
`a_dial_that_is_given_up_leaves_no_connection`.
The return to the first way is tested on the link with a paused clock, not with processes.

# T-1304: A new machine under an old name keeps the old connection and pin of the mux

**Source:** dot-bridge's needs, 2026-12-25 (S12), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A rented machine comes back under the same name with a new host key and address. The mux keeps the old connection
and cannot be told the new pin while it runs.

## Premise

- A mux is keyed by the host as `start` named it (`crates/podssh-cli/src/mux/place.rs:9`), and its flags are those of its own
  start (`crates/podssh-cli/src/man/notes_mux.rs:20`).

## Approach

`mux change NAME` gives the new host key and address: the old connection is dropped at once, the new pinned key is
used, and a command that waits then uses the new connection. No path leads to "accept any key"; `add` without a pinned
key refuses (78).

## Prove

A test with two servers under one name: after `change` the old connection ends and the new key is checked; a
wrong key is refused (77). No run accepts an unknown key.

## Done

2026-12-26, `a1863faa0`, `20ce7cc6f`. `mux change NAME` with another key or address ends the old connection at once;
a command that waits runs on the new one; `add` without a key gives 78.
tests: `a_new_key_and_address_are_used_at_once` (two servers under one name; the old key at the new address is
`host_key_changed`), `the_commands_answer_as_the_contract_says` (`host_key_missing`, 78),
`check_is_0_only_where_a_command_goes_out_now` (`host_key_changed` is 77).
No one test gives exit 77 from a process for the wrong key.

# T-1305: A command does not survive a broken connection: no id, no attach, no result later

**Source:** dot-bridge's needs, 2026-12-25 (S13), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

A command ends with its connection, or is lost to the caller. There is no id to come back with for the missing
output and the real exit code.

## Premise

- `job` with `--no-tmux` writes stdout and stderr into one file (`crates/podssh-cli/src/job/far_notmux.sh:152`).
- `log --follow` gives up after 5 new connections (`crates/podssh-cli/src/job/follow.rs:194`, `crates/podssh-cli/src/job/queue.rs:21`), and lost job and
  no connection both give 255 (`crates/podssh-cli/src/job/follow.rs:199`).
- Nothing reads the boot id of the far host.

## Approach

A form in the foreground (`ssh --keep HOST CMD`, or `job run`), with `job attach HOST ID` and
`job result HOST ID`. The far side is a runner under `sh` with `nohup` and `setsid` where there, no tmux: command, input,
stdout and stderr in a directory of the id, sent with lengths so that a half script never runs. The client counts bytes
of each stream and passes them as offsets after a new connection. It retries for a time that is a setting, then exits 75.
A boot id that differs means "gone" (a code of its own).

## Prove

Cut the connection for 45 s while a command prints for 90 s: all output arrives once, with the right exit code.
Restart the machine in the middle: the answer is "gone", not silence. Both against a stock sshd with PID 1 that reaps
nothing. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01. Detached jobs support separate streams with --split and byte cursors per stream. Foreground input and reboot detection remain open.

# T-1306: Long jobs cannot all be started, listed, read and stopped in a form a program reads

**Source:** dot-bridge's needs, 2026-12-25 (S14), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

`job` has the verbs, but only `list` and `events` give JSON, and `start`, `log`, `wait` and `stop` give text. A job
without tmux needs `--no-tmux`, so users still write `setsid ... </dev/null >log 2>&1 &`.

## Premise

- `--json` is of `list` only (`crates/podssh-cli/src/flags/job.rs:33`, `crates/podssh-cli/src/job/list.rs:72`).
- A job starts in tmux unless `--no-tmux` is given (`crates/podssh-cli/src/flags/job.rs:58`).

## Approach

Build it on the base of T-1305: `--json` with `schema` on each verb, a reason for a lost job (restarted or not),
and the runner without tmux where tmux is absent.

Also asked, from the gap list of ToolKit's wrappers (2026-12-31): `log --since OFFSET` for each stream, with the next offset in the
answer, also with `--follow`; `stop` ends also the processes that left the group or the session, never one that is not the job's; one
call says if anything still runs or writes. T-1305 holds the separate streams.

## Prove

On a host with no tmux, start, list, log, wait and stop work with no flag beyond the job's own, each with a JSON
object that a test reads. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01. Start, status, activity and stop have machine replies. Wait JSON and automatic fallback from tmux remain open.

# T-1308: `each` has no time limit for a host or for the whole run, and no input

**Source:** dot-bridge's needs, 2026-12-25 (S16), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

One dead or hung host stalls the report of `each`: it has no `--timeout`, and no stdin or script.

## Premise

- The flags of `each` have `--parallel`, `--json` and no time limit (`crates/podssh-cli/src/flags/each.rs:24`); the default is 8 hosts
  at once (`crates/podssh-cli/src/each/mod.rs:56`).

## Approach

`--timeout` for each host and for the whole run, a script or stdin for all hosts, and each host's end in the JSON
with its reason.

## Prove

Twenty hosts, one dead and one that hangs: 18 results and two clear errors, in the time of the limit. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01. The deadlines test distinguishes an expired queue, an unsent command and a command with output whose end is unknown. Output files use new names exclusively and mode 0600 on Unix. The file test checks refusal before a second run and preservation of the previous results.

# T-1310: No events for a program: a lost or restarted machine and its tunnels are said nowhere

**Source:** dot-bridge's needs, 2026-12-25 (S18), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

A program cannot learn that a connection was lost, came back, or that the machine restarted.

## Premise

- `job events` gives the states of one job only (`crates/podssh-cli/src/job/events.rs:1`).
- Nothing reads the boot id of the far host.

## Approach

`mux` gives events as JSON lines, or a hook: `machine.silent`, `machine.back`, `machine.restarted` (by the boot
id), `tunnel.up`, `tunnel.down`. It builds on the link state of T-1296.

Also, from the gap list of ToolKit's wrappers (2026-12-31): `podssh each --watch` probes hosts that have no mux, at an interval, and
gives the same events (`silent`, `back`, `restarted` by the boot id, a full disk), with a hook for a program.

## Prove

A kill, a silent link, a restart and a tunnel change each give their one event with the right words, in a test. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01. Watch reuses a healthy SSH login and delays further attempts for each unavailable host. The OpenSSH test compares the connection across samples and counts hook calls. A paused clock covers a twelve-hour outage and recovery. Mux tunnel events remain open.

# T-1311: Only `mux` uses the warm connection: `job`, `each`, `run`, `cp`, `sftp` and MCP log in each time

**Source:** dot-bridge's needs, 2026-12-25 (the design of the warm mux), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** L
**Status:** partial

## Problem

Each call of `job`, `each`, `run`, `cp`, `mv`, `scp`, `sftp`, `ssh` on Windows and MCP `ssh_exec` is a new login,
also when a mux of the host runs.

## Premise

- `job`, `run`'s fallback and the Windows mux daemon connect through one function (`crates/podssh-cli/src/job/far.rs:71`), `cp`
  through another (`crates/podssh-cli/src/cp/link.rs:148`), `each` through a third (`crates/podssh-cli/src/each/host.rs:227`).
- MCP forces `ControlMaster=no` and `ControlPath=none` (`crates/podssh-cli/src/mcp/tools.rs:204`).

## Approach

A transport that speaks SSH to the endpoint of the warm mux (T-1297) below those callers, with the endpoint's
pinned local key and method `none`. No new frame and no second opener. A call whose flags differ from the mux's start
skips the mux or is refused.

## Decision

The warm mux is reached by a transport below the callers. Lost: an opener for `exec` and `subsystem` for each
caller through frames, which is three changes and a second protocol.

## Prove

With a mux up, `job`, `each`, `run`, `cp` and `sftp` each log in no more times than zero, counted at a test server,
and each works as before with no mux.

## Done

2027-01-01. The stock-server test counts one login while `cp`, `sftp`, `run`, `each` and `job list` use the
registered machine offline. A command appended once. MCP and the Windows duplex proof remain open.

# T-1343: A command that comes some seconds after a silent break is lost

**Source:** dot-bridge's test of the build `2459ab570`, 2026-12-26 (M1), no issue
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The way to a machine stops and says nothing. A command that comes then is sent into it, and ends with 255 after 20 to 36 s,
though a new login works.

## Premise

- Measured by dot-bridge with `2459ab570`: 11 of 11 commands lost, sent 0 to 10 s after the break on an idle mux.
- Read, 2026-12-29: the candidate asked each 3 s and held a command only once an answer took longer than two round trips and 1 s, so a
  command within about 4.5 s of the break was lost, and within 11 s where nobody had used the mux for 5 min.

## Approach

A connection that gave no byte for 2 s gets no command before it answered a question (`crates/podssh-cli/src/mux/engine/link/held.rs`). In the first minute
after a command it is asked each 1.5 s, so that a row of commands finds an answer that is fresh, and waits for nothing.

## Decision

A command after a long quiet costs one round trip more. Lost: to ask each second for ever, which wakes each machine of a home for nothing; and
to send at once and repeat after a loss, as a command that was sent can have run.

## Prove

`cargo test -p podssh-cli --lib mux::engine::link`

## Done

2026-12-29: 121 tests of `mux::` passed. With the repair taken out four of them failed:
`a_command_shortly_after_the_way_stood_still_is_not_sent_into_it` (100 moments of a break, the command 2 to 15 s later, none lost),
`a_command_after_a_long_quiet_waits_for_one_answer`, `silence_begins_with_the_first_late_answer` and
`bytes_that_come_unasked_put_no_question_off`. A command within 2 s of the break can still be lost: it ends with 255 and says so.

A review of the same day found that late answers put off the pause after a refused login: 60 logins in ten minutes on a machine that
takes no second one. `late_answers_bring_no_row_of_refused_logins` holds it at 4, and failed with 60 before the repair. What else it found
is T-1370.

# T-1344: A command that waits gives 255 `internal` when somebody stops the mux

**Source:** dot-bridge's test of the build `2459ab570`, 2026-12-26 (M3), no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A command waits for its machine, and `mux stop` ends the mux. The command ends with 255, which says that it may have run, and its result
says `internal`. Nothing was sent.

## Premise

- Measured by dot-bridge: 3 of 3 on Linux.
- Read: the end of the stream before the reply was taken for a program that speaks another protocol (`crates/podssh-cli/src/mux/client_exec.rs`).

## Approach

An end of the stream before anything was sent is a mux that ended: 69 in a home, `not_running`, `refused`, `sent` false.

## Prove

`cargo test -p podssh-cli --test mux_faults a_stop_ends_a_command_that_waits_as_not_sent`

## Done

2026-12-29: passed against OpenSSH 10.0. With the repair taken out it failed with 255 in the place of 69.

# T-1345: A detached start whose first word nobody reads never ends

**Source:** CI, `gate (mux)` of the run 51959052137, 2026-12-26, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`a_starter_that_reads_nothing_does_not_hold_a_late_run` did not end within 60 s in CI. A run in the background whose starter reads
nothing stands in a write to a full pipe.

## Premise

- Read: the watch that ends such a run at its limit began after the first words of the run could go to stderr (`crates/podssh-cli/src/mux/client/start.rs`): a
  refusal, a note of the settings, a key that could not be kept.
- Measured, 2026-12-29: a run that is refused with `--wait 1` and a full pipe did not end within 60 s.

## Approach

The watch begins before the first word.

## Prove

`cargo test -p podssh-cli --test mux_faults a_starter_that_reads_nothing_does_not_hold_a_late_run`

## Done

2026-12-29: the test also has a run that is refused, and passed. With the repair taken out it failed after 60 s with the line of CI.
In the image of CI the step `mux` failed in this test at `6f1097089`, and passed it at `c903e3540` (run 52478975580: `mux_faults`, 9 passed). The stack of the hanging process there, at `6f1097089`: `start` writes the note about the user
name (a container sets no `USER`) to stderr, before the watch began; it has no thread that could end it. The cause is proven: there the old
program hung 5 of 5 times with no `USER` and 0 of 5 with one, the new one 0 of 5 with none; the whole of `mux_faults` failed 3 of 3 and 0 of 7.

# T-1346: A stock Windows `sshd` stands still when a command's input ends while its output still comes

**Source:** the Windows suite of 2026-12-26 (`t18_both`), no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

64 MiB go into a command on Windows and come back at the same time. In some runs the last 160 to 192 KiB never come, and the server's whole
connection says nothing more. podssh sees the silence, connects again, and ends the command with 255 after about 35 s.

## Premise

- Measured, 2026-12-29, OpenSSH's `sshd` on a Windows Server 2022: Git's own `ssh`, with no podssh, stalled in 3 of 8 copies (2 of 3, then 1 of 5).
  The mux stalled in 6 of 14: 4 of 7 with the candidate, with and without a program as its way, and 2 of 7 with the build `2459ab570`.
- Measured the same day, the last row of `scripts/windows-mux/t18_both.py`, each cut at 8 s, in turns, `sshd` 10.4p1, the host not idle: the mux
  stalled in 3 of 10 with the candidate and in 12 of 20 with `2459ab570`, Git's `ssh` in 4 of 20.
- Measured the same day, 40 copies of each in turns: the mux with a program as its way 10 (47 MB/s), the mux with `--direct` 24 (54 MB/s),
  `podssh ssh --direct` 15 (51 MB/s), Git's `ssh` 10 (23 MB/s). So it is not the mux alone, and speed alone does not explain it.
- Measured: with the end of the input held back until all output was there, none of 11 copies of Git's `ssh` and none of 10 of the mux stalled.
- Not read: the place in the server. So it is a limit seen with that server, and no proven fault of its code.

- Measured, 2026-12-29, the suite on `394e1cee6`: the mux stalled in 4 of 10, Git's `ssh` in 0 of 10. On the published file of
  v1.1.0-beta.4: the mux 3 of 10, Git's 0 of 10. The same test against the `sshd` of Linux passed 10 of 10.

## Approach

Trace what podssh sends around the end of the input on a direct road beside stock `ssh`: the end, the window's adjusts, the questions. Then look whether the mux can send the end of the input to a Windows server only once the output rests for some round trips, and what that costs
a command that ends by that end. Report the fault to the OpenSSH of Windows, with the copy as its proof.

## Prove

`scripts/windows-mux/t18_both.py` with the end of the input at once, 20 copies of 64 MiB, none stalled.

# T-1348: A mux whose home was deleted runs on, logged in, and `mux stop` does not reach it

**Source:** GitHub #466, and dot-bridge's test of `2459ab570` (M4)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The folder of `--home` is deleted while its mux runs. The mux keeps its login, no command reaches it, and a new `start` makes a second one.

## Premise

- Measured in the issue with `2459ab570` on Linux; one such mux was there after 50 minutes.
- Read, 2026-12-29: nothing in `crates/podssh-cli/src/mux/engine/mod.rs` looks for its own place again.

## Approach

The mux looks each 30 s whether its socket in the home is there and its own. Where it is not, it takes no new work and ends once
its commands ended. The process of a home of machines, and its guard, do the same. A process that hands over is no such case. On Windows the
folder of the home is what is looked for.

## Decision

Keep a handle to the directory. Testing the path alone would mistake a move or a temporary lookup error for deletion. Poll on a blocking thread every 30 s so an idle home can finish within 40 s. An idle client is no running command.

## Prove

A test in `crates/podssh-cli/tests/mux_faults.rs`: a home is deleted, and the mux and its connection are gone within 40 s, while a
command that runs goes on to its end.

## Done

2027-01-01, `f2c296501`. A mux keeps a handle to the directory of its home and looks each 30 s. Where the home was deleted it takes nothing new, ends once its commands
ended, and its guard with it; a home that was only moved keeps both. `mux_end::a_mux_goes_with_its_deleted_home` and
`cargo test -p podssh-cli --test mux_faults` hold it on Linux: a 45 s command ended with its own code before the mux and its login went.
On Windows the same check was only read, not run.

# T-1349: A program cannot lock a mux: a machine whose time is over still takes commands

**Source:** dot-bridge's list of 2026-12-29 (5), measured with the build `2459ab570`, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A standing connection does not know that its owner may not use the machine any more. Stock `ssh` is refused at the login, and `mux exec`
still runs.

## Premise

- Measured by dot-bridge: `mux exec` ran and gave 0 after the end of a lease.

## Approach

`mux start`, `mux add` and `mux change` take `--lock-file FILE`. While FILE is there each command, forward and stream is refused before
anything is sent: 77, `sent` false, `locked`, with the first line of FILE as its reason. It is read at each request. What runs goes on.

## Prove

A test against `sshd`: a command before, under and after the lock, one that waits, one through stock `ssh`, and none that ran under the lock.

The joined Linux fixture waits for a server-side start marker from both native exec and stock ssh before
it creates the lock. Both commands must finish, and a fresh stock command must leave its marker absent.

## Done

`start`, `add` and `change` take `--lock-file FILE`. While FILE is there no command, forward or stream goes out, for native `exec` and stock
`ssh` alike: 77, `sent` false, `locked`, and the first line of FILE. The last look comes after the client's answer (T-1420), with no wait between
it and the writer. `cargo test -p podssh-cli --test mux_lock` and `mux_end::answer` hold it.

2027-01-01: each machine has readers of its own (`crates/podssh-cli/src/mux/engine/gate.rs`). Before, 32 were shared by all, so the file of one
machine on a dead disk refused each other machine. A command waits 2 s for its look, a status 250 ms; a file that is not read in that time locks
its own machine. A process that gives its name away reads the registry for each command: where that takes longer than 2 s the answer is 75,
`busy_elsewhere`, and no lock. With 250 ms the test of a change under load lost one command of 4,000 on a busy host. T-1450 tracks the shared read.

# T-1350: `mux connect` does not start the mux, so stock `ssh` ends with 255 until somebody does

**Source:** dot-bridge's list of 2026-12-29 (7), measured with the build `2459ab570`, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The `Host` block that `mux ssh-config` prints works only while a mux runs. An editor or `git` that comes first fails.

## Premise

- Read: `crates/podssh-cli/src/mux/connect.rs`.

## Approach

`connect` starts the mux, once for many callers, and never one that was stopped by hand. The console and the pipes of the caller stay its own.

## Prove

40 stock `ssh` at once with no mux: each works, and one mux is there after them. The same on Windows with Git's `ssh`.

## Done

A block of `mux ssh-config` with the flags of a start has `connect` start the mux, once for many callers, and never one that `mux stop` ended:
the stop mark is looked at before the start, after the turn, and after the listener is bound. A stop that cannot write its mark gives 73. IPC
setup and a blocked output obey an explicit wait.

On Linux `cargo test -p podssh-cli --test mux_autostart` starts 40 stock `ssh` at once: one mux, one dial. On a real Windows with Git's `ssh` the
same holds (`scripts/windows-mux/t19_begin.py`). Windows' own `ssh.exe` 9.5p2 hangs at its end on that host without podssh too.

2027-01-01: one run of the Linux test in the CI's image found no process and then a mux that answered. The mux was there: a detached process takes
the title `pod-agent` where the kernel lets it (T-1157), and the test looked for the home on its command line. It failed each time on a host with
such a kernel. The test turns the title off now.

# T-1352: `mux exec -t` is refused in a home

**Source:** dot-bridge's list of 2026-12-29 (9), measured with the build `2459ab570`, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

With `--home` a command gets no terminal (64), so an interactive session logs in again.

## Premise

- Read: `crates/podssh-cli/src/mux/engine/exec.rs` can ask for a pty; the client refuses the flag.

## Approach

The client's terminal goes raw as in `podssh ssh`: its size and its changes, Ctrl-C to the far side, and the terminal as it was after each
end, also after a cut. Windows' console and Linux.

## Decision

- With no COMMAND the login shell opens. An empty COMMAND stays refused (64): it is most often a variable with nothing in it. OpenSSH opens a shell.
- Who gets a pty is decided as OpenSSH's client decides it. With no home on Unix `-t` gave a pty also where stdin is no terminal; now `-tt` does.
- `~R`, `~#`, `~Z` and `~C` go to the host as typed, as the mux has the connection. Lost: to refuse them with a line, which OpenSSH does.
- `--wait` ends with the start of a session. For a command with no terminal it still bounds the whole run.

## Prove

`scripts/interop-pty.py` and `scripts/interop-conpty.py` with `mux exec -t`: a full-screen program, a change of the size, Ctrl-C, a cut of the way.

## Correction

2026-12-31: the checks are `cargo test`s and not the two scripts: `mux_terminal` on Linux, with OpenSSH's `ssh` through the same table, and
`console` on Windows.

## Done

2027-01-01. `cargo test -p podssh-cli --test mux_terminal` passed on Linux: 8 tests, for a mux of a home, a control master and stock `ssh`.
Raw mode returned after `~.`, four signals, a killed `sshd` and a killed mux. Each promise failed with its repair taken out.
Rust's reader of a Windows console takes Ctrl-Z for the end of the input, so `podssh ssh` lost each key after it. podssh reads a raw console itself now.
Open: `cargo test -p podssh-cli --test console` on a real Windows. It is type-checked only.

# T-1353: A machine with several ways tries the next one only after three failures

**Source:** dot-bridge's list of 2026-12-29 (ways in), measured with the build `2459ab570`, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** open

## Problem

dot-bridge has four ways to one machine: its portal, the platform's tunnel, the tailnet and a relay. A way that is silent holds a
command for as long as its dial may take, three times.

## Premise

- Read: `docs/cli.md`, "Ways and dials": after three failures of a way the next `--fallback` is tried.

- Measured, 2026-12-29, two Linux hosts, a real break (the first way silent for 12 minutes, then back): the second way after 75 s with
  `--dial-limit 20s` and after 107 s with the default; a long command ended with 255 after 147 s and 214 s, and with no fallback 600 s after
  the break. Back on the first way 5.5 and 5.8 minutes after its return. 1,176 commands: 1,173 ran once, 3 were lost with 255 and did not
  run, none twice.
- Measured by a user the same day: a first login over a good second way took 5.4 s. With `--dial-limit 10s` the first answer came 9.5 s after
  a silent cut.

## Approach

Any number of `--fallback` in the order given. While a command waits, the next way starts beside the first after some seconds with no
answer; the first login wins, and the others end. A way that was left is tried again later, as today.

Also, from the gap list of ToolKit's wrappers (2026-12-31): each way has its own health and a time of rest after a failure; a way can
be a jump through another machine with no stock `ssh`; the way that won and the dead ones are kept across a restart of the mux
(`crates/podssh-cli/src/mux/engine/link/pace.rs:98` starts at the first way with no memory); and `podssh proxy` takes the same ordered
ways, with an `exec:` road and a proxy's CONNECT among them.

## Prove

Four ways, of which the first is silent and the second refuses: a command works within 5 s and two round trips. Run with `cargo test -p podssh-cli`.

## Correction

2026-12-29: no fixed limit of a few seconds for a dial: it would cut a good way that is slow. The next way starts beside the first, and a
way's limit counts until its first byte, or grows when each way fails. One user wished 5 s as the default with a fallback, another
showed that 5 s is too short. The test of a real break above is the run for today's code.

# T-1354: The first burst of commands and the first login of a mux are slower than they need to be

**Source:** dot-bridge's list of 2026-12-29 (6), measured with the build `2459ab570`, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

20 commands at once take 2 to 3.4 s in the first round and 0.3 s in each later one, as the further connections open only then. The first
login with its command took 2.1 s at 276 ms.

## Premise

- Measured by dot-bridge: 1.95 s in the lab, 3.4 s over a real way. The candidate of v1.1.0-beta.4 has one round trip less at the login.

- Measured by dot-bridge, 2026-12-29, on a candidate of v1.1.0-beta.4: a first login 3.10 s at the median of 10, and the first round of 40 at
  once 1.58 s, later rounds 0.57 s.

## Approach

`--ahead N` keeps sessions open, not connections. `--ready-for N` opens the connections for N commands ahead, and one more goes ahead
once half of the places are taken. Write down where each round trip of a first login goes, and drop those that the protocol does not need.

## Prove

`scripts/bench-warm`, with `--ready-for 40`: the marks of dot-bridge at 276 ms, each to beat. A further command 0.28 s, a first login with
its command under 2 s, and 40 commands at once in 0.33 s. The first round of 20 is within two round trips of a later one.
Measured before this entry, 145 ms each way (`docs/STATUS.md`): 306 ms, 1.45 s and 387 ms.

# T-1355: A mux and its dial program keep each variable of the program that started them

**Source:** dot-bridge's list of 2026-12-29 (10), measured with the build `2459ab570`, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The environment of the starter lives as long as the mux, also a ticket that is in it.

## Premise

- Measured by dot-bridge: its own ticket reached the dial program of a mux.

## Approach

`--env-only NAME,NAME` for `start` and `add`: those, and what the system needs to run a program at all, and nothing else.

## Prove

A test that reads the environment of the mux and of its dial program on Linux and Windows: no other variable is there. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01. The option is spelled `--env-keep` as requested by the caller. A home
stores the names only. Changing the list takes the guard startup lock.
The guard, machine processes and single-host mux starts filter inheritance.

# T-1356: A mux is not found in the list of processes by the name podssh

**Source:** dot-bridge's list of 2026-12-29 (11), measured with the build `2459ab570`, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The process is called `pod-agent` (T-1157), so `pgrep podssh` finds nothing. One mux of a tester stayed logged in for 50 minutes unseen.

## Premise

- Read: `Title` and `PODSSH_TITLE` set another name today.

## Approach

`mux status` with no home named lists each mux of this user, in each home that it knows, with its pid. The neutral name stays the default.

## Prove

A mux in a home that the caller does not name is in the list, and `mux stop` with its pid ends it.

# T-1357: Three loads that ended another program's sessions are not in podssh's tests

**Source:** dot-bridge's list of 2026-12-29 (17), measured with the build `2459ab570`, no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

1. Five downloads of 680 MB from four machines at once: after 35 s the sessions beside them ended.
2. One of 1,500 logins on Windows failed, as the list of machines was written in that moment.
3. On a PC under full load a slow daemon was taken for a dead one, and several new ones started.

## Premise

- Measured by dot-bridge with a program of its own, 2026-12-27. Not measured with podssh.

## Approach

Each as a test: on Linux with `scripts/bench-warm`, on Windows beside `scripts/windows-mux/t17_rates.py`.

## Prove

Each load three times: no session lost, no login failed, one process of the home. Run with `python3 scripts/windows-mux/t17_rates.py` on Windows.

# T-1359: podssh as the normal way in of dot-bridge: the tracker of its sixteen points

**Source:** dot-bridge's answer of 2026-12-29 to the question of what else stops it from shipping podssh, no issue
**Category:** chore
**Milestone:** M10
**Priority:** P1
**Effort:** L
**Status:** open

## Problem

dot-bridge ships podssh as its normal way to a machine only when sixteen points hold. No one place says which of them do.

## Premise

- Read: dot-bridge's answer of 2026-12-29. Its marks: 0.28 s for a further command, a first login under 2 s, 40 commands at once in 0.33 s.
- A point is "in beta.4" only where a test or a measurement is named. With none it is "exists in the code, not proven".

## Approach

Keep the table with each change of an entry that it names. A version is a plan, not a promise.

| Point | Entry | State | Version |
| --- | --- | --- | --- |
| 1. No lost command: a silent connection, and the code at a stop | T-1343, T-1344 | in beta.4: `a_command_shortly_after_the_way_stood_still_is_not_sent_into_it`, `a_stop_ends_a_command_that_waits_as_not_sent`. A command within 2 s of a break can be lost, and says so | beta.4 |
| 2. Signed files for Windows, Linux and macOS, x86_64 and ARM64, with `SHA256SUMS` | T-211 | in beta.4: `.github/workflows/release.yml` builds each, signs `SHA256SUMS` and verifies the signature | beta.4 |
| 3. `exec -t` in a home, on Windows and Linux | T-1352 | missing | beta.5 |
| 4. Stock tools through the `Host` block, also with no mux running, and 40 at once | T-1350, T-1366 | `scp`, `sftp` and `git` in beta.4: `ssh_scp_sftp_and_git_use_the_mux_with_the_block_alone`. `rsync`, VS Code Remote and JetBrains: not proven. A start by `connect`: missing | beta.5 for the start; the other tools after beta.6 |
| 5. More ways than one, the next after some seconds | T-1353, T-1358 | one further way after three failures in beta.4: `a_further_way_is_taken_after_three_failures`. The rest: missing | beta.6 |
| 6. The same host key connects again, another stops | T-1360 | a reconnect in beta.4: `a_killed_connection_ends_its_command_and_the_next_one_runs`. A restart with another key: exists in the code, not proven | beta.6 |
| 7. Profiles and two versions side by side | T-1361 | exists in the code (`--home`), not proven for two versions | beta.6 |
| 8. An update while a mux runs | T-1301, T-1362 | the mux hands over, in beta.4: `nothing_is_cut_by_a_change_under_load`. The files of a dial program on Windows: missing | beta.6 |
| 9. No mux is left by itself | T-1348, T-1363 | missing | beta.5 |
| 10. One JSON line for each failure, with a word, the code and `sent` | T-1364 | `mux exec --result FILE` has them, in beta.4: `the_object_says_whose_end_it_was`. Each other failure: missing | beta.5 |
| 11. The command for the ticket | T-1365, T-1358 | a time limit, the last line of stderr and a stop at 77 in beta.4: `a_refusal_of_the_program_ends_the_start_with_its_code`, `a_program_that_never_answers_ends_at_the_limit`. One run at once for a lease: missing | beta.6 |
| 12. `-L`, `-R`, `-D` over the mux, one ends alone | T-1298 | in beta.4: `tunnels_come_and_go_beside_a_stream` (`-R`, Linux) | beta.4 |
| 13. Copies with resume and several streams over the mux | T-1309, T-1311 | missing over the mux; `cp` has both with a login of its own | after beta.6 |
| 14. A proxy with a password, a company's certificate, no secret in a log or a process list | T-1367 | `podssh ssh` in beta.4: `the_session_goes_inside_the_tls_of_the_proxy_with_its_credentials`. Through a mux: not proven | after beta.6 |
| 15. Under 10 MB for each file, little memory for each of 60 machines | T-1339, T-1330, T-1368 | missing: the full file for Linux x86_64 had 47.0 MB (2026-12-26). 40 machines took 17.3 MiB of private memory on Windows | after beta.6 |
| 16. A way back to stock `ssh` | T-1301, T-1350 | in beta.4: a stop holds (`starts_at_once_make_one_guard_and_a_stop_holds`), and `autostart off` removes the entry | beta.4 |

The same need behind the points, `podssh net` (machines reach each other by name): T-1319 to T-1330, directly after beta.6. To beat:
1.40 s for a login and 2 to 9 s to join.

## Prove

Each row is "in" a released version with its test or measurement named, and dot-bridge says that it ships podssh. `cargo todo check` holds each id.

# T-1360: No test restarts a machine with the same host key and with another one

**Source:** dot-bridge's sixteen points of 2026-12-29 (6), no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** open

## Problem

A machine that restarts must come back by itself with the same key, and must stop the mux with another key. No test restarts a server so.

## Premise

- Read: the link gives `host_key_changed` (`crates/podssh-cli/src/mux/engine/link/ssh/failed.rs`), and `a_new_key_and_address_are_used_at_once`
  changes the entry, not the server under it.
- T-1304 says that no one test gives 77 from a process for the wrong key.

## Approach

A test with a server that stops and starts again at the same place, once with its key and once with another one.

## Prove

Same key: the next command runs with no other call. Another key: 77, `sent` false, `host_key_changed`, and nothing is sent. Both with OpenSSH's `sshd`.

# T-1361: Two versions of podssh and several profiles on one PC are not tested side by side

**Source:** dot-bridge's sixteen points of 2026-12-29 (7), no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

Two programs of dot-bridge, each with its own podssh, must not share a socket or a pipe name, and no mux of one serves the other.

## Premise

- Read: `--home` gives a place of its own (`docs/cli.md`). No test runs two versions.

## Approach

A test with two homes and two builds on Linux and Windows. Where a name is shared, put the home into it.

## Prove

Two versions run at once: each `status` lists its own machines only, and a `stop` in one home leaves the other as it was.

# T-1362: An update cannot replace the files that a dial program of a running mux holds

**Source:** dot-bridge's sixteen points (8) and its list of 2026-12-29 (12), no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

On Windows a program that runs keeps its files in use. `mux restart` hands over the mux, and the dial programs of the old one end only with their work.

## Premise

- Measured by dot-bridge: the dial program of a running mux kept its files in use.
- Read: `docs/cli.md`, "A new version": the old process ends what runs there, then itself.

## Approach

`restart` says for each machine what still runs in the old process and keeps a file open. A choice ends the old one when nothing runs.
The new process starts the dial program from its new path.

## Prove

On Windows: an update while a mux with a dial program runs. After the restart and the end of the running commands no file of the old version is in use, and the answer named what was open. Run with `cargo test -p podssh-cli`.

# T-1363: A mux does not end by itself after its last user is gone

**Source:** dot-bridge's sixteen points of 2026-12-29 (9), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A mux stays logged in after the last lease ended, after a crash of the program that started it, or after a sign-out.

## Premise

- Measured in #466: one mux was there after 50 minutes. T-1348 covers a deleted home alone.

## Approach

`start --until-idle TIME` ends a mux that had no command, forward or stream for TIME. `--while-pid PID` ends it when that process is
gone. A sign-out ends each process of a home with no entry of `autostart`.

## Prove

Tests on Linux and Windows: the time passes, or the named process is killed, and no process of the mux is left within 40 s. A command that runs goes on to its end. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01: `mux start --until-idle TIME` and `--while-pid PID` end the whole home, and `--idle-limit TIME` of a machine ends a
connection that nobody uses, with its dial program. `docs/cli.md` says what is use. Decision: the home is then stopped as
after `stop --all`, so `exec` gives 69 until a `start`, as T-1386 decided; a caller that is late would else start it for nobody.
What was sent goes on beside a new `start`. On Linux `cargo test -p podssh-cli --test mux_life --test mux_until` proves it
in each shape of the home: an owner that is a zombie, 48 commands at the moment of the end, a stop after it. A sign-out was not
built: `--while-pid` with a process of the sign-in does that. Windows was not tested here. macOS refuses `--while-pid`, as
podssh does not know the birth of a process there.

# T-1364: Most failures of the mux give no word, code and `sent` in one line that a program reads

**Source:** dot-bridge's sixteen points of 2026-12-29 (10), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** open

## Problem

A 255 with no `sent` does not say if the command ran. Only `mux exec --result FILE` says it.

## Premise

- Read: `docs/cli.md` gives the object of `--result` with `sent`, `reason_code` and `kind`.
- `connect`, `forward`, `check` and the start give a line of text on stderr.

## Approach

With `--json`, or `PODSSH_ERRORS=json`, each failure of a `mux` command is also one JSON line on stderr: `reason_code` from one
list that `docs/cli.md` holds, the exit code, `sent` true or false, and the text.

Also, from the gap list of ToolKit's wrappers (2026-12-31): `docs/cli.md` holds one list of the reason words. A word that is not in
the list becomes `internal` (`crates/podssh-cli/src/mux/home/answer.rs:113`); say which words can come. The exit codes 69, 75 and 77
can also be a remote command's own, and `ssh`, `job` and a mux with no home give 255: the line says whose code it is. T-1427 holds the
versions of the JSON forms.

## Prove

A table-driven test: each failure of each `mux` command gives one line with the three values, and `sent` is false only where the server got nothing.

## Done

2027-01-01. Mux diagnostics identify whose status was returned. The machine result keeps
its boolean send field. An ambiguous submission is unknown on stderr, and
an unrecognized peer reason survives in the error text.

# T-1365: Two dial programs with one credential can run at once

**Source:** dot-bridge's sixteen points of 2026-12-29 (11), no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A command for a cookie and a ticket must never run twice at once for one lease. The home limits the dials to four, not by lease.

## Premise

- Read: four locks in the home, `dial-1.lock` to `dial-4.lock` (`docs/cli.md`, "Ways and dials").
- Held by tests: the time limit of a dial, the last line of stderr as the reason, and a stop at 77.

## Approach

`--dial-group NAME` for `add` and `change`: the machines of one group dial one after the other. After a 77 of one, the others of the group wait too, until a `start`.

## Prove

Ten machines of one group and a dial program that counts itself: never two at once. After a 77 no further run until `mux start`.

# T-1366: `rsync`, VS Code Remote and JetBrains through the `Host` block are not tested

**Source:** dot-bridge's sixteen points of 2026-12-29 (4), no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

dot-bridge's users reach a machine with these tools. A test covers `ssh`, `scp`, `sftp` and `git` alone.

## Premise

- Read: `crates/podssh-cli/tests/mux_openssh.rs`.

## Approach

Add `rsync` to the interop harness. For the two editors, record what each one runs on the server and over the block, and test that.

## Prove

`rsync` both ways with equal digests on Linux. One connect of VS Code Remote and of JetBrains Gateway through the block, recorded in `docs/STATUS.md` with its date.

# T-1367: A proxy with a password and a company's certificate are not tested through a mux

**Source:** dot-bridge's sixteen points of 2026-12-29 (14), no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A mux must pass `HTTPS_PROXY` with a name and a password and `--ca-file`, and put no secret into a log or a list of processes.

## Premise

- Read: `crates/podssh-cli/tests/https_proxy.rs` covers `podssh ssh`. `the_log_shows_no_option_of_a_machine` covers the options in `mux.log`.

## Approach

The stand-in proxy of `https_proxy.rs` under `mux start`, a reconnect and `restart`.

## Prove

The session goes through. The password is in no line of `mux.log`, of `status --json`, or of the command line of a process.

# T-1368: The memory of a home with 60 machines on a small PC is not measured

**Source:** dot-bridge's sixteen points of 2026-12-29 (15), no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

dot-bridge runs up to 60 machines on one small PC. 40 are the largest number measured.

## Premise

- Measured, 2026-12-26, Windows: 40 machines at rest, 17.3 MiB of private memory in two processes (`docs/cli.md`).

## Approach

Measure 60 machines at rest and under a command each, on Windows and Linux, with the dial program beside the mux.

Also, from the gap list of ToolKit's wrappers (2026-12-31): measure with one tunnel for each machine. Measured that day with 30 machines
and tunnels: 506 MB private in 121 processes, of which podssh's own process 15.9 MB; the dial programs are the rest.

## Prove

A row in `docs/STATUS.md` for 60 machines, and a test that fails above the limit that the row sets.

# T-1370: What the review of the held commands (T-1343) left

**Source:** the review of `c903e3540`, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The hold of a command after a quiet time has four gaps. Each was found by reading; none is measured.

1. With a jump host each byte of the jump host counts as an answer of the machine. With `-J bastion`, `ClientAliveInterval 15`
   there and a silent break behind it, a command goes into the dead leg for 1 to 2 s after each such byte, and the silence is forgotten.
2. A `-R` whose port another program holds asks for the connection again, 15 s apart at most. Each try counts as use, so the
   machine is asked each 1.5 s for ever.
3. More than 4 MiB of input to a held command, while the process of the home ends or hands over, gives 69 `not_running` with the
   kind `refused`. The guard starts the process again.
4. The scripted machine of the tests answers after 40 ms in each test: no test has a steady round trip of 1 to 3 s.

## Premise

- Read: `holds` in `crates/podssh-cli/src/mux/engine/link/held.rs`; the clock of the last byte is on the outermost stream (`crates/podssh-cli/src/mux/engine/link/ssh.rs`).
- Read: `keep` in `crates/podssh-cli/src/mux/engine/tunnels/remote.rs`.
- Read: `Failed::ended` in `crates/podssh-cli/src/mux/client.rs`.
- Read: `crates/podssh-cli/src/mux/engine/link/script.rs` sleeps 40 ms before an answer.

## Approach

1. With more than one hop, only the answer of the question counts. The manual names this limit.
2. The own try of a tunnel is no use of the connection.
3. For a machine of a home the kind is `retry`.
4. The scripted machine takes its round trip from the test.

## Prove

Each run fails before its repair:

1. A jump host that sends a byte each 15 s and a machine behind it that is silent: a command after such a byte is not sent.
2. A `-R` whose port is held: with no command, the questions to the machine stop.
3. More than 4 MiB of input to a held command while the process of the home ends: the kind is `retry`.
4. A round trip of 1 s and of 3 s: a command after a quiet time is sent once, and none is lost or refused.

Run with `cargo test -p podssh-cli`.

# T-1374: A machine of a home does not find a login key that was given by a relative path, and does not say so

**Source:** the trial of the README of the candidate of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`mux add NAME ... -- -i key` is taken. The process of the home runs in another directory, and the login ends with "Permission denied" (77). No
line says that the file was not found.

## Premise

- Measured, 2026-12-29, Linux: with the whole path the same login works, and after `mux change` to the relative one it ends with 77.

## Approach

`add` and `change` write each path of the words whole, by the directory of the caller. A key file that is not there is named, by `add` and
by the login that fails.

## Prove

A test with a relative `-i`, `CertificateFile` and `UserKnownHostsFile`, and one with a key that is not there: the line names the file.

# T-1382: A mux over `node://` waits for the relay where `podssh ssh` changes roads

**Source:** a user's trial of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** open

## Problem

A way of a node is away. A mux waits for the relay, and a plain `podssh ssh` to the same node is on another road much sooner.

## Premise

- Measured, 2026-12-29, by a user: the mux waited 154 s, `podssh ssh` changed roads after 30 s.
- Read: the mux dials with `node_roads::reach_any` (`crates/podssh-cli/src/mux/engine/link/ssh.rs:215`). The cause is not known.

## Approach

Find where the time goes with a silent relay stand-in, then make the mux dial as `ssh` does.

## Prove

A node with a silent relay and a live DERP stand-in: a command through a mux works in the same time as through `podssh ssh`, within 2 s.

# T-1383: `mux remove` cannot drain: nothing waits for what was sent, and nothing names what is under way

**Source:** dot-bridge's four wishes of 2026-12-29, from building podssh in, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A program that ends a lease must know what still runs. `remove` gives up at once, and on a slow line commands start on the machine after
it.

## Premise

- Measured by dot-bridge, 2026-12-29: on a silent line 0 commands start after the end of a machine. On a slow line (0.4 s each way) 1 to 7
  start up to 0.3 s late in 9 of 20 rounds, and at a take-over a median of 8, up to 1.4 s late.
- Measured the same day: `mux stop --wait 3 NAME` gives 64, though `--help` names `--wait`. `mux check` takes no `--json`.

## Approach

`mux remove NAME --drain SECONDS`: take nothing new, give up what waits (69), and return when each sent command ended, or name those
that did not, with an exit code of their own. Make `stop --wait` work, or take it out of the help. Give `check` a `--json`.

## Decision

A generation of the machine shares a record of admissions across reconnects. A hand-over keeps a stream to the previous process so that a drain can reach earlier commands. A silent server cannot prove that an exec request in flight will never start. Report it by ID and keep its outcome unknown. Exit 79 follows the last sysexits code and distinguishes this case from a failed request to stop.

## Prove

On a slow line, 20 rounds of 20 commands: after `remove --drain` returned no command starts, and each one under way is named.

## Done

`remove NAME` and `stop NAME` take `--drain SECONDS`. Admission closes first. 0: each command that was sent is over, and none starts any more;
79: `remaining` names by its id what may still run, and `unnamed` counts what nobody can name. An immediate stop with uncertain work gives 79
too. The off mark records the uncertainty before the daemon is asked, and an explicit start begins anew. A predecessor in a take-over is asked
over its stream. `cargo test -p podssh-cli --test mux_end` holds it: slow, silent and returning lines, 20 commands a round.

2027-01-01: the ids outlive the process that sent them (`crates/podssh-cli/src/mux/home/pending.rs`): one file for each machine and process, 24 KB
for ever, a row written in place with no new file and no flush, beside the other waits of a command. Of more than 256 only the number is
kept. On a full disk commands go on, and a drain after the death of the process gives `unnamed`; a home that takes no change at all refuses the
command (75, `command_record`, `sent` false). On a real Windows `scripts/windows-mux/t22_pending.py` names both commands of a killed mux. Not
covered: a loss of power of this host, as nothing is flushed.

# T-1384: The manual does not promise that no waiting command is sent after `mux remove` returned

**Source:** dot-bridge's four wishes of 2026-12-29, from building podssh in, no issue
**Category:** docs
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A program relies on the order: when `remove` returned, each waiting command is given up with `sent` false. No text says so.

## Premise

- Measured by dot-bridge, 2026-12-29: it held in its tests. It is not promised.

## Approach

Write the promise for `remove` and `stop NAME` into the manual and `docs/cli.md`, and hold it with a test.

## Decision

State the promise for acknowledged ends (0 and 79). A timeout while reaching the mux cannot make that promise. Separate queued work from SSH requests that may already be in flight.

## Prove

A test: callers that wait at a held line, then `remove`; each ends with `sent` false before `remove` returns or right after it.

## Done

2027-01-01, `f2c296501`. The manual and `docs/cli.md` promise it for each end that was acknowledged (0 and 79): when `remove` or `stop NAME` returned, no waiting command is
sent, and its client hears 69, `not_running` and `sent` false. A stop that gave 75 promises nothing. `mux_end::what_waits_is_given_up_and_never_sent` and
`mux_end::answer::a_lock_and_a_stop_before_the_answer_win` hold it.

# T-1385: A session that a mux opened ahead can take a command while the line is silent

**Source:** dot-bridge's four wishes of 2026-12-29, from building podssh in, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A command goes into a channel that was opened ahead, and starts on the machine when a silent line comes back.

## Premise

- Measured by dot-bridge, 2026-12-29: without its own `--ahead 0`, 2 to 3 commands for each silence were on their way. With it each warm
  command costs one round trip more (0.85 s to 1.68 s at 0.8 s of round trip).

## Approach

At a `remove`, close the sessions ahead first. No session ahead takes a command while bytes to the server have no answer.

## Decision

A byte can belong to another channel. Use the existing SSH ping and its own reply for each competing request. Concurrent pings travel together. This avoids a change to russh and keeps an idle warm command at one round trip.

## Prove

A held line with sessions ahead: no command starts after `remove`, and a warm command on a good line still takes one round trip.

## Done

On a connection with other work a command first asks for an answer of its own; many at once share that round trip. A warm command alone takes
one round trip. A held line admits one command and no second (`mux_end::a_silent_line_gets_one_command_and_no_second`), and the sessions ahead close
when admission stops. 2027-01-01, `v1.1.0-beta.5` and this one in turns, 200 warm commands each, median and 95th: 9.9 and 15.4 ms against 8.9 and
14.7 ms at 0 ms, 65.9 and 101.4 against 64.5 and 101.3 at 50 ms, 300.8 and 338.6 against 299.0 and 333.5 at 285 ms.

# T-1386: `mux exec` starts the mux of a home that somebody ended on purpose

**Source:** dot-bridge's four wishes of 2026-12-29, from building podssh in, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A program ends a mux to end its work. A waiting caller starts it again, and its command is sent.

## Premise

- Measured by dot-bridge, 2026-12-29: after the process was killed, waiting callers started it again and all 20 commands ran.

## Approach

A switch, for the home or for the call, that forbids `exec` to start a mux that was ended; else 69. Read T-1350 first.

## Prove

A home with the switch: after `stop` and after a kill, `exec` gives 69 and no mux starts.

## Done

2027-01-01, `f2c296501`. `--no-start` of `exec`, `connect` and `ssh-config`: nothing starts, 69 where nothing of the home runs, and `sent` is false. A command that waited at a
process that was killed gets the same, on Windows too since T-1420. `cargo test -p podssh-cli --test mux_no_start` passed on Linux, and
`scripts/windows-mux/t20_ended.py` on a real Windows: 69 nine times, and the one without the flag ran once.

# T-1391: A server that closes without a word is dialed 21 times in five minutes

**Source:** dot-bridge's test of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

podssh cannot tell such a close from a loss. A server that bans by count can ban the client.

## Premise

- Measured by dot-bridge, 2026-12-29, a wrong key and a line that ends before the answer: 21 logins in 5 minutes, with pauses that grow from
  5 s to about 30 s.

## Approach

After the third end during a login with no command sent, pause much longer, as after a refusal. Say it in the manual.

## Prove

A door that always ends the login: at most 6 logins in 5 minutes, and a door that opens again is used within its pause. A unit test with a stand-in: `cargo test -p podssh-cli`.

# T-1395: `mux status` does not name the commit of the running mux

**Source:** dot-bridge's test of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

After an update a caller cannot tell which build a mux still runs.

## Premise

- Asked by dot-bridge, 2026-12-29 (its F6).

## Approach

Put the commit beside the version in `mux status` and its JSON.

## Prove

A test reads both from a running mux. A unit test with a stand-in: `cargo test -p podssh-cli`.

# T-1399: On Windows an `exec:` proxy program in a path with spaces needs quotes inside the words

**Source:** a user's trial of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A program under `Program Files` is hard to name, and the wrong form gives a line that does not help.

## Premise

- Measured, 2026-12-29, by a user, on Windows.
- Read: `exec:` splits its words with single and double quotes alone (`docs/cli.md:7045`).

## Approach

Say the form in the manual with an example, and name the word that was not found.

## Prove

A test with a program in a path with a space, through `ProxyCommand=exec:` and `mux`.

# T-1400: The line "the connection was lost:" can end with no reason

**Source:** a user's trial of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A log says that the connection was lost and gives nothing after the colon.

## Premise

- Measured, 2026-12-29, by a user, after a `mux change` of a fallback alone, which ended an idle connection.
- Read: the line takes the reason as it is (`crates/podssh-cli/src/mux/engine/told.rs:104`).

## Approach

Give each end a reason: a change of the machine, an end of the far side, a time limit.

## Prove

A test: each way to end a connection gives a line with words after the colon. A unit test with a stand-in: `cargo test -p podssh-cli`.

# T-1401: On Windows a machine name that the home does not have gives 69, not 78

**Source:** dot-bridge's test of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A program that reads 69 starts the home, asks again, and never learns that the name is wrong.

## Premise

- Measured, 2026-12-29, Windows: `mux exec --home H nobody` gives 69 `not_running` with the hint to start it.
- Read: the check for an unknown name is for Unix alone (`crates/podssh-cli/src/mux/client.rs:80`).

## Approach

Make the check for Windows too.

## Prove

On Windows an unknown name gives 78 in a running home and with no machine. A unit test with a stand-in: `cargo test -p podssh-cli`.

# T-1402: On Windows `mux add` refuses a host key or login key file that another account may write, as in `Downloads`

**Source:** dot-bridge's test of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The first step of a new user fails, and the line names a SID and not an account.

## Premise

- Measured, 2026-12-29, two users: `mux add --host-key FILE` with a public key file in a folder below `Downloads` is refused (78); a key
  file there too. The key as text works.

## Approach

A public host key is no secret: read it, and warn where others may write it. Name the account. Test the `icacls` line that the message gives.

## Prove

On Windows, a public key file with a second writer is taken with a warning, and the `icacls` line of a refusal repairs the file.

# T-1403: A command sent into a silent line is told as lost only after 36 to 40 s

**Source:** dot-bridge's test of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A caller waits long for the answer that its command may still run.

## Premise

- Measured by dot-bridge, 2026-12-29, Windows: 10 of 10 commands sent within 1 s of a break ended with 255 after 35.9 to 40.4 s.

## Approach

Read which limits add up to that time, and shorten them where a live slow line is not cut.

## Prove

A held line: the 255 comes within 15 s, and 30 s of silence on a slow good line still end with 0. A unit test with a stand-in: `cargo test -p podssh-cli`.

# T-1408: `mux status` has no `--quiet`, and `mux ssh-config` writes no way back with `--fallback`

**Source:** a user's trial of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A user writes the `Match ... exec` block by hand, and on Windows must throw the output away.

## Premise

- Asked by a user, 2026-12-29: `mux status --quiet`, and `mux ssh-config --fallback` that writes the `Match originalhost X exec` form.
- Measured: Win32-OpenSSH passes the output of such a command into its own.

## Approach

`ssh-config --fallback` writes the block with `mux check` (75 on a silent way) and the output thrown away, for each system.

## Prove

Stock `ssh` with the written block takes its old way while no mux runs, on Linux and Windows, and its output holds no line of the check.

# T-1409: A way that is only full looks silent after 2 s, and the mux logs in a second time

**Source:** a user's trial of the candidates of v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

40 commands at once over a slow way fill it. The mux takes the 2 s with no byte as silence and makes a second login.

## Premise

- Measured by a user, 2026-12-29, 40 commands at once to a far machine.

## Approach

Count bytes that leave as a sign of life, or wait in round trips of the way, without weakening T-1343.

## Prove

On a narrow shaped link, 40 commands at once make one login, and a really silent line still holds its commands back. A unit test with a stand-in: `cargo test -p podssh-cli`.

# T-1413: The mux ends a session that would come back, because a new connection answers over another road

**Source:** the acceptance rig of the roads of a node on v1.1.0-beta.4, 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A command through `podssh mux` is lost (255) where the same command through `podssh ssh` is kept. A session over `node://` waits for its
road, a new connection gets in over another one, and 30 s later the mux ends the old one with all that runs on it. `mux.log` says nothing.

## Premise

- Measured twice, 2026-12-29: the pair cut at 60 s, DERP at 180 s, the transit relay at 300 s, DERP back at 598 s. The commands of the mux
  were lost 267 s after their start; `podssh ssh` kept the same session through 420 s with no road.
- Read: the rule that a silent connection is gone once another one answers for 30 s is right for a transport that ends with its link. A
  session of the resumable layer is kept by the far side for its `--resume-deadline`.

## Approach

The task of a road tells who holds its connection that the link is lost, and until when the session is kept
(`crates/podssh-cli/src/ssh/transport/carriage.rs`). The link of a mux ends no such connection because another one answers, counts it in no
place of the two, and holds eight in all. A way that cannot say so keeps the rule. The status, `mux.log` and the line of who waits say that a
connection waits for its road.

## Decision

Use the same test as the resume loop, a completed layer handshake with resumes enabled. A lost-link notice can arrive
after SSH stopped answering. Waiting for the notice before protecting the connection leaves a race. An address can lead to
a plain stream and a program can hide the road, so neither its name nor its scheme proves that a session can resume.

Keep the two ordinary places and one dial at a time. Silent resumable connections count only toward a total of eight.
Two places in all would strand new commands on the second outage. An unlimited list would let repeated cuts exhaust the home.
A silence limit chosen by the user still applies. Older homes cannot distinguish the default from an explicit 600 s, so
treat that value as the default until the user sets it again. The road keeps its own deadline even with a zero silence limit.

A spare can lose its handshake before the normal resume window starts. Include the handshake timeout in the
upper bound until that attempt ends, then report the revised deadline with the original time of loss.
Record an idle wait or an explicit change of machine as a local end without counting a network failure.

## Prove

1. `cargo test -p podssh-cli --lib mux`: five minutes beside a connection that answers, its own deadline, a far side that does not know the
   session, a plain connection, three generations, eight at most.
2. `cargo test -p podssh-cli --test mux_road`: a node of the pair on the loopback, its road away for 55 s.
3. The rig of the roads, `mux-ssh` in full: 600 of 600 lines, exit 7, 1 GB equal.

## Done

2026-12-30, Linux x86_64. The link checks the session negotiated by its own road before considering another
login as evidence of loss. A waiting session keeps its commands, including those inside another SSH channel.
The status adds `waits_for_road` with the generation, two UTC times and the number of commands and streams.
The log records the wait and its outcome. An opaque program still follows the plain rule.

`cargo test -p podssh-cli --lib mux` passed 142 tests. With a static musl build, the full mux-ssh and mux-scp
runs each gave 600 numbered lines, one start, exit 7 and 1,000,000,000 bytes equal by SHA-256. Three short runs
of each gave 60 lines and 5,000,000 bytes each, also equal. The longest full gaps were 431.880 s and 453.314 s.

# T-1414: A login in the first seconds after a road came back fails at once, where a wait of seconds would do

**Source:** the road test of v1.1.0-beta.4 (`scripts/ways-rig`), 2026-12-29, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

A user types a command as soon as the network is back, and it ends with 255 after 7 s. The node comes to the same road some seconds later.

## Premise

- Measured with `v1.1.0-beta.4`, all roads cut and DERP back at 598 s: a login ended with 255 after 7.1 s, "the DERP road: no link to the node",
  and the node was at its server again at 606 s. In two other runs it was there 7 s and 30 s after the return.
- Read in the node's log: a connect in flight ends after 19 s, then the pause, which grows to 45 s.

## Approach

The node ends a pause early when the host's network changes or another of its roads comes back. A client whose roads all said "no link to
the node" tries them again within its time for the login.

## Decision

The client has 45 s for a cold road search unless ConnectTimeout sets the time. The
11 s and 33 s attempts cover the measured returns and leave room for a greeting.
Retries precede the stream handoff. Shorter budgets place the first retry halfway
through the budget when that is sooner. A mux with its own backoff owns its dials.
A cold DERP fleet search holds the home connection while it tries one fallback
connection at a time. A node can then return home without another public login.
Once a road wins, unused connections close. The winning socket retires with its link.

## Prove

`python3 scripts/ways-rig/run.py --mode short --case ssh`: a login 1 s after the return works with one try, in ten rounds.

## Done

2026-12-30: The client half waits after a unanimous absence. The node half remains open:
interrupt its reconnect pause when its network changes or another road reaches home.

# T-1417: A control master can report a command as unsent after losing its answer

**Source:** Review of the mux for programs, 2026-12-30
**Category:** defect
**Milestone:** M10
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

An exec reaches the server. A missing reply looks like a refusal, so a caller could repeat the command.

## Premise

In `crates/podssh-ssh/src/mux/msession.rs`, the master sends FAILURE for both a missing answer and a refusal.
In `crates/podssh-ssh/src/mux/client.rs`, neither records an end. The Unix client then writes sent false.

## Approach

End the control stream for a podssh client when a submitted request has no confirmed start.
Recognize the ambiguous failure of an older master too. Keep a refusal to open the channel distinct.

## Prove

`cargo test -p podssh-ssh --lib mux` with a server that receives exec and closes without acknowledgment.
`cargo test -p podssh-cli --test mux_master` with OpenSSH, including a refused channel.

## Done

2026-12-30, in the commit for T-1417. The Unix client records the uncertain start as lost, including
the failure text of beta.4. A master closes the stream for clients that requested loss reporting if
it submitted the request and cannot confirm the start. No new message is needed.
The SSH library mux tests passed (18), including the unanswered exec and the older reply.
All seven mux_master tests passed with OpenSSH, including the refusal before exec.

# T-1420: `mux exec` can say `no_answer` and `sent` false in the moment in which the command goes out

**Source:** a reading of the repairs of `v1.1.0-beta.5`, 2026-12-30, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A client whose patience ends reports 75 with `sent` false. If the mux writes its word "sent" in that moment, the command runs all the same, and a
program that believes the result sends it again.

## Premise

- Read: `crates/podssh-cli/src/mux/client_exec.rs`: the timer can win after a read that was pending, and nothing is read after it.

## Approach

Once the request was written whole, the end of the patience is `unknown`. Or the mux waits for a word of the client before it sends the
command, so that 75 stays certain.

## Prove

A stand-in of the mux that writes "sent" as the time ends: the result never says `sent` false. `cargo test -p podssh-cli --test mux_home`.

## Done

2027-01-01, the second approach: the mux says that a session is there, and sends the command only after the client's word
(`crates/podssh-cli/src/mux/client_exec/exchange.rs`, `crates/podssh-cli/src/mux/engine/exec.rs`). Until the client wrote it nothing ran, whatever ended
the wait, and `sent` is false; from then on an end with no reply is `unknown`. The lock file and the stop are looked at after the answer. No
answer within 10 s gives the session back. `mux::client_exec::tests` has each order of events, and `mux_end::answer` the mux against a real `sshd`; each
fails without the repair. The program of `v1.1.0-beta.5` works as the client of this mux and as its mux, where the old `unknown` stays.
The answer costs 0.1 ms at the median of 1,000 warm commands on the local stream, where the same mux served a client with and without it in turns.

# T-1421: A road that a mux gave up goes on dialing until its session ends

**Source:** a reading of the repairs of `v1.1.0-beta.5`, 2026-12-30, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A mux that ends a connection by a silence limit of the user cuts its SSH alone. The task that carries the session in the layer resumes on, beside
the new login, up to 10 minutes.

## Premise

- Read: `crates/podssh-cli/src/ssh/transport/carriage.rs` has no way to cancel, and the guard of the login ends with the hand-over.

## Approach

The owner of the SSH connection holds the way to end the carriage: its `CLOSE` within a bound, then the end of the task.

## Prove

A test with a road that is away and a short `--silent-limit`: 15 s after the end no dial of the old session comes.

## Done

2027-01-01, `9fcbf97db`, `db0235373` and `828dc50cd` gave the mux a way to end the carriage and released relay legs on a failed or cancelled race.

# T-1426: A program reads the internal files of a home to learn which processes and which settings run

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A program hashes `registry.json` and reads `guard.json` and the list of processes to learn whether the running mux is the one that it
started. Those files are no contract.

## Premise

- Read: `crates/podssh-cli/src/mux/home/status.rs:24` (`MachineStatus`) has `pid` and `version`, and no digest of the machine's
  settings and no start time of the process.

## Approach

`mux status --json` adds, for each machine, a digest of its entry (words, pins, fallbacks, settings) and the pid and start time of the
guard and of the mux process. `docs/cli.md` names these fields as the contract, and says that the files of a home are none.

## Prove

A test: a `change` of a machine changes the digest, and a new process changes the start time. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01: `mux status --json` has `start_time` of the guard beside `pid`, `processes` (the guard, each process of the
machines, and an older one that still ends its commands), and for each machine `settings_hash` and the `start_time` of
its process. `docs/cli.md` gives the form of the hash, which stays over versions, and says what `start_time` is on each
system. `mux add --replace` puts another machine in the place of a name, and what waited for the old one is not
sent. `cargo test -p podssh-cli --test mux_identity` and `the_hash_of_a_machine_stays_over_versions` prove it on Linux; a
program other than podssh made the expected hash. Windows was not tested here. macOS gives no `start_time`.

# T-1428: A mux has no end of its right: after a lease ended it still takes commands

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A program that lends a machine for a time needs a process of its own that removes the machine at the end. When that program dies, the
mux goes on.

## Premise

- Read: `crates/podssh-cli/src/flags/mux.rs` has no flag for an end time or for a check of validity.

## Approach

`add` and `change` take `--valid-until TIME` and `--valid-cmd COMMAND`. After the end, or when the command says no, the mux sends no new
command (69, `sent` false) and closes the sessions ahead. This goes beside T-1349 (lock) and T-1363 (end when idle).

## Prove

A test with a paused clock: a command before the time runs, one after it is not sent. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01: `--valid-until TIME` of `mux add` and `mux change`. It gives 77 and `expired`, beside `locked`, and not 69: the home
runs. It is looked at with the lock file, last before the request, by the clock of the host. `--valid-cmd` was not built: a
program that knows more than a time writes the lock file (T-1349). `cargo test -p podssh-cli --test mux_until` and the `rest_tests` of the
link prove it, with a sleep, a clock that jumps, and a machine that is gone with its time.

# T-1429: An exec road cannot say which way it took, at which phase it failed, and whether to try again

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A program that gives the authentication and the URL of a way also has to own the retries and the error words, because a dial program
tells podssh its stderr and its exit code alone.

## Premise

- Read: `crates/podssh-cli/src/ssh/exec_proxy.rs` gives the program its arguments and no channel for facts.

## Approach

The program may write one JSON line on a side channel: the route, the phase and a retryable code. The mux keeps the retry, the hedge
(T-1353) and the words. A program that writes none works as today.

## Prove

A dial program in a test that says `retryable: false` is not run again, and its route is in `mux status`. Run with `cargo test -p podssh-cli`.

# T-1430: A mux has no -W, so a jump through a warm machine needs a second login

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A program that goes through one machine to another with `-W` starts stock `ssh` or a new `podssh ssh` login.

## Premise

- Read: `crates/podssh-cli/src/flags.rs:149` gives `-W` to `ssh`; the table of `mux` (`crates/podssh-cli/src/flags/mux.rs`) has none.

## Approach

`mux connect NAME -W HOST:PORT` opens one `direct-tcpip` channel on the warm connection and joins it to stdio.

## Prove

`ssh -o ProxyCommand='podssh mux connect NAME -W %h:%p'` against two `sshd`: one login at the first. Run with `cargo test -p podssh-cli`.

# T-1434: A mux on Windows does not notice a changed network or a wake from sleep

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

After a sleep or a new network a mux waits for the silent limit of its links before it dials again. Linux wakes them at once.

## Premise

- Read at `dea5d1fba`: `follow` of `crates/podssh-cli/src/mux/engine/host_watch.rs` returns a future that never ends on Windows.

## Approach

`NotifyRouteChange2` and the notice of resume from suspend call the same `changed` as on Linux.

## Prove

A test with a stand-in of the two notices; on a real Windows, a new network makes the next command go within seconds. Run with
`cargo test -p podssh-cli`.

## Done

2027-01-02. Windows tells of a changed route, a changed address and the end of a sleep, and macOS of the first two (`crates/podssh-cli/src/mux/engine/host_watch/`);
each system is looked at every 2 s beside that. Then each connection is asked at once, a dial that waits for its time goes at once, and the
log says so. Windows Server 2025, two minutes in which each dial failed, then a new default route: a connection 0.6 s after the route, five
times of five; the code of beta.6 took 0.0 to 8.3 s, as its next try came. A line that died within five minutes of a command is found in 3 to 4 s with
and without the notice, as the mux asks that often. With it a way whose line stalls again and again gets no new work, and a command on a line
that stands still lives while its program does (`link/flap_tests.rs`). On macOS the code is compiled and tested by GitHub's job alone.

# T-1435: A mux on macOS does not notice a changed default route

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

macOS has the check of the clock for a sleep, and no check of the routes.

## Premise

- Read at `dea5d1fba`: `now` of `crates/podssh-cli/src/mux/engine/host_watch.rs` reads the routes on Linux only.

## Approach

A routing socket (`PF_ROUTE`) gives the change.

## Prove

A test with a stand-in of the socket; on a macOS runner a changed route calls `changed`. Run with `cargo test -p podssh-cli`.

# T-1436: A home dials four machines at once, and this number is fixed

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Thirty machines took 34.6 s to connect. A machine with a waiting command stands behind the others.

## Premise

- Read: `crates/podssh-cli/src/mux/home/slots.rs:13` (`MOST = 4`).
- Measured, 2026-12-31: 30 machines connected, each with a tunnel, after 34.6 s.

## Approach

A setting of the home for the number of dials at once, and a machine with a waiting command dials first. T-1365 (one dial for one
credential) is a different limit.

## Prove

Thirty machines of a test: with a higher number they connect sooner, and a command for the last one is served first. Run with
`cargo test -p podssh-cli`.

## Done

2026-12-31, in `v1.1.0-beta.6`. `mux start --all --dials N` sets the number of the home, 1 to 64, and `auto` takes it back. With none, the dials
through one helper program go from four up to 32 as the logins work, and back to half after a failure; four go toward one server. A machine that a
command waits for is dialed first, and a dial that hangs gives its place back after 10 s (`crates/podssh-cli/src/mux/home/slots.rs`). 30 machines
over a program that answers after 2.5 s, 8 of them silent: the other 22 are connected after 17 to 19 s on Linux and on Windows.

# T-1437: mux add takes one machine for each call, and nothing applies a list

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A program with 30 machines and 30 tunnels starts 60 processes to set them up, and must find by itself what is already there.

## Premise

- Read: `crates/podssh-cli/src/mux/home/cmd.rs:147` (`add`) takes one name and one host.

## Approach

`mux apply FILE`: a JSON list of machines and tunnels. It adds, changes and removes to make the home equal to the file, and says each
change. A second call with the same file changes nothing.

## Prove

A test: apply, apply again, then a changed file; the registry equals the file each time. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01: `mux apply FILE [--prune]`, `-` for stdin. `cargo test -p podssh-cli --test mux_apply`: 60 machines and a tunnel in one
call, the same again with no byte of the registry changed, a changed one, and seven documents with a fault that change nothing.

# T-1438: mux exec takes one machine, so a command for many starts one process for each

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A program that runs one command on 30 machines starts 30 processes of podssh and collects their ends itself.

## Premise

- Read: `crates/podssh-cli/src/flags/mux.rs:115` gives `--all` to `start` and `stop` only.

## Approach

`mux exec --all` or a list of names, with one JSON row for each machine (status, `sent`, outputs under a limit), a limit of time for
each and for all. T-1311 gives `each` the warm connection; this is the verb of the mux.

## Prove

Twenty machines with one dead: 19 results and one clear error within the limit. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01: `mux exec --each NAME,NAME COMMAND` and `--all`. `--wait` bounds the wait until a command is sent, as with one machine, and no command that runs. `cargo test -p podssh-cli --test mux_each`: twenty machines ran side by side beside one that is away, one whose
time is over and a name that is none, each with its line within the limit.

# T-1440: Each dial program of a mux on Windows has its own console host

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** measurement
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

Eight machines had eight `conhost.exe`, 9.7 MB. Dial programs are most of the memory of a home.

## Premise

- Read: at `a05d49de7`, line 134 of `crates/podssh-cli/src/ssh/dial_program/life.rs` started each program with `CREATE_NO_WINDOW`; the process of the home is
  `DETACHED_PROCESS` (`crates/podssh-cli/src/mux/home/spawn.rs:96`).

## Approach

Measure first: one hidden console of the home that the programs share. Take it only when the memory falls, and no window shows.

## Prove

The private memory of 8 and 30 machines before and after, in `docs/STATUS.md`, on a real Windows.

# T-1450: At a restart on a busy host each waiting command reads the registry for itself

**Source:** the joined beta.6 restart under load
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

During `mux restart` the retiring process reads the registry for each waiting command, at most eight at once. On a busy host a command can wait past two seconds and get 75, `busy_elsewhere`, with nothing sent.

## Premise

- Read: `crates/podssh-cli/src/mux/engine/gate.rs:291-300`. Each call to `Gate::permission` starts a registry read when the process is retiring.

## Approach

Share one registry read among all commands waiting for the same takeover decision.

## Prove

Run `cargo test -p podssh-cli --test mux_takeover` under load.

## Done

2027-01-01. All that wait at a moment share one read that began after they asked (`crates/podssh-cli/src/mux/engine/gate_rounds.rs`), and
the look at the lock file has its own two seconds, so that a slow registry is no lock. `each_waiting_command_of_a_retiring_process_is_answered_in_time`:
400 commands, 50 ms for each look: all answered with one or two looks; the code of beta.6 refuses the last ones. `mux_takeover` on a Linux with
five processors under twelve busy loops, 4,000 commands across 20 restarts, three runs each in turns: the slowest command 352, 237 and 282 ms, with beta.6
202, 435 and 373; no command lost and none twice.

# T-1456: A `mux exec` whose command was sent waits for ever where the mux itself stands still

**Source:** a test of `v1.1.0-beta.6` from the outside, 2027-01-01, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A mux whose process is stopped, or whose host has no processor for it, answers nobody. A command that was not sent ends with its limit
(`--wait`), and one that was sent waits with no line and no end. A program that calls `mux exec` cannot tell that from a long command.

## Premise

- Measured, 2027-01-01, Linux, the mux stopped with `SIGSTOP` after the command was sent: `mux exec` says nothing and does not end.
- Read: `docs/releases/v1.1.0-beta.6.md`, "Known limits".

## Approach

The client asks the mux on a connection of its own, as `mux check` does, each 30 s while the command runs. With no answer it says so on
stderr and in the JSON of `--result`, and goes on waiting, as the command can run on. With `--mux-silent SECONDS` it ends then: `sent`
true, `lost` true, `kind` `unknown`, never a second try. A sleep of the host counts for nothing.

## Prove

`cargo test -p podssh-cli --test mux_faults`: a stopped mux, with the option and without it; one that stands still for 8 s is no loss.

# T-1457: `podssh operator --ca-file` with a file that is not there gives 69

**Source:** a test of `v1.1.0-beta.6` from the outside, 2027-01-01, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A CA file that cannot be read is the user's slip, and the exit codes give 66 for a file that is named and not there. `operator` finds it
only in the TLS handshake and says 69, unavailable, so a program tries again.

## Premise

- Measured, 2027-01-01: `podssh operator --ca-file /no/such NAME` ends with 69.
- Read: `crates/podssh-cli/src/operator.rs:162` takes the name of the file and reads nothing.

## Approach

Each command that takes `--ca-file` or `PODSSH_CA_FILE` reads the file before it dials, in one place, and refuses it with 66 and its name.

## Prove

`cargo test -p podssh-cli --test exit`: a table of the commands that take the flag, each with a file that is not there.
