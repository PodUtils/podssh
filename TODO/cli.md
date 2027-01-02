This file holds the work on the command line of podssh: the parser and its
refusals, `--help` and `podssh man`, the options of `podssh ssh` and
`podssh proxy`, the time limit of the commands that need one, and
`podssh keygen`. The rules behind these tables are in `docs/cli.md`.

# T-007: Bracketed IPv6 literal destinations are refused (GitHub #2)

**Source:** GitHub #2 (Nemo-010, 2026-10-08), re-measured by the reporter on
`3a88e1d`; measured again here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh ssh` and `podssh proxy` refuse each IPv6 literal with exit 64 before
they connect: `[V6]`, `[V6]:PORT`, `user@[V6]:PORT` and a bare `V6`. An
IPv6-only target cannot be reached by its address, but `docs/cli.md`
(lines 53-54 at `eaf9822`) says that "an IPv6 literal needs brackets". OpenSSH with
`ProxyCommand='podssh proxy %h %p'` fails too: it gives `%h` as the bare
literal.

## Premise

Measured offline (`PODSSH_OFFLINE=1`, the debug binary of `3ee70dc`):
`podssh proxy '[::1]' 22` exits 64, "'[' is not allowed".
`podssh proxy 2607:99c0:900:da::1 8079` and
`podssh ssh -T 'root@[2607:99c0:900:da::1]:8079' true` (also the bare, the
`ssh://` and the `-J` forms) exit 64, "':' is not allowed". `--direct` and
`-W '[V6]:8079'` reach the offline stop (255): only the relay path refuses.
OpenSSH 10.3p1 (`ssh -G -F none`, offline) gives `hostname 2001:db8::1` for
`root@[2001:db8::1]` and for `root@2001:db8::1`, and port 22 for
`[2001:db8::1]:8079`: it reads no port there.

Read: `parse_hop` already removes the brackets
(`crates/podssh-cli/src/ssh/hop.rs:30-103`). The refusal is `check_host`
(`crates/podssh-ws/src/names.rs:8-32`, re-exported by `podssh_relay::relay`), called at
`crates/podssh-cli/src/ssh/resolve.rs:326`, `crates/podssh-cli/src/proxy.rs:392`
and in `forward_path` (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:205-218`); since this
entry, each calls `check_target` there. Tests assert the refusal:
`PodUtils/podssh:crates/podssh-relay/src/relay.rs:351`, and `crates/podssh-cli/tests/proxy.rs`
(lines 49-50 at `eaf9822`).

Not known: how `/connect/<host>/<port>` takes a literal. The contract does not
say, and says "numeric hosts must be a strict dotted quad"
(`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:231`). Read in
GitHub #2, not verified here: the relay's `/trace` dials `[V6]:8079`.

## Approach

1. Measure first: an ignored live test in `PodUtils/podssh:crates/podssh-relay/tests/live.rs`,
   built like `open_github` (`PodUtils/podssh:crates/podssh-relay/tests/live.rs:15-31`), so the
   token stays in the process. It opens one public IPv6 target, chosen with
   `/trace`, by three paths: the bare literal, `%5B` and `%5D`, raw brackets.
   Give `/trace` its token in a header file, never on argv (`AGENTS.md`,
   section 4). Write the answers in `docs/relay.md`.
2. A target check beside `check_host`: a name that `check_host` accepts, or
   text that `std::net::Ipv6Addr` parses. A zone id does not parse, so the rule
   of `PodUtils/podssh:crates/podssh-relay/src/relay.rs:205-211` holds. Keep `check_host` for
   relay hosts, which are TLS names (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:190-203`,
   `PodUtils/podssh:crates/podssh-relay/src/pool.rs:148`).
3. `forward_path` writes the literal in the measured form. `podssh ssh` uses
   the new check at `crates/podssh-cli/src/ssh/resolve.rs:326`, and refuses
   `-4` with an IPv6 literal (64).
4. `podssh proxy` (`crates/podssh-cli/src/proxy.rs:384-394`): `HOST PORT` takes
   a bare literal (the `%h %p` form) or `[V6]`. One word takes `[V6]:PORT` and
   refuses `V6:PORT`: `2001:db8::1:22` is itself an address. Reuse the rule of
   `split_host_port` (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:356-375`).
5. Messages use `podssh_ws::dial::authority` (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:336-343`),
   not `host:port` (`crates/podssh-cli/src/ssh/transport.rs:190`,
   `crates/podssh-cli/src/proxy.rs:314`, where it is used since this entry). `known_hosts` keeps the literal as
   typed: `host_name` writes `[V6]:PORT` as OpenSSH does
   (`crates/podssh-ssh/src/known_hosts.rs:89-96`).
6. Same commit: `docs/cli.md` (lines 62-75 at `3cbf215`), the help at
   `crates/podssh-cli/src/positionals.rs:20` and
   `crates/podssh-cli/src/positionals.rs:267`, an example in
   `crates/podssh-cli/src/man/examples.rs:8-363`, `docs/relay.md`,
   `docs/STATUS.md`. Use `2001:db8::/32` in offline tests only: the relay
   refuses that range.

## Decision

Recommendation: send the form that the relay takes, in this order of
preference: the bare literal (`/connect/2001:db8::1/22`), then the brackets
percent-encoded. RFC 3986 allows `:` in a path segment, and does not allow a
raw `[` or `]` there. Raw brackets lost: a proxy or an edge can refuse them.
Use them only if the relay takes no other form. If it takes none, keep the
refusal with a message that says so, and ask the operator for a relay change.

## Prove

```sh
cargo test -p podssh-relay --lib -- ipv6
cargo test -p podssh-cli --test ssh_args -- ipv6
cargo test -p podssh-cli --test proxy -- ipv6
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh proxy 2001:db8::1 22 </dev/null; test $? -eq 69
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh ssh -T 'u@[2001:db8::1]:8079' true </dev/null; test $? -eq 255
cargo test -p podssh-relay --test live -- --ignored ipv6
```

The unit tests pass each IPv6 form, and refuse a zone id and `V6:PORT`. The
binary runs reach the offline stop (69 and 255, not 64), so no check of the
client refuses the literal. The live test shows the relay's answer. Plant:
make the new check refuse `:` again; both binary runs then exit 64.

## Correction

2026-10-08, measured (the Approach, step 1): the relay takes an IPv6 address
in `/connect/<host>/<port>` in each form tried: bare, `%5B` and `%5D`, raw
brackets, and `%3A` for each colon. The reading of GitHub #2 holds:
`/trace` reports `dialed_literal: true` and `address_family: 6`. But
`/trace` says `ok` for a dial that carries no byte: the relay's egress
reached no IPv6 host. Through it, the session opens and closes at once with
`1011 target closed before sending anything` (T-253, blocked on the relay's
operator).

2026-11-11, the take of `pod-relay` (PodUtils/podcrates): the test target `live` moved to `pod-relay` with its name; run it there with `cargo test -p pod-relay --all-features --test live`.

## Done

2026-10-08, in the commit "IPv6 addresses as targets: podssh sends the bare
literal to the relay".

- `podssh_relay::relay::check_target` takes a host name or a bare IPv6
  address (no zone id); `forward_path` writes the bare address
  (`/connect/2001:db8::1/22`). A relay host stays a TLS name (`check_host`).
- `podssh ssh` takes `u@V6`, `u@[V6]:PORT`, `ssh://u@[V6]:PORT` and the same
  forms in `-J` and `-W`. `-4` with an IPv6 address and `-6` with an IPv4
  address exit 64.
- `podssh proxy` takes `V6 PORT` (OpenSSH's `%h %p`), `[V6] PORT` and
  `[V6]:PORT`. `V6:PORT` in one word exits 64, and the message names the
  brackets.
- Messages bracket an IPv6 address (`podssh_ws::dial::authority`).
  `known_hosts` files a port other than 22 as `[V6]:PORT`, as before.
- When the relay closes the session to an IPv6 target at once, podssh adds
  a note: "an IPv6 target that closes at once usually means that the relay
  has no IPv6 route out", and for `ssh` the `--direct` remedy.
- `cargo test -p podssh-relay --lib -- ipv6` (2 tests),
  `cargo test -p podssh-cli --test ssh_args -- ipv6` and
  `cargo test -p podssh-cli --test proxy -- ipv6` pass. Offline,
  `podssh proxy 2001:db8::1 22` exits 69 and
  `podssh ssh -T 'u@[2001:db8::1]:8079' true` exits 255. Planted (the old
  refusal of `:` in `check_target`): both exit 64.
- Live (`cargo test -p podssh-relay --test live -- --ignored ipv6
  --nocapture`): the relay took `/connect/2001:4860:4860::8888/853`, then
  closed the session with 1011.
- The manual (a note for `ssh` and for `proxy`, an example, the help of
  both destinations), `docs/cli.md`, `docs/relay.md`, `README.md` and
  `docs/STATUS.md` say the same.

# T-008: The `--timeout` refusal with no terminal names `chat` for each command, and contradicts itself (GitHub #6)

**Source:** GitHub #6 (Nemo-010, 2026-10-08), re-measured by the reporter on
`3a88e1d`; measured again here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

With no terminal, `podssh cp`, `mv`, `relay` and `chat` exit 64 and show the
example `podssh chat --send '#chan hi' --timeout 30s` for each of them. The
second line, "Without it a script cannot hang for ever — it hangs for ever.",
contradicts itself. The first line shows an internal name, `(Pipe)`. The four
commands are not implemented, so a script is told to fix a command line that
would change nothing.

## Premise

Measured offline (stdin from `/dev/null`, stdout to a file): `podssh cp`,
`mv`, `relay` and `chat` exit 64 with the three lines above. With
`--timeout 5s` each exits 70, "'cp' is not implemented yet; nothing was
done." `podssh status`, `node` and `operator x` (no `--timeout` row) exit 70.

Read: dispatch runs the `--timeout` gate (`crates/podssh-cli/src/dispatch.rs` lines 186-196 at `37ace00`)
before the refusal of a verb that is not implemented
(line 212 at `37ace00` in `crates/podssh-cli/src/dispatch.rs`). `require_timeout` writes the
fixed text and has no verb to name (`crates/podssh-cli/src/non_interactive.rs` lines 194-201 at `37ace00`).
`podssh ts` uses the same function (`crates/podssh-cli/src/ts.rs:57-66`), so a
build with the `ts` feature shows the chat example for `ts` too (read, not
measured: the debug binary has no `ts`).

## Approach

1. In the `Parsed::Command` arm, refuse a verb of `VERB_OWNER`
   (`crates/podssh-cli/src/flags.rs`, line 453 at `7aa955a`) before the gate. Keep one usage
   error first: a `--timeout` value that was given and does not parse is 64
   (`docs/cli.md:8390-8391`).
2. Give `require_timeout` the verb's name. The message names that verb, gives
   one true reason, and shows an example for that verb only. Replace
   `({attachment:?})` with words: "stdin or stdout is not a terminal", or
   "--jsonl was given".
3. Pass `"ts"` from `crates/podssh-cli/src/ts.rs:57-66`.
4. Change the tests that use `chat` for the gate
   (`crates/podssh-cli/src/dispatch.rs`, lines 424-477 at `7aa955a`,
   `crates/podssh-cli/tests/non_interactive.rs` lines 252-284 at `37ace00`). `ts` is the only verb
   that runs the gate today (`crates/podssh-cli/tests/ts_behave.rs:268-274`).
5. Same commit: `docs/STATUS.md`. `docs/cli.md:8505` needs no change.

## Decision

Recommendation: a verb that does nothing says so first (exit 70), the
reporter's second option. It has nothing to bound, and a 64 tells a script
that its command line is wrong when it is not. The alternative, the gate first
with the right verb, lost: it still asks for a flag that changes nothing. A
malformed `--timeout` value stays 64 for each verb, because it is wrong in
each case.

## Prove

```sh
cargo test -p podssh-cli --test non_interactive -- not_implemented_before_the_timeout the_timeout_refusal_names_the_verb
cargo test -p podssh-cli --lib -- dispatch::tests
cargo test -p podssh-cli --features ts --test ts_behave -- ts_without_timeout_in_a_pipe_is_usage_64
for v in cp mv relay chat; do
  PODSSH_OFFLINE=1 timeout 20 target/debug/podssh "$v" </dev/null 2>/tmp/t008.err
  test $? -eq 70 && grep -q 'not implemented yet' /tmp/t008.err && ! grep -q -- --send /tmp/t008.err || exit 1
done
```

The new process test (crates/podssh-cli/tests/non_interactive.rs) runs the
four verbs with no terminal and expects 70, and `cp --timeout 30x` expects 64.
The new unit test expects `podssh ts` in the message, and no `chat` and no
`Pipe`. The loop checks the real binary. Plant: put the gate back before the
refusal; the process test gets 64.

## Done

2026-10-08, in the commit "A command that is not implemented says so before
the --timeout gate".

- Dispatch: a verb of `VERB_OWNER` skips the gate. A `--timeout` that was
  given and does not parse is still 64; then the refused flags (64); then
  the refusal "not implemented yet" (70).
- `require_timeout` takes the verb: "podssh ts: --timeout DURATION is
  required when stdin or stdout is not a terminal: nobody may be there to
  stop a run that waits." and "Example: podssh ts --timeout 30s -W
  HOST:PORT". With `--jsonl`, the reason is "--jsonl was given". No internal
  name, and no other verb.
- `cargo test -p podssh-cli --lib -- dispatch::tests`: 13 passed, among them
  `the_timeout_refusal_names_the_verb`. `cargo test -p podssh-cli --test
  non_interactive`: 19 passed, among them `not_implemented_before_the_timeout`
  and `the_timeout_refusal_names_the_verb`. In the container,
  `sh scripts/dev.sh test -p podssh-cli --features podssh-cli/ts --test
  ts_behave`: 10 passed, 1 ignored (live).
- The loop of the Prove, offline on Windows: `cp`, `mv`, `relay` and `chat`
  exit 70 with "not implemented yet" and no `--send`. Planted (the gate
  before the refusal): each exits 64, and `not_implemented_before_the_timeout`
  fails.
- Found by the full run: `the_p_split_is_visible_in_the_binarys_output`
  (`crates/podssh-cli/tests/binary_streams.rs`) asserted the old order, 64
  for a piped `cp` with no `--timeout`. It now expects 70 and "not
  implemented yet". `cargo test --no-fail-fast`: 734 passed, 0 failed, 6
  ignored.

# T-009: A missing flag value is reported as an unknown flag (GitHub #8)

**Source:** GitHub #8 (Nemo-010, 2026-10-08), re-measured by the reporter on
`3a88e1d`; measured again here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A known flag with no value is reported as an unknown flag, with its long name
and its value name joined: `podssh ssh -p` prints
`podssh: unknown flag '--port <PORT>'.` The user then looks for another flag.
A refused flag with no value (`podssh ssh -L`) also says "unknown flag", and
not its refusal and its replacement. The last line of the message, about a
dropped `-o`, does not apply.

## Premise

Measured offline: exit 64 and `unknown flag` for each of these:

- `podssh ssh --port`, `ssh -p`, `ssh host -p`: `'--port <PORT>'`.
- `podssh ssh -o`: `'--option <NAME=VALUE>'`.
- `podssh keygen -t ed25519 -f`: `'--file <FILE>'`.
- `podssh proxy --relay-host`, `podssh doctor --ca-file`: the same form.
- `podssh ssh -L`: `'--forward-local <SPEC>'`. `podssh ssh -l -x host`:
  `'--login-name <USER>'` (clap reads `-x` as a flag).

Read: clap 4.6.7 (`Cargo.lock`) reports a missing value as
`ErrorKind::InvalidValue`, with an empty `InvalidValue` context and
`InvalidArg` set to the flag's display, `--port <PORT>` (its `empty_value` and
`verify_num_args`, read in the local cargo registry). podssh sends this kind to
the `_` arm (`crates/podssh-cli/src/clap_error.rs` lines 70-77 at `3cd368b`). The token is
flag-shaped (`crates/podssh-cli/src/clap_error.rs:160-162`), so the arm calls
`unknown_flag` (`crates/podssh-cli/src/refuse.rs:28-52`).

## Approach

1. In `rebuild_error` (`crates/podssh-cli/src/clap_error.rs:33-104`), before
   the `_` arm, read `InvalidValue` with an empty value as a missing value.
2. Find the row: take the long name between `--` and the first space of
   `InvalidArg`, and look it up in the verb's rows (`crate::flags::verb_for`).
3. Add `refuse::missing_value`: `podssh ssh: -p (--port) needs a value: PORT.`,
   then `Run 'podssh ssh --help'`. Exit 64. clap gives the long spelling also
   when the user typed `-p`, so print both spellings.
4. A `Refused` row with no value gets its own refusal: a value would not change
   the answer. Move the refusal text of `refusals`
   (`crates/podssh-cli/src/dispatch.rs:425-433`) to `refuse.rs`, so the two
   cannot differ.
5. A long name with no row keeps today's message, as a fallback.
6. Same commit: `docs/cli.md:75-81` (a flag with no value names the flag and
   its value), `docs/STATUS.md`.

Pitfall: `-l -x`: OpenSSH takes `-x` as the user, clap takes it as a flag. Say
"needs a value", and do not guess.

## Prove

```sh
cargo test -p podssh-cli --test tree -- a_missing_value_names_the_flag
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh ssh -p </dev/null 2>/tmp/t009.err
test $? -eq 64 && grep -q 'needs a value' /tmp/t009.err && ! grep -q 'unknown flag' /tmp/t009.err
```

The new test in `crates/podssh-cli/tests/tree.rs` covers each measured case:
`needs a value` with both spellings, and no `unknown flag`. `ssh -L` names
`-W HOST:PORT`. The control: `ssh --no-such-flag` still says `unknown flag`.
Plant: remove the new arm; the test reads `unknown flag` and fails.

## Done

2026-10-08, in the commit "A flag with no value names the flag and its
value".

- The premise, measured again with the `probe_clap` example (now it takes a
  command line, `cargo run -p podssh-cli --example probe_clap -- ssh -p`):
  kind `InvalidValue`, an empty `InvalidValue`, and `InvalidArg` as
  `--port <PORT>`, also for `-p`; `ssh --no-such-flag` is `UnknownArgument`.
- `rebuild_error` reads that shape as a missing value, finds the row by its
  long name in the verb's table, and gives `refuse::missing_value`:
  "podssh ssh: -p (--port) needs a value: PORT." and the help hint. A
  refused row gives the refusal that it gives with a value. A long name
  with no row keeps the old message.
- `refuse::refused` is the one text of a refused flag; `dispatch` and the
  new arm both use it. The unused `refuse::refused_flag` is gone.
- `cargo test -p podssh-cli --test tree`: 13 passed, among them
  `a_missing_value_names_the_flag` with each measured case and the control.
  The binary, offline: `podssh ssh -p` exits 64 with "needs a value" and no
  "unknown flag". Planted (the new arm off): the test fails, and the binary
  says `unknown flag '--port <PORT>'`.
- `docs/cli.md` and `docs/STATUS.md` say the same.

# T-010: `podssh --help` with other words prints the help and drops the words silently (GitHub #10)

**Source:** GitHub #10 (Nemo-010, 2026-10-08); measured here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh --help` followed by other words prints the top-level help, exits 0,
and ignores the words. `podssh --help --json` gives no sign that `--json` does
not exist, against "No option is dropped silently" (`docs/cli.md:75-81`).
`podssh --help ssh` prints the top-level help, not the help of `ssh`.
`podssh --version` drops its other words in the same way.

## Premise

Measured offline:

- `podssh --help --json`, `--help ssh`, `-h doctor`, `--help --help`: exit 0,
  the same 1558 bytes of top-level help.
- `podssh --version --json`, `-V example.org`: exit 0, `podssh 0.1.0`.
- Controls: `podssh --json` is exit 64, `unknown flag '--json'`.
  `podssh ssh --help --json` and `podssh man --json` are exit 64 too.

Read: `parse` returns at the first word when it is `-h`, `--help`, `-V` or
`--version` (`crates/podssh-cli/src/tree.rs` lines 266-272 at `56b466b`), and never reads the
rest. For a verb, clap reads each word before `--help` is answered
(`crates/podssh-cli/src/tree.rs:245-254`), so an unknown word is refused there.

## Approach

1. At `crates/podssh-cli/src/tree.rs:156-170`: `-h` or `--help` alone is
   `Parsed::Help("")`. With one more word that names a verb
   (`crate::flags::verb_for`), it is `Parsed::Help` of that verb, as
   `podssh VERB --help` is. Any other word is `Parsed::Usage`:
   `unknown_flag` for a flag-shaped word
   (`crates/podssh-cli/src/refuse.rs:28-52`), else a message that names it.
2. `-V` or `--version` with any other word is `Parsed::Usage` (exit 64).
3. Keep the verb level as it is: `podssh ssh --help host` prints the help of
   `ssh`, after clap has checked each word.
4. If the top-level help text changes (`TOP_OPTIONS`,
   `crates/podssh-cli/src/flags/lookup.rs:7-10`), update its test
   `no_top_level_option_runs_into_its_description`
   (`crates/podssh-cli/src/help.rs:138-148`). Same commit: `docs/cli.md:75-81`,
   `docs/STATUS.md`.
5. The JSON that GitHub #10 asks for is T-050. This entry only stops the drop.

## Decision

Recommendation: `podssh --help VERB` prints the help of VERB. Users type it,
and its meaning is clear, so the word is answered, not dropped. The
alternative, refuse each other word, lost: it refuses a clear request. Each
word that is not a verb is refused.

## Prove

```sh
cargo test -p podssh-cli --test tree -- the_top_level_help_drops_no_word
cargo test -p podssh-cli --test plants -- the_control_help_and_version_are_not_refusals
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh --help --json </dev/null >/tmp/t010.out 2>/tmp/t010.err
test $? -eq 64 && test ! -s /tmp/t010.out && grep -q -- --json /tmp/t010.err
```

The new test in `crates/podssh-cli/tests/tree.rs`: `--help --json`,
`--help ssh extra` and `--version --json` are `Parsed::Usage`;
`--help ssh` is the help of `ssh`; `--help` alone is the top-level help. The
existing control keeps `--help`, `-h`, `--version` and `-V` alone working.
Plant: restore the early return for `--help`; the new test fails on
`--help --json`.

## Done

2026-10-08, in the commit "podssh --help and --version drop no word".

- `tree::parse`: `-h` or `--help` with a word that names a verb is the help
  of that verb (`--help scp` is the help of `cp`); a flag-shaped word, or a
  second word, is `Parsed::Usage`; another word is refused as an unknown
  subcommand, with its suggestion (`--help sssh`). `-V` or `--version` with
  any word is `Parsed::Usage`. The message: "podssh: --help takes no word
  '--json'." and the hint.
- The top-level help says "Print help; --help COMMAND prints the help of one
  command"; its test `no_top_level_option_runs_into_its_description` follows.
- `cargo test -p podssh-cli`: each test passes, among them
  `the_top_level_help_drops_no_word` and the control
  `the_control_help_and_version_are_not_refusals`. The binary, offline:
  `podssh --help --json` exits 64, stdout empty, stderr names `--json`.
  Planted (the early return back): the test fails, and the binary prints
  1605 bytes of help with exit 0.
- `docs/cli.md` and `docs/STATUS.md` say the same. GitHub #10 stays open
  for T-050.

# T-011: A host or target that starts with `-` can be read as a flag

**Source:** GitHub #22 (the Petyok/SSHub report: reject leading-dash hosts,
pass the destination after `--`), GitHub #25 (the USBoverSSH report: strict
input validation) and GitHub #23 (the cubic-vm/cubic report: a documented `--`
contract); read in the reports, not verified here. Measured here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A script that runs `podssh ssh "$HOST" uptime` with a host it did not write
can have that host read as a flag. `-oHostName=evil.example` as the first word
sets an option, and the next word becomes the destination. podssh refuses each
word that starts with `-` in the place of a host, but no help, manual page or
example tells a script to put `--` before the host. In `podssh proxy`, a host
read as a flag gives "missing PORT", which hides the cause.

## Premise

Measured offline (`PODSSH_OFFLINE=1`):

- `podssh ssh -v -oHostName=evil.example real.example true` connects to
  `evil.example:22` (the offline stop, 255). With `--` first it is 64, "a host
  name cannot start with '-'". `--relay-host=evil.example` there sets the relay.
- `podssh proxy --relay-host=evil.example 22` is 64, `missing PORT`.
- Exit 64: `ssh -- -oProxyCommand=x`, `ssh -- user@-x true`, `ssh -J=-x host`
  (`crates/podssh-cli/src/ssh/hop.rs:108-110`); `ssh --relay-host=-x host`,
  `proxy -- -oX 22`, `proxy - 22` (`crates/podssh-ws/src/names.rs:17-19`).
  `ssh -- host -x` runs the command `-x`: `--` ends the options.
- `ssh --direct -oHostName=-x host true` reaches the offline stop: `HostName`
  replaces the host (`crates/podssh-cli/src/ssh/resolve.rs` line 92 at `4bceef6`) with no check.
- OpenSSH 10.3p1 (`ssh -G -F none`, offline) refuses `-- -oProxyCommand=x` and
  `-J -x host` (255), so it never gives such a `%h` to `podssh proxy`.

Read, at `61e55d1`: no option made podssh start a program: `ProxyCommand` is refused and
`LocalCommand` was ignored (`crates/podssh-cli/src/ssh/keywords.rs` lines 93-103; T-191 runs it with
`PermitLocalCommand yes`, as OpenSSH does). The risk is a changed option (a host, a relay, a trust store), not a command.

## Approach

1. Document `--`: `usage_tail` (`crates/podssh-cli/src/help.rs:63-98`) gives
   `[OPTIONS] [--] [user@]host [COMMAND...]` for `ssh` and
   `[OPTIONS] [--] HOST PORT` for `proxy`; `--help` and the synopsis of the
   manual (`PodUtils/podssh:crates/podssh-cli/src/man/model.rs:186-190`) read it.
2. A note for `ssh` and `proxy` (`crates/podssh-cli/src/man/notes_ssh.rs:4-500` and `crates/podssh-cli/src/man/notes_ssh_more.rs:4-228` and `crates/podssh-cli/src/man/notes.rs:88-313`)
   and an example (`crates/podssh-cli/src/man/examples.rs:8-363`). Pitfall: the
   notes test reads a bare `--` as a flag that does not exist
   (`crates/podssh-cli/src/man/notes_tests.rs:56-72`); teach `flag_exists`
   (`crates/podssh-cli/src/man/notes_tests.rs:13-29`) that `--` ends the options.
3. `podssh proxy` (`crates/podssh-cli/src/proxy.rs:384-389`): when HOST or PORT
   is missing and a relay or trust flag was given, add one line: a HOST that
   starts with `-` is read as a flag; put `--` before it.
4. Check `HostName` with the rule of the destination: one function for the
   checks at `crates/podssh-cli/src/ssh/hop.rs:105-110`, also called at
   `crates/podssh-cli/src/ssh/resolve.rs:166-173`.
5. Same commit: `docs/cli.md` (lines 62-75 at `3cbf215`; the `--` rule, and a host that starts
   with `-` is refused, as OpenSSH refuses it), `docs/STATUS.md`.

## Decision

Recommendation: keep OpenSSH's parsing, and document `--`. podssh reads options
before and after the destination, as OpenSSH does
(`crates/podssh-cli/src/positionals.rs:11-14`), so a caller needs `--` with
OpenSSH too. The alternative, no options after the first positional, lost: it
breaks `podssh ssh host -p 2222`, and it does not protect the word before the
destination.

## Prove

```sh
cargo test -p podssh-cli --test leading_dash
cargo test -p podssh-cli --lib -- man::
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh ssh --direct -o HostName=-x -l u host true </dev/null 2>/tmp/t011.err
test $? -eq 64 && ! grep -q PODSSH_OFFLINE /tmp/t011.err
```

The new test file crates/podssh-cli/tests/leading_dash.rs runs the binary with
`PODSSH_OFFLINE=1` for each shape above. A refusal is exit 64 with no
`PODSSH_OFFLINE` line, so nothing came near a connection. Its control:
`ssh -l u -- host -x` reaches the offline stop. The manual tests accept the
new note and example. Plant: delete the `-` check in `parse_hop`;
`ssh --direct -l u -- -x true` then reaches the offline stop, and the test
fails.

## Done

2026-10-08, in the commit "A host that starts with -: refused also as
HostName, and -- is documented".

- The usage line of `ssh` is `[OPTIONS] [--] [user@]host [COMMAND...]`, and
  of `proxy` `[OPTIONS] [--] HOST PORT`; `--help` and the synopsis of the
  manual read it. The manual has a note for `ssh` and for `proxy`, and an
  example (`podssh ssh -- user@example.org uptime`); the notes check knows
  that `--` ends the options.
- One rule, `host_rule`, for a destination, a `-J` hop, a `-W` target and
  `-o HostName`: not empty, not starting with `-`. `-o HostName=-x` had
  reached the connection; now it is 64.
- `podssh proxy`: when HOST or PORT is missing and a relay or trust flag was
  given, a line says that a HOST that starts with - is read as a flag, and
  to put -- before it. The usage line shows `[--]`.
- `cargo test -p podssh-cli`: each test passes, among them the new
  `crates/podssh-cli/tests/leading_dash.rs` (3 tests: nine shapes refused
  with 64 and no `PODSSH_OFFLINE` line, the proxy remedy, and the control
  `ssh -l u -- host -x`, which reaches the offline stop) and the manual
  tests. The binary, offline: `ssh --direct -o HostName=-x -l u host true`
  exits 64. Planted (the `-` check off): the test fails, and both that run
  and `ssh --direct -l u -- -x true` reach the offline stop.
- `docs/cli.md` and `docs/STATUS.md` say the same.

# T-012: `PODSSH_TIMEOUT` gives the default of `--timeout` (GitHub #12)

**Source:** GitHub #12 (Nemo-010, 2026-10-08), also listed in GitHub #23;
measured here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

With no terminal, each verb with a `--timeout` row needs the flag on each
call. An agent that runs many commands cannot set the limit once. GitHub #12
asks for `PODSSH_TIMEOUT` as the default, with the flag first.

## Premise

Measured offline: `PODSSH_TIMEOUT=5s podssh mv` and
`PODSSH_TIMEOUT=5s podssh chat --send '#c hi'` still exit 64 with the
`--timeout` refusal. No file of `crates/` or `docs/` names the variable.

Read: the `--timeout` rows are those of `cp` and `mv`
(`crates/podssh-cli/src/flags/copy.rs:78-79`), `chat`
(`crates/podssh-cli/src/flags.rs`, lines 274-275 at `7aa955a`), `ts`
(`crates/podssh-cli/src/flags.rs:419-420`) and `relay`
(`crates/podssh-cli/src/flags.rs` lines 317-318 at `af0a163`). Each but `ts` exits 70
(`crates/podssh-cli/src/flags.rs` lines 436-443 at `af0a163`), and `ts` needs its feature. So the
variable matters when `cp`, `mv` and `relay` exist. `ssh` and `proxy` have no
`--timeout`.

## Approach

1. One reader in `crates/podssh-cli/src/non_interactive.rs`, with the variable
   lookup passed in, as `proxy_from_vars` does
   (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:109-123`): the flag, else a `PODSSH_TIMEOUT`
   that is not empty, else nothing. It returns the text and its source.
2. Call it at both gate sites: `crates/podssh-cli/src/dispatch.rs:411-438` and
   `crates/podssh-cli/src/ts.rs:57-66`. Parse with `parse_timeout`
   (`crates/podssh-cli/src/non_interactive.rs:136-182`): a whole duration,
   never zero.
3. A malformed value names its source: `--timeout` (exit 64), or
   `PODSSH_TIMEOUT` (exit 78, see Decision). The variable never bounds `ssh`
   or `proxy`.
4. Same commit: a row in `VARIABLES` (`crates/podssh-cli/src/man/facts.rs:46-293`),
   which `each_variable_in_the_source_is_documented` requires
   (`crates/podssh-cli/src/man/facts/tests.rs:68-81`); "default: env
   PODSSH_TIMEOUT" in the help of each `--timeout` row, as `--relay-host` says
   it (`crates/podssh-cli/src/flags.rs:182-183`); `docs/cli.md:9243-9245`;
   `docs/STATUS.md`.
5. Do this after T-008, so that a verb that does nothing still exits 70 first.

## Decision

Recommendation: a malformed `PODSSH_TIMEOUT` exits 78 (`EX_CONFIG`). The
command line is correct and a setting is not (`docs/decisions.md`, "Exit
codes"). The alternative, 64 as for the flag, lost: a script would look for
the fault in its arguments. Note that a bad `PODSSH_RELAY` exits 64 today
(measured: `PODSSH_RELAY='bad host!' podssh proxy example.org 22`); this
entry does not change it.

## Prove

```sh
cargo test -p podssh-cli --test non_interactive -- podssh_timeout
cargo test -p podssh-cli --lib -- man::facts
cargo test -p podssh-cli --features ts --test ts_behave -- podssh_timeout
```

The first runs the reader with a supplied lookup: the flag wins, the variable
is used, an empty value is unset, and `30x` from the variable is 78 and names
`PODSSH_TIMEOUT`. The second checks ENVIRONMENT against the source in both
directions. The third runs the binary of a `ts` build: with
`PODSSH_TIMEOUT=30s`, `podssh ts` passes the gate and stops at the missing key
file (77, as `crates/podssh-cli/tests/ts_behave.rs:68-76`); without it, 64.
Plant: drop the variable from the reader; the third test gets 64.

## Correction

2026-10-09: the note in the Decision is out of date. Since T-231, a bad
`PODSSH_RELAY` exits 78 too, by the same rule as this entry.

## Done

2026-10-09, in the commit "PODSSH_TIMEOUT gives the default of --timeout".

- `crates/podssh-cli/src/non_interactive.rs`: `timeout_text` reads the
  flag, else a `PODSSH_TIMEOUT` that is not empty, with the lookup passed
  in; `require_timeout_or_env` gives a bad value of the variable `Config`
  (78) and a message that names it, and leaves the flag's rules as they
  were. `parse_duration` names the setting in its refusal. Both gate sites
  use it (`dispatch.rs` and `ts.rs`); a command that is not implemented
  still exits 70 before the gate (T-008).
- The help of each `--timeout` row says "default: env PODSSH_TIMEOUT"; the
  variable has a row in ENVIRONMENT; `docs/cli.md` gives the rule.
- Prove: `cargo test -p podssh-cli --test non_interactive -- podssh_timeout`
  passed (the flag wins, the variable is used, an empty value is no value,
  `30x` from the variable is 78 and names it, `30x` from the flag is 64);
  `cargo test -p podssh-cli --lib -- man::facts` passed (the variable is in
  the source and in ENVIRONMENT). The `ts` test ran in the container (a `ts`
  build): with `PODSSH_TIMEOUT=30s`, `podssh ts` passed the gate and
  stopped at the missing key file (77); without it, 64; with `30x`, 78.
- Plant, in the container: the reader looked up another name; the `ts`
  test got 64 for 77.

# T-013: The help groups the commands by purpose

**Source:** GitHub #23 (the cubic-vm/cubic report, item 10: "Consistent
success feedback + command grouping help", cubic issues 451 and 548); read in
the report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh --help` lists 13 commands in one list, in the order of the table. The
five commands that work are mixed with seven that are not implemented, and
with `ts`, which is not in the default build. A new user must read each line
to find what works. The manual's "Commands" table and the refusals for a
missing or unknown command show the same list.

## Premise

Measured offline: the `SUBCOMMANDS:` block of `podssh --help` is ssh, proxy,
node, operator, chat, cp, mv, man, relay, status, doctor, keygen, ts. Seven
lines say "(not implemented yet)" and `ts` says "(not in this build)".
`podssh man --no-pager` shows the same order under "Commands".

Read, at `3a78cff`: one table, `VERBS` (`crates/podssh-cli/src/flags.rs:411-495`), has no
group. Four places render it: `top_level_help`
(`crates/podssh-cli/src/help.rs`, lines 132-146), the start of the manual
(`crates/podssh-cli/src/man/model.rs`, lines 120-126), `unknown_verb`
(`crates/podssh-cli/src/refuse.rs:175-179`) and `no_arguments`
(`crates/podssh-cli/src/refuse.rs:202-213`).

## Approach

1. Add the group to the table in `crates/podssh-cli/src/flags.rs`: a field of
   `Verb` (`crates/podssh-cli/src/flags.rs:400-411`), or one list of groups. A
   new test in `crates/podssh-cli/tests/flag_table.rs` asserts that each verb
   is in exactly one group, as `every_verb_has_an_owner_so_no_verb_can_be_a_silent_stub`
   does for owners (`crates/podssh-cli/tests/flag_table.rs:104`).
2. Render the groups in `--help` and in the manual's "Commands" table. Keep
   the availability note of each line (`crates/podssh-cli/src/help.rs:209-216`).
3. Keep the two refusal lists flat, or raise their limit with a reason:
   `a_refusal_is_a_line_not_a_usage_dump` allows 18 lines
   (`crates/podssh-cli/src/refuse.rs:332-333`), and the list for
   `example.org` has 17.
4. Update `scripts/interop-man.sh` (lines 35-36 at `3a78cff`) in the same commit. It reads the
   `SUBCOMMANDS:` block up to the first blank line, and takes the first word
   of each line as a verb. A heading or a blank line between groups breaks it.
5. Same commit: `docs/STATUS.md`.

## Decision

Recommendation: group by purpose, with the availability note on each line.
For example: "Connect" (ssh, proxy, ts), "This host" (doctor, keygen, status),
"Files" (cp, mv), "Reverse mode" (node, operator), and one group each for
relay, chat and man. Purpose does not change between releases and builds. The
alternative, the working commands first, lost: the groups would move with
each milestone and with the `ts` feature.

Taken, with these calls made in the work (2026-10-11). One list of groups, `GROUPS` in
`crates/podssh-cli/src/flags.rs`, beside `VERBS`, so that a test can find a verb listed twice,
which a field of `Verb` could not be. Eighteen commands are in eight groups: Connect (ssh,
proxy, pipe, ts), Copy files (cp, mv, scp, sftp), Keys (keygen, agent), Check this host and the
path (doctor, status, ping), The reverse road (node, operator), Messages (chat), The relay
(relay) and This manual (man). `--help` prints each group's name two spaces in, and its verbs four
spaces in, with no blank line, so the block still ends at the end of the list; the manual's
"Commands" has each group's name, then its table. The two refusals keep their flat lists.
`scripts/interop-man.sh` takes as a verb each line of the block with four spaces before a
letter, where it took the first word of each line: a group's name of two words is no verb.

## Prove

```sh
cargo test -p podssh-cli --test flag_table -- each_verb_is_in_one_group
cargo test -p podssh-cli --lib -- help::tests refuse::tests man::model
cargo test -p podssh-cli --test man_flag_parity
sh scripts/dev.sh check
```

The first test fails when a verb is in no group or in two. The second and the
third check the help, the refusals and the manual against the table. The gate
runs `scripts/interop-man.sh` with its planted page, so a block that the
script cannot read fails there. Plant: put one verb in two groups; the first
test fails.

## Correction

Measured at `3a78cff`: `podssh --help` lists 18 commands (ssh, proxy, pipe, node, operator, chat,
cp, scp, sftp, mv, man, relay, status, doctor, keygen, ts, agent, ping), and none says "(not
implemented yet)"; only `ts` says "(not in this build)" in a build without the feature. The
problem of one long list stands; the mix of working and missing commands is gone.

## Done

2026-10-11. `GROUPS` in `crates/podssh-cli/src/flags/groups.rs:8-24`; `--help`
(`crates/podssh-cli/src/help.rs:175-202`) and the manual's "Commands"
(`crates/podssh-cli/src/man/model.rs:120-131`) print the commands in their groups.
- `cargo test -p podssh-cli --test flag_table -- each_verb_is_in_one_group`: 1 passed. Planted:
  `ssh` also in "Copy files"; the test failed.
- `cargo test -p podssh-cli`: 538 passed, 0 failed, 31 ignored (the help, the refusals, the
  manual and the parity of the flags among them); clippy. `scripts/interop-man.sh`'s new reading
  of the block gave the same 17 verbs (all but `ts`, not in this build); the gate runs it with its
  planted page at this push.

# T-014: `podssh man` writes the whole manual from the binary (GitHub #1)

**Source:** GitHub #1 (Azathothas, 2026-10-08).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podssh man` printed a roff page. A host with only the binary could not read
it, and a manual that is written by hand drifts from the code. GitHub #1 asked
for the whole manual from the binary, with `--no-pager`.

## Premise

Read in the commit message of `d0b16a3`: `podssh man` wrote roff only, and its
`Fl` macro showed blank flag names (T-015).

## Approach

The binary builds the manual as data from its own tables, and two renderers
write it:

1. The model (`crates/podssh-cli/src/man/model.rs`), the text renderer
   (`PodUtils/podssh:crates/podssh-cli/src/man/text.rs`) and the roff renderer
   (`crates/podssh-cli/src/man/roff.rs`).
2. The facts from constants (`crates/podssh-cli/src/man/facts.rs`), the notes
   (`crates/podssh-cli/src/man/notes.rs`), the examples
   (`crates/podssh-cli/src/man/examples.rs`), and one table of `-o` keywords
   that the parser also reads (`crates/podssh-cli/src/ssh/keywords.rs`).
3. The pager: `PAGER`, else `less`, else its own
   (`crates/podssh-cli/src/pager.rs`); `--no-pager`, `--roff` and
   `podssh man SECTION`.

## Prove

```sh
cargo test -p podssh-cli --test man_page
cargo test -p podssh-cli --test man_flag_parity
cargo test -p podssh-cli --lib -- man::
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh man --no-pager </dev/null >/tmp/t014.out 2>/tmp/t014.err
test $? -eq 0 && test -s /tmp/t014.out && test ! -s /tmp/t014.err
```

The tests check the manual against the code in both directions: flags, `-o`
keywords and their defaults, variables, exit codes, examples and notes. The
binary run writes the whole manual to stdout and nothing to stderr.

## Done

2026-10-08, commit `d0b16a3` ("podssh man: the whole manual from the binary,
as text"; `Closes #1`).

- `cargo test -p podssh-cli` passed on Windows, with the man tests:
  `crates/podssh-cli/tests/man_page.rs`, `crates/podssh-cli/tests/man_flag_parity.rs`,
  and the drift tests in `crates/podssh-cli/src/man/facts.rs`,
  `crates/podssh-cli/src/man/notes.rs`, `crates/podssh-cli/src/man/examples.rs`
  and `crates/podssh-cli/src/ssh/keywords.rs`.
- The container gate step `scripts/interop-man.sh` passed in CI run
  37755468121 (`d0b16a3`, success).
- The checks of the binary are in `docs/STATUS.md`, section "`podssh man`,
  measured".
- GitHub #1 closed 2026-10-08 09:16Z.
- Measured again here on `3ee70dc` (offline): `podssh man --no-pager` exits 0
  with 31,620 bytes and nothing on stderr; `podssh man nonsense` exits 64 and
  lists the sections.

# T-015: The manual showed blank flag names under groff and mandoc (GitHub #4, audit C7)

**Source:** GitHub #4 (Nemo-010, 2026-10-08), the verification of audit item
C7, re-measured by the reporter on `3a88e1d`.
**Category:** defect
**Milestone:** M3
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh man | groff -man -Tascii` showed each option without its flag names:
"Print help" in place of `-h, --help`. mandoc did the same. So the page was of
no use as the only reference on a host with just the binary.

## Premise

Read in GitHub #4 and measured for the change: the page defined a macro `Fl`
with the body `\fB\$*\fR`, and groff 1.23.0 and mandoc printed blank flag
names (`docs/STATUS.md`, section "`podssh man`, measured"). The tests read the
roff source and not a renderer, so CI stayed green.

## Approach

1. The roff writer uses only standard man(7) requests and defines no macro
   (`crates/podssh-cli/src/man/roff.rs:1-10`). A flag is a `.TP` term in bold.
2. The gate renders the page with groff and mandoc, and finds each flag
   spelling of `--help` in both (`scripts/interop-man.sh`). A planted page
   must fail (`scripts/interop-man.sh:115-126`).
3. `docs/cli.md:28-33` states the rule.

## Prove

```sh
cargo test -p podssh-cli --lib -- man::roff
cargo test -p podssh-cli --test man_page -- a_real_renderer_shows_each_flag_name
sh scripts/dev.sh check
```

The first checks the requests (`crates/podssh-cli/src/man/roff.rs:65`) and
the `.TP` term of each flag (`crates/podssh-cli/src/man/roff.rs:91`). The
second renders the page when the host has groff or mandoc, and says so when
it has neither. The gate runs `scripts/interop-man.sh` with both renderers,
`groff -ww`, `mandoc -Tlint -W error` and the planted page.

## Done

2026-10-08, commit `d0b16a3` (`Fixes #4`).

- `scripts/interop-man.sh` in the container gate: groff (`-ww`, no warning)
  and mandoc (`-Tlint -W error`, no error) show all 48 flag spellings from
  `--help`, and a planted page with one flag term removed fails. CI run
  37755468121 passed.
- GitHub #4 closed 2026-10-08 09:16Z.
- Measured again here on `3ee70dc` (offline): `podssh man --roff` exits 0 with
  32,583 bytes and nothing on stderr. It has no `.de` request, uses only the 11
  requests of `MACROS`, and has 184 `.TP` terms. This Windows host has no groff
  or mandoc, so the rendering was not repeated here.

# T-016: Each flag of OpenSSH 10.3p1 answers by name (GitHub #5, audit C10)

**Source:** GitHub #5 (Nemo-010, 2026-10-08), audit item C10, re-measured by
the reporter on `3a88e1d`.
**Category:** defect
**Milestone:** M3
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Sixteen flags in the usage of OpenSSH 10.3p1 had no row in the table of
`podssh ssh`. `-c`, `-m`, `-X`, `-Y`, `-O` and the others gave a bare
"unknown flag", against the rule that each flag of OpenSSH is supported or
refused by name.

## Premise

Measured by the reporter on the release binary and on `3a88e1d`:
`podssh ssh -c aes128-ctr x@h true` exited 64 with `unknown flag '-c'`, and
the same for the other fifteen.

## Approach

1. Rows in `SSH_FLAGS`: `-c -m -f -G -I -K -M -O -S -Q -w -X -Y -y` are refused
   by name with what to use instead (`crates/podssh-cli/src/flags.rs:277-309`).
   `-k` is supported and `-g` is accepted with no effect
   (`crates/podssh-cli/src/flags.rs`, lines 205-209 at `97146aa`).
2. A refusal with nothing to use instead says "Leave it out."
   (`crates/podssh-cli/src/dispatch.rs:425-433`), and `--help` shows
   "(refused)" (`crates/podssh-cli/src/help.rs:130-133`).
3. A test holds the reviewed set (`crates/podssh-cli/tests/flag_table.rs:15-30`).
   `docs/cli.md:1105-1109` states the rule.

## Prove

```sh
cargo test -p podssh-cli --test flag_table
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh ssh -c aes128-ctr x@h true </dev/null 2>/tmp/t016.err
test $? -eq 64 && grep -q 'Leave it out' /tmp/t016.err
```

`the_ssh_short_flags_are_exactly_the_reviewed_set` fails when a flag is added
or removed without an edit of the reviewed set. The binary run shows a refusal
by name.

## Done

2026-10-08, commit `0c93a7c` (`Fixes #5`).

- The reviewed set: `SSH_SHORT_FLAGS = "plinJNstTeC46WEFvqVoxaPLRDABbkgcmfGIKMOSQwXYy"`.
- `cargo test -p podssh-cli` passed on Windows. The CI run of `eacd94e`, which
  contains `0c93a7c`, passed.
- GitHub #5 closed 2026-10-08 09:29Z.
- Measured again here on `3ee70dc` (offline): `-c aes128-ctr`, `-X` and
  `-O check` exit 64 with "... is refused. Leave it out." and the reason; `-G`
  exits 64 with "Use podssh man ssh instead."

# T-017: A repeated flag follows OpenSSH; `-J` and `-W` only once (GitHub #16)

**Source:** GitHub #16 (talaria0101, 2026-10-08), with the reporter's narrower
scope in a comment; the KTM report, review 2.
**Category:** defect
**Milestone:** M3
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

`podssh ssh` kept the last value of a repeated value flag. `-J a -J b` dropped
the first hop with no message, so the session took another path to the host.
`-p 2222 -p 22` connected to port 22, where OpenSSH connects to 2222. A
repeated `--relay-host` cut a failover list to its last host.

## Premise

Measured by the reporter on the release binary and on `4853e6c`:
`-J a.invalid -J b.invalid` dialled only `b.invalid`, and `-p 2222 -p 22`
connected to port 22; `ssh -G -p 2222 -p 22` of OpenSSH gives `port 2222`.
Read then: each value flag but `-i` and `-o` was `ArgAction::Set`.

## Approach

1. The value flags of `ssh` keep each value (`ArgAction::Append`,
   `crates/podssh-cli/src/tree.rs:80-89`).
2. `SshArgs::from_matches` picks the value as OpenSSH does: the first `-p` and
   `-l`, the last `-e`, `-E` and `-F`, and the first value of each `-o`
   keyword (`crates/podssh-cli/src/ssh/args.rs:265-439`).
3. `ONCE` and `repeated` refuse a second `-J`, `-W`, `--relay-host`,
   `--relay-addr` or `--ca-file` with exit 64 before anything connects
   (`crates/podssh-cli/src/ssh/args/once.rs:7-78`, called at
   `crates/podssh-cli/src/tree.rs:487-491`).
4. `docs/cli.md:1099-1104` and a note of the manual
   (`crates/podssh-cli/src/man/notes_ssh_more.rs:125-127`) state the rule.

## Prove

```sh
cargo test -p podssh-cli --test ssh_args
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh ssh -J a.invalid -J b.invalid host </dev/null 2>/tmp/t017.err
test $? -eq 64 && grep -q 'was given 2 times' /tmp/t017.err
```

`a_repeated_value_follows_openssh` and
`a_flag_that_may_be_given_once_is_refused_when_repeated` in
`crates/podssh-cli/tests/ssh_args.rs` assert the value that wins and each
refusal. The control is one `-J` with two hops. The binary run refuses the
second `-J` before any connection.

## Done

2026-10-08, commit `3ee70dc`, pushed. Its `Fixes #16` closed GitHub #16.

- Measured against `ssh -G` of OpenSSH 10.3p1, rule by rule (`docs/STATUS.md`,
  section "`podssh ssh`, measured", the row of repeated flags).
- `cargo test -p podssh-cli --test ssh_args`: 15 of 15 on Windows.
- The binary: `podssh ssh -J a.invalid -J b.invalid host` exits 64 with "-J was
  given 2 times; give the hops as one comma list, as in -J a,b."
- Measured again here on `3ee70dc` (offline): the same; `-W` twice and
  `--relay-host` twice exit 64; `-v -p 2222 -p 22 -l first -l second host true`
  says "connecting to host:2222".
- P0, because `-J a -J b` changed the path to the host with no message.

# T-018: `podssh keygen -p` and `-c`: change the passphrase and the comment of a key

**Source:** the lablup/bssh report in GitHub #18, #20 and #22, item 5
("cross-check podssh keygen flag coverage", `lablup/bssh:src/bin/bssh_keygen.rs`);
read in the report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A host with no working `ssh-keygen` cannot change the passphrase or the
comment of a key: the `ssh-keygen` of OpenSSH does not run without a user
database entry (`docs/cli.md:3876-3877`). `podssh keygen -p` and `-c` exit 64
with "unknown flag", not a refusal by name. podssh's own message for a PEM key
names `ssh-keygen -p -f FILE` as the remedy
(`crates/podssh-ssh/src/keygen.rs`, lines 163-166 at `bdbe658`), a program that may not run there.

## Premise

Measured offline: `podssh keygen -p -f k`, `-c -f k` and `-P old -f k` exit 64
with `unknown flag`. The usage of OpenSSH 10.3p1 (`ssh-keygen -?`, offline):
`-p [-a rounds] [-f keyfile] [-m format] [-N new_passphrase] [-P old_passphrase] [-Z cipher]`
and `-c [-a rounds] [-C comment] [-f keyfile] [-P passphrase]`.

Read: `KEYGEN_FLAGS` has generation, `-y` and `-l`
(`crates/podssh-cli/src/flags/keygen.rs:8-71`). The parts exist: decryption with a
prompt (`crates/podssh-cli/src/keygen.rs`, lines 342-373 at `8290fe1`), a new passphrase asked
twice (`crates/podssh-cli/src/keygen.rs:397-416`), encryption as OpenSSH does
it (`crates/podssh-ssh/src/keygen.rs:95-109`), and the refusal of a passphrase
on argv (`crates/podssh-cli/src/keygen.rs:132-139`).

## Approach

1. Rows in `KEYGEN_FLAGS`: `-p`, `-c` and `-P PHRASE`. `-P` follows `-N`: only
   `-P ''` is accepted; another value is refused (64) and not kept
   (`NewPassphrase`, `crates/podssh-cli/src/keygen.rs:30-38`).
2. Read the key with each format that `podssh ssh -i` reads:
   `russh::keys::decode_secret_key`, the reader behind `load_secret_key`
   (`crates/podssh-ssh/src/keys.rs`, line 231 at `fe19445`). Ask for the old passphrase on the
   terminal or through `SSH_ASKPASS`, as `-y` does. With neither, refuse at
   once and name `-P ''` and `-N ''` (as `crates/podssh-cli/src/keygen.rs:420-422`).
3. `-p`: ask for the new passphrase twice (or take `-N ''`), and encrypt with
   `keygen::protect`. `-c`: take `-C` or ask; refuse a control character, as
   `crates/podssh-cli/src/keygen.rs:302-305` does. Write the OpenSSH format.
4. A new invariant beside "never over an existing file" (`docs/cli.md:3878`):
   write a new file in the same directory (`create_new`, mode 0600), read it
   back, decrypt it with the new passphrase, compare its public key with the
   original, then rename it over the original. Never write a different key
   over the file. For `-c`, write `FILE.pub` again.
5. Same commit: the PEM message at `crates/podssh-ssh/src/keygen.rs` (lines 184-187 at `8290fe1`)
   names `podssh keygen -p`; `docs/cli.md:3871-4065`, the notes of `keygen`
   (`crates/podssh-cli/src/man/notes_keygen.rs:4-78`), `docs/STATUS.md`.

## Decision

Recommendation: keep no copy of the old file. A copy keeps the key under the
old passphrase, or with none, which the user wanted to change. The
alternative, a `FILE.old` as `ssh-keygen -R` keeps for `known_hosts`, lost for
that reason. For a key in another format, write the OpenSSH format, as
`ssh-keygen -p` does; to keep PEM needs the writers of T-022.

Taken, with these calls made in the work (2026-10-11). The questions and the lines printed are
those of `ssh-keygen`: "Enter old passphrase: ", "Enter new passphrase (empty for no
passphrase): ", "Enter same passphrase again: " and "Enter new comment: "; `-p` prints "Your
identification has been saved with the new passphrase.", and `-c` "Old comment: OLD" and
"Comment 'NEW' applied". `-p` with `-c`, either of them with `-y` or `-l`, and `-c` with `-N` are
refused (64), and each needs `-f FILE`. The new file is `.NAME.podssh-new-PID` beside the key,
made by `podssh_relay::cache::create_new_private` (mode 0600; on Windows an access list of its
own, T-274). The work found that ssh-key's `encrypt` drops the comment from the public half of a
key, so the `FILE.pub` of each key made with a passphrase had no comment: `keygen::protect` keeps
it now, for `-c` and for a new key.

## Prove

```sh
cargo test -p podssh-cli --test keygen -- change
sh scripts/dev.sh check
```

New tests in `crates/podssh-cli/tests/keygen.rs`: `-p` with `SSH_ASKPASS`
changes the passphrase and keeps the public key; `-P secret` and `-N secret`
are refused and the digest of the file does not change; `-c -C new` changes
the comment in the key and in `.pub`. New checks in
`scripts/interop-keygen.sh`: OpenSSH's `ssh-keygen -y -P NEW` decrypts the
result, the old passphrase fails, and `sshd` still accepts the key. Plant: skip
the compare of step 4 and write a fresh key; the public-key test fails.

## Done

2026-10-11. `podssh keygen -p` and `-c` in `crates/podssh-cli/src/keygen_change.rs:22-95`, their
flags at `crates/podssh-cli/src/flags/keygen.rs:21-26` and their refusals at
`crates/podssh-cli/src/keygen.rs:140-147` and `:254-273`; `keygen::protect` keeps the comment
(`crates/podssh-ssh/src/keygen.rs:95-109`).
- `cargo test -p podssh-cli --test keygen -- change`: 3 passed; `cargo test -p podssh-cli --lib --
  keygen_change`: 1 passed; `cargo test -p podssh-ssh --lib -- keygen`: 5 passed. Planted, each
  restored: a fresh key written over the file with the compare skipped (the Prove's plant) failed
  `change_passphrase_keeps_the_key` ("the key changed"); `same_key` taking each key failed
  `only_the_same_key_replaces_the_file`; `protect` without the comment failed
  `change_comment_in_the_key_and_in_its_public_file`.
- Against the `ssh-keygen` of OpenSSH for Windows 10.0p2: after `-p`, `ssh-keygen -y -P NEW`
  printed the same key, and the old passphrase exited 255; after `-c`, `ssh-keygen -y` and
  `FILE.pub` gave the new comment; after `-p` to no passphrase, `-P ''` opened the key. Keys that
  `ssh-keygen -m PEM` and `-m PKCS8` made (RSA, also encrypted, and ECDSA) and the plain PuTTY
  keys of ssh-key 0.7.0-rc.11's tests became keys of OpenSSH with the same public key. Encrypted
  keys of PKCS#8 and of PuTTY were refused before any question, and an encrypted ECDSA key in PEM
  was "incorrect passphrase" with its passphrase; `podssh ssh -i` reads them the same way (T-287).
  A key that `podssh keygen` made on Windows took the access list of its directory, and OpenSSH
  refused it (T-288).
- `scripts/interop-keygen.sh` has seven new checks, `keygen.change.*` (the floor of keygen is 35):
  OpenSSH opens the key with the new passphrase and not with the old one, the mode stays 600,
  sshd accepts the key, and OpenSSH reads the new comment, which `FILE.pub` has too. The gate runs
  them at this push.
- `cargo test -p podssh-cli`: 542 passed, 0 failed, 31 ignored; `cargo test -p podssh-ssh`: 112
  passed; clippy.

# T-019: `podssh keygen -F`, `-R` and `-H`: find, remove and hash `known_hosts` entries

**Source:** the lablup/bssh report in GitHub #18, #20 and #22, item 5
(`lablup/bssh:src/bin/bssh_keygen.rs`); read in the report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podssh refuses a changed host key and shows both fingerprints. Then the user
must remove the old line from `known_hosts` by hand: `ssh-keygen -R` does not
run without a user database entry, and `podssh keygen` has no `-R`. A host
with only podssh also cannot look a host up (`-F`) or hash a file (`-H`).

## Premise

Measured offline: `podssh keygen -F example.org`, `-R example.org` and `-H`
exit 64 with `unknown flag`. Measured with the `ssh-keygen` of OpenSSH 10.3p1
on a scratch file that holds one public host key (offline):

- `-F github.com -f FILE` prints `# Host github.com found: line 2` and the
  line, exit 0. A missing host prints nothing, exit 1. `-F` also finds a hashed
  line.
- `-R other.example -f FILE` prints the found line, "FILE updated." and
  "Original contents retained as FILE.old", exit 0. A missing host prints
  "Host missing.example not found in FILE", exit 0.
- `-H -f FILE` writes each host as `|1|salt|hash`, keeps the comment line,
  keeps `FILE.old`, and warns that `FILE.old` holds the names.

Read: podssh matches hashed lines with HMAC-SHA1
(`crates/podssh-ssh/src/known_hosts.rs:288-322`), finds the lines of a host
with their numbers (`scan`, `crates/podssh-ssh/src/known_hosts.rs:163-193`), and
appends without a rewrite (`crates/podssh-ssh/src/known_hosts.rs`, lines 323-372 at `f6b7676`).
The default files are the ones of `podssh ssh`
(`crates/podssh-cli/src/man/data_files.rs:31`).

## Approach

1. Rows in `KEYGEN_FLAGS` (`crates/podssh-cli/src/flags/keygen.rs:8-71`):
   `-F HOST`, `-R HOST` and `-H`. `-f FILE` selects the file; else the first
   user `known_hosts` file. Accept `[host]:port`, as `host_name` writes it
   (`crates/podssh-ssh/src/known_hosts.rs:89-96`).
2. `-F`: reuse `entries_for`, and print the lines of OpenSSH; exit 1 when no
   line matches.
3. `-R` and `-H`: one rewrite: a new file in the same directory (`create_new`,
   mode 0600) that keeps each line it does not change byte for byte
   (comments, unknown markers, lines that do not parse), `FILE.old`, then a
   rename. A line with a wildcard or a negated pattern cannot be hashed: keep
   it, and say so.
4. `-H`: a random salt of 20 bytes and the HMAC-SHA1 of `hashed_matches`, so
   podssh and OpenSSH both find the result.
5. Same commit: `docs/cli.md:3871-4065`, the notes of `keygen`, `docs/STATUS.md`.

Pitfall: a rewrite can lose a key that `podssh ssh` appends at the same moment
(T-029). Read the file again just before the rename, and refuse if it changed.

## Decision

Taken, with these calls made in the work (2026-10-11), after a measure of the
`ssh-keygen` of OpenSSH for Windows 10.0p2 on a file of each kind of line. The
lines, the messages and the exit codes are that `ssh-keygen`'s: `-F` prints
`# Host HOST found: line N` and a space, then `CA`, `REVOKED` or nothing, then
the line; `-q` the lines alone; `-H` with `-F` each name hashed; exit 1 when no
line names the host. `-R` prints `# Host HOST found: line N` for each line
removed (not with `-q`), then `FILE updated.` and `Original contents retained as
FILE.old`, and keeps `@revoked` and `@cert-authority` lines; a missing host is
`Host HOST not found in FILE` on stderr, exit 0. `-H` writes each name of a line
on a line of its own, hashed in lower case, keeps a marked line, a hashed name
and a wildcard line (with OpenSSH's warning), and warns that `FILE.old` holds the
names. Three calls differ, to lose nothing: `-R` keeps a line that names the
host through a wildcard, whose key is for other hosts too, and says so (OpenSSH
removes it); a line that is no line of a host key is kept as it is (OpenSSH
refuses to rewrite the file); and `-H` with no name to hash leaves the file as
it is. A missing file exits 1, podssh's code for a failure (OpenSSH 255). For
the pitfall: the rewrite holds the lock of `append` from its read to its
rename, and `append`, once it holds the lock, looks again at which file the path
names, and opens it again when another took its place; the plant of an `append`
that writes to the file it locked lost its line. A symbolic link stays, and its
target is rewritten. `FILE.old` and the new file are made by
`podssh_relay::cache::create_new_private`.

## Prove

```sh
cargo test -p podssh-ssh --lib -- known_hosts
cargo test -p podssh-cli --test keygen_known_hosts
sh scripts/dev.sh check
```

Unit tests: the rewrite keeps the other lines byte for byte, and `matches`
finds a line that `-H` wrote. New checks in `scripts/interop-keygen.sh`:
OpenSSH's `ssh-keygen -F` finds each host in a file that `podssh keygen -H`
hashed, and `podssh keygen -F` finds each host that `ssh-keygen -H` hashed.
Plant: drop the comment lines in the rewrite; the byte test fails.

## Done

2026-10-11. `find`, `remove`, `hash` and `rewrite` in
`crates/podssh-ssh/src/known_hosts/edit.rs:89-294`, on the bytes of the file;
`append` opens the file again when a rewrite took its place
(`crates/podssh-ssh/src/known_hosts.rs:356-426`); the flags at
`crates/podssh-cli/src/flags/keygen.rs:35-40`, and the command in
`crates/podssh-cli/src/keygen_hosts.rs:23-191`.
- `cargo test -p podssh-ssh --lib -- known_hosts`: 8 passed on Windows (9 in the build image, with
  the link): the lines found are those that `ssh-keygen -F` printed; `-R` keeps every other line
  byte for byte (a comment, a blank line, a CRLF line, spacing, a line that is not UTF-8, the
  marked lines, a last line with no line end); `-H` hashes each name and podssh's lookup finds it;
  the hash of "Two.Example" equals the one that OpenSSH's `-H` wrote; a rewrite keeps `FILE.old`;
  a run of `append` that waited for the lock during a rewrite wrote its line to the new file.
  Planted, each restored: the comment lines dropped (the Prove's plant) failed the byte test; an
  `append` that writes to the file it locked failed the test of the wait ("the line went to the
  file replaced"); a name hashed as typed failed the test of OpenSSH's hash and the lookup of
  "Indented.Example".
- `cargo test -p podssh-cli --test keygen_known_hosts`: 4 passed.
- Beside the `ssh-keygen` of OpenSSH for Windows 10.0p2, on copies of one file (2026-10-11): 21 of
  22 commands (`-F` of 11 hosts, `-q -F`, `-F -H` of a wildcard line, `-R` of 7 hosts, `-q -R`
  and `-H`) printed the same lines on stdout and stderr and exited the same; after each `-R`, the
  file and `FILE.old` were equal byte for byte, and after `-H` the lines not hashed were the same.
  The 22nd is the call above: `-R x.wild.example` kept `*.wild.example`.
- `scripts/interop-keygen.sh` has six new checks, `keygen.known_hosts.*` (the floor of keygen is
  47): against OpenSSH in the box, `-F` prints the lines and codes of `ssh-keygen -F`, each tool
  finds the hosts that the other hashed, and `-R` leaves the file and `FILE.old` of
  `ssh-keygen -R`. The gate runs them at this push.
- `cargo test -p podssh-ssh`: 126 passed; `cargo test -p podssh-cli`: 548 passed, 0 failed, 31
  ignored; clippy; rustfmt. In the build image: the tests of `known_hosts`, `keygen` and
  `ssh_host_keys` passed.

# T-020: `podssh keygen -Y`: SSH signatures

**Source:** the lablup/bssh report in GitHub #18, #20 and #22, item 5
(`lablup/bssh:src/bin/bssh_keygen.rs`); read in the report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A host with only podssh cannot sign a file with an SSH key, or verify such a
signature (PROTOCOL.sshsig): the `ssh-keygen` of OpenSSH does not run without
a user database entry. git's SSH signing calls `ssh-keygen -Y` (git's
documentation, not verified here).

## Premise

Measured offline: `podssh keygen -Y sign -f k -n file` exits 64 with
`unknown flag '-Y'`. The usage of OpenSSH 10.3p1 (offline): `-Y sign -f
key_file -n namespace file`, `-Y verify -f allowed_signers_file -I
signer_identity -n namespace -s signature_file [-r krl_file]`,
`-Y check-novalidate`, `-Y find-principals` and `-Y match-principals`.

Read: the key library in the tree, `ssh-key` 0.7.0-rc.11 (`Cargo.lock`), has
`SshSig` with its PEM armour, `PrivateKey::sign(namespace, hash, msg)` and
`PublicKey::verify(namespace, msg, sig)` (its sshsig.rs, private.rs and
public.rs, read in the local cargo registry; not built here). podssh-ssh uses
that crate as `russh::keys::ssh_key` (`crates/podssh-ssh/src/keygen.rs:11-13`).

## Approach

1. Rows: `-Y OP`, `-n NAMESPACE`, `-s FILE` and `-I IDENTITY`. `-f` keeps its
   row, with a help that names both uses (a key, or an allowed-signers file).
   `-n` and `-s` mean other things with CA signing (T-021): one row for each
   letter, with a help for each mode, and tests for the combinations.
2. `sign`: read the private key as `-y` does (a passphrase by prompt or
   `SSH_ASKPASS`, never from argv). Sign with SHA-512. Write `FILE.sig` with
   `create_new`, never over a file.
3. `verify`, `check-novalidate`, `find-principals`, `match-principals`: parse
   the allowed-signers format of ssh-keygen(1) (principals, `namespaces=`,
   `valid-after=`, `valid-before=`, `cert-authority`), with the pattern
   matcher of `known_hosts` (`crates/podssh-ssh/src/known_hosts.rs:325-347`).
   Print the lines and the exit codes of OpenSSH.
4. Refuse `-r` (a key revocation list) by name until podssh reads one.
5. Same commit: `docs/cli.md:3871-4065`, the notes of `keygen`, `docs/STATUS.md`.

Pitfalls: read the signed file as bytes, never as text. A namespace that does
not match is a failure, never a warning.

## Decision

Taken, with these calls made in the work (2026-10-11), after a measure of the
`ssh-keygen -Y` of OpenSSH for Windows 10.0p2. The lines, the messages and their
streams are OpenSSH's: `sign` says `Signing file F` and `Write signature to
F.sig` on stderr (not with `-q`), or `Signing data on standard input`; `verify`
says `Good "NS" signature for P with TYPE key SHA256:...` (with `-O
print-pubkey`, the key's line too), else `Could not verify signature.` on stdout
and why on stderr: `Couldn't verify signature: namespace does not match`,
`Signature verification failed: incorrect signature`, `FILE:N: key is not
permitted for use in signature namespace "NS"` or `FILE:N: key has expired:
verify time T > valid-before T` (in local time), and nothing for a principal
that no line names; `find-principals` prints each principal of each line that
allows the key in the signature's namespace and at the time, and passes over a
refused line in silence; `match-principals` prints the principals of each line
that names `-I`; else `No principal matched.`. The calls of podssh's: a failure
exits 1 (OpenSSH 255), and a usage error 64; an existing `FILE.sig` is never
written over (OpenSSH asks), and the message names it; without `-U` the agent
signs when it holds the key of `-f`, as OpenSSH does, else the private key of
`-f`, read in each format of T-287, its passphrase asked; with `-U`, the agent
alone. The data is hashed as it is read. A signature made with a certificate,
and the `cert-authority` lines that would allow it, wait for T-289: ssh-key reads
the key of a signature as a plain key, and such a signature is named, never
misread. The flags: `-Y OP`, `-n NAMESPACE`, `-s FILE`, `-I PRINCIPAL`, `-O
OPTION` (each kept), `-U`, and `-r` refused by name; a positional `FILE` for
`sign`. The help of `-n`, `-s` and `-I` names their use with `-Y`; T-021 adds
their use with a CA.

## Prove

```sh
cargo test -p podssh-cli --test keygen_sign
sh scripts/dev.sh check
```

New checks in `scripts/interop-keygen.sh`: OpenSSH's `ssh-keygen -Y verify`
accepts each podssh signature (Ed25519, ECDSA and RSA), `podssh keygen -Y
verify` accepts each OpenSSH signature, and both refuse a changed file and a
wrong namespace. Plant: sign with the namespace `file` whatever `-n` says;
OpenSSH's verify with `-n git` then fails.

## Done

2026-10-11. Signatures and allowed signers in `crates/podssh-ssh/src/sshsig.rs:1-397`; an RSA key
signs through `RsaSigner::sign_sha512` (`crates/podssh-ssh/src/rsa_key.rs:81-88`), and the keys of
the agent come from `agent_keys` (`crates/podssh-ssh/src/keys.rs:364-376`). The command is
`crates/podssh-cli/src/keygen_sign.rs:1-397`, its flags at `crates/podssh-cli/src/flags/keygen.rs:41-52` and `:69-70`.
- `cargo test -p podssh-ssh --lib -- sshsig`: 6 passed: the signatures of OpenSSH's (Ed25519 in
  `git`; RSA in `file` with SHA-256) verify, and refuse another namespace and changed data with
  OpenSSH's words; each kind of key signs with each hash, an RSA key with `rsa-sha2-512`; the lines
  of allowed signers parse as ssh-keygen(1) reads them; times are local unless they end in Z;
  principals match with their case and negation; a line refuses with OpenSSH's words.
- `cargo test -p podssh-cli --test keygen_sign`: 4 passed; `--test agent_cli`: 4 passed, among them
  `-Y sign -U` with the key that `podssh agent` held, then its refusal once the agent forgot it.
  Planted, each restored: the namespace `file` whatever `-n` said (the Prove's plant) failed the
  test of the CLI ("namespace does not match"); a line's namespaces passed over, and an RSA
  signature named `rsa-sha2-256`, each failed a unit test.
- Beside the `ssh-keygen` of OpenSSH for Windows 10.0p2 (2026-10-11): each verified the other's
  signatures of an Ed25519, an ECDSA and an RSA key, and refused changed data and another
  namespace; 19 of 19 commands of `verify`, `check-novalidate`, `find-principals` and
  `match-principals` printed the same lines on stdout and stderr, and failed alike.
- `scripts/interop-keygen.sh` has twelve new checks, `keygen.sign.*` (the floor of keygen is 59):
  for each kind of key, each tool verifies the other's signature, and both refuse changed data and
  another namespace. The gate runs them at this push.
- `cargo test -p podssh-ssh`: 132 passed; `cargo test -p podssh-cli`: 553 passed, 0 failed, 31
  ignored; clippy; rustfmt. In the build image: the tests of `sshsig`, `keygen_sign`, `agent_cli`
  and `keygen` passed.
- At `b37abb3` the job `windows` of CI failed: its checkout, with CRLF, gave the signed test data a
  CR, and the check of OpenSSH's signature over it failed. `6078e57` keeps the bytes of the test
  data of signatures and certificates (`.gitattributes`): a checkout with `core.autocrlf=true` gave
  `hello, signed\r\n` before, and keeps the signed bytes after.

# T-021: `podssh keygen -s`: user and host certificates

**Source:** the lablup/bssh report in GitHub #18, #20 and #22, item 5
(`lablup/bssh:src/bin/bssh_keygen.rs`); read in the report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A host with only podssh cannot sign a user key or a host key with a CA key
(PROTOCOL.certkeys), and cannot print a certificate. Certificates with a short
validity give access to many hosts with no edit of each `authorized_keys`.

## Premise

Measured offline: `podssh keygen -s ca -I id -n u k.pub` exits 64 with
`unknown flag '-s'`. The usage of OpenSSH 10.3p1 (offline):
`-I certificate_identity -s ca_key [-hU] [-D pkcs11_provider] [-n principals]
[-O option] [-V validity_interval] [-z serial_number] file ...`, and `-L`.

Read: `ssh-key` 0.7.0-rc.11 (`Cargo.lock`) has a certificate builder: a random
nonce, the serial, the type, the key id, the principals, critical options,
extensions, and `sign` (its certificate/builder.rs, read in the local cargo
registry). `podssh ssh` uses no certificate: it ignores `CertificateFile`
(`crates/podssh-cli/src/ssh/keywords.rs:95`), and it checks host certificates
as plain keys (`docs/STATUS.md`, section "Components"). T-027 covers that side.

## Approach

1. Rows: `-s CA`, `-I ID`, `-n PRINCIPALS`, `-V INTERVAL`, `-z SERIAL`,
   `-O OPTION` (repeatable), `-h` (a host certificate) and `-L`. `-h` is free:
   a verb declares only `--help` (`crates/podssh-cli/src/tree.rs:99-108`). `-V`
   is a validity here, not the version: say so in `--help`, as the help says
   it for `-P` (`crates/podssh-cli/src/help/notes.rs:27-51`).
2. Read the CA key as `-y` reads a private key (a passphrase by prompt or
   `SSH_ASKPASS`).
3. Build the certificate with the builder of the library, and write
   `FILE-cert.pub` with `create_new`.
4. `-V`: the forms of ssh-keygen(1) (`+52w`, `YYYYMMDD[HHMMSS]`, a pair,
   `always:forever`); a malformed interval is exit 64. `-O`: `clear`,
   `force-command=`, `source-address=`, and the `no-` and `permit-` options;
   refuse the others by name.
5. `-L`: print the certificate as `ssh-keygen -L` does.
6. Same commit: `docs/cli.md:3871-4065`, the notes of `keygen`, `docs/STATUS.md`.

## Decision

Recommendation: user and host certificates in one step: `-h` changes only the
type and the default extensions. The alternative, user certificates first,
lost: it saves little, and leaves `-h` as an unknown flag. The check of
`@cert-authority` in `podssh ssh` stays in T-027.

Taken, with these calls made in the work (2026-10-11), after a measure of the
`ssh-keygen -s` and `-L` of OpenSSH for Windows 10.0p2. The messages and the
lines are OpenSSH's: `Signed user key F-cert.pub: id "ID" serial N for
NAMES valid VALIDITY` on stderr (not with `-q`), the validity as `forever`,
`before T`, `after T` or `from T to T` in local time; `-L` with its fields,
its indents, `(none)`, and `UNKNOWN FLAG OPTION` or `UNKNOWN OPTION: HEX (len
N)` for an option that it does not know; `Must specify key id (-I) when
certifying`, `Invalid certificate life specification`, `Empty certificate
validity interval`, `Invalid serial number`, `Unsupported certificate option`.
`+TIME` alone starts a minute back, as OpenSSH's `((now - 59) / 60) * 60`. A
user certificate has the five `permit-` extensions unless `-O` changes them;
a host certificate has no option. One call differs from the Approach: as
OpenSSH does, `FILE-cert.pub` replaces the one that is there, whole, by a
rename (the Approach said `create_new`): a certificate is public, and a
renewal makes it again. A failure exits 1 (OpenSSH 255), and a usage error 64.
An RSA CA signs through aws-lc-rs with `rsa-sha2-512`, or `rsa-sha2-256` with
`-t`, through one signer that ssh-key's builder calls, in
`crates/podssh-ssh/src/rsa_key.rs`; the check of T-257 now allows `try_sign`
in that file alone. `-U` certifies with a CA in the agent: the certificate is
built once to learn what is signed, and again with the agent's signature.
`-D` (PKCS#11) is refused by name. The rows `-n`, `-s`, `-I`, `-O` and `-U`
say their use with `-Y` and with `-s`; the help of `keygen` says that `-V`
here is a validity.

## Prove

```sh
cargo test -p podssh-cli --test keygen_cert
sh scripts/dev.sh check
```

New checks in `scripts/interop-keygen.sh`: `ssh-keygen -L` reads each
certificate that podssh makes; `sshd` with `TrustedUserCAKeys` accepts a user
certificate for a login with the `ssh` of OpenSSH; `sshd` refuses a
certificate whose validity has ended. Plant: ignore `-n` when podssh signs;
the `sshd` login check fails.

## Done

2026-10-11. Certificates in `crates/podssh-ssh/src/cert.rs:1-429`, signed by an RSA CA through
`Detached` (`crates/podssh-ssh/src/rsa_key.rs:121-149`); the command in
`crates/podssh-cli/src/keygen_cert.rs:1-216`, its new flags at
`crates/podssh-cli/src/flags/keygen.rs:53-60` and `:67-68`.
- `cargo test -p podssh-ssh --lib -- cert::`: 5 passed: `-L` of a certificate of OpenSSH's prints
  the lines that OpenSSH printed for it (each kind of option among them); `-V`, `-z` and `-O` as
  ssh-keygen takes them, and their refusals in its words; an Ed25519, an ECDSA and an RSA CA
  certify, with each SHA for RSA, and the certificate holds against its CA and not after its
  end. `cargo test -p podssh-ssh --test no_rsa_private_op`: 2 passed, its plants found.
- `cargo test -p podssh-cli --test keygen_cert`: 4 passed; `--test agent_cli`: 5 passed, among
  them `-s CA.pub -U` with the CA that `podssh agent` held. Planted, each restored: `-n` ignored
  when podssh signs (the Prove's plant) failed the test of the CLI; an RSA CA signing with SHA-256
  whatever `-t` said failed a unit test (ssh-key's builder checks the signature it is given:
  "certificate validation failed"); a host certificate with a user's extensions failed two.
- Beside the `ssh-keygen` of OpenSSH for Windows 10.0p2 (2026-10-11): 16 of 16 commands (user and
  host certificates, two keys at once, options, an Ed25519, an ECDSA and an RSA CA, `-t
  rsa-sha2-256`, `always:` and `:forever`, `-q`, and five refusals) printed the same lines and
  failed alike; each tool's `-L` of both tools' certificates printed the same, the signing CA
  among it.
- `scripts/interop-keygen.sh` has nine new checks, `keygen.cert.*` (the floor of keygen is 68):
  `ssh-keygen -L` reads the certificates of an Ed25519 and an RSA CA, and a host certificate; an
  sshd that trusts those CAs (`TrustedUserCAKeys`, no `authorized_keys`) lets OpenSSH's ssh in
  with each, and refuses one that has expired and one for another principal. The gate runs them
  at this push.
- `cargo test -p podssh-ssh`: 137 passed; `cargo test -p podssh-cli`: 558 passed, 0 failed, 31
  ignored; clippy; rustfmt. In the build image: the tests of `cert`, `keygen_cert`, `agent_cli`,
  `keygen_sign` and the check of T-257 passed.
- At `8290fe1` the gate's step release failed in CI: in the box, `-V -5m:+1h` was refused with 64,
  as clap read a value that starts with `-` as flags, where getopt takes the next word; the checks
  of an expired certificate and of another principal then passed with no certificate made. The next
  commit lets `-V` take such a value (`takes_hyphen_value`, `crates/podssh-cli/src/tree.rs:59-64`), tests it
  (`a_validity_may_start_with_a_hyphen`; planted, the old parse failed it with 64), and counts
  each of the two refusals only once its certificate is made.

# T-022: `podssh keygen -e`, `-i` and `-m`: convert key formats

**Source:** the lablup/bssh report in GitHub #18, #20 and #22, item 5
(`lablup/bssh:src/bin/bssh_keygen.rs`); read in the report, not verified here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`podssh keygen -y` and `-l` refuse a PEM or PKCS#8 private key, and the
message names `ssh-keygen -p -f FILE`
(`crates/podssh-ssh/src/keygen.rs`, lines 163-166 at `bdbe658`), which does not run without a user
database entry. `podssh ssh -i` reads the same file. A host with only podssh
cannot export a public key for another system (RFC 4716, PKCS#8), or import
one.

## Premise

Measured offline: `podssh keygen -e -f k.pub`, `-i -f k.pub` and
`-m PEM -f k` exit 64 with `unknown flag`. The usage of OpenSSH 10.3p1
(offline): `-i [-f input_keyfile] [-m key_format]`,
`-e [-f input_keyfile] [-m key_format]`, and `-m format` with a new key and
with `-p`.

Read: `read_key_file` takes only an OpenSSH private key or a public key line
(`crates/podssh-ssh/src/keygen.rs`, lines 174-195 at `8290fe1`). `podssh ssh -i` loads a key with
`russh::keys::load_secret_key` (`crates/podssh-ssh/src/keys.rs`, line 231 at `fe19445`), which
calls `decode_secret_key`: OpenSSH, PKCS#1 RSA, PKCS#8 (also encrypted), SEC1
EC and PuTTY PPK. russh also has `encode_pkcs8_pem` and
`encode_pkcs8_pem_encrypted` (russh 0.64.1, `Cargo.lock`; its
keys/format/mod.rs, read in the local cargo registry).

## Approach

1. `read_key_file`: give a `-----BEGIN` block that is not OpenSSH to
   `decode_secret_key`, so `-y` and `-l` read each key that `podssh ssh -i`
   reads. An encrypted PEM key asks for its passphrase, as `-y` does.
2. Rows: `-e`, `-i` and `-m FORMAT`: `RFC4716` (the default for `-e` and
   `-i`), `PKCS8` and `PEM`.
3. `-e`: write the public key to stdout, in the format of `-m`. `-i`: read a
   public key in that format, and write the OpenSSH line to stdout.
4. `-m` with a new key and with `-p` (T-018): write the private key in that
   format; use `encode_pkcs8_pem_encrypted` when there is a passphrase.
5. Same commit: `docs/cli.md:3871-4065`, the notes of `keygen`, `docs/STATUS.md`.

Pitfalls: no new C dependency. A format that a key type does not have (PEM
for Ed25519) is refused by name.

## Decision

Recommendation: `-i` imports public keys only, and a private key in another
format goes through `-p` (T-018). podssh never prints a private key
(`crates/podssh-cli/src/keygen.rs:6-9`). The alternative, `-i` prints the
private key on stdout as `ssh-keygen` does, lost for that reason.

Taken, with these calls made in the work (2026-10-11), after a measure of the
`ssh-keygen` of OpenSSH for Windows 10.0p2. `-e` writes OpenSSH's forms: RFC
4716 with its comment `N-bit TYPE, converted by USER@HOST from OpenSSH` and lines
of 70; PKCS8, a SubjectPublicKeyInfo; PEM, PKCS#1 for RSA and a
SubjectPublicKeyInfo for ECDSA; an Ed25519 key has RFC 4716 only, and the others
are refused by name, as OpenSSH refuses them. `-i` reads each, its RFC 4716
headers passed over (continued with `\`), and a PEM block of `PUBLIC KEY` or
`RSA PUBLIC KEY` under either `-m PKCS8` or `-m PEM`. `-m` with a new key or
`-p` writes PEM (PKCS#1, SEC1) encrypted with AES-128-CBC as OpenSSH writes it,
or PKCS#8 encrypted with PBES2 (PBKDF2 with HMAC-SHA256, 100 000 rounds,
AES-256-CBC), where OpenSSH's has 2048 rounds; an Ed25519 key keeps OpenSSH's
format, as `ssh-keygen` does, and podssh says so. `-y`, `-l` and `-e` read a key
in each format of T-287 through one loader of the CLI, which asks for the
passphrase; `-l` and `-e` read the public half of an OpenSSH key, or `FILE.pub`,
with no question. `read_key_file` of the library reads the other formats too, for
an unencrypted key. A failure exits 1 (OpenSSH 255) and a usage error 64.

## Prove

```sh
cargo test -p podssh-ssh --lib -- convert
cargo test -p podssh-cli --test keygen_convert
sh scripts/dev.sh check
```

New checks in `scripts/interop-keygen.sh`: `ssh-keygen -i -m PKCS8` reads
what `podssh keygen -e -m PKCS8` writes, and the reverse, for each key type;
`podssh keygen -y` reads a PEM key that `ssh-keygen -m PEM` wrote, and prints
the line of `ssh-keygen -y`. Plant: drop the PEM branch of `read_key_file`;
the last check fails.

## Correction

Read after T-018 (2026-10-11): the message of `read_key_file` names `podssh keygen -p -f FILE`
(`crates/podssh-ssh/src/keygen.rs`, lines 184-187 at `8290fe1`), which writes a key of PEM, PKCS#8 or PuTTY in the
format of OpenSSH; `-y` and `-l` still refuse such a file. Since T-287 (2026-10-11), each key
file is read through `podssh_ssh::key_file` (`crates/podssh-ssh/src/key_file.rs:25-43`), which asks
for the passphrase of an encrypted key of each format and opens an encrypted PEM key of RSA or
ECDSA; `-y` can read through it.

## Done

2026-10-11. The forms of other systems in `crates/podssh-ssh/src/convert.rs:1-332`, an encrypted
PEM key written by `encrypt_pem` (`crates/podssh-ssh/src/key_file.rs:212-236`); the command in
`crates/podssh-cli/src/keygen_convert.rs:1-76`, the key loader and the text of `-m` at
`crates/podssh-cli/src/keygen_convert.rs:78-221`, and the flags at `crates/podssh-cli/src/flags/keygen.rs:61-66`.
- `cargo test -p podssh-ssh --lib -- convert`: 3 passed: `-e` writes, byte for byte, what OpenSSH's
  `ssh-keygen -e` wrote for its Ed25519, ECDSA (P-256, P-384, P-521) and RSA keys in each form,
  and `-i` reads each back; the refusals name their reason; `-m PEM` and `-m PKCS8` keys of RSA and
  each curve read back through `key_file`, plain and encrypted.
- `cargo test -p podssh-cli --test keygen_convert`: 4 passed. Planted, each restored: `-y` reading
  OpenSSH's format alone (the Prove's plant, in the loader that `-y` uses now) failed two tests; an
  RSA SubjectPublicKeyInfo named as ECDSA failed the test of OpenSSH's bytes; `-m` ignored for a
  new key failed the test of the forms.
- Beside the `ssh-keygen` of OpenSSH for Windows 10.0p2 (2026-10-11), 51 of 51 checks held: `-e`
  wrote what OpenSSH wrote in each form for Ed25519, ECDSA and RSA (the comment of RFC 4716
  apart), and refused Ed25519's PKCS8 and PEM; each tool read the other's exports (OpenSSH's `-i`
  of PKCS8 and PEM exits with no word in this build, and the box checks it); `-y` and `-l` read
  OpenSSH's PEM and PKCS8 keys, plain and encrypted, `-l` with no `.pub`; OpenSSH read the keys of
  `-m PEM` and `-m PKCS8`, plain and encrypted, and of `-p -m PEM`.
- `scripts/interop-keygen.sh` has eleven new checks, `keygen.convert.*` (the floor of keygen is
  79): against OpenSSH in the box, each tool reads the other's PKCS8 exports of ECDSA and RSA and
  RFC 4716 exports of Ed25519, `-y` reads the keys of `ssh-keygen -m PEM`, and OpenSSH reads the
  keys of `-m pem` and `-m pkcs8` with their passphrase. The gate runs them at this push.
- `cargo test -p podssh-ssh`: 140 passed; `cargo test -p podssh-cli`: 563 passed, 0 failed, 31
  ignored; clippy; rustfmt. In the build image: the tests of `convert`, `key_file`, `keygen`,
  `cert`, each `keygen_*` test file, `flag_table` and the manual passed.
- `flags.rs`, `keygen.rs` and `man/notes.rs` of the CLI had gone over 500 lines: the flags and
  the notes of `keygen` moved to `crates/podssh-cli/src/flags/keygen.rs:1-71` and
  `crates/podssh-cli/src/man/notes_keygen.rs:1-78`, as those of the other commands are, and the
  key loader to `keygen_convert.rs`; the manual did not change.

# T-230: The help and the manual say that `-R` is refused because podssh never binds

**Source:** found while the entries T-007 to T-022 were written (the report of
the writer of this file); measured here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh ssh --help` says "-L, -R and -D are refused by name: podssh never
binds a listener.", and `podssh man ssh` says it with "never listens on a
port". This is wrong for `-R`: the server listens, and podssh only connects
out. `docs/cli.md`, lines 153-156 at `a9299c4` says that the refusal of `-R` must not say that
podssh never binds. The refusal of `-R` also says "Use -W HOST:PORT instead",
but `-W` carries a connection in the other direction.

## Premise

Measured offline:

- `podssh ssh --help` has the line "-L, -R and -D are refused by name: podssh
  never binds a listener." `podssh man ssh --no-pager` has "-L, -R and -D are
  refused by name: podssh never listens on a port. Use -W HOST:PORT ...".
- `podssh ssh -R 8080:localhost:80 host`: exit 64, "-R SPEC is refused. Use
  -W HOST:PORT instead. remote forwarding is not in the first release."
- Control: `podssh ssh -o RemoteForward=8080:localhost:80 host`: exit 64,
  "remote forwarding is not implemented yet", with no listener and no `-W`.

Read: the texts are at `crates/podssh-cli/src/help.rs` (lines 205-206 at
`25ab0e7`), `crates/podssh-cli/src/man/notes.rs` (lines 31-32 at `25ab0e7`)
and in the `-R` row (`crates/podssh-cli/src/flags.rs` lines 194-195 at
`25ab0e7`). The keyword's text is at `crates/podssh-cli/src/ssh/options.rs`, line 162 at `a9299c4`.
A test keeps the wrong replacement: `the_forwarding_rows_all_name_w` asserts
that `forward-remote` names `-W HOST:PORT`
(`crates/podssh-cli/tests/flag_table.rs` lines 68-77 at `25ab0e7`).

## Approach

1. The `-R` row (`crates/podssh-cli/src/flags.rs`, lines 206-207 at `a9299c4`): the help "remote
   forwarding is not implemented yet", the words of `-o RemoteForward`; the
   replacement `no flag`, so the refusal says "Leave it out."
   (`crates/podssh-cli/src/dispatch.rs:425-433`).
2. `crates/podssh-cli/src/help.rs`, lines 213-215 at `a9299c4` and
   `crates/podssh-cli/src/man/notes.rs`, lines 70-72 at `a9299c4`: `-L` and `-D` need a local
   listener and are refused, and `-W HOST:PORT` carries one connection; `-R`
   is not implemented yet.
3. `crates/podssh-cli/tests/flag_table.rs`, lines 82-98 at `a9299c4`: keep `-W` for `-L` and `-D`.
   For `-R`, assert that its row names no `-W` and no listener.
4. Only texts change; T-035 implements `-R` (M8). `docs/cli.md`, lines 148-157 at `a9299c4` already
   gives the rule. Same commit: `docs/STATUS.md`.

Pitfall: the manual tests read these texts. `each_name_in_a_note_exists`
checks each flag that a note names (`crates/podssh-cli/src/man/notes.rs`, lines 445-449 at `a9299c4`),
and the parity tests compare the sentence of each row in `--help` and in the
manual (`crates/podssh-cli/tests/man_flag_parity.rs`). Change the row and both
notes in one commit.

## Prove

```sh
cargo test -p podssh-cli --test flag_table -- the_forwarding_rows
cargo test -p podssh-cli --lib -- help::tests man::notes
cargo test -p podssh-cli --test man_flag_parity
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh ssh -R 8080:localhost:80 host </dev/null 2>/tmp/t230.err
test $? -eq 64 && grep -q 'not implemented yet' /tmp/t230.err && ! grep -q -- '-W' /tmp/t230.err
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh ssh --help </dev/null >/tmp/t230.out; ! grep -q -- '-R.*never' /tmp/t230.out
```

## Done

2026-10-08, in the commit "The -R refusal gives its own cause, not the
listener".

- The `-R` row says "remote forwarding is not implemented yet", the words of
  `-o RemoteForward`, and has nothing to use instead, so its refusal says
  "Leave it out." `--help` and the manual give `-L` and `-D` the listener as
  their cause and `-W HOST:PORT` in their place, and give `-R` a sentence of
  its own. The comments in `dispatch.rs` and `tree.rs` that quoted the old
  text follow it.
- Prove: `cargo test -p podssh-cli --test flag_table -- the_forwarding_rows`
  (1 passed), `cargo test -p podssh-cli --lib -- help::tests man::notes`
  (11 passed, with the new tests `the_lines_about_r_name_no_listener` and
  `the_note_about_r_names_no_listener`), and
  `cargo test -p podssh-cli --test man_flag_parity` (5 passed). The binary:
  `podssh ssh -R 8080:localhost:80 host` exits 64 with "-R SPEC is refused.
  Leave it out." and "remote forwarding is not implemented yet.", and names
  no `-W`; no line of `podssh ssh --help` has `-R` and "never".
- Plant: the old `-R` row fails the flag-table test and the help test; the
  old notes of `--help` and of the manual fail the two new tests.

The changed table test pins the replacement of each forwarding row. The binary
runs show the refusal of `-R` with no `-W`, and no help line that joins `-R`
and "never". Plant: put `-W HOST:PORT` back in the `-R` row; the table test
fails.

# T-231: A bad `PODSSH_RELAY` or `PODSSH_RELAY_ADDR` exits 64, not 78

**Source:** found while T-012 was written (the report of the writer of this
file); measured here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A `PODSSH_RELAY` or `PODSSH_RELAY_ADDR` that cannot be used makes
`podssh proxy`, `podssh ssh` and `podssh doctor` exit 64, the code of a usage
error. The command line is correct; a setting of the environment is not.
`docs/cli.md:8390-8391` and `docs/decisions.md` ("Exit codes") give 78
(`EX_CONFIG`) for a configuration error. A script that reads 64 looks for the
fault in its arguments.

## Premise

Measured offline (`PODSSH_OFFLINE=1`):

- `PODSSH_RELAY='bad host!' podssh proxy example.org 22`: exit 64,
  `bad relay "bad host!": ...`. The same for `podssh ssh -l u host true`.
- `PODSSH_RELAY_ADDR=nonsense`, with the same two commands: exit 64,
  `PODSSH_RELAY_ADDR: "nonsense" is not HOST=IP`.
- Control: `podssh proxy --relay-host 'bad host!' example.org 22` is 64, and
  that is correct: there the fault is in the command line.

Read: `select_relays` (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:134-152`) and
`pins::apply` (`crates/podssh-cli/src/pins.rs` lines 10-20 at `cd3fea5`) give
one error for the flag and for the variable. Each caller maps it to 64, at
`cd3fea5`: `crates/podssh-cli/src/proxy.rs` lines 60-71,
`crates/podssh-cli/src/ssh/mod.rs` lines 33-43 (through
`crates/podssh-cli/src/ssh/resolve.rs` line 183), and
`crates/podssh-cli/src/doctor/mod.rs` lines 47-56 (read, not run). The code 78
exists (`crates/podssh-cli/src/exitmap.rs:68`), and `podssh proxy` gives it for
a bad proxy URL or token (`crates/podssh-cli/src/proxy.rs:485-500`).

## Approach

1. Keep the source of the value: `select_relays` and `pins::apply` tell a bad
   flag from a bad variable (an error type, or the flag parsed first and then
   the variable).
2. A bad flag stays 64. A bad variable is 78 in `proxy`, `ssh` and `doctor`;
   the message names the variable, as it does now.
3. Same commit: the 78 row of EXIT STATUS
   (`crates/podssh-cli/src/man/facts.rs` lines 263-268 at `332ee58`) names `PODSSH_RELAY`,
   `PODSSH_RELAY_ADDR` and each command; `docs/STATUS.md`. T-012 gives
   `PODSSH_TIMEOUT` the same rule.

## Decision

Recommendation: 78 also for `podssh ssh`. Its own failures are 255, as in
OpenSSH, but a usage error before anything is attempted is already 64 there
(`crates/podssh-cli/src/ssh/mod.rs` lines 37-43 at `cd3fea5`), and OpenSSH does not read these
variables, so it has no code to copy. The alternative, 255 for `ssh`, lost: a
script could not tell a bad setting from a failed connection.

## Prove

```sh
cargo test -p podssh-cli --test proxy -- a_bad_variable_is_a_configuration_error
PODSSH_OFFLINE=1 PODSSH_RELAY='bad host!' timeout 20 target/debug/podssh proxy example.org 22 </dev/null; test $? -eq 78
PODSSH_OFFLINE=1 PODSSH_RELAY_ADDR=nonsense timeout 20 target/debug/podssh ssh -l u host true </dev/null; test $? -eq 78
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh proxy --relay-host 'bad host!' example.org 22 </dev/null; test $? -eq 64
```

The new test in `crates/podssh-cli/tests/proxy.rs` runs the binary with each
bad variable for `proxy`, `ssh` and `doctor`, and expects 78 and the variable's
name on stderr. The last command is the control: a bad flag stays 64. Plant:
map the variable's error to 64 again; the test and the two checks of 78 fail.

## Done

2026-10-08, in the commit "A bad relay variable is a configuration error
(78)".

- `crates/podssh-cli/src/relay_settings.rs` (new): `Refusal`, a message
  with its exit code, and `relays`, which selects the relay hosts and names
  the source of a bad value: `--relay-host` (64) or `PODSSH_RELAY` (78).
  `pins::apply` gives 64 for `--relay-addr` and 78 for `PODSSH_RELAY_ADDR`.
  `proxy`, `doctor` and `ssh` print the refusal and return its code;
  `resolve_or_refuse` carries it through the resolution of `ssh`, which
  still checks the command line first.
- The 78 row of EXIT STATUS names both variables and the three commands,
  and `docs/cli.md` gives the rule.
- Prove: `cargo test -p podssh-cli --test proxy --
  a_bad_variable_is_a_configuration_error` passed (78 and the variable's
  name for `proxy`, `ssh` and `doctor`, with each variable; 64 for each
  flag). The binary: `PODSSH_RELAY='bad host!' podssh proxy example.org 22`
  gave 78, `PODSSH_RELAY_ADDR=nonsense podssh ssh -l u host true` gave 78,
  and `podssh proxy --relay-host 'bad host!' example.org 22` gave 64.
  `cargo test -p podssh-cli`: 238 passed.
- Plant: both variables mapped to 64 again. The test failed (`left: 64,
  right: 78` for `PODSSH_RELAY` with `proxy`), and the two binary checks
  gave 64.

# T-232: `gate_prompt` and `PromptSite` are used only by tests, and name flags that do not exist

**Source:** found while T-008 and T-012 were written (the report of the
writer of this file); read here on `3ee70dc`.
**Category:** chore
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`crates/podssh-cli/src/non_interactive.rs` holds a second prompt gate that no
command calls. Its module comment says that this gate is the only path to a
prompt, which is false. Its refusals name flags that podssh does not have
(`--accept-new`, `--relay URL`) and ids of a former planning process (E01,
E13). A reader who trusts the comment changes the wrong code, and a test keeps
the false flag name.

## Premise

Read: no source outside the module and the tests uses `gate_prompt`,
`PromptSite` or `force_interactive` (a search of `crates/` for each name). The
texts, in `crates/podssh-cli/src/non_interactive.rs`: `--accept-new` at lines 281-282 at `8c05b5e`,
`--relay URL` at line 289 at `8c05b5e`, E01 at lines 293-294 at `8c05b5e`; the claim at
lines 9-13 at `8c05b5e`. A test asserts the false
flag (`crates/podssh-cli/tests/non_interactive.rs`, line 185 at `8c05b5e`).

The real gate is `can_ask` (`crates/podssh-ssh/src/prompt.rs:85`), called at
`crates/podssh-ssh/src/auth.rs:277`, `crates/podssh-ssh/src/auth.rs:403`,
`crates/podssh-ssh/src/keys.rs:318` and `crates/podssh-cli/src/keygen.rs:420`.
Its refusals name the real remedies (`docs/cli.md:9200-9202`). Commands use
these parts of the module, which stay: `Attachment`, `resolve`, `resolve_tty`,
`parse_timeout`, `require_timeout` (`crates/podssh-cli/src/dispatch.rs:411-438`,
`crates/podssh-cli/src/ts.rs:57-66`) and `refuse_jsonl_in_proxy`
(`crates/podssh-cli/src/tree.rs:230-233`).

## Approach

1. Remove `force_interactive` and the variant `Attachment::ForcedInteractive`
   (`crates/podssh-cli/src/non_interactive.rs`, lines 78-96 at `8c05b5e`), `PromptSite`
   (lines 112-134 at `8c05b5e`) and `gate_prompt` (lines 255-308 at `8c05b5e`).
2. Remove their tests (`crates/podssh-cli/tests/non_interactive.rs`, lines 40-48,
   118-165 and 179-186 at `8c05b5e`), and take
   `ForcedInteractive` out of `missing_timeout_outside_a_terminal_is_usage_64`
   (lines 89-98 at `8c05b5e`).
3. Write the module comment again (`crates/podssh-cli/src/non_interactive.rs`, lines 1-28 at
   `8c05b5e`): what the module holds and why, with no `⛔` and no planning ids
   (`AGENTS.md`, section 5, rule 6).

## Decision

Recommendation: remove. podssh-ssh asks, so its `can_ask` is the gate, and its
refusals name the real remedies. The alternative, connect `gate_prompt` with
real flag names, lost: two gates for one decision can disagree, and this crate
does not hold the prompts. T-005 works on the real gate.

## Prove

```sh
cargo test -p podssh-cli
grep -rn "gate_prompt\|PromptSite\|force_interactive\|accept-new (E13)" crates; test $? -eq 1
```

The tests pass without the removed code. The search finds none of its names
(grep exits 1 when nothing matches). Plant: restore `gate_prompt`; the search
finds it, and the second line fails.

## Correction

2026-10-12: the false flags were gone before this entry was done. T-244 (`e3ea638`, 2026-10-09)
wrote the refusals of `gate_prompt` again: `--accept-new` became
`-o StrictHostKeyChecking=accept-new`, `--relay URL` became `--relay-host HOST` or
`PODSSH_RELAY`, and E01, E13 and E33 became words; the test then asserted the real option, and
the search of the Prove for "accept-new (E13)" found nothing before this change. The rest held
at `8c05b5e`: no command called `gate_prompt`, `PromptSite` or `force_interactive`; the module
comment still said that `gate_prompt` was the only path to a prompt; and the doc of
`Attachment` named `--non-interactive` and `--interactive`, which podssh does not have. The
Approach stands, and it also takes those two names out of the doc of `Attachment`.

## Done

2026-10-13.

- `crates/podssh-cli/src/non_interactive.rs`: `force_interactive`,
  `Attachment::ForcedInteractive`, `PromptSite` and `gate_prompt` are gone, with the arm of
  `require_timeout` that named `--interactive`. The module comment says what the module holds
  (the attachment, the time limit and its variable, the two refusals of `--jsonl`), that it asks
  nothing and gates no prompt, as podssh-ssh's `prompt::can_ask` is the gate, and which exit
  code each refusal gives. The doc of `Attachment` says that `Forced` is `--jsonl`; those of
  `Refusal` and `is_non_interactive` no longer speak of prompts. What the commands use stays:
  `Attachment`, `resolve`, `resolve_tty`, `timeout_text`, `require_timeout_or_env`,
  `parse_timeout`, `parse_duration`, `require_timeout` and the two refusals.
- `crates/podssh-cli/tests/non_interactive.rs`: the tests of the removed code are gone
  (`forced_interactive_is_refused_unless_both_fds_are_ttys`,
  `every_prompt_site_refuses_outside_a_terminal_and_names_its_remedy`,
  `a_changed_host_key_refuses_even_on_a_terminal`, `other_sites_allow_a_terminal` and
  `a_refusal_names_the_site_and_the_remedy`); `missing_timeout_outside_a_terminal_is_usage_64`
  checks `Pipe` and `Forced`; the comment of the file no longer names `gate_prompt`. No other
  source, test or document named the removed code.
- Prove, Windows 11: `cargo test -p podssh-cli`: 762 passed, 0 failed, 34 ignored. The search
  of the Prove: no line, exit 1. Planted, the module as it was restored: the search finds 16
  lines; restored, none. Clippy and rustfmt: clean.
- Nothing waits for T-251: the entry has no run in the build image.

# T-233: The help of a command that is not implemented does not say so

**Source:** found by the writer of `TODO/copy.md`; measured here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh cp --help` prints seven options of `cp` and exits 0, with no sign that
`cp` is not implemented. Each command that exits 70 does the same, and so does
`ts` in a build without the `ts` feature. Only the top-level help marks them.
`docs/cli.md:44-47` says that `--help` and the manual mark such a command. A
user reads options such as `--timeout` and `-r`, and then gets exit 70.

## Premise

Measured offline: `podssh node`, `operator`, `chat` (also `irc`), `cp` (also
`scp`), `mv`, `relay`, `status` and `ts`, each with `--help`, exit 0, and the
text has no "not implemented" and no "not in this build". Controls:
`podssh --help` marks each of them (`crates/podssh-cli/src/help.rs:194`), and
the manual says "Not implemented yet. The command exits 70 and does nothing."
with no options (`crates/podssh-cli/src/man/model.rs` lines 188-200 at
`fdbba30`).

Read, at `fdbba30`: `verb_help` (`crates/podssh-cli/src/help.rs` lines
178-216) never calls `availability_note` (lines 169-175 there). The test
`a_command_that_does_not_work_says_so_in_both` checks only the top-level help
(`crates/podssh-cli/tests/man_flag_parity.rs` lines 113-124), so the gap
passes.

## Approach

1. In `verb_help`, for a verb that is not `Works`
   (`crates/podssh-cli/src/flags/availability.rs:36-44`): the title with the note, the
   sentence of the manual, and no option but `--help`, as the manual does.
2. Keep that sentence in one place, so that `--help` and the manual
   (`crates/podssh-cli/src/man/model.rs` lines 188-200 at `fdbba30`) cannot
   differ.
3. Extend `a_command_that_does_not_work_says_so_in_both` to the help of each
   such verb.
4. `scripts/interop-man.sh:37-38` already skips these verbs (it drops each line
   with "(not "). Same commit: `docs/STATUS.md`.

## Decision

Recommendation: no options, as in the manual. The options of a command that
does nothing cannot be used. The alternative, the options with a mark, lost: a
script that reads `--help` still finds flags that do nothing.

## Prove

```sh
cargo test -p podssh-cli --test man_flag_parity -- a_command_that_does_not_work_says_so_in_both
for v in node operator chat cp mv relay status ts; do
  PODSSH_OFFLINE=1 timeout 20 target/debug/podssh "$v" --help </dev/null >/tmp/t233.out
  test $? -eq 0 && grep -q 'not implemented yet\|not in this build' /tmp/t233.out || exit 1
done
```

The extended test reads the help of each verb that does not work. The loop
checks the binary of the default build, where `ts` is not built. Plant: remove
the note from `verb_help`; the test fails on `cp`.

## Done

2026-10-08, in the commit "The help of a command that does not work says
so".

- `availability_sentence` in `crates/podssh-cli/src/help.rs` holds the one
  sentence for a command that is not implemented and for one that is not
  in this build. `verb_help` marks the title as the top-level help does,
  gives the sentence, and shows no option but `--help`; the manual takes the
  same sentence. The notes under the options of `ssh`, `cp` and `mv` moved
  to `verb_notes`, so the test of the `-P` note of `cp` still reads it.
- Prove: `cargo test -p podssh-cli --test man_flag_parity --
  a_command_that_does_not_work_says_so_in_both` passed: for each command
  that does not work, the title is marked, its help and the manual have
  the sentence, and its help has no option but `--help`. The loop over
  `node`, `operator`, `chat`, `cp`, `mv`, `relay`, `status` and `ts` with
  the default build: each exits 0 and says "not implemented yet" or "not in
  this build".
- Plant: `verb_help` without the sentence. The test failed on the first
  such command, `node` ("its help lacks the sentence"), not on `cp` as the
  Prove expected: the test reads the commands in the order of the table.

# T-234: `podssh man relay` shows the command and not the topic THE RELAY, and the list of sections names `relay` twice

**Source:** found by the writer of `TODO/transport.md` (measured there);
measured again here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Two sections of the manual have the key `relay`: the command `relay` and the
topic THE RELAY (hosts, failover, tokens, liveness, DNS, trust and the idle
limit). `podssh man relay` shows the command, a stub of five lines, and no
name selects the topic. The list of sections that an unknown name prints has
`relay` twice, and the help of the SECTION argument offers `relay` as a topic.

## Premise

Measured offline: `podssh man relay --no-pager` exits 0 with 159 bytes: the
heading `RELAY` and "Not implemented yet. ...". `podssh man nonsense` exits
64, and its list has `relay` twice. The whole manual has the heading THE RELAY
(`podssh man --no-pager`).

Read: the key of the topic is `relay` (`crates/podssh-cli/src/man/facts.rs`
line 39 at `02e4e1f`).
The commands come before the topics (`crates/podssh-cli/src/man/model.rs:75-81`),
and `find` takes the first match (`crates/podssh-cli/src/man/model.rs:61-67`).
The SECTION help names `relay` (`crates/podssh-cli/src/positionals.rs` line
37 at `02e4e1f`).
`each_verb_and_alias_finds_its_section` passes, because the command wins
(`PodUtils/podssh:crates/podssh-cli/src/man/model.rs:350-359`).

## Approach

1. Give the topic a key of its own, for example `relay-facts` (the term of
   `docs/cli.md:16-17`). Keep the heading THE RELAY.
2. The section of the command `relay` names the topic in one line.
3. A new test: no two sections share a key or an alias, and each topic key
   finds its own section.
4. Change the SECTION help (`crates/podssh-cli/src/positionals.rs:120`):
   `the_section_argument_names_each_topic` requires each topic key in it
   (`PodUtils/podssh:crates/podssh-cli/src/man/model.rs:417-428`). Same commit: `docs/STATUS.md`.

## Decision

Recommendation: a unique key for the topic. Then a name selects one section,
and the list names each section once. The alternative, `podssh man relay`
shows both sections, lost: the list still names `relay` twice, and the name
keeps two meanings when the command exists (M4).

## Prove

```sh
cargo test -p podssh-cli --lib -- man::model
cargo test -p podssh-cli --test man_page
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh man relay-facts --no-pager </dev/null >/tmp/t234.out; test $? -eq 0 && head -1 /tmp/t234.out | grep -q 'THE RELAY'
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh man nonsense </dev/null 2>/tmp/t234.err; test $? -eq 64 && test "$(grep -cx '  relay' /tmp/t234.err)" -eq 1
```

The new test fails when two sections share a name. The binary runs select the
topic by its new key, and find `relay` once in the list. Plant: give the topic
the key `relay` again; the new test fails.

## Done

2026-10-08, in the commit "podssh man relay-facts selects THE RELAY".

- The topic THE RELAY has the key `relay-facts`, the term of
  `docs/cli.md`; `relay` selects the command. The section of the command
  points to the topic in one sentence. The help of SECTION names
  `relay-facts`.
- A new test, `each_name_selects_one_section`: no two sections share a key
  or an alias, and each topic's key finds that topic.
- Prove: `cargo test -p podssh-cli --lib -- man::model` (8 passed, with the
  new test) and `cargo test -p podssh-cli --test man_page` (8 passed).
  `podssh man relay-facts --no-pager` exits 0 and its first line is
  `THE RELAY`; `podssh man nonsense` exits 64, and its list names `relay`
  once and `relay-facts` once.
- Plant: the key `relay` again. The new test failed: "\"relay\" names two
  sections".

# T-235: The help puts `--help` at a different indent from the other options

**Source:** found by the writer of `TODO/transport.md` (measured on `relay`
and `proxy`, the source line not found there); measured here on `3ee70dc`,
and the source line found.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

In the help of each command, `--help` starts 4 columns to the left of the
other long options, and its text starts in a column of its own. The block
reads as two tables, and a reader that parses it by column can miss `--help`.

## Premise

Measured offline, with the spaces counted: in `podssh proxy --help` and
`podssh relay --help`, 8 spaces come before each long option and 4 before
`--help`. The text of `--help` starts after 12 characters; the text of the
other rows starts at their common column. In `podssh ssh --help`, a short
option starts after 4 spaces and its long name after 8; `--help` again starts
after 4, with its text at character 13.

Read: `--help` has a line of its own, `format!("{:<12}{}", "    --help", ...)`
(`crates/podssh-cli/src/help.rs`, line 215 at `8c05b5e`), outside `flag_line`
(`crates/podssh-cli/src/help.rs:78-89`). `flag_column` measures only the
verb's own rows (`crates/podssh-cli/src/help.rs:34-39`).

## Approach

1. Write `HELP_FLAG` with `flag_line`, and compute `flag_column` over the
   verb's rows and `HELP_FLAG` together. Then `--help` has the indent of a
   long-only row and the common text column.
2. Keep `--help` as the last line of the block, with no blank line before it:
   `options_block` stops at the first blank line
   (`crates/podssh-cli/tests/man_extract/mod.rs:35-52`).
   `scripts/interop-man.sh:48-50` reads an option line at any indent.
3. Add `--help` to the layout test `no_flag_runs_into_its_description`
   (`crates/podssh-cli/src/help.rs:186-195`), or add a test that each
   long-only line and `--help` start in one column.
4. The block before a command (`  -h, --help`) is another table and stays as
   it is. Same commit: `docs/STATUS.md`.

## Prove

```sh
cargo test -p podssh-cli --lib -- help::tests
cargo test -p podssh-cli --test man_flag_parity
PODSSH_OFFLINE=1 timeout 20 target/debug/podssh proxy --help </dev/null >/tmp/t235.out; grep -q '^        --help ' /tmp/t235.out
```

The new layout test compares the indent and the text column of `--help` with
the other rows of each verb. The parity tests still read the same flags. The
binary check finds `--help` after 8 spaces. Plant: restore the `{:<12}` line;
the layout test fails.

## Done

2026-10-13.

- `crates/podssh-cli/src/help.rs`: `block_rows` gives a verb's rows and then `HELP_FLAG`, and
  `options_lines` writes them with `flag_line` in one column, which `flag_column` measures over
  them all. `verb_help` calls it for each verb, also for a command that does not work here, whose
  block is `--help` alone. So `--help` starts 8 spaces in, as each long option with no short form
  does, its text starts in the column of the other rows, and it is the last line of the block,
  with no blank line before it. The block of the options before a command (`  -h, --help`) did
  not change.
- Tests: `no_flag_runs_into_its_description` (`help::tests`) checks `--help` with the verb's rows,
  in the column of the block (step 3's first form). The new test
  `help_starts_in_the_columns_of_the_other_options` is in
  `crates/podssh-cli/tests/man_flag_parity.rs`, not in `help::tests`: with it, `help.rs` had 516
  lines. It reads the text of each verb's `--help` through the parity gate's own reader of the
  block: each long name, `--help` among them, starts 8 characters in; each description beside
  its flag starts in the column of the text of `--help`; and `--help` is the last line.
- `docs/STATUS.md`: a row in Commands.
- Prove, Windows 11: `cargo test -p podssh-cli --lib -- help::tests`, 8 passed; `cargo test
  -p podssh-cli --test man_flag_parity`, 6 passed; `podssh proxy --help` has `--help` after 8
  spaces, its text in the column of the other rows. Planted, `--help` out of the rows and the
  `{:<12}` line again in `options_lines`: `help_starts_in_the_columns_of_the_other_options`
  failed; restored, it passed.
- Waits for T-251: `scripts/interop-man.sh` in the build image, which takes an option line at
  any indent, so it should read the same spellings as before.

# T-288: On Windows, `podssh keygen` writes a private key with the access list of its directory

**Source:** the work of T-018 (2026-10-11): OpenSSH for Windows refused a key that `podssh keygen`
had made.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On Unix, `podssh keygen` makes the private key with mode 0600, and a missing directory with mode
0700 (`crates/podssh-ssh/src/keygen.rs`, lines 93-136 at `a0757ed`). On Windows it sets neither: the key takes the
entries that its directory passes down, so each user or group that may read the directory may
read the key, and OpenSSH for Windows refuses to use it. The notes of `keygen` say that the private
key has mode 0600 (`crates/podssh-cli/src/man/notes.rs`, lines 334-335 at `a0757ed`).

## Premise

Measured on Windows 11 with OpenSSH for Windows 10.0p2 (2026-10-11), in a directory of this
checkout whose access list gives Modify to a group of sandbox users and to two other accounts:

- `podssh keygen -q -N '' -f DIR/k`: `icacls` shows only inherited entries on `k`, the three that
  may modify it among them. `ssh-keygen -y -f DIR/k` says "Bad permissions. Try removing
  permissions for user: ..." and "WARNING: UNPROTECTED PRIVATE KEY FILE!".
- `ssh-keygen -q -t ed25519 -N '' -f DIR/k`, OpenSSH's own: the key has an access list of its
  own, none of it inherited: the Administrators and SYSTEM with full control, and the owner with
  Modify. `k.pub` has the same, and Everyone may read it.
- A key that `podssh keygen -p` or `-c` rewrote (T-018) is made by
  `podssh_relay::cache::create_new_private`, with an access list of its own (T-274):
  `ssh-keygen -y` read it.

## Approach

1. Write the private key with `podssh_relay::cache::create_new_private` (Unix: mode 0600, never
   through a symlink; Windows: the user, SYSTEM and the Administrators, nothing inherited), and
   make a missing directory with `podssh_relay::cache::private_dir`. `write_pair` is in
   podssh-ssh, which does not depend on podssh-relay: it takes the two as functions, and the CLI
   passes them.
2. The notes of `keygen` and `docs/cli.md` say what the key gets on Windows.

## Prove

```sh
cargo test -p podssh-cli --test keygen -- private
```

On Windows the test makes a key in a directory that the group Users may modify, and checks it with
`podssh_relay::cache::closed`, and with OpenSSH's `ssh-keygen -y` when that is installed. Plant:
write the key with `OpenOptions`, as now; the test fails.

## Done

2026-10-11. `write_pair` makes the files of a key pair with the makers that its caller passes,
`KeyFiles` (`crates/podssh-ssh/src/keygen.rs:118-189`), and the CLI passes podssh-relay's
(`crates/podssh-cli/src/keygen.rs:401-408`): the private key by `create_new_private`, a missing
directory by `private_dir`, and `FILE.pub` by the new `create_new_public`
(`crates/podssh-relay/src/cache.rs:284-312`), on Windows with an access list of its own that lets
Everyone read it, as OpenSSH's `ssh-keygen` makes it. `FILE.pub` is removed and made again, so
that it never keeps a list that lets others change it, also after `-c`.
- `cargo test -p podssh-cli --test keygen -- private`: 2 passed. On Windows the test opened the
  scratch directory's files to the group Users (Modify): `podssh_relay::cache::closed` found the
  key closed, the `.pub` and the new directory closed to changes, and the `ssh-keygen` of OpenSSH
  for Windows 10.0p2 printed the key's public line. Planted, each restored: the key, the `.pub`
  or the missing directory made as before, by `OpenOptions` or `create_dir_all`; each failed the
  test ("the group Users (S-1-5-32-545) may write it"). In the build image the same test passed,
  with the modes 0600, 0644 and 0700.
- `cargo test -p podssh-relay --all-features`: 243 passed, 0 failed, 16 ignored; `cargo test -p
  podssh-ssh`: 112 passed; `cargo test -p podssh-cli`: 543 passed, 0 failed, 31 ignored; clippy.

# T-289: `podssh keygen -Y` with certificates: a signature made with a certificate, and `cert-authority` lines

**Source:** the work of T-020 (2026-10-11).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

OpenSSH's `ssh-keygen -Y sign` signs with a certificate when the key of `-f` has one, and
`-Y verify` accepts such a signature when a line of the allowed signers marked `cert-authority`
names the certificate's CA (ssh-keygen(1), ALLOWED SIGNERS; read in the manual, not verified
here). `podssh keygen -Y` (T-020) refuses a signature made with a certificate, by name, and a
`cert-authority` line allows no signature.

## Premise

Read in ssh-key 0.7.0-rc.11 (the local cargo registry): `SshSig` keeps the key of a signature as a
`KeyData` (its `src/sshsig.rs`, line 269), which holds no certificate, so its parser refuses a
signature whose key is one. Read: podssh names such a signature (`read_signature`,
`crates/podssh-ssh/src/sshsig.rs`, lines 93-103 at `3224a88`) and passes over a `cert-authority`
line (`names_key`, lines 332-335 at `3224a88`).

## Approach

1. Read a signature whose key is a certificate: the blob of PROTOCOL.sshsig parsed here, and the
   certificate with `ssh_key::Certificate`. Verify the signature with the certificate's key.
2. A `cert-authority` line allows it when its key is the certificate's CA, the certificate is a
   user certificate valid at the time, and one of its principals is `-I` (`verify`); as the checks
   of a host certificate (T-027, `crates/podssh-ssh/src/hostcert.rs`).
3. `-Y sign` with `-f KEY-cert.pub` signs with the certificate, as OpenSSH does; `-f KEY` signs
   with the plain key, also when `KEY-cert.pub` is there (the Correction).
4. `find-principals` prints the principals of the certificate that a `cert-authority` line allows.

## Decision

Taken, with these calls made in the work (2026-10-12). OpenSSH's sources were not on this host:
the calls follow ssh-keygen(1) and OpenSSH's `ssh-keygen.c`, `sshsig.c` and `sshkey.c` as the writer
knew them, and each message below is a string of the `ssh-keygen` of Git for Windows and of the
`ssh-keygen` of OpenSSH for Windows here (read with grep in the binaries, not run). The checks
`keygen.sigcert.*` of `scripts/interop-keygen.sh` measure them against OpenSSH at T-251.

- Signing: `-f KEY-cert.pub` signs with that certificate, as OpenSSH's `load_sign_key` does: the
  private key is the path without `-cert.pub` (or `.pub`), and must hold the certificate's key
  (`Public key F doesn't match private K`; none there: `No private key found for public key "F"`).
  `-f KEY` signs with the plain key, also with `KEY-cert.pub` beside it (the Correction). The agent
  signs when it holds the certificate's key; an agent that holds it only in a certificate is asked
  by the certificate, as OpenSSH's ssh-agent finds a key by it.
- The blob of PROTOCOL.sshsig with a certificate as its key is read and written in podssh-ssh's
  `sshsig_cert`, with ssh-key's types for its parts (`Certificate`, `Signature`, `HashAlg`). The
  signature is then ssh-key's `SshSig` with the certificate's key, so each check of T-020 runs on
  it unchanged; its reserved field is read and passed over, as OpenSSH passes it. A certificate
  whose CA signature fails is refused as the signature is read (`Couldn't parse signature: ...`), as
  OpenSSH's parser checks it.
- A `cert-authority` line: the checks of OpenSSH's `sshkey_cert_check_authority` for a signature
  (a user certificate, `valid-after <= now < valid-before`, a list of principals, and `-I` in it
  as written, with no wildcard), in its order and its words, said on stderr as
  `FILE:N: certificate not authorized: REASON`; then the line's namespaces and times, as for a
  key. ssh-key's `validate_at` with the CA of the line checks it again, a redundant check. The
  critical options are not read, as OpenSSH's signatures do not read them: they restrict a login.
  The alternative, to refuse an unknown critical option as T-027 refuses one of a host
  certificate, lost: OpenSSH accepts such a signature, and a git that verifies with each tool
  would get two answers.
- A plain line names only a plain signature, and a `cert-authority` line only a certificate's, as
  OpenSSH's `sshkey_equal` compares the types. The alternative, a plain line of the key that also
  allows the signature of its certificate, lost for the same reason.
- `find-principals`: of a `cert-authority` line, the principals of the certificate that its patterns
  match, pattern by pattern (OpenSSH's `cert_filter_principals`); with none,
  `FILE:N: no valid principals found` on stderr, and the line is passed over.
- What is printed: the type with `-CERT` (`ED25519-CERT`) and the fingerprint of the certificate's
  key, as OpenSSH's `sshkey_type` and `sshkey_fingerprint` give them; `-O print-pubkey` prints the
  certificate's line.

## Prove

```sh
cargo test -p podssh-ssh --lib -- sshsig
cargo test -p podssh-cli --test keygen_sign -- cert
```

Tests with certificates made with ssh-key's builder, as the tests of T-027 make them. New checks in
`scripts/interop-keygen.sh`: a key certified with OpenSSH's `ssh-keygen -s`, its signature
verified by each tool against a `cert-authority` line. Plant: accept a certificate of another CA;
the test of the CA fails.

## Correction

2026-10-12. The Problem ("when the key of `-f` has one") and Approach step 3, as it was first
written, say that `-Y sign -f KEY` signs with `KEY-cert.pub` when it is there, "as OpenSSH does".
OpenSSH's `sig_sign` reads the public key of `-f` with `sshkey_load_public`,
which tries FILE, then `FILE.pub`, then the private key, and never `FILE-cert.pub`; it signs with a
certificate when `-f` names it, and `load_sign_key` then finds the private key by dropping
`-cert.pub` (its message `%s looks like a public key, using private key path %s instead` is a
string of the `ssh-keygen` binary here). Read as the writer knew the source; not run here. The work
follows OpenSSH: `-f KEY-cert.pub` signs with the certificate, and `-f KEY` with the plain key.
Taking `KEY-cert.pub` for `-f KEY` would make a signature that a plain line of the key no longer
allows, where OpenSSH's own signature of `-f KEY` passes. The check
`keygen.sigcert.key_beside_signs_plain` measures OpenSSH's choice at T-251.

## Done

2026-10-13. Signatures made with a certificate, and the `cert-authority` lines that allow them, in
`crates/podssh-ssh/src/sshsig_cert.rs:1-197`: the blob read (`:74`) and written (`:109`), the
checks of a line (`not_authorized`, `:145`) and the principals of `find-principals` (`:178`).
`read_signature` gives a `Signed`, the signature and its certificate
(`crates/podssh-ssh/src/sshsig.rs:26-32`, `:147-154`); `names_key` names a CA's certificate
(`:392-397`); an agent that holds a key only in a certificate signs by it (`:114-132`). The
command: `-f KEY-cert.pub` in `crates/podssh-cli/src/keygen_sign.rs:197-265`, the lines of `verify`
and `check-novalidate` (`:258-316`) and `find-principals` (`:333-373`). The manual's note
(`crates/podssh-cli/src/man/notes_keygen.rs:31-36`), the help of `-f`
(`crates/podssh-cli/src/flags/keygen.rs:17-18`), `docs/cli.md` (section of `keygen`) and
`docs/STATUS.md` say it.

- `cargo test -p podssh-ssh --lib -- sshsig`: 11 passed on Windows 11 and in the build image. The new tests, in
  `crates/podssh-ssh/src/sshsig_cert_tests.rs` with certificates of ssh-key's builder (through
  `cert::certify`): `a_signature_made_with_a_certificate_is_written_and_read` (an Ed25519, an ECDSA
  and an RSA key: the armour, the certificate read back, the check, changed data refused),
  `a_certificate_that_its_ca_did_not_sign_is_refused`,
  `a_cert_authority_line_names_the_certificate_ca_alone`,
  `a_certificate_refuses_with_openssh_words` and `find_principals_filters_those_of_the_certificate`.
  The tests of T-020 in `sshsig_tests.rs` take the `Signed`.
- `cargo test -p podssh-cli --test keygen_sign`: 8 passed on Windows 11 and in the build image. The new tests, with keys and
  certificates of `podssh keygen` and `podssh keygen -s`:
  `a_certificate_signs_and_its_cert_authority_line_allows_it` (OpenSSH's lines of `verify`,
  `check-novalidate`, `find-principals` and `-O print-pubkey`, and another principal refused),
  `a_certificate_of_another_ca_or_a_plain_line_allows_nothing` (the test of the CA),
  `a_key_beside_its_certificate_signs_without_it` and
  `certificate_signatures_refused_in_openssh_words` (expired, not yet valid, a host certificate, no
  principal, no private key, another private key).
- `cargo test -p podssh-cli --test agent_cli -- cert`: 2 passed (the whole binary 6 in the build image). The new test
  `keygen_signs_with_a_certificate_of_the_agents_key`: `-Y sign -U -f KEY-cert.pub` signs with the
  key of `podssh agent`, and `check-novalidate` names an `ED25519-CERT` key. The branch of an agent
  that holds the key only in a certificate has no test: `podssh agent` holds no certificate, and
  OpenSSH's `ssh-add` adds the plain key with its certificate.
- The whole of `--test keygen_sign` and `--test agent_cli`, the tests of the manual
  (`cargo test -p podssh-cli --lib -- man`, 42 passed), clippy 1.99 in the build image, rustfmt
  and `cargo todo check`: clean. `python scripts/check-repo.py`: ok.
- The Prove's plant, a certificate of another CA accepted (`names_key` with no comparison of the
  CA: `Some(_) => signer.cert_authority`):
  `a_cert_authority_line_names_the_certificate_ca_alone` and
  `a_certificate_of_another_ca_or_a_plain_line_allows_nothing` failed; restored, they passed; the
  second fails because the
  line of the other CA then says `certificate not authorized` on stderr, where nothing is due.
- `scripts/interop-keygen.sh` has eight new checks, `keygen.sigcert.*` (the floor of keygen is 87):
  a key certified with OpenSSH's `ssh-keygen -s` signs with `-f KEY-cert.pub` in each tool, each
  verifies the other's signature by a `cert-authority` line, both print the same lines for
  `find-principals` and `check-novalidate`, both refuse another principal, a line of another CA and
  a plain line of the key, and `-f KEY` beside the certificate signs plain in each. In the build
  image (the steps `lint` and `release`, green; interop 517 passed, 0 failed), against OpenSSH
  10.3p1's `ssh-keygen`: the 8 passed, `keygen` 87 of 87. So OpenSSH refuses a signature of a
  certificate by a plain line of its key, and filters the certificate's principals by the line,
  as the Decision read from memory of its source.

# T-357: `doctor` names `pipe` alone as a listener, and its module says that it alone calls `bind()`

**Source:** GitHub #69 (Nemo-010, 2026-10-31), its asks 1 and 3 as its amendment restates them;
its ask 2, a listen after the bind, is T-358.
**Category:** defect
**Milestone:** backlog
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podssh doctor` binds a TCP socket and a Unix socket, closes each, and reports each answer as
`ok`. Where the host refuses the bind, the line says that only `pipe` would listen; five more
features listen: `-L` and `-D`, on a port or a path, the control socket of `-M`, `podssh agent`
and `podssh session`. Where the host allows the bind, the line does not say that a bind is not a
listener, so it reads as a listener that works. The module says that its probes are the only
place where podssh calls `bind()`, and the help of `pipe` says that it joins two streams with no
listener. A user who asks doctor whether `-L` can work on this host is told the wrong thing, or
nothing.

## Premise

- Read: `bind_inet` makes a TCP socket, binds 127.0.0.1 port 0, reads its name and closes it,
  with no `listen()` (`crates/podssh-cli/src/doctor/unix.rs` lines 137-161 at `48a8744`); each answer is `ok`, and
  `crates/podssh-cli/src/doctor/unix.rs` line 164 at `48a8744` says "only podssh pipe tcp-listen: would listen".
  The Unix probe ends each answer the same way:
  `crates/podssh-cli/src/doctor/unix.rs` line 186 at `48a8744` says "podssh listens only for podssh pipe unix-listen:".
  The lines are `bind AF_INET` and `bind AF_UNIX` (`crates/podssh-cli/src/doctor/host.rs` lines 20-21 at `48a8744`),
  and the module's head says of its probes that podssh needs none of them:
  `crates/podssh-cli/src/doctor/unix.rs` line 4 at `48a8744` says "needs none of these".
- Read: `crates/podssh-cli/src/doctor/mod.rs` line 15 at `48a8744` says "The bind probes here are the only place
  podssh calls". The listener scan of `scripts/check-repo.py` allows a `bind(` in 17 files
  (`scripts/check-repo.py:170-191`), and these listen, each when the user asks: `pipe`'s
  `tcp-listen:` and `unix-listen:` (`crates/podssh-cli/src/pipe/listen.rs:149-163`, `:190-214`),
  the control socket of `-M` (`:216-224`), `-L` and `-D` on a port or a path
  (`crates/podssh-cli/src/ssh/local_bind.rs:90-100`, `:130-147`), `podssh agent`
  (`crates/podssh-cli/src/agent/serve.rs:45-48`) and `podssh session`
  (`crates/podssh-cli/src/session/daemon.rs:175`); on Windows, `bind` and `listen` together
  (`crates/podssh-cli/src/pipe/listen_win.rs:147`).
- Read: a refused listener exits 77 in `pipe`, `podssh agent` and `podssh session`
  (`crates/podssh-cli/src/pipe/listen.rs:68-75`), and 255 in `-L` and `-D`, with the system's
  words and "this host refuses the listener" (`crates/podssh-cli/src/ssh/local_bind.rs:101-108`).
  The issue's amendment says that `-L` exits 77: it exits 255, as OpenSSH's ssh does for a
  failure of its own (`crates/podssh-ssh/src/run.rs:28`).
- Read: `crates/podssh-cli/src/flags.rs` line 364 at `48a8744` says "join two byte streams, as socat does, with no
  listener", though `pipe` listens for `tcp-listen:` and `unix-listen:` since T-177; the note of
  the manual says it right, "with no listener unless one side asks for one"
  (`crates/podssh-cli/src/man/notes_pipe.rs:6`, where `pipe`'s notes moved from `notes.rs`).
- Read: doctor's rule: a condition that podssh is built for, no listener among them, is a fact,
  reported `ok`, and `FAIL` is kept for what stops podssh or one of its fallbacks
  (`crates/podssh-cli/src/doctor/mod.rs:6-9`); `docs/cli.md:3198-3236` says the same.

## Approach

1. The module's comment (`crates/podssh-cli/src/doctor/mod.rs` lines 15-16 at `48a8744`) says what is true: the
   probes of doctor bind and close; each other bind is a listener that the user asks for, or the
   UDP socket of a road, and the listener scan of `scripts/check-repo.py` holds their files. The
   head of `crates/podssh-cli/src/doctor/unix.rs` names what needs each probe's capability.
2. The detail of a refused bind names each feature that cannot listen here, by family: for
   AF_INET, `-L` and `-D` on a port and `pipe tcp-listen:`; for AF_UNIX, `-L` and `-D` on a path,
   the control socket of `-M`, `podssh agent`, `podssh session` and `pipe unix-listen:`; and it
   says that the roads need no listener. The detail of a bind that worked says that `listen()` was
   not tried, so the same features may still be refused (until T-358).
3. One table in doctor of the features that listen, each with its family, and a test that each
   verb and flag of the table is in the flag tables (`crates/podssh-cli/src/flags.rs`), so that a
   later change that renames one meets the test.
4. The about of `pipe` (`crates/podssh-cli/src/flags.rs` lines 363-364 at `48a8744`) names its listeners, as the
   manual's note does. `docs/cli.md` ("`podssh doctor`") gives the words of the new lines.

## Decision

A refused bind stays `ok`, with the features named. `FAIL` lost: the hosts that podssh is built
for refuse the bind (sandbox A for AF_INET, `docs/STATUS.md:548`; the measured cage by the
operator's report, `docs/target-environment.md:25`), and doctor exits 1 on a `FAIL`, so each run
there would fail where each road works (`crates/podssh-cli/src/doctor/mod.rs:6-9`). A fourth
status lost: the report and its JSON have three (`docs/cli.md:3410-3413`). The issue's grade by a
run for a listener feature lost: doctor is given no feature to check, and each feature refuses on
its own, with the system's words.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib doctor
cargo test -p podssh-cli --test flag_table
python scripts/check-repo.py
```

The details of a refused and of an allowed bind, from the function that writes them, given a
planted error: each names the features of its family, and the allowed one says that no
`listen()` was tried. Planted: a verb of the table renamed; the test against the flag tables
fails.

## Done

2026-10-31, in one change with T-358, whose listen replaces the words of item 2 for a bind that
worked ("listen() was not tried"): the line now says what the listen did.

- `crates/podssh-cli/src/doctor/listeners.rs`: the table `LISTENERS` of the features that listen,
  each with its family (AF_INET: `-L` and `-D` on a port, `pipe tcp-listen:`; AF_UNIX: `-L` and
  `-D` on a path, the control socket of `-M`, `podssh agent`, `podssh session`, `pipe
  unix-listen:`), and the words of the lines: a refused bind or listen ends "so ... cannot listen
  here; no road needs a listener", each feature of its family named, and stays `ok` (the
  Decision).
- The module's comment says what is true (`crates/podssh-cli/src/doctor/mod.rs:18-21`), the head
  of `crates/podssh-cli/src/doctor/unix.rs` names what needs each probe, and the about of `pipe`
  names its listeners.
- Tests: `doctor::listeners::tests`, three: a refused bind names each listener of its family and
  no other, a bind that worked says what its listen did, the list in words; `cargo test -p
  podssh-cli --lib doctor`, 33 passed. `flag_table`'s
  `each_listener_that_doctor_names_is_a_verb_and_a_form_of_the_tables`, 9 passed; planted, the
  verb `session` written `sessions`, it failed ("sessions: no such verb"). `python3
  scripts/check-repo.py`, exit 0. `docs/cli.md` gives the lines.

# T-358: `doctor` measures a bind and never a listen, so a host that refuses `listen()` reads as one that listens

**Source:** GitHub #69 (Nemo-010, 2026-10-31), its ask 2: `listen()` after `bind()` on the same
socket, then close.
**Category:** defect
**Milestone:** backlog
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A host can allow `bind()` and refuse `listen()`: a seccomp filter takes each call apart, and the
policy of an LSM can refuse listening for one family. On such a host doctor says that the bind
works, and `-L`, `-D`, `-M`, `podssh agent`, `podssh session` and the `-listen:` addresses of
`pipe` each fail at `listen()`. Each of them takes the bind and the listen as its probe; doctor
alone measures less than they use, so it cannot answer what a user asks it.

## Premise

- Read: doctor's probes bind and close with no `listen()`
  (`crates/podssh-cli/src/doctor/unix.rs` lines 137-166 and 200-231 at `48a8744`). The listeners make the socket,
  bind and listen in one attempt, which is their probe
  (`crates/podssh-cli/src/pipe/listen.rs:1-6`, `crates/podssh-cli/src/ssh/local_bind.rs:1-6`).
- Read: T-038 and T-177 knew it. `TODO/forwarding.md:501-504` says "A seccomp filter can allow",
  and `TODO/pipe.md:420-422` says "A bind that works does not prove"; T-177 kept doctor as it
  was, and `TODO/pipe.md:448-449` says "doctor stays bind-and-close".
- Read: `AGENTS.md` lines 248-250 at `48a8744` says "closes it without listening" of doctor's bind in rule 2;
  `SECURITY.md` lines 112-113 at `48a8744`, `docs/architecture.md` lines 133-134 at `48a8744` and `docs/cli.md` lines 1346-1347 at `48a8744` say the same.
  The ruling of 2026-10-08 lets a listener open when the user asks for it and a probe at run time
  allows the bind (`docs/decisions.md:100`). A listen of doctor's is no listener that the user asks
  for, so it waits for a ruling: Q53.
- Read: the measured cage's listening was not measured, and stands on the operator's report
  (`docs/target-environment.md:25`); sandbox A's AF_UNIX bind was doctor's bind
  (`docs/STATUS.md:548`), so whether it listens is not known. The box refuses each bind
  (`scripts/box/seccomp.json:11-18`): it has no case of a bind allowed and a listen refused.
- Read, in the issue (measured by its reporter on a development host, not with podssh): a bind
  of an AF_INET stream socket refused, where an AF_INET datagram socket and an AF_UNIX socket
  bound. Inferred: each call and each family is a gate of its own, so one line cannot stand for
  another.

## Approach

1. After the bind, `listen(fd, 1)` on the same socket, then close: nothing is accepted, and
   nothing is left. For AF_INET on 127.0.0.1 port 0; for AF_UNIX on the file in the temporary
   directory, made mode 0600 as `pipe` makes its socket
   (`crates/podssh-cli/src/pipe/listen.rs:226-243`), and on Linux on an abstract name. With
   `PODSSH_LISTEN=no` (`crates/podssh-cli/src/pipe/listen.rs:22-48`) no listen is made, and the
   line says so.
2. The lines `listen AF_INET` and `listen AF_UNIX`, each with what happened: bound and listened;
   bound, and `listen()` refused with its error; or the bind refused. A refusal names the features
   that cannot listen here (T-357's table), and stays `ok` by T-357's Decision.
3. `AGENTS.md` (rule 2), `SECURITY.md`, `docs/architecture.md` (rule 3) and `docs/cli.md` say what
   doctor does; the listener scan allows `listen(` in `crates/podssh-cli/src/doctor/unix.rs`
   (`scripts/check-repo.py` line 152 at `48a8744`).
4. The box: a second seccomp profile beside `scripts/box/seccomp.json`, which allows `bind` and
   refuses `listen` with EPERM, for doctor's line and for the refusals of `pipe`, `-L` and
   `podssh agent`.

## Decision

The operator's ruling of 2026-10-31 on Q53 (`docs/decisions.md`): `doctor` may call `listen()` once
on each socket that it binds, with a backlog of 1, on 127.0.0.1 port 0 and on a Unix socket of mode
0600 in the temporary directory, accept nothing, and close each at once; never with
`PODSSH_LISTEN=no`. Rule 2 of `AGENTS.md`, `SECURITY.md` and `docs/architecture.md` say so in the
same change.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib doctor
sh scripts/test_in_box.sh   # with the second profile, which refuses listen
```

Natively: the lines from the function that writes them, given each answer of the bind and of the
listen. In the box with the second profile: `listen AF_INET` says that the bind worked and
`listen()` was refused, and `podssh pipe tcp-listen:0 -` exits 77 with the same error. Planted:
the listen left out; the line says that the bind worked, and the check of the box fails. The run
in the box waits for T-251.

## Done

2026-10-31, under the operator's ruling on Q53: doctor's lines are `listen AF_INET` and `listen
AF_UNIX`. After the bind, one `listen()` with a backlog of 1, nothing accepted, the socket closed
at once; the socket file is made mode 0600 before it listens; on Linux the abstract name too; with
`PODSSH_LISTEN=no` no listen is tried, and the line says that the variable turns the listeners
off. Here: "127.0.0.1:41303: bound, listened and closed with no connection taken; so -L on a
port, -D on a port and podssh pipe tcp-listen: can listen here".

- Tests: `doctor::unix::tests::listen_once_makes_the_socket_listen` reads `SO_ACCEPTCONN` after
  the probe; planted, an answer of `Listened` with no listen made, it failed ("the socket does not
  listen"), where the words alone passed. `a_probe_listens_once_and_says_so`, and the three of
  `doctor::listeners`; `cargo test -p podssh-cli --lib doctor`, 33 passed; clippy `-D warnings`
  and rustfmt clean.
- Rule 2 of `AGENTS.md`, `SECURITY.md`, `docs/architecture.md` (rule 3) and `docs/cli.md` say
  what doctor does; the listener scan allows `listen(` in `crates/podssh-cli/src/doctor/unix.rs`.
- The box: `scripts/box/seccomp-nolisten.json` allows the bind and refuses `listen` with EPERM,
  selected by `BOX_SECCOMP=nolisten sh scripts/test_in_box.sh`. Its run, and the plant of the
  listen left out there, wait for T-251.
- 2026-10-31, after the close: CI's job macos failed this test at b9e007c (build run
  41181675084), as macOS refuses to read `SO_ACCEPTCONN` (`getsockopt` gave -1 on macos-15).
  The test now also connects to the socket with a bound of 10 s, which completes into the
  backlog of a socket that listens and is refused by one that does not, on each Unix;
  `SO_ACCEPTCONN` stays a second witness on Linux. Planted again, `Listened` with no listen
  made: refused, "the socket does not listen: ... Connection refused", at the connect's check.

# T-380: `--detach`: a run of podssh sent into the background by podssh itself

**Source:** the operator, 2026-11-01: "a native/built in `--detach/--daemonize` or similar,
currently we use `&` or `nohup`, but this is fragile in the environments where podssh is supposed
to work", after a study (`docs/detach.md`).
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

A tunnel that must outlive its call (`podssh ssh -N -L ...`, a `podssh pipe` that listens, a
`podssh node`) goes to the background by `&` or `nohup`. Each fails somewhere podssh runs: a
closed pty's SIGHUP ends `&`; a background job that reads the terminal stops (SIGTTIN); a caller
that reads to the end of its pipes waits for the job that holds them, or kills its group; `nohup`
needs a writable directory and a program that busybox may lack. A login that fails shows only
later, in a file, and `ssh -f`, OpenSSH's way, is refused.

## Premise

- Read: `-f` is a refused row (`crates/podssh-cli/src/flags.rs:282`), and
  `ForkAfterAuthentication` a refused keyword that says to use `&`
  (`crates/podssh-cli/src/ssh/keywords.rs:140`).
- Read: `podssh session start` (T-186) starts this binary again, its child in a session of its
  own (`setsid` in `pre_exec`), and returns at the child's line of ready
  (`crates/podssh-cli/src/session/start.rs:51-65`); its child cannot prompt, as it left the
  terminal at its start.
- Read: Rust's standard library hands each inherited descriptor without close-on-exec to a
  child, as no `close_range` is in its spawn (`docs/detach.md`, section 1); measured there, a
  caller's extra pipe never saw its end. `start.rs:155-156` says the opposite of Unix.
- Read: a run of `podssh ssh` reaches `Phase::Requested` after its login, with `-L` and `-D`
  bound before anything connects (`crates/podssh-ssh/src/retry.rs:16-26`,
  `crates/podssh-ssh/src/run.rs:233-240`); `podssh pipe` binds its listener in one place
  (`crates/podssh-cli/src/pipe/serve.rs:93`).
- Measured in the study: the Claude Code Bash tool's TaskStop kills each descendant of a living
  parent, a new session's included, and spares one that PID 1 adopted; Codex CLI kills a group
  whose pipes stay open; GitHub Actions kills, at a job's end, each process with its
  `RUNNER_TRACKING_ID`.

## Approach

As `docs/detach.md`, section 4:

1. `--detach` on `ssh`, `pipe` and `node`; `-f` and `ForkAfterAuthentication yes` on `ssh`, with
   a command or `-N`, as OpenSSH's.
2. The parent: the refusals that need no network, PID 1 refused (69), the hazards said; then this
   binary again (`/proc/self/exe`, else `current_exe()`, else `argv[0]`) with `--detach-child`,
   its stdout a pipe to the parent, its stdin and stderr the caller's; then the child's line of
   ready, or its code.
3. The child: each descriptor from 3 up closed and its signals reset at its start; the command
   as in the foreground, prompts included; at ready, stdin to the null device, stderr to its log,
   `setsid()` and SIGHUP ignored (Unix) or `FreeConsole()` (Windows), the line of ready, and
   stdout to the null device.
4. Windows: a group of its own, out of the caller's job where the job allows it, else in it with
   a line.
5. The manual, `docs/cli.md`, `SECURITY.md` (no CI's tracking variable is touched).

## Decision

- Started again, not forked: a fork once tokio runs is unsafe, and Windows has none. The rule
  against helper processes is about podssh's own shims (Q22, `docs/decisions.md`), and T-186
  starts this binary again for `session start`; T-039's reading of rule 3 (no podssh started
  again as a helper) came before T-186 and lost to it. Q61 asks the operator to confirm. Lost: a
  fork before the runtime, which no prompt could precede.
- The child keeps the caller's terminal until ready, so that a password, a passphrase and a host
  key are asked as in the foreground, and Ctrl-C before ready reaches both; it leaves at ready.
  Lost: T-186's leave at the start, which no prompt can follow.
- The channel of ready is the child's stdout, a pipe to the parent, as T-186's: no descriptor's
  number crosses the command line, and Windows needs no handle list for it. Lost: a pipe of its
  own named by a flag.
- No deadline of the parent's own: each wait of the child has its own (the connection's, the
  login's), and a prompt waits for its user as in the foreground. Lost: a deadline (75), which
  would end a prompt that the user is still answering.
- `ssh -f HOST CMD`: the command's output goes to the log, not the caller's stdout, which the
  parent releases. Lost: OpenSSH's, which keeps the caller's stdout and so its pipe.
- A CI's tracking variable is never removed: the user asked to outlive the caller, not the job.
- The move out of a session's scope of systemd (logind's `KillUserProcesses`) is T-381, as it
  needs a ruling (Q61) on a connection to the user's systemd.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib detach
cargo test -p podssh-cli --test detach
```

The caller's pipes end at once, an extra descriptor included; the child outlives a kill of the
parent's group and a closed pty, in a session of its own; a failure before ready is the parent's
code; PID 1 refuses. Planted: no close of the descriptors, no `setsid`, the parent exiting 0 at
the start; each fails its test.

## Done

2026-11-01: built and tested here, after the study of `docs/detach.md` (the operator's request).

- `crates/podssh-cli/src/detach/` (`mod.rs`, `child.rs`, `hazards.rs`): the parent starts this
  binary again (`/proc/self/exe`, else `current_exe()`, else `argv[0]`) with `--detach-child`
  first, its stdout a pipe back, and waits for the child's line of ready or its end; the child
  closes each descriptor from 3 up (`close_range`, else `/proc/self/fd` or `/dev/fd`, else up to
  `RLIMIT_NOFILE`), resets its signal mask and the actions of INT, TERM and QUIT, and is named
  `podssh` again on Linux, before any thread (`main.rs`); at ready it sends stdin to the null
  device and stdout and stderr to its log (`detached/VERB-PID.log` in the cache, mode 0600, cut
  back past 1 MiB), calls `setsid()` and ignores SIGHUP (Windows: frees its console), then says
  so. Windows: a group of its own and `CREATE_BREAKAWAY_FROM_JOB`, retried without it on
  `ERROR_ACCESS_DENIED` with a line. PID 1 refuses (69); a unit of systemd, WSL, Termux and a
  `bwrap` namespace are named first.
- `podssh ssh -f` (`--detach`, the long form of `-f`; `ForkAfterAuthentication yes`, of `-o` and
  of `ssh_config`): with a command or `-N`, ready at `Phase::Requested`; a shell or `-W` refused
  (64); a command reads no stdin. `podssh pipe --detach`: a listening side whose other side is not
  stdio, ready once bound. `podssh node --detach`: ready at `online` (the pair's road, DERP), at
  the quick tunnel's registration, after the iroh road's ticket; refused with `--install`,
  `--uninstall` or `--temporary`.
- Repaired in `podssh session start` (T-186), as the study found: its child now starts with
  `--detach-child` too, so it releases each inherited descriptor (its comment said the opposite),
  and is started by each of the ways above, not by `current_exe()` alone. Its prompts and its
  Windows job are T-382; `--detach` measured on Windows and macOS is T-383.
- The manual (the notes of `ssh`, `pipe` and `node`, the keyword, the flags, the variables that
  the hazards read, `detached/` in FILES; its checker takes `podssh --detach-child` as the
  child's word), `docs/cli.md` (a section; `ControlPersist`'s note now says `-f`),
  `SECURITY.md`, `docs/detach.md`.
- `cargo test -p podssh-cli --test detach` (Linux, 2026-11-01): 4 passed: `-f -N -L` returns 0
  with the child's pid and log and the forward works from the child; the child leads a session of
  its own and outlives a SIGKILL of the parent's process group; the caller's extra descriptor 5
  ends within 2 s of the parent's exit; a refused connection is the parent's 255, and `-f` with
  no command 64. `--test node_detach`: a node through the stand-in relay returns once it said
  `online`, and `node://` then logs in through it. `--lib`: 496 passed (`detach::` 4,
  `hazards` 2, the notes' checker's controls). podssh-cli's whole suite: 1160 passed, 0 failed,
  49 ignored. clippy `-D warnings` on podssh-cli and with `iroh-test`: clean; rustfmt clean;
  `cargo +1.89 check --locked --all-targets -p podssh-cli`: exit 0.
- Planted (2026-11-01): no close of the descriptors: the pipes' test failed, and only it; no
  `setsid`: the session's test failed, and only it; the parent exiting 0 at the start: three
  tests failed; `online` never read as ready: the node's test failed at its limit of 60 s.
  Each restored by `cp`, then 4 and 2 passed.

# T-381: `--detach` on Linux leaves the session's scope of systemd, as tmux does

**Source:** the study of T-380 (`docs/detach.md`, section 2, item 7).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Where logind kills a session's processes at logout (`KillUserProcesses=yes`, the default upstream,
`logind.conf(5)`), a detached podssh in the session's scope ends with the logout, as tmux and
screen did until they moved themselves into a scope of the user's systemd.

## Premise

- Read in the study: tmux asks the user's systemd for a transient scope that holds its own pid
  (`tmux/tmux:compat/systemd.c`), over D-Bus; systemd's own clients reach the user's manager at
  `$XDG_RUNTIME_DIR/systemd/private`.
- Read: rule 2 of `AGENTS.md` allows one outbound connection, and no helper on the loopback; a
  connection to the user's systemd over a socket of this host is neither, and no ruling names it.

## Approach

After Q61: at ready, when `/proc/self/cgroup` names a `session-N.scope`, a native D-Bus call
`StartTransientUnit` with the child's pid, then `/proc/self/cgroup` read again as its proof; a
failure is a line, never the run's end.

## Decision

2026-11-01: the operator ruled Q61 as recommended (`docs/decisions.md`), and the entry was open
again. The calls made in the work:

- **A client of D-Bus of podssh's own**, the login EXTERNAL, `Hello` and one call, about 270
  lines with its tests (`crates/podssh-cli/src/detach/dbus.rs`), in place of a crate: zbus would
  bring an async runtime of its own and some 40 crates for one call.
- **Where it asks:** the user's bus of `DBUS_SESSION_BUS_ADDRESS` (`unix:path=`), else
  `XDG_RUNTIME_DIR/bus` (or `/run/user/UID/bus`), else systemd's own socket there
  (`systemd/private`, a peer with no `Hello`). Each try a line's worth of reason when it fails.
- **When:** at ready, on a thread of its own so that no client waits, and only from a login
  session's scope (`session-N.scope` in `/proc/self/cgroup`), the case that a logout ends;
  `PODSSH_SYSTEMD=yes` asks anywhere (the live check of the runner, whose processes are in no
  session), `no` never. With `--restart` the supervisor's pid goes into the scope too, so that
  each run it starts again is there.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib detach::scope
```

In a session of systemd with lingering off: the detached child's cgroup is its own scope after
ready, and it outlives a `loginctl terminate-session`.

## Correction

2026-11-01: "with lingering off" cannot hold for the user's last session: logind stops the user's
systemd when the last session of a user with lingering off ends, and each of its scopes with it,
tmux's as well (`logind.conf(5)`, `UserStopDelaySec`). The scope keeps the run past a logout while
the user's systemd stays: lingering on, or another session. The run's line says so where lingering
is off (`/var/lib/systemd/linger/NAME`), with `loginctl enable-linger`; GitHub's runner, where the
live check runs, has lingering on. And `loginctl terminate-session` ends the processes of a
session that is still open: once its login ended, logind already stops it and leaves what remains
alone, so the live check keeps the login open until it ends the session.

## Done

2026-11-01:

- `crates/podssh-cli/src/detach/dbus.rs`: a client of D-Bus of podssh's own (the EXTERNAL login,
  `Hello`, one call and its reply); `detach/scope.rs`: `StartTransientUnit` of
  `podssh-detached-PID.scope` with the run's pid (and its supervisor's), on the user's bus, else
  `XDG_RUNTIME_DIR/bus`, else `systemd/private`; then `/proc/self/cgroup` read again as the proof,
  and the line of the run's log; `PODSSH_SYSTEMD` (`no`, `yes`, unset: only from a session's scope).
  The manual (`notes_ssh.rs`, `facts.rs`) and `docs/cli.md` say so (`afbd10d`, and here the words
  of lingering).
- `cargo test -p podssh-cli --lib detach::scope`: the body of the call equals the bytes that
  systemd 255's `busctl` sent for it (captured with `dbus-monitor --pcap`); planted, a struct at 4
  and not at 8: it failed. `the_line_says_what_lingering_off_leaves`. `--test detach_scope`: 2
  passed against a dbus-daemon of the test, which took the login, `Hello` and the call, and answered
  that no systemd serves the name, which the run's log says, the run serving on. `--lib`: 537 passed;
  clippy and rustfmt clean.
- `service-live.yml` on GitHub's runner (systemd, lingering on): at `afbd10d` (run 41332043808), the
  run in a scope of its own with `PODSSH_SYSTEMD=yes`; at `314668a` (run 41336623492), an SSH login
  whose PAM made `session-3.scope`: the run moved to `podssh-detached-7210.scope` and lived 15 s
  after `loginctl terminate-session 3`; with `PODSSH_SYSTEMD=no`, the planted case, the run stayed in
  `session-4.scope` and ended with it.


# T-382: `podssh session start` asks no prompt, and on Windows stays in the caller's job

**Source:** the study of T-380 (`docs/detach.md`, section 1, the column of T-186).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podssh session start` (T-186) leaves the caller's terminal at its child's start, so a password,
a passphrase or a host key that the login needs cannot be asked: a session whose login prompts
fails where `podssh ssh` would ask. On Windows its child stays in the caller's job, so it ends
with a Windows OpenSSH session, whose job kills its processes on close but allows breakaway; and,
started with `DETACHED_PROCESS`, each console program that it starts later opens a window.

## Premise

- Read: the child is made with `setsid` in `pre_exec` on Unix, and with `DETACHED_PROCESS |
  CREATE_NEW_PROCESS_GROUP` on Windows (`crates/podssh-cli/src/session/start.rs:134-151`).
- Read in the study: Win32-OpenSSH puts each session in a job with `KILL_ON_JOB_CLOSE` and
  `BREAKAWAY_OK` (`PowerShell/openssh-portable:contrib/win32/win32compat/w32-doexec.c`), and
  Microsoft's documents say that a process of `DETACHED_PROCESS` gives each console program that
  it starts a new console.
- Repaired with T-380: its child now releases each descriptor that it inherited, and is started
  by each way that T-380 finds (`/proc/self/exe` first), not by `current_exe()` alone.

## Approach

1. The session's child as T-380's: the caller's terminal until its line of ready, then `setsid`
   or `FreeConsole`; its prompts then work as in the foreground.
2. On Windows: `CREATE_BREAKAWAY_FROM_JOB`, retried without it on `ERROR_ACCESS_DENIED` with a
   line; `CREATE_NO_WINDOW` in place of `DETACHED_PROCESS` once it has freed its console.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test session
```

A login that asks a password through `SSH_ASKPASS` with `SSH_ASKPASS_REQUIRE=prefer`, and one
through the terminal of a pty harness, start a session; on Windows in GitHub Actions, the child
outlives a job that kills on close and allows breakaway. Planted: the child's `setsid` at its
start again; the prompt's test fails.

## Done

2026-11-01: the Unix part built and tested here; the Windows part (breakaway from the caller's
job, `CREATE_NO_WINDOW`) goes with T-383, which measures Windows in GitHub Actions.

- `crates/podssh-cli/src/session/start.rs`: the child is no longer made with `setsid` at its
  start; it keeps `start`'s terminal and session until its line of ready, and `leave()` then
  calls `setsid()` and ignores SIGHUP after stdout and stderr went to the null device. Its prompts
  are `podssh ssh`'s, on the controlling terminal (`crates/podssh-ssh/src/terminal/ctty.rs`).
  With T-380, the child releases each inherited descriptor and is started by T-380's ways.
- The test server's `pass-pty-...` user asks a password and gives a pty
  (`crates/podssh-cli/tests/ssh_harness/mod.rs`).
- The manual's note of `session start` and `docs/cli.md` say it.
- `cargo test -p podssh-cli --test session` (Linux, 2026-11-01): 5 passed; the new
  `start_asks_a_password_on_the_terminal_then_leaves_it` runs `session start` on a pty that is
  its controlling terminal, answers `password:` there, sees `start` exit 0 and `list` name the
  session, and the daemon leading a session of its own. And `--test detach`: 5 passed, with
  `f_asks_a_password_on_the_terminal_before_it_detaches` (`ssh -f -N -L` asks on the terminal,
  then detaches, and the forward works).
- Planted (2026-11-01): the child's `setsid` at its start again: no prompt came, the test failed
  at its limit; no `setsid` in `leave()`: "the daemon leads no session of its own"; T-380's child
  leaving its session at its start: the prompt test of `-f` failed. Each restored by `cp`.

# T-383: `--detach` on Windows and macOS, measured in GitHub Actions

**Source:** T-380's Done: its tests run on Unix hosts that this session has; Windows' jobs and
consoles, and macOS, are measured on GitHub's runners (`docs/detach.md`, section 5).
**Category:** measurement
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

T-380's child leaves a Windows job where the job allows it, retries without it where it does
not, and frees its console at ready; none of that ran on Windows yet. On macOS, `tests/detach.rs`
runs in the gate's job, but no run of it there is recorded.

## Premise

- Read: `crates/podssh-cli/tests/detach.rs` is for Unix (`#![cfg(unix)]`), and reads a session
  with `getsid`, which macOS has.
- Read in the study: a job with `KILL_ON_JOB_CLOSE` and `BREAKAWAY_OK` is Win32-OpenSSH's for each
  session; one without `BREAKAWAY_OK` refuses a breakaway with `ERROR_ACCESS_DENIED`.

## Approach

A test for Windows, run in the gate's Windows job: `podssh pipe --detach tcp-listen:...` started
in a job of the test's with `KILL_ON_JOB_CLOSE` and `BREAKAWAY_OK`, the job closed after ready,
and the listener still answers; the same in a job without `BREAKAWAY_OK`: the line of the retry,
and the listener ends with the job. A ConPTY closed after ready (`scripts/interop-conpty.py`)
leaves the child. From T-382: `podssh session start`'s child on Windows the same way, with
`CREATE_BREAKAWAY_FROM_JOB` retried without it, and `CREATE_NO_WINDOW` in place of
`DETACHED_PROCESS` once it freed its console, as each console program that a process of
`DETACHED_PROCESS` starts opens a window.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test detach
cargo test -p podssh-cli --test detach_windows
cargo test -p podssh-cli --test session
```

On `windows-latest`: the child outlives a closed job that allows breakaway; in one that does
not, the retry's line, and the end with the job. On `macos-latest`: the four tests of Unix pass.
Planted: no `CREATE_BREAKAWAY_FROM_JOB`; the first fails.

## Correction

2026-11-01: the check of a console closed after ready runs in a pseudo console of the test's own
(`crates/podssh-cli/tests/conpty_harness/mod.rs`), not in `scripts/interop-conpty.py`, which
needs a server with a shell. `session start`'s child on Windows keeps the caller's console until
it is ready, as T-382's keeps the terminal on Unix: no `DETACHED_PROCESS` and no group of its own,
so that a prompt before ready is asked in the console and Ctrl-C there reaches it; it frees the
console just before its line of ready. `CREATE_NO_WINDOW` goes only where this process has no
console window: to the child, and to each console program that a run in the background starts
later (`SSH_ASKPASS`). T-380's child drops its group of its own for the same reason: with the
group, Ctrl-C before ready ended the parent and left the child reading the console's input. A
line of ready that `start` can no longer read ends the session (75), as nobody would know of it.

## Done

2026-11-01, done; the planted runs on Windows wait for T-251 (no Windows host here):

- Windows (CI's job `windows`, `windows-2025`, run 41272359849 at `ec2252b`): `--test
  detach_windows` 3 passed (`the_child_leaves_a_job_that_allows_it_and_outlives_its_close`,
  `a_job_that_allows_no_breakaway_is_said_and_ends_the_child`,
  `a_console_closed_after_ready_leaves_the_child`), and `--test session` 6 passed, among them
  `on_windows_the_session_leaves_a_job_that_allows_it` and
  `on_windows_start_asks_a_password_in_the_console_then_frees_it`. The Unix `--test detach` has
  no test there, as it should.

- `podssh session start`'s child on Windows (`crates/podssh-cli/src/session/start.rs`):
  `CREATE_BREAKAWAY_FROM_JOB`, retried in the job on `ERROR_ACCESS_DENIED` with the line "the
  caller's job of Windows allows no process to leave it: the session ends with that job"; no
  `DETACHED_PROCESS` and no group of its own, so it shares the console until ready. Just before its
  line of ready the daemon leaves the terminal (`leave_terminal`: `setsid` and SIGHUP ignored on
  Unix, `FreeConsole` on Windows), then sends stdout and stderr to the null device; a line that
  `start` can no longer read ends it with 75.
- T-380's child (`crates/podssh-cli/src/detach/child.rs`): no group of its own; the line of the
  job said only once the child started in it.
- `podssh_ssh::terminal::child_console_flags()`: `CREATE_NO_WINDOW` where this process has no
  console window, for those two children and for `SSH_ASKPASS` (`crates/podssh-ssh/src/prompt.rs`).
- Tests for Windows: `tests/detach_windows.rs` (3: a job that allows breakaway, one that does not,
  a pseudo console closed after ready), and in `tests/session.rs` 2 (`start` in each kind of job; a
  password asked in a pseudo console, then the console closed). The jobs come from
  `tests/win_job/mod.rs`, whose `cmd /d /s /c` takes the line as it is (`raw_arg`), as `cmd`
  reads no `\"` of the C runtime's quoting.
- Here, for Windows: `cargo clippy --target x86_64-pc-windows-gnu -p podssh-ssh -p podssh-cli
  --all-targets -- -D warnings`, clean, with the release's Zig 0.16.0 as the C compiler of aws-lc
  (`scripts/fetch-zig.sh`, its pinned sum). It found `tests/serve_install.rs`'s `exe()` unused on
  Windows, now of Unix alone.
- macOS (CI's job `macos`, `macos-15`, run 41267591529 at `adb0cfe`): `--test detach` 4 passed,
  `--test node_detach` 2 passed, `--test session` 4 passed.
- A defect of T-380 on Windows: CI's job `windows` at `cd56f64` (run 41270810947, cancelled at
  24 min) passed `a_console_closed_after_ready_leaves_the_child`, and each test of a job ran past
  60 s: each reads the caller's stderr to its end. Read in the code: the child got that stderr
  (`Stdio::inherit`, which Rust duplicates as inheritable), and at ready `SetStdHandle` pointed
  the standard handle at the log but closed none, so the caller's pipe stayed open as long as the
  child lived; a caller that reads it to its end (the test, a CI's step, `$(...)`) waits for the
  child. On Unix `dup2` closes the descriptor it replaces. Repaired: at ready the child closes
  each standard handle that it replaced, and the parent's own standard handles are not
  inheritable before the spawn (`keep_own_handles`, now shared with `session start`). The test
  reads the caller's stderr within 10 s, so a child that keeps it fails instead of holding the
  job.

# T-389: A failed write of a line on stderr aborts podssh: a detached node ends when its log's disk is full

**Source:** the operator, 2026-11-01: a study of Nemo-010/d-mon, a daemonizer ("our daemonizer must
be most redundant as a failed podssh in prod means locked out of a server"); its first finding.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A node, a pipe, a chat or an agent that runs for days says its lines with `eprintln!`, which panics
when the write fails, and the release build aborts on a panic. A detached node writes its stderr to
its log: a disk that fills, an I/O error, or a journal that went away (EPIPE under systemd) ends the
node at its next line, often "online again" after a reconnect. A server then has no tunnel.

## Premise

- Read: `panic = "abort"` in the release profile (`Cargo.toml:200`).
- Read: the node's lines are `eprintln!` (`crates/podssh-cli/src/node.rs:363`,
  `crates/podssh-cli/src/node_derp.rs:376`, `crates/podssh-cli/src/node_iroh.rs:320`), as are 40
  more sites in `crates/podssh-cli/src` and 4 in `crates/podssh-ssh/src` (2026-11-01, a search for
  `eprintln!`, `println!`, `eprint!` and `print!`).
- Read: after ready a detached child's stderr is its log (`crates/podssh-cli/src/detach/child.rs:354`).
- Read in Rust's documentation: `eprintln!` "panics if writing to io::stderr fails"; only EBADF is
  ignored.
- Read: `crates/podssh-ssh/src/log.rs:161` already writes its lines and ignores a failure.

## Approach

One writer of a line that ignores a failure, in `podssh-ssh` (`err_line`, `out_line`, and their
macros), used by each site of the two crates. A check of `scripts/check-repo.py` refuses
`eprintln!`, `println!`, `eprint!`, `print!` and `dbg!` in the sources of each crate outside their
tests, with a plant of its own.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib log::
cargo test -p podssh-cli --test node_detach a_node_whose_stderr_fails_goes_on_serving
python scripts/check-repo.py
```

The node's test runs `podssh node` with stderr on `/dev/full` through the stand-in relay, and a
client logs in through it twice. The planted defect: one `eprintln!` back in the node's lines, and
the node ends with SIGABRT.

## Done

2026-11-01: each line of podssh's sources that a failed write could end is now dropped on failure.

- `crates/podssh-ssh/src/line.rs`: `write_line` writes the line and its end in one write, under
  the stream's lock, and drops a failure; `err_line!` and `out_line!` take `eprintln!`'s and
  `println!`'s arguments. Each of the 45 sites of `crates/podssh-cli/src` and
  `crates/podssh-ssh/src` uses them: the lines of `node`, `pipe`, `chat`, `operator`, `agent`, the
  quick tunnel's URL on stdout, and `-O forward`'s port.
- `scripts/check-repo.py` (its check 9, with `scripts/repo_scans.py`, where the scan of `uses:`
  moved so that each file keeps to 500 lines) refuses `eprintln!`, `println!`, `eprint!`, `print!`
  and `dbg!` in `PodUtils/podssh:crates/*/src` outside tests: 782 files read; planted, an `eprintln!` in a
  source is found and one in a module of tests is not; with `eprintln!` back in the node's lines,
  the check fails and names `crates/podssh-cli/src/node.rs` at its line.
- `tests/node_detach.rs`, `a_node_whose_stderr_fails_goes_on_serving`: a node with stderr on a
  pipe whose reader is closed (EPIPE), then on `/dev/full` (ENOSPC), serves two logins through the
  stand-in relay: passed. Planted, the `eprintln!` back in the node's lines: the node ended before
  the first login (exit 101 in the debug build, whose panic unwinds; the release aborts).
- The gate's rustfmt now formats podssh-tor too (`scripts/gate.sh`, `PKGS`), which it had left out.
- `cargo test -p podssh-ssh`: 308 passed, 0 failed; `cargo test -p podssh-cli`: 1179 passed, 0
  failed, 49 ignored, in 138 binaries; clippy `-D warnings` of both, all targets: clean;
  `python scripts/check-repo.py`, and `--plant-empty`: each of the 9 checks failed on an empty
  tree.

# T-390: `--detach --restart`: a resident supervisor that starts the detached run again when it ends

**Source:** the operator, 2026-11-01: the study of Nemo-010/d-mon (T-389's Source); its second
finding.
**Category:** feature
**Milestone:** none
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

A detached run (`ssh -f -N -R`, `node --detach`, `pipe --detach`) that ends, by a crash, an abort, a
kill of the OOM killer, or a failure that the run took for final, stays ended. A server that only
that tunnel reaches is then locked out until somebody starts it again by hand, and nobody can reach
it to do so. A unit of `--install` restarts it (T-121), but only where the user installed one, and
not a run of `ssh -f`.

## Premise

- Read: T-380's parent returns once the child said ready, and nothing watches the child after that
  (`crates/podssh-cli/src/detach/mod.rs:208`).
- Read: the node retries its relay for ever within its process (`PodUtils/podssh:crates/podssh-relay/src/open.rs:429`,
  its backoff); what ends the process ends the tunnel.
- Read in d-mon's code: a supervisor of one `poll` loop that restarts its program, with a cap that
  counts the program's whole life (its supervisor, of d-mon at d64d6ec, read in the
  study), and `PR_SET_PDEATHSIG`, so that a supervisor that dies takes its program with it.

## Approach

With `--restart` (and `-o Restart=yes`), the detached process becomes a small supervisor at ready:
it holds no runtime and no connection, and starts this binary again with `--detach-child` and the
same arguments. It restarts each end but a usage error (64), a refusal of the relay that a restart
cannot change (77, 78) and its own SIGTERM, which it passes to the child, with `open::backoff`
(1 to 30 s with jitter), reset after 30 s that the child ran. It never gives up. No PDEATHSIG: a
supervisor that dies leaves its child running. Each restart is a line of the log. Unix first;
Windows by the same plan (a job object that the supervisor holds).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test node_detach a_restarted_node_comes_back_after_a_kill
cargo test -p podssh-cli --lib detach::supervise
```

The node's test SIGKILLs the child, and a client logs in again through the new child within 40 s;
SIGTERM to the supervisor ends both. The planted defect: no restart, and the second login fails.

## Done

2026-11-01: `--restart` beside `--detach` (or `-f`) on `ssh`, `pipe` and `node`.

- `crates/podssh-cli/src/detach/supervise.rs`: the parent starts this binary with
  `--detach-supervise` in the child's place; the supervisor starts the child, passes on its prompts,
  lines and ready, then leaves the terminal itself (the same step as the child's, `child::leave`),
  and its ready names its pid, the run's and the log. It holds no runtime and no connection: a loop
  of `try_wait` each 200 ms. After each end but 64, 77 and 78 it starts the run again, the relay's
  backoff between (`open::backoff`), the count reset after a run of 30 s, and never gives up; a
  start that fails is tried again. SIGTERM or SIGINT stops it: SIGTERM to the run, SIGKILL after
  10 s. A run that ends before its first ready ends the supervisor with its code, as without
  `--restart`. Each run writes the supervisor's log (`PODSSH_DETACH_LOG`, in the manual's
  ENVIRONMENT as podssh's own). No PDEATHSIG. `--restart` without `--detach` is 64.
- Tests, `cargo test -p podssh-cli --test node_detach`: 6 passed, three new:
  `a_restarted_node_comes_back_after_a_kill` (SIGKILL of the node; a login through the new one
  within 60 s; the log says "the run ended (signal 9)" and names run 2; SIGTERM to the supervisor
  ends both within 20 s), `a_killed_supervisor_leaves_its_node_serving` (SIGKILL of the
  supervisor; the node serves a login) and `restart_without_detach_is_a_usage_error`. Planted, a
  supervisor that never restarts: the first test failed with no login after 60 s. `--lib
  detach::supervise`, 2 passed; `--lib man::`, 36 passed; clippy `-D warnings` here and for
  `x86_64-pc-windows-gnu` (with Zig as aws-lc's C compiler): clean.
- Windows: `tests/detach_windows.rs` gains `a_restarted_run_comes_back_after_a_kill` (`pipe
  --detach --restart`, the run killed by `taskkill /F`, the port serving again). CI's job `windows`
  at `4cddf05` (run 41291523831) failed it: "the caller's stderr did not end with the parent": the
  supervisor started the run with its own standard handles still inheritable, so the run held a
  copy of the caller's pipe, T-383's defect. Repaired: the supervisor calls `keep_own_handles`
  before each start. The job then failed the test at each push from `f3ceca1` to `0c4bc78` (runs
  41293260843 to 41297715078): `taskkill` found no process of the run's pid. A defect of the
  test: `pipe tcp-listen:` takes one client and ends with it, so the test's first greeting ended
  the run, and the supervisor had started it again, as it should, before the kill. Shown here on
  Linux with the same words: the run ended after one client; with `--keep-listening` it lived on,
  came back after `kill -9` and greeted again. The test now gives `--keep-listening`; the job's run
  after the push is in `docs/STATUS.md`.
- The heartbeat that ends a hung run is T-394; a lock that refuses a second copy, T-392.

# T-392: A lock for each detached run, with its list, its status and its stop

**Source:** the operator, 2026-11-01: the study of Nemo-010/d-mon (T-389's Source); its fourth
finding.
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A detached run tells its pid and its log, and nothing else knows it is running: a second start (a
cron line, a unit, a person) starts a second copy, which the relay refuses for a node of the same
pair (409) and which a `-R` forward meets as a port in use. Nobody can ask whether a run is alive,
or stop it, but by `kill` of a pid that may have been reused.

## Premise

- Read: T-380's files are in `detached/` of the state directory; there is no lock
  (`crates/podssh-cli/src/detach/mod.rs:116`).
- Read: `session start` probes its socket before it binds, and two starts can pass the probe
  (`crates/podssh-cli/src/session/daemon.rs:175`).
- Read in d-mon's code: a `flock` on the pid file, which `status` and `stop` test by taking it
  themselves, never trusting the pid in the file (src/ctl.rs of d-mon, read in the study).

## Approach

With `--detach` and `--name NAME` (the default: the command's words), the run holds
`detached/NAME.lock` (`flock`, or `LockFileEx` on Windows) for its life, beside a record of its pid
and its arguments. A start whose lock is held refuses with 75 and names the running pid.
`podssh detached list`, `status NAME` and `stop NAME` read the lock, not the pid alone; `stop` sends
SIGTERM, then SIGKILL after 10 s. The supervisor of T-390 holds the lock, so its restarts keep it.

## Decision

The draft's calls, 2026-11-01:

1. The name is a flag of its own, `--detach-name NAME` on `ssh`, `pipe` and `node` (letters, digits,
   `_` and `-`, 64 at most: it names files), and with none the verb and the pid of the run's holder
   (`ssh-4242`), which no other held lock has, so that a run with no name is never refused and T-380's
   runs start as before. Lost: `--name` (`node`'s NAME is the pair's label, and `--name` would read
   as it); the command's words as the default, which make a long file name of hosts and paths, and
   would refuse a second run of the same words under another `HTTPS_PROXY` or relay.
2. The holder: the child, or with `--restart` the supervisor, so that its restarts keep the name; and
   each run that a supervisor starts holds `NAME.run.lock`, so that a run whose supervisor was killed
   (T-390 leaves it serving) still holds its name, and a second start refuses while it serves. Lost:
   the supervisor's descriptor of the lock handed down to its run (the child closes each descriptor
   from 3 up at its start, and Windows' locks of a range belong to a process); the supervisor's lock
   alone, which a killed supervisor lets go while its run serves.
3. Where: the child takes its lock in `dispatch::main_with_args`, before its verb parses, so before
   anything connects; the supervisor at its start. The parent takes none: it exits at ready. The
   parent gives the name in `PODSSH_DETACH_NAME` (and removes it, and the supervisor's variables,
   when none was given); a supervisor gives its runs the name and `PODSSH_DETACH_SUPERVISOR`, its pid.
   Lost: the name read from the parsed command line of each verb, in three places, which the
   supervisor, which parses nothing, could not read.
4. A held name ends the start with 75 (a later try can work), before it connects, with the pid
   that runs. Lost: T-393's 0 with no line, which suits cron's second start of a service, not a
   person who must learn that nothing started.
5. `status`, `stop`, `list` and the start's own check try a lock shared, and write nothing; a start
   tries a held lock again for 1 s, as a reader holds it for a moment. The pid comes from the lock's
   file, where T-393's `try_hold` writes it, else from the record (Windows locks a held file against
   reads). Lost: a check by the pid (a pid that lives says nothing of whose it is).
6. `stop`: SIGTERM to the holder of the name, SIGCONT too, as a stopped process acts on SIGTERM only
   once it goes on; after 10 s, SIGKILL to each holder still there, the supervisor first (whose own
   SIGKILL of its run comes at the same 10 s); exit 0 once each lock is free, 69 when none was held,
   75 when one is still held 5 s after the kill. Windows: `TerminateProcess` of the supervisor, then
   of its run, at once, as Windows' supervisor catches no stop and would start the run again.
7. `list` writes each name of a record or a lock, its state `ended` too, so that a person sees what
   ended; `status` exits 69 for a run that does not run, as `podssh session` does for a session.
8. The race of `podssh session` that the Premise names, repaired with the same lock: its daemon holds
   `PATH.lock` beside a socket's file from before the probe to its end, and a second one is refused
   with 69, as "a program listens on it already" is; an abstract name and a named pipe, whose bind
   alone decides, take none.
9. T-393's lock stays as it is, and need not take T-392's later: a service's run is started by a
   service manager or by cron, and its second start must end with 0 and say nothing (cron mails each
   line), where T-392's tells a person; its file is the service's (`FILE.lock` beside the file of
   variables, which `--uninstall` removes); and no run holds both, as `--install` refuses `-f` and
   `--detach`. Both take one `try_hold` (`crates/podssh-cli/src/node_install/lock.rs`). Lost: one
   lock for both, which would list a service in `podssh detached`: a later entry, if it is asked for.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test detach a_second_start_of_a_name_refuses_while_the_first_runs
cargo test -p podssh-cli --test detach status_and_stop_read_the_lock_not_the_pid
cargo test -p podssh-cli --lib detach::lock
cargo test -p podssh-cli --lib session::tests::a_second_daemon_of_a_socket_is_refused_while_the_first_holds_it
cargo test -p podssh-cli --test detach_windows a_named_run_refuses_a_second_start_and_stops_by_its_name
```

## Correction

Read on 2026-11-01:

- The files of T-380 are in `detached/` of the cache, not of a state directory, made by `log_file`
  of `crates/podssh-cli/src/detach/child.rs`; the line of `crates/podssh-cli/src/detach/mod.rs` that
  the Premise cites is `when_requested`, which makes no file. There was no lock, as it says.
- The probe of a session's socket is the daemon's (`session serve`, which `start` runs), in `stale`
  of `crates/podssh-cli/src/pipe/listen.rs:257`, inside the bind that the Premise cites. Two daemons
  can both pass it, and the race is worse than two copies: the second, whose bind failed, removes
  the first one's socket (`crates/podssh-cli/src/pipe/listen.rs:210`), which then answers nobody.

## Done

2026-11-01: drafted by a drafting agent (`worktree-agent-a7ba28ac5cf2de854`), merged, built and run
the same day.

- `crates/podssh-cli/src/detach/lock.rs`: the name (`--detach-name`, else the verb and the pid), the
  directory `detached/` of the cache, the lock of the name and the run's lock (T-393's `try_hold`,
  tried again for 1 s, and on Unix checked to still name its file), the record `NAME.json` (written
  in one rename; its log at ready, its run's pid at each start of a supervisor's run), and the
  shared try of a lock that writes nothing. `crates/podssh-cli/src/detach/control.rs`: `podssh
  detached list`, `status NAME` and `stop NAME`. The child takes its lock in `dispatch.rs`, the
  supervisor in `supervise.rs`; the parent passes the name and removes the supervisor's variables.
  The line of ready names the run (`named NAME`) before its log.
- The command line: `--detach-name` on `ssh`, `pipe` and `node` (`crates/podssh-cli/src/flags/detach.rs`,
  with `-f` and `--restart` of `ssh`, moved there so that `flags.rs` keeps to 500 lines), 64 without
  `-f` or `--detach`; the verb `detached` (its table, its place in the tree and dispatch, its group,
  its usage, its arguments); `podssh session`'s daemon holds `PATH.lock` (69 for a second).
- The manual: the notes of `detached`, `ssh`, `pipe` and `node`, two examples, FILES (`detached/`,
  and `NAME.sock.lock`), EXIT STATUS (69, 75), ENVIRONMENT (`PODSSH_DETACH_NAME`,
  `PODSSH_DETACH_SUPERVISOR`). `docs/cli.md`, `docs/detach.md`, `SECURITY.md`, `README.md` and
  `AGENTS.md` (the list of commands).
- Tests: `--test detach` gains `a_second_start_of_a_name_refuses_while_the_first_runs`
  (75 and the pid of the first; two runs with no name both start; after `detached stop` the name
  starts again) and `status_and_stop_read_the_lock_not_the_pid` (status and list of a run; a record
  whose pid is the test's own, with no lock held, reads as ended and its stop is 69 with no signal;
  the stop of the run); `--lib detach::lock` 3 (names; a held lock seen by a try that writes
  nothing, a second holder refused after its patience; a record read back);
  `--lib session::tests::a_second_daemon_of_a_socket_is_refused_while_the_first_holds_it`;
  `--test detach_windows a_named_run_refuses_a_second_start_and_stops_by_its_name` (CI's job
  `windows`, after the push: `docs/STATUS.md`). `--test detach`: 7 passed; `--lib`: 524 passed
  (the three of `detach::lock` and the session's among them); `--test flag_table`, `man_flag_parity`,
  `man_page`, `man_json`, `node_detach` and `session`: passed. clippy `-D warnings`, here and for
  `x86_64-pc-windows-gnu`: clean.
- Planted, each failed its test: no lock taken in `enter` (the second start ran beside the first);
  `stop` that signals the record's pid when no lock is held (the test's own process got the
  SIGTERM); `socket_lock` that takes nothing (the session's test failed).

# T-394: A heartbeat of the detached run, which its supervisor watches

**Source:** the operator, 2026-11-01: the study of Nemo-010/d-mon (T-389's Source); its sixth
finding.
**Category:** feature
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A run that hangs (a deadlock, a stopped process, a runtime that no longer polls) stays alive to
each check of T-390 and T-392, and serves nothing.

## Premise

- Read: neither T-380 nor a unit of T-121 has a watchdog; a unit restarts only a process that ended
  (node_install/text.rs:153, moved to `pod-unit` in T-820).

## Approach

A detached child under `--restart` touches `detached/NAME.alive` each 10 s from its runtime while it
is up (for a node: online, or retrying). The supervisor of T-390 reads it each 10 s; a file older
than 90 s ends the child (SIGTERM, then SIGKILL) and restarts it, with a line in the log.

## Decision

The draft's calls, 2026-11-01:

1. The beat is a task of the run's own runtime, spawned where `ssh`, `pipe` and each road of `node`
   (the pair's, DERP, iroh, the quick tunnel) build theirs (`crate::detach::beat::keep`), so it
   beats only while that runtime polls. Lost: a thread of its own, which beats on while the runtime
   is deadlocked; a beat at the node's lines alone, which a node that serves for hours never says.
2. The run sets the file's time, not its bytes: a full disk still takes a new time (T-389's case).
   Lost: a counter written in the file, which a full disk refuses.
3. The supervisor compares the file's times with each other, by its own monotonic clock: a run is
   hung when the time it read has not changed for 90 s. Lost: the age of the file by the wall
   clock, which a clock that steps would turn into the end of a healthy run.
4. A run is watched only once the supervisor has seen its file change after the run started; a
   run that never beats is said once in the log and never ended for it. Lost: the end of a run
   with no beat within 90 s of its start, which ends each run each 90 s where the file cannot be
   written (no cache, a directory gone), and so locks the server out. With no directory of the runs
   at all, the supervisor says once that a hang is not seen.
5. A hung run gets SIGTERM and SIGCONT (a stopped process acts on SIGTERM only once it goes on),
   then SIGKILL after 10 s, as a stop of the supervisor; then it is started again as after any end
   (its count of restarts reset, as it ran past 30 s). On Windows, `TerminateProcess` at once.
6. Only a run of `--restart` beats: without a supervisor nobody reads the file. 10 s and 90 s are
   the Approach's: nine beats missed.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test node_detach a_stopped_node_is_restarted_by_its_heartbeat
cargo test -p podssh-cli --lib detach::beat
```

The test stops the child with SIGSTOP; a client logs in through a new child within 150 s.

## Start condition

T-390 is done: a supervisor exists.

## Correction

Read on 2026-11-01: the line that the Premise cites in `crates/podssh-cli/src/node_install/text.rs`
is the unit's `ExecStart`; its `Restart=always`, which restarts only a process that ended, was at
node_install/text.rs:155 (moved to `pod-unit` in T-820), and the unit has no `WatchdogSec`. The Premise
holds.

## Done

2026-11-01: drafted by a drafting agent on T-392's draft (the run's name names its file), merged,
built and run the same day.

- `crates/podssh-cli/src/detach/beat.rs`: `keep`, the run's task, which sets the time of
  `detached/NAME.alive` each 10 s (a run that `PODSSH_DETACH_SUPERVISOR` names alone); `Watch`, the
  supervisor's reading each 10 s, armed at the first change after a run's start, hung after 90 s with
  no change. `supervise.rs`: the watch in its wait, a line and the end of a hung run (SIGTERM and
  SIGCONT, SIGKILL after 10 s), then the restart. The six runtimes of `ssh`, `pipe` and `node` spawn
  the beat. `podssh detached status` shows the age of the last beat.
- The manual (the note of `--restart` in `ssh`'s, `detached`'s, FILES), `docs/cli.md`,
  `docs/detach.md`.
- Tests: `--test node_detach a_stopped_node_is_restarted_by_its_heartbeat` (a node of
  `--restart --detach-name lab`, SIGSTOP 30 s after its first login; a login through the new node
  within 150 s; the log names the hung pid and run 2; SIGTERM to the supervisor ends both);
  `--lib detach::beat` 2 (the verdicts; a touch arms the watch after its reset, and nothing before).
  `--test node_detach`: 8 passed in 126 s; `--lib detach::`: 14 passed; clippy `-D warnings` here
  and for `x86_64-pc-windows-gnu`: clean.
- Planted, a supervisor that reads no heartbeat (`Watch::check` always fine): the test failed, "no
  login through a new node within 150 s of the stop".

# T-397: `--detach`'s smaller gaps: no `/dev/null`, a rotation that loses lines, old files, the working directory

**Source:** the operator, 2026-11-01: the study of Nemo-010/d-mon (T-389's Source); its tenth
finding.
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Four small ways for a detached run to fail or to lose what it said: a sandbox with no `/dev/null`
ends a child that logged in well; the log's rotation copies, then truncates, and loses the lines
written between the two; the files of `detached/` stay for ever; and the run holds the caller's
working directory, which an unmount then refuses.

## Premise

- Read: `leave` returns false when `/dev/null` does not open, and the child then ends with 75
  (`crates/podssh-cli/src/detach/child.rs:382`).
- Read: the rotation is `fs::copy` and then `set_len(0)` (`crates/podssh-cli/src/detach/child.rs:134`).
- Read: no code removes a file of `detached/` (2026-11-01, a search of `crates/podssh-cli/src/detach`).

## Approach

Without `/dev/null`, stdin is a pipe whose writer is closed, and the outputs go to the log. The log
rotates by a rename and a new file put in place of the standard descriptors (`dup2`). At each start,
files of `detached/` older than 30 days and of no running pid go. After the arguments were made
absolute, the child goes to `/` (or the root of its drive).

## Decision

The draft's calls, 2026-11-01:

1. With no `/dev/null`, the child's stdin is a pipe whose writer is closed (it reads as its end),
   and with no log either its outputs a pipe whose reader is closed (each write fails and is
   dropped, T-389); the supervisor starts each restart with stdin a pipe that it closes at once, on
   each system, and stderr the log, else the null device, else a pipe that it reads to its end.
   Lost: the end with 75, which turned a login that worked into a server locked out; the caller's
   descriptors kept, which a caller that reads its pipes to their end would wait for.
2. The cut renames the log to `.1` and puts a new file in place of stdout and stderr (`dup2`; on
   Windows `SetStdHandle`, whose replaced handles stay open, two a cut at most once a minute, as a
   thread may be writing through one and a closed handle's number could name another object). A
   log that several processes write (a supervisor's and its runs') has one cutter, the supervisor,
   which lives the longest; each other writer takes the path again within a minute once it names
   another file than its own (by device and inode; on Windows by volume and index). Where the
   rename fails, the copy and the cut of before. Lost: the copy and the cut, which lose the lines
   written between them; a lock among the writers to cut, more parts for the same end.
3. The sweep runs in the parent of each start of `--detach` or `-f`, before its child: each file of
   `detached/` older than 30 days (by its time) whose run runs no more goes: a file of a name
   (`NAME.json`, its part, `NAME.lock`, `NAME.run.lock`, `NAME.alive`) when no lock of the name is
   held, a log (`VERB-PID.log`, `.log.1`) when the process of its pid is gone; a file of no form
   that podssh writes stays. A start that meets a lock file removed under it holds it again
   (T-392's check that the path still names its file, on Unix). Lost: a sweep at a run's end,
   which a killed run never reaches; a sweep by count, which would remove a long run's young log.
4. The working directory: at ready the run (and a supervisor) goes to the root, on Windows the
   system drive's, unless a word of the run may still need it: a relative path (a separator, a
   leading `.`, a name of a file there, a value of a flag whose value is a file, a path keyword of
   `-o`), or a command that runs here (`exec:` of `pipe`, `ProxyCommand`, `LocalCommand`,
   `PermitLocalCommand`, `KnownHostsCommand`); and `ssh`'s run stays when its settings hold a
   relative key or known_hosts, as `ssh_config` may write them, which no word shows. A supervisor,
   which reads none of its run's settings and whose directory each restart starts in, leaves only
   where its first run says in its line of ready that it left (an older binary says nothing, and the
   supervisor stays). In doubt it stays: a run that cannot read its key again at a reconnect locks
   its server out, and a held directory does not. Lost: the Approach's arguments made absolute, which cannot tell a host `web`
   from a file `./web`, and would rewrite paths inside `-o` and the addresses of `pipe`, kind by
   kind; the directory always kept, as OpenSSH's `-f` (`daemon(1, 1)`) keeps it.
5. `lock::dir()` is found once a process: the last directory of the cache is in the working
   directory, and a run's files must not move when it leaves that.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib detach::
cargo test -p podssh-cli --test detach
```

## Correction

Read on 2026-11-01: the Premise reads the tree at `a09f40e`. This change moved the log's code, its
rotation among it, from `crates/podssh-cli/src/detach/child.rs` to
`crates/podssh-cli/src/detach/log.rs`, and rewrote `leave`.

## Done

2026-11-01: drafted by a drafting agent on the drafts of T-392 and T-394, merged, built and run the
same day.

- `crates/podssh-cli/src/detach/child.rs`: `leave` with no `/dev/null` (pipes); the log's code in
  `crates/podssh-cli/src/detach/log.rs`: the cut by a rename and a new file in place of stdout and
  stderr, the copy and the cut where the rename fails, the follower of a supervisor's log, and the
  sweep of `detached/`; `crates/podssh-cli/src/detach/cwd.rs`: the root at ready unless a word, or
  `ssh`'s settings, may need the working directory. `supervise.rs`: a restart's stdin and stderr
  with no `/dev/null`, the supervisor as the one cutter of its log, and its own leave of the
  directory. `mod.rs`: the sweep at each start.
- The manual (FILES of `detached/`, the note of `-f`), `docs/cli.md`, `docs/detach.md`.
- Tests: `--lib detach::` gains `log::tests` 2 (a cut renames aside and loses no line,
  and a follower sees the new file; the files of a run and of a log known by their names) and
  `cwd::tests` 2 (runs of hosts and absolute paths leave; a relative path, a joined value, an `-o`
  path or command and `exec:` keep the directory); `--test detach` gains
  `a_start_sweeps_old_files_and_the_child_leaves_the_working_directory` (old files of a name and of
  a dead pid's log go; a young record, the log of a living pid and a file of no form stay; the
  child's `/proc/PID/cwd` is `/`). `--lib detach::`: 18 passed; `--test detach`: 8 passed;
  `--test node_detach`: 8 passed; the library, 530 passed, once the manual's ENVIRONMENT named
  `SystemDrive`, which `cwd.rs` reads on Windows and the merge added (its check failed without it);
  clippy `-D warnings` here and for `x86_64-pc-windows-gnu`: clean.
- Not tested here: a run with no `/dev/null`, which needs a mount namespace; a box like the target
  sandbox (`scripts/test_in_box.sh`) measures it with the release's checks (T-251).
- Planted, each failed its test: the sweep skipped ("ghost.json stayed"); `cwd::to_root` that never
  changes directory ("the child holds .../work"); `cut` that copies and cuts (the line written
  meanwhile was not in `.1`).

# T-512: The help and the manual leave out eight facts that the report of 2026-11-02 found by trial or after a refusal

**Source:** the report of the operator's testing agents on `v1.0.0` (`35a0d19`), 2026-11-02 (T-500's
Source): its ledger's L-10, L-14, L-17, L-22, L-25, L-27, L-29 and L-36, each too small for an
entry of its own. Read at `01e371e`.
**Category:** docs
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A user finds each of these by trial: the version line that podssh sends (a server that admits
clients by OpenSSH's line refuses it); where a broken copy keeps its state; a job's ID and the 75
of `job fetch`; why a file given by process substitution is refused; the direct road for OpenSSH's
`ProxyCommand`; which file faults are 78; and that `keygen -l` takes the private key too.

## Premise

- Read (L-10): the client's version line is `SSH-2.0-podssh_VERSION`
  (`crates/podssh-ssh/src/run_config.rs:69-70`), as RFC 4253 allows, and no part of the manual says
  it. Inferred: a line shaped as OpenSSH's would make OpenSSH's server apply the quirks of its own
  client's versions to podssh, so the line stays podssh's. Against the report: the README says
  that podssh has "the options of OpenSSH" (`README.md:153`), not that it is OpenSSH.
- Read (L-14): the side file of a broken copy is in FILES (`crates/podssh-cli/src/man/data_files.rs:98-99`)
  and in the notes (`crates/podssh-cli/src/man/notes.rs:227`), and in no row of `cp --help`
  (`crates/podssh-cli/src/flags/copy.rs:20-79`).
- Read (L-17): `job fetch` of a job that runs exits 75, as EXIT STATUS says
  (`crates/podssh-cli/src/man/data.rs:126-128`); the rows of `job --help` do not
  (`crates/podssh-cli/src/flags/job.rs:12-51`).
- Read (L-22): a job's ID is 8 hex digits (`crates/podssh-cli/src/job/args.rs:138-143`), which the
  about of `job` does not say (`crates/podssh-cli/src/flags.rs:426-427`).
- Read (L-25): a file that is a link is refused with "is a symbolic link, which podssh does not
  follow here" (`PodUtils/podssh:crates/podssh-relay/src/cache/own.rs`, lines 37-38 at `38f424c`);
  `--allow <(...)` gives such a link (`/dev/fd/63`), and the line does not say that a regular
  file works.
- Read (L-27): `podssh proxy` has no direct road (`crates/podssh-cli/src/man/notes_ssh.rs:256`);
  `podssh pipe - tcp:%h:%p` is that road as a `ProxyCommand` (`crates/podssh-cli/src/man/notes_pipe.rs:5-15`),
  and the notes of `proxy` do not name it (`crates/podssh-cli/src/man/notes.rs:321`).
- Read (L-29): a bad line of the settings file or of an `ssh_config` file is 78, and the same
  keyword with `-o` is 64, by the decision of 2026-10-05; the row of 78 names the settings of the
  environment and the flag's 64 (`crates/podssh-cli/src/man/data.rs:156-181`), not the files.
- Read (L-36): the README's `keygen -l` names the public file alone (`README.md`, line 114 at
  `38f424c`).

## Approach

1. The notes of `ssh`: the version line that podssh sends, and why it is podssh's own.
2. `cp --help`: a line under the rows that a broken copy goes on from its side file when the same
   command runs again, and where that file is.
3. `job --help`: the about says that an ID is the 8 hex digits that `start` or `submit` printed,
   and the notes of `fetch` say its 75 for a job that runs.
4. The refusal of a link adds "name a regular file (a process substitution gives a link)".
5. The notes of `proxy` name `podssh pipe - tcp:%h:%p` as OpenSSH's `ProxyCommand` for the direct
   road.
6. The row of 78 names the settings file and an `ssh_config` file, and says that the same keyword
   on the command line is 64.
7. The README's line of `keygen -l` says that the file of the private key works too.
8. Tests: the manual's own tests hold each new sentence; the help of `job` and of `cp`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib man
cargo test -p podssh-cli --test man_json
cargo test -p podssh-cli --test man_page
```

Planted: none; each sentence is text, which the manual's tests read.

## Correction

Read at `38f424c` (2026-11-03): the notes of `proxy` are in `crates/podssh-cli/src/man/notes_proxy.rs`
since T-431, and the premise's line of `crates/podssh-cli/src/man/notes.rs` holds the notes of
`mv`; the about of `job` is at `crates/podssh-cli/src/flags.rs:417-418`. The manual's notes of
`job` already gave the 8 hex digits and the 75 of `fetch` (`crates/podssh-cli/src/man/notes_job.rs:13`,
`:82`): the gap was `job --help` alone. `crates/podssh-cli/src/help.rs` had 496 lines, so the
notes under a verb's options went to a file of their own, `crates/podssh-cli/src/help/notes.rs`.
Inferred: where `/dev/fd/63` is no link (macOS's `/dev/fd`), the file that opens is the pipe,
refused as no regular file; that refusal names the same way out.

## Done

Drafted 2026-11-03 (built nothing; the main session merges and measures it):

- `crates/podssh-cli/src/man/notes_ssh_more.rs`: a note of `ssh`, the version line
  `SSH-2.0-podssh_VERSION` (each dash an underscore, as RFC 4253 allows none), that a server or a
  filter that lets in only OpenSSH's lines refuses it, and why podssh sends its own (L-10).
- `crates/podssh-cli/src/help/notes.rs` (new, from `help.rs`, with its two tests): under the
  options of `cp`, `mv` and `scp`, that a broken copy goes on when the same command runs again,
  from `podssh-cp-*.resume` in the cache; under those of `job`, what an ID is, and that `fetch` of
  a job that is queued or running exits 75 (L-14, L-17); the tests
  `cp_help_says_where_a_broken_copy_goes_on` and `job_help_names_the_id_and_the_75_of_fetch`.
  `crates/podssh-cli/src/help.rs` declares the module and re-exports `verb_notes` and
  `PROXY_OF_SSH` (440 lines).
- `crates/podssh-cli/src/flags.rs`: the about of `job` ends "an ID is the 8 hex digits that start
  or submit printed" (L-22).
- `PodUtils/podssh:crates/podssh-relay/src/cache/own.rs` (`pod_core::files` since T-820): a link is refused with "name a regular file (a process
  substitution, <(...), gives a link)", and a file that is not regular with "name one (a process
  substitution, <(...), gives a pipe)" (L-25); `crates/podssh-relay/tests/identity_file.rs` holds
  the first.
- `crates/podssh-cli/src/man/notes_proxy.rs`: `podssh proxy` has no direct road, and
  `ssh -o ProxyCommand='podssh pipe - tcp:%h:%p' user@host` is that road (L-27).
- `crates/podssh-cli/src/man/data.rs`: the row of 78 names a line of the settings file or of an
  `ssh_config` file (`-F`, `~/.ssh/config`, the system's, an `Include`) and such a file that
  cannot be read or that others can change, and the 64 of the same keyword with `-o` (L-29);
  `crates/podssh-cli/src/man/facts/tests.rs`, `the_row_of_78_names_the_files_of_settings`.
- `crates/podssh-cli/src/man/notes.rs`: the note of a broken copy names `podssh-cp-*.resume`.
- `README.md` and `crates/podssh-cli/src/flags/keygen.rs`: `keygen -l` takes the private file or
  its `.pub` (L-36).
- `crates/podssh-cli/src/man/notes_tests.rs`: `the_notes_say_what_users_found_by_trial` holds each
  new sentence of the notes.
- `docs/STATUS.md`: the row of this entry, `unreleased`.

At the merge (2026-11-03): `cargo test -p podssh-cli --lib man`, 39 passed; `--lib help`, 12;
`--test man_json`, 4; `--test man_page`, 10; `--test man_flag_parity`, 6; `--test flag_table`, 9;
the lib, 753; `cargo test -p podssh-relay --test identity_file`, 10. `cargo fmt --check` and
clippy (all targets, `-D warnings`) on `podssh-cli` and `podssh-relay`: clean.

# T-634: A `PODSSH_*` variable that a release stopped reading is ignored in silence; there is no table of retired names

**Source:** GitHub #132 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh refuses a flag it does not take and a keyword it does not know, by name, with what to use
instead. A variable that a release stops reading has no such refusal: a service whose file of variables
still sets it starts, looks healthy, and does not do what its owner believes.

## Premise

Read at `2042200`:

- A flag's refusal names its replacement: `crates/podssh-cli/src/refuse.rs:103` says
  "pub fn refused(verb: &str, given: &str, instead: &str, reason: &str) -> String {".
- A service's file of variables takes each `PODSSH_` name but the secrets:
  `crates/podssh-cli/src/node_install/env.rs:89` says "name.starts_with(OWN) && !SECRET.contains(&name)",
  and the install writes each such variable that is set (`crates/podssh-cli/src/node_install/env.rs:114-134`);
  its reader refuses a secret and an unknown name with their line
  (`crates/podssh-cli/src/node_install/env.rs:168-176`), so a retired name is a third case beside them.
- No module holds retired names (no `retired` in `crates/podssh-cli/src/`), and no variable has been
  retired, as the issue says: the table starts empty.
- The manual's variables are checked both ways: `crates/podssh-cli/src/man/facts/tests.rs:111` (each
  documented one is read) and `crates/podssh-cli/src/man/facts/tests.rs:125` (each read one is
  documented). The issue says the second does not exist; it does, and a retired name written in the
  source would trip it, so the table needs its own place in the manual.
- The run's funnel `crates/podssh-cli/src/dispatch.rs` is 439 lines; `main_with_args` is at
  `crates/podssh-cli/src/dispatch.rs:438`.

## Approach

1. A module of `podssh-cli` with the table (name, the release that retired it, the replacement or
   none, why) and one lookup that takes the reader of variables, so that a test needs no environment; an
   empty value is unset; a name not in the table passes, so this never becomes a list of allowed names.
2. Called once in `main_with_args`, after the parse and before the verb runs, skipped for what only
   prints (`--version`, `--help`, `man`): a set name refuses with 78 on stderr alone, in the words
   "podssh: PODSSH_X is no longer read (since vN): use Y instead; remove it".
3. In a service's file: the reader refuses it with its line and its replacement, and the install leaves
   it out with a line.
4. The manual gets a section of retired variables from the table, which the test of documented
   variables reads apart; `docs/cli.md` says the rule.

## Decision

2026-11-04 (the drafting agent).

- The lookup takes the variables of the run as pairs (`retired::environment`), not a reader of one
  name: the defect that the line of this entry guards against, a check that refuses each unknown
  `PODSSH_` name, can then be written, and is planted and caught. Lost: a reader of one name, the shape
  of the issue, under which that defect cannot be planted, so the test of an unknown name could never
  fail.
- Each name of the table that is set gets its line, in the table's order, and the run ends once: a user
  with two stale names learns both at one start. Lost: the first name alone, which needs a start for
  each.
- What only prints answers: `--help`, `--version`, `man`, and a usage error (64), which tries nothing
  and says its own words. A refused flag (`Parsed::Command` with a refusal) is refused with 78 by the
  retired name first. Lost: refusing all but `--version` and `--help`, which would hide the manual that
  says what replaced the name.
- An empty value in a service's file passes, as an empty variable does in a run.
- The table starts empty: each `PODSSH_` name that a release read is read still. Read on 2026-11-04 in
  the sources of the eight tags (`v1.0.0-beta.1` to `v1.1.0-beta.2`, from GitHub): each name that a
  tag's manual lists as read is in this tree's manual, and each quoted `PODSSH_` name of the Rust
  sources of a tag's crates is quoted in this tree's. The manual's tests read both directions since `v1.0.0-beta.1`.
- `podssh man --json` keeps its `variables` as they were (the variables that are read); the retired
  names are in the text and roff of `podssh man environment`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib retired
cargo test -p podssh-cli --lib node_install
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --test retired_env
```

With a table of one test row: a set name stops a run with 78 before anything is tried, stdout empty; an
empty value starts; an unknown `PODSSH_NO_SUCH_THING` passes; `podssh --version` answers; a service's
file with the name is refused with its line; no row names a variable that the manual lists as read; each
row names a replacement or says none. Planted: the lookup that refuses each unknown `PODSSH_` name, and
the test of an unknown name fails.

## Done

2026-11-04, merged from its draft (`0e9152e`).

- A table of retired `PODSSH_*` names (`crates/podssh-cli/src/retired.rs`), read before any command
  runs (`dispatch.rs`, `run_unless_retired`) and in a `node-NAME.env` file (its line named): a
  retired name that is set ends the run with 78, its replacement and the words to remove it, each
  name on its line; `--help`, `--version` and `man` still answer. The table is empty: the sources of
  each release from `v1.0.0-beta.1` to `v1.1.0-beta.2` read each name that they documented, and
  each is still read. The manual lists the table (`man/facts/retired.rs`).
- `cargo test -p podssh-cli --lib -- retired node_install man:: journal relay_settings`: 82 passed
  (at the merge, a test's call of the module's `blocks` that a local of that name hid is written
  by its path); `--test retired_env --test man_page --test man_flag_parity`: 2, 11 and 6; the CLI
  crate whole: 1,903 passed, 0 failed. Plant `t634-unknown-name-refused` caught. Clippy and rustfmt
  clean.

# T-706: `podssh doctor --tier`: one verdict of the host's capabilities and what each closes

**Source:** GitHub #166
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`doctor` has one line for each probe of the host: where a host key goes, whether a program runs from
a writable directory, whether a pty can be allocated, how names resolve. No line says what a
restriction closes. A user on a restricted host wants one answer: which capabilities does this host
allow, and which features does that close, before the user tries a session.

## Premise

- Read: the probes exist and each is local: `crates/podssh-cli/src/doctor/host.rs:254-268` (exec,
  with `ok` and `unknown`, never `FAIL` for a refusal), `crates/podssh-cli/src/doctor/unix.rs:95-110`
  (`pty`), `crates/podssh-cli/src/harden.rs:302` (`status_sets`, reads `CapEff`,
  `CapPrm`, `CapInh`), `crates/podssh-ws/src/resolve.rs:1-19` (the order of the resolver).
- Read: no `--tier` and no composed verdict exist; a search for `tier` in `crates/podssh-cli/src/doctor/`
  and in `crates/podssh-cli/src/flags.rs` finds nothing.
- Read: `????` never counts as `ok` and never fails the run (`docs/cli.md`, the list of verdicts).
- T-248 (open, M5, research, `TODO/serve.md`) owns the serve-side tty routes. This entry composes its
  lines and does not reopen its question.
- Not measured here: how `doctor`'s sections are assembled in `crates/podssh-cli/src/doctor/sections.rs`;
  read it first.

## Approach

1. Add `--tier` to `doctor`. All existing lines stay. Reuse each probe; copy none.
2. Report five categories, each with a result of ok, closed or `????`, and the probe that decided it:
   - identity: a named user or a numeric one, and the capability sets read with `status_sets` (read
     only; never run the drop of `relay serve`);
   - exec floor: the path probe only (see Decision);
   - terminal: the result of the existing `pty` probe only;
   - state: the first writable directory of the cache chain;
   - resolver: one class over the sources of `names.rs`: proxy, pins, system, DoH or none.
3. Print "unavailable because of this: FEATURES" from a static table, category to features, in code.
4. Add a test that fails when a feature that needs a category has no row in the table.
5. Exit as the existing rule says: 1 only when a check failed. A probe that could not run prints `????`.

## Decision

The calls were made by the coordinator on 2026-11-09. No `memfd_create` plus `execveat` probe now:
the exec rung reports the path probe only. Alternative that lost: the memfd probe from the issue. It
loses because it needs a trampoline binary to embed and a forked child, its result depends on a
kernel setting, and no feature reads the rung yet (`node upgrade` execs from a path:
`crates/podssh-cli/src/node_upgrade/pass.rs:140` stages bytes in memory and then execs a path). Add the rung
when a feature needs it. Alternative that lost: re-answer the serve-side tty routes here. It loses
because T-248 owns them. Start the `terminal` category with the `pty` line only, and compose
T-248's lines when they exist.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib doctor::
cargo run -q -p podssh-cli -- doctor --tier
sh scripts/test_in_box.sh   # a read-only /etc/ssl and a noexec directory show their closed features
```

Plant a defect (a probe that returns ok on error). The test of the table must fail on it.

## Correction

The probes named in the Premise exist, but each gave only a line of words, not a fact: `unix::user`
and `unix::pty` returned a `Verdict` whose text says `ok` even for a refusal, and `exec::check` and
`token_cache` printed their results and kept none. `--tier` needs facts, so each probe now returns
or fills one (`doctor/tier.rs`: `Name`, `Pty`, `State`, `Floor`), and `host::check` returns them as
`Facts`; the line of each probe is unchanged, and no probe is copied or run twice. The sets are read
by `harden::status_sets` (it was at `harden.rs:244`), the order of the resolver stays that of
`podssh-ws/src/resolve.rs:1-18`, and `names::system_lookup` is `pub(super)` for the resolver's
class. `doctor/sections.rs` is not touched: `--tier` ends the run after the section "this host",
as `--hop` does (`doctor/mod.rs`).

## Done

2026-11-09: drafted (DRAFT T-706, `9313fe55`) and merged by the main session, with three repairs: the
table's row of `node --listen`, which its own test refused (no such flag), is `exit --listen`; the
manual's note named flags that its check read as `doctor`'s; clippy's lint of the variants' shared
prefix is allowed, as each names a capability that is missing.

- `podssh doctor --tier` (`doctor/tier.rs`, `doctor/tier_tests.rs`): five categories, each `ok`,
  `closed` or `????`; the closed ones name the features that they close, from the table `CLOSES`
  (a verb and a flag of the flag table, and the words for what is closed). A fact that could not
  be read is `????`, never `ok`. A closed category counts as no check and never fails the run.
  Exec reports the path probe only (the Decision). The serve side's tty routes are T-248's and are
  not touched. Capability sets are read and never dropped.
- Wired: the flag row (`flags/relay.rs`), `Parsed::Doctor` and `DoctorArgs`, the manual
  (`man/notes_doctor.rs`, `DOCTOR_TIER`), `docs/cli.md`, and the MCP tool `doctor` (`tier`).
- Tests: `cargo test -p podssh-cli --lib`: 1,040 passed, with `doctor::tier::tests` (10);
  `--test doctor` 13, `man_page`, `man_flag_parity`, `mcp`: passed. The table's own test caught a row
  that named a flag that does not exist, at the merge: that is its planted defect, found for real.
- `cargo run -q -p podssh-cli -- doctor --tier` in this cloud container (root): the section `tier`,
  5 of 5 capabilities open, and the run's 19 ok, exit 0.
- Waits for the checks of the release (T-251): the box run (`sh scripts/test_in_box.sh`, a read-only
  `/etc/ssl` and a noexec directory show their closed features), and a planted probe that says ok on
  an error.

# T-747: `podssh doctor`: a probe of concurrent handshakes that tells a per-connection limit from a lone failure

**Source:** PodUtils/podnet#438 (COORD-020 of podnet, 2026-11-11): the owner's review of donor projects, relayed by the podnet session, block "satmux 7" (donor Th0rgal/satmux, MIT).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`doctor` samples a path with sequential tries, so it cannot see a gateway that resets connections only when
several are open at once: each probe is ok alone, and an operator whose sessions reset when a second and a
third start together cannot tell a concurrency limit from a flaky network, and picks the wrong remedy.

## Premise

- The review: `crates/podssh-cli/src/doctor/samples.rs:17-18` (`TRIES`, `SPREAD`) and `:138-145` (a sleep
  before each later try) make every probe sequential.
- The review: no probe separates a concurrency limit from a lone-connection failure (GitHub #99's case).

## Approach

A section `burst` (in `--quick` too): K = 6 handshakes to the relay host at once, a sequential control of the
same K, the two rounds in swapped order; a verdict of three, "no concurrency limit seen up to 6", "concurrency
limit: k/6 together, 6/6 one at a time", or "not shown to be a concurrency limit: m/6 fail even alone"; each
failure classed by its kind (reset, timeout, refused by the proxy), never by its words; within `BUDGET`; both
arms' counts in `--json`; through a proxy, the line says that it measures the proxy's limit. The block's
Proposal and Acceptance in PodUtils/podnet#438 are the full text.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test doctor_burst
```

A fake relay listener that accepts the first N concurrent connections and resets the rest gives `k_ok = N`;
one that resets each gives "not shown"; a clean one, 6/6 twice; a silent one, `timeout` within `BUDGET`;
`--jobs 1` and the default agree. Planted: a probe that counts the burst arm alone fails the "not shown" case.

## Done

2026-11-11. `crates/podssh-cli/src/doctor/burst.rs` (with `burst_tests.rs`): the section `burst`, in the relay's part
after its own checks (`doctor/sections.rs`), so that no other section opens a connection to the relay beside it, and in
`--quick` too. K = 6 TLS handshakes with the first relay host at once (`burst`), 6 one after another 125 ms apart
(`control`), in the order burst, control, control, burst, each with a pause of 125 ms before it so that what came
before has closed, all within `BUDGET` (10 s), each handshake bounded by what is left of it (8 s at most). Each
failure is classed by `ConnectError::cut()` or a refusal of the proxy, never by its words. The verdict: `ok` "no
concurrency limit seen up to 6"; `FAIL` "concurrency limit: k/6 handshakes succeed together, 6/6 one at a time", k the
worse burst's; `????` "not shown to be a concurrency limit", where a control failed (GitHub #99's case); through a proxy,
the line says that it measures the proxy's limit; `--json` carries `k`, `burst_ok`, `control_ok` and each round's.
The manual (`DOCTOR_BURST`, and `DOCTOR_AT_ONCE`'s count of connections) and `docs/cli.md` say so.

Measured: `cargo test -p podssh-cli --test doctor_burst`, 4 passed, 3 runs in 3, in a namespace with the loopback alone,
against relay hosts of the test with TLS of its own CA: a clean one, 6/6 in each round; one that resets each
connection past 3 open, `concurrency limit: 3/6 ... 6/6 one at a time`, `burst_ok` 3 and `control_ok` 6, with `--jobs 1`
and the default alike; one that resets each, `not shown`, `control_ok` 0; a silent one, each failure `timeout`, cut at
10 s. The unit tests of the rounds on a paused clock, 4 passed (`--lib`, 1089 passed). Planted
(`scripts/plants/t747-burst-arm-alone.patch`), a verdict of the burst arm alone: the test of the relay that resets each
FAILED, the other three passed. clippy and rustfmt clean; `--test doctor --test doctor_tls --test doctor_cleartext`,
13, 4 and 3 passed. Found on the way: a gateway counts a connection until it sees its end, so the round right after
another met the last one's slot; the pause before each round is that finding's repair.

2026-11-11: the gate's runs after this entry failed in `--test doctor_jobs` on each platform (build run 43011838227 and
the four before it): the test of `--quick` listed its sections without `burst`, which this entry puts in `--quick` too.
The test's list now holds it: `cargo test -p podssh-cli --test doctor_jobs`, 3 passed.

2026-11-13: the gate of `d4966a3` failed once on macOS in `a_relay_that_resets_past_three_open_is_a_limit_of_three_with_jobs_1_or_not`:
the three over the limit were `closed`, not `reset`. The stand-in reset each such connection at its accept, which
races the client's hello: macOS answers that write with EPIPE (pod-proxy's `Cut::Closed`), Linux with ECONNRESET.
A gateway resets after it read the hello, and the stand-in now does so, so the client's read meets the RST on each
system; the test's words are unchanged. `cargo test -p podssh-cli --test doctor_burst`: 4 passed, 3 runs in 3 on Linux.

# T-864: The host picker's several hosts: the manual promises a command that no form can give

**Source:** T-809's third black-box pass, 2026-11-24 (an agent with the debug binary of `8f5a6ce2`, `podssh man` and README.md alone, no source), finding 1.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The manual of `podssh ssh` says that with a command, several numbers of the picker (`1 3`, `1,3`) run it on each host picked, as `podssh each` does. With no destination the first word of a command becomes the destination (`podssh ssh -F cfg --direct echo hello`), and `-- ''` gives `"": no host` (64); picking `1 4` with no command re-prompts "Several hosts take a command...". No documented form reaches that path.

## Premise

- Seen by the pass, not yet read in the code: the commands and outputs above. The first step reads the code.

## Approach

1. Read how T-832's picker gets its command, and choose one form that gives a command with no destination (e.g. `--` with nothing before it, or `-o RemoteCommand=`), or change the manual to what exists. Write the call in a `## Decision`.
2. A CLI test of the form, and the manual and `docs/cli.md` held to it.

## Decision

The form is `-o RemoteCommand=COMMAND` (and `--snippet NAME`, which already
worked): `podssh ssh -o RemoteCommand=uptime`, then `1 3`. It is OpenSSH's
own way to give a command with no word after the destination, it needs no
new flag, and `podssh each` takes it in place of `-- COMMAND` as well
(`picker::given_command`, shared by both). `RemoteCommand none` is no
command, for the picker and for a run. Alternatives that lost:

- `--` with nothing before it (`podssh ssh -- uptime`): OpenSSH reads `ssh --
  host cmd` with the destination after `--`; a different meaning here would
  break that form, and clap's matches cannot tell it apart.
- An empty destination (`podssh ssh '' uptime`): an unset variable in a typed
  line would open the picker and could fan the command out to several hosts;
  a usage error is safer.
- A flag of its own (`--command CMD`): a second spelling of what OpenSSH
  already has, one more row of the flag tables and the manual.
- The manual alone changed to `--snippet NAME`: a command of the moment would
  need a settings file first.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_args
```

## Correction

Read in the code, 2026-11-24: the Premise holds. `crates/podssh-cli/src/positionals.rs`
gives `ssh` a `destination` and then a trailing `remote-command`, so with no
destination the first word after the flags is the destination, as OpenSSH
parses it; `-- ''` is a destination of `""`. `picker::pick` took several
hosts only with `args.command` or `--snippet`. So `--snippet NAME` was the one
form that reached the path, and the manual did not name it. Found beside it:
`RemoteCommand none` ran a command named `none`, where OpenSSH clears it
(`readconf.c`, `fill_default_options`, `CLEAR_ON_NONE`); repaired here, as
the form needs `none` to mean no command.

## Done

Draft, 2026-11-23: `picker::given_command` (the words after the destination,
`--snippet`, or `-o RemoteCommand=COMMAND` that is not `none`) decides
whether several numbers are taken, and `each::run_each` takes the same
forms; the picker's line for several numbers names the form. `resolve`
clears `RemoteCommand none`, as OpenSSH does. The manual (`notes_ssh.rs`,
the picker's note; `notes_each.rs`, a note of `-o RemoteCommand`) and
`docs/cli.md` ("The host picker") say what works. Test: `ssh_args`'s
`ssh_picker::a_command_with_no_destination_comes_by_remote_command_or_a_snippet`,
one table of five command lines parsed as the binary parses them, the
first word as the destination, and `each`'s 64 with no form. Result:
passed (merged and run here 2026-11-24: --test ssh_list_hosts, ssh_args, each; --lib 1257). `llms-full.txt` written again from the binary: done at the merge.


# T-865: `podssh ping` to a destination that refuses its connection exits 69 with a dangling line, where the table says 255

**Source:** T-809's third black-box pass, 2026-11-24 (an agent with the debug binary of `8f5a6ce2`, `podssh man` and README.md alone, no source), finding 2.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh ping --direct -i KEY -p 22899 root@127.0.0.1` (nothing listens) printed `could not connect ... Connection refused`, then a line `ssh root@127.0.0.1: ` with nothing after it, and exited 69. The exit table names 255 for "the destination could not be reached or logged in to".

## Premise

- Seen by the pass, not yet read in the code: the commands and outputs above. The first step reads the code.

## Approach

1. Read `podssh ping`'s path to its exit code and its lines; one line of the cause, and the table's code (or the table changed, with a `## Decision`).
2. A table-driven CLI test of ping's error paths: refused, unreachable, a name with no answer, a login refused.

## Decision

- A destination not reached: 255, as `podssh ssh` and the table say, but 64 where the road says the target is the
  command line's fault (a target that the relay cannot carry), as `podssh health` maps it. Lost: the table changed
  to 69 (the code of `proxy`), since the table and the code's own comment both promise `podssh ssh`'s code.
- The line of a road that logged each try already: `ssh DEST: not reached; each try is said on stderr`, on stdout and
  in the JSON's `error`. Lost: `Transport::Direct` returning its last try's line in place of logging it, which would
  change each other caller of `transport::reach` (`ssh`, `cp`, `each`, `health`, `job`, `containers`, `pipe`) in a
  defect of `ping`'s.
- `ping --direct` with no destination (from T-868): a usage error (64) before anything connects, "--direct reaches a
  destination without the relay: name one; with none, ping measures the relay". Lost: the relay legs as the
  documented behaviour, since `--direct` asks for no relay, and a measure of the relay under it reads as the
  opposite of what was asked.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ping
```

## Correction

Read in the code, 2026-11-24: the premise holds, and names its cause. `--direct`'s road
(`crates/podssh-cli/src/ssh/transport.rs`, `Transport::Direct`) logs each failed dial on stderr and returns a
`NotReached` with no line and `EX_UNAVAILABLE` (69); `ping`'s `destination` (`crates/podssh-cli/src/ping/mod.rs`)
took that code as its exit and joined the empty lines into `ssh root@127.0.0.1: `. `podssh ssh` itself
(`ssh/tries.rs`) exits 255 for each `NotReached`, as the table says. `--connect-runs` (`ping/cold.rs`) had the same
code. T-868's item "`ping --direct` with no destination pings the relay unasked" is taken here too (the same verb
and file).

## Done

Draft, 2026-11-24: `ping/mod.rs`'s `unreached` gives a `NotReached` its code (255, 64 kept) and a line that is
never empty; `destination` and `cold::one` (`--connect-runs`) take it. `run` refuses `--direct` with no destination
(64). The manual (`man/notes_ping.rs`, the relay leg's and the destination's paragraphs) and `docs/cli.md`
(`podssh ping`, the exit codes) say both. Tests in `crates/podssh-cli/tests/ping.rs`: one table of the destinations
not reached or not logged in to (a refused port, `100::1` with no route, `no-such-host.invalid`, a user that the
test's server refuses): 255, one line on stdout with its cause, the try named; JSON `exit` 255 and a non-empty
`error`; and `--direct` with no destination in the table of refusals (64, nothing connects). Merged and run here
(2026-11-24, Linux, Rust 1.100): `--test ping` 17 passed, after one repair at the merge: a refused login's cause
carried the client's hint (the keys tried) on a second line, so ping's result was two lines; `one_line` joins a cause's
own lines with "; " where ping prints it (`crates/podssh-cli/src/ping/mod.rs`). clippy and fmt clean.


# T-866: `--result-file` with `-N` at Ctrl-C: no file, or `failed` where the manual says interrupted

**Source:** T-809's third black-box pass, 2026-11-24 (an agent with the debug binary of `8f5a6ce2`, `podssh man` and README.md alone, no source), finding 3, 4 and 5.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

With `-N -L ...` and SIGINT, podssh was killed (130) and wrote no file. With `--persist -N -L .. -R ..` and SIGINT while the forwards were up, it said `podssh: interrupted`, exited 255 and wrote `"end":"failed","failure":"connect"`. The manual says the file is written at the end of each run, and that a run with no pty ends at Ctrl-C as interrupted (`sleep 30` and SIGINT gives that, rightly). Also: a run that failed before connecting has no `forwards` key though it had forwards; and a forward that `~C` stopped keeps `"state":"up"` with `"closed":true` in the file, where `~#` says `closed` and the manual's list of words (bound, waiting, up, refused) names none.

## Premise

- Seen by the pass, not yet read in the code: the commands and outputs above. The first step reads the code.

## Approach

1. `-N` and `--persist -N` take SIGINT as the end of the run: the file written with `end: interrupted`, exit 130.
2. The file's `forwards` for a run that failed before its link (each forward `bound` or not made), and `closed` as a state of its own or the manual's list naming it (a `## Decision`).
3. Tests: `--test ssh_result` and T-840's `persist_forwards` with SIGINT.

## Decision

- `closed`: a state word of its own in `--result-file`, as `~#` and the lines of `-v` already say it and the manual
  already wrote ("A forward that ~C stopped says closed instead"); the boolean `closed` stays, for the readers that
  hold it. One rule for both, `tally::Forward::word`. Lost: the manual naming `closed` beside an `up` state, which
  keeps two words for one forward in two places.
- A forward of a run that failed before its link: each one of the command line is named in the table before
  anything connects (`ssh/result.rs`, `name_forwards`, called by `connect_and_run` once the listeners of `-L` and
  `-D` are bound), `bound`, whose definition becomes "the listener is bound, or the remote forward is asked for".
  `--persist` named them so already (T-840); its copy is gone. Lost: a new word (`pending`) for a `-R` not yet asked,
  which would change T-840's states and its tests for a run that ends before any link.
- Ctrl-C at `-N`: the end `interrupted`, 130, and no failure, also when a try before it failed (`--persist`'s wait):
  Ctrl-C is the cause of the end. `--no-signal` keeps SIGINT's default action there, as it does for a command.
  Lost: `-N` ending at SIGINT with 255, as OpenSSH's client is killed; the manual promises the file and the word.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_result --test persist_forwards
```

## Correction

Read in the code, 2026-11-24: the premise holds. A plain `-N` (`podssh-ssh/src/run.rs`, `Request::Nothing`) had no
handler of SIGINT, so its default action killed podssh before `run_ssh` wrote the file. `--persist -N`'s `carry`
(`podssh-ssh/src/persist.rs`) had none either during a link; `keep` (`podssh-cli/src/ssh/persist.rs`) armed one
after the first loss, and its two ends at Ctrl-C returned 255 with no end word, so the file said `failed` with the
failure of the try before. The forwards were named only by `--persist` or at their first use, and the result file
gave `f.state.word()` beside `closed`.

## Done

Draft, 2026-11-24: the wait of `-N` moves to `podssh-ssh/src/run_wait.rs` (`run.rs` stays under 500 lines) and ends
at Ctrl-C with `End::Interrupted` and 130; `persist::carry` does the same during a link; `keep`'s two ends at Ctrl-C
clear the failure of a try (`outcome::fresh`), end `interrupted` and return 130, and its handler is armed before the
line `waiting` is said. `result::name_forwards` names each forward (`-L`, `-D`, `-R`, `-W`) before anything
connects; `forward::stdio_name` is the one name of `-W`. `tally::Forward::word` gives `closed` for a forward that
`~C` stopped. Manual (`man/notes_ssh.rs`, `man/notes_ssh_more.rs`), `docs/cli.md` and `docs/terminal.md` say each.
Tests: `tests/ssh_result.rs` (a run that fails before its link lists `-L` and `-R`, `bound`; on Unix, SIGINT to
`-N -L` with its forward carrying: 130, `interrupted`, no failure, the forward `up`), `tests/persist_forwards.rs`
(SIGINT to `--persist -N -L`, up and in the wait after a cut: 130, `interrupted`, no failure, `up` and `waiting`),
and `tally_state_tests.rs` (`word()` is `closed`). Merged and run here (2026-11-24): `--test ssh_result` 7,
`persist_forwards` 3, `ssh_interrupt` and `persist` passed; podssh-ssh `--lib tally` 8; podssh-cli `--lib` 1257 after one
sentence of the manual was cut to 25 words or fewer; `llms-full.txt` written again.


# T-867: `--list-hosts`: an `-F` file that others may change is not refused, and one bad line stops the whole list

**Source:** T-809's third black-box pass, 2026-11-24 (an agent with the debug binary of `8f5a6ce2`, `podssh man` and README.md alone, no source), finding 6.
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The manual says a file that cannot be read, or that others may change, exits 78. Only `~/.ssh/config` is checked: `-F` with a file of mode 0666, or one owned by `nobody`, gives 0. A syntax error (`HostName` with no value, `Port 99999`) exits 78 and stops the list, where per-alias errors go in `error` and the list goes on. `HostName 300.1.1.1` passes.

## Premise

- Seen by the pass, not yet read in the code: the commands and outputs above. The first step reads the code.

## Approach

1. The same check of owner and mode for `-F` and each `Include` as for `~/.ssh/config` (as `podssh ssh` itself does, or the manual says the difference).
2. Which faults stop the list (78) and which are an alias's `error`, in one table of the manual and the test.
3. T-832's tests extended.

## Decision

- **`-F` is not checked, and the manual says so.** Alternatives that lost:
  check `-F` in `--list-hosts` alone (the list and a run would read the files
  differently, against T-832's rule that they cannot differ); check `-F` in
  `podssh ssh` too (a refusal that OpenSSH never gives, of a file the user
  named on purpose, and a change of behaviour for each verb that reads
  ssh_config, beyond this entry's scope).
- **The line between "stops" and "error": whether each alias meets the
  fault.** The names are read first, with each line that holds for any host
  applied and each `Include` of any host read and checked: a fault there
  stops the list (78). Then a host of no alias, `podssh-list-hosts.invalid`
  (`.invalid` is reserved, RFC 2606), is resolved: a 78 there is a fault of
  the environment (`PODSSH_RELAY`) or of a block for every host, and stops the
  list. Each alias's own refusal, 64 or 78, is then its `error`. Alternatives
  that lost: stop on any 78 (as before: one bad block hides each good alias);
  never stop (a bad variable would give a list of N identical errors and exit
  0, which a script reads as success); classify by the words of a message
  (brittle, and wrong the day a message changes).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_list_hosts
```

## Correction

Read in the code, 2026-11-24. The pass saw true things, with a different
cause for the first:

- `podssh ssh` itself does not check the file of `-F` (or of
  `PODSSH_SSH_CONFIG`): `crates/podssh-cli/src/ssh/config.rs`, `Reader::file`,
  checks `Kind::User` (`~/.ssh/config`) and `Kind::Included` only, and says
  why in `files_of`: OpenSSH 10.3p1 reads `-F` with `SSHCONF_USERCONF` and no
  `SSHCONF_CHECKPERM` (`ssh.c`, `process_config_files`), and checks each
  `Include` (`readconf.c`, `oInclude`). `--list-hosts` reads through the same
  reader, so it was right; the manual (`notes_ssh_more.rs`) was wrong to say
  "a file ... that others may change exits 78" of each file.
- The stop at a bad line: `list_hosts::record` turned each 78 of an alias's
  resolve into the run's refusal, so a bad value in one alias's block stopped
  the list, where a usage fault (64) of a block was that alias's `error`.
- `HostName 300.1.1.1`: no name is resolved by a list (nothing connects, and
  this host often cannot resolve at all); OpenSSH takes it too. No defect: the
  manual now says it.

## Done

Draft, 2026-11-23: `list_hosts::records` resolves a host of no alias before
the aliases and stops on its 78; `list_hosts::record` keeps each refusal,
64 or 78, as the alias's `error` (it no longer returns a `Result`; the
picker's `detail` follows). The manual's note under `--list-hosts` is split:
a second note lists which faults stop (78) and which are an alias's `error`,
says that no name is resolved, and that `-F` is not checked as in OpenSSH;
`~/.ssh/config` in FILES (`man/data.rs`) says the same of `-F`. `docs/cli.md`
holds the same table. Test: `ssh_list_hosts`'s
`a_fault_that_each_alias_meets_stops_the_list_and_a_block_s_fault_is_its_error`,
one table of 10 rows (3 Unix-only, for modes). Result: passed (merged and run here 2026-11-24: --test ssh_list_hosts, ssh_args, each; --lib 1257).
`llms-full.txt` written again from the binary: done at the merge.


# T-868: Words of the black-box pass: lines that are not true or not clear, and gaps in the manual

**Source:** T-809's third black-box pass, 2026-11-24 (an agent with the debug binary of `8f5a6ce2`, `podssh man` and README.md alone, no source), finding 7, 8, 13, 14, 15, 16 and 17.
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`PODSSH_RELAY does not apply to node://lab: the pair names its relay` is a refusal the manual never names. `keygen -l -f KEY` on a key with a passphrase shows `no comment` where `ssh-keygen -l` shows its comment. `ssh --policy` goes on at an unmeasured size (69 only for `health`), and the manual does not say. The refusals of `--policy` with `--persist`, `--upgrade` or `--preflight` end "give one", which reads unclear. `podssh help serve` says `unknown subcommand 'help'. Try: podssh health`. `detached stop NAME` for a name that never existed says `(ended)`. `each` says "1 hosts". The footer of an unknown flag speaks of `-o` where none was given. `ssh --bogus-flag` suggests `--log-file`. `ping --direct` with no destination pings the relay unasked.

## Premise

- Seen by the pass, not yet read in the code: the commands and outputs above. The first step reads the code.

## Approach

1. Each line made true and clear, or the manual made to say what the binary does: one commit, the manual's tests (`--lib man`, `man_flag_parity`) and the CLI tests that pin each line, table-driven where lines share a rule.
2. `podssh help VERB` as `VERB --help`, since a user types it.

## Decision

- `-l` takes `FILE.pub` only when it holds the same key as the private file; else the private key's own half.
  Lost: OpenSSH's order alone, which would show the comment of another key, a line that is not true.
- A flag is suggested when it is within 3 edits (case aside, dashes and value off) and fewer than half its
  length, the threshold of `suggest`'s verbs. Lost: a relative bound alone, which `suggest` measured as worse.
- The refusals of two flags that do not go together read "A and B cannot be used together: WHY", from one
  table (`refuse::APART`). The other "give one" lines of the code (`--sudo`/`--su`, `--nodes`/`--net`, and
  the values of `ssh`'s flags) were not named by the pass and stay.
- `podssh help` with no word is `podssh --help`; `help --json` pairs as `--help --json` does.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib man
cargo test -p podssh-cli --lib refuse
cargo test -p podssh-cli --lib suggest
cargo test -p podssh-cli --lib keygen_convert
cargo test -p podssh-cli --test words --test tree --test upgrade --test each
cargo test -p podssh-cli --test detach
```

## Correction

Read in the code, 2026-11-24: the refusal of `PODSSH_RELAY` beside `node://NAME` was named in the notes of
`podssh ssh` ("node://NAME and --exit NAME refuse ... PODSSH_RELAY (78)"), but not in its row of ENVIRONMENT,
where the pass looked. `keygen -l` read the public half of an OpenSSH private key before `FILE.pub`; an
encrypted key keeps its comment in its encrypted part, so the half has none. OpenSSH's `sshkey_load_public`
reads `FILE.pub` first. clap's suggestion is a similarity with no bound of edits: `--log-file` for
`--bogus-flag` is six edits away. The footer's `-o` line was chosen by the verb alone (T-828), never by the
command line.

The item "`ping --direct` with no destination pings the relay unasked" is done in T-865 (the same verb and file,
`crates/podssh-cli/src/ping/mod.rs`), with its `## Decision`: a usage error (64). This entry keeps the others.

## Done

Draft, 2026-11-24 (not built; the main session builds and tests):

- (a) ENVIRONMENT's `PODSSH_RELAY` row names the refusal beside `node://NAME` and `--exit NAME` (78)
  (`man/facts.rs`); pinned by `man::notes::tests::the_manual_says_what_the_third_pass_looked_for`.
- (b) `keygen -l` on a private key takes the comment of `FILE.pub` when it is the same key
  (`keygen_convert.rs`, `half_or_beside`); the manual says so (`notes_keygen.rs`). Table test
  `the_comment_of_l_comes_from_file_pub_when_it_is_the_same_key` (six rows: encrypted and plain, with the
  same, no, or another `FILE.pub`).
- (c) `ssh --policy`'s note says that an unmeasured size goes on, named at -v, and only `health` exits 69
  (`notes_policy.rs`).
- (d) `--policy` beside `--persist`, `--upgrade` or `--preflight`, and `--upgrade` beside `--persist`: one
  table `refuse::APART`, "A and B cannot be used together: WHY"; unit test
  `a_pair_that_does_not_go_together_says_so_first` and four rows of `tests/words.rs`.
- (e) `podssh help VERB` is `podssh VERB --help`, and `podssh help` is `podssh --help` (`tree.rs`); test
  `help_verb_is_verb_help` compares the bytes; `docs/cli.md` says so.
- (f) `detached stop NAME` for a name with no record and no lock says `no run named NAME is known in DIR`
  (69), as `status` does (`detach/control.rs`); a row of `tests/words.rs` and `tests/detach.rs`.
- (g) `each`'s summary and broadcast banner say "1 host" (`each::fan::hosts`); `tests/each.rs`.
- (h) The last line of an unknown flag speaks of `-o` only when the command line gave one (`tree::given_o`,
  `refuse::unknown_flag`); the table in `refuse`'s test and rows of `tests/words.rs`.
- (i) clap's suggestion is kept only when close (`suggest::close_flag`, `clap_error::close_suggestion`);
  table test `a_flag_is_suggested_only_when_it_is_close`; `ssh --bogus-flag` names `podssh ssh --help`.
 
- `ping --direct` with no destination is not here: another draft owns `podssh ping` (T-865's area), and
  that item goes with it; this entry closes when that draft is merged.

Merged and run here (2026-11-24, Linux, Rust 1.100): podssh-cli `--lib` 1261 (the unit tables of `refuse`, `suggest`,
`keygen_convert` and the manual among them); `--test words` 2, `tree` 14, `upgrade` 6, `each` 4, `detach` 9, `man_flag_parity`
and `man_json`; `llms-full.txt` written again; clippy and fmt clean. With T-865's ping item, each item of this entry is done.

# T-965: A write of the output that fails is passed over with exit 0

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`keygen -y > /dev/full`, `keygen -Y sign ... > /dev/full`, `man doctor > /dev/full`, `status > /dev/full`, `doctor
--tier [--json] > /dev/full`, `config import ... > /dev/full` and `keygen -l >&-` each lost their output and exited
0, with no line.

## Premise

- Read, at `07d7d9b`: each of these commands writes its answer with `let _ = writeln!(out, ...)`, so a write's error
  is dropped; line 441 of `crates/podssh-cli/src/dispatch.rs` hands them the process's stdout.
- Read: Rust's runtime opens /dev/null on a stdout that was closed before `main` (`sanitize_standard_fds` of the
  standard library on Unix), for reading and writing, so a write to a closed stdout succeeds and nothing is lost in
  the program's sight.
- Read: podssh had no exit code for an output that could not be written; `node --print-unit` used 73
  (`crates/podssh-cli/src/node_install/print.rs:35`, its line before it), and a closed pipe (`| head`) is no failure
  there and in `job follow`.

## Approach

1. One helper, `crate::output::deliver` (`crates/podssh-cli/src/output.rs:142`): the command writes to a checked
   stdout, whose first failure is kept and fails each later write at once; at the end it flushes, and a failure is
   one line, `podssh VERB: the output could not be written: WHY`, with 74 (`EX_IOERR`) where the command would exit
   0; a command that failed first keeps its code; a broken pipe is no failure. Dispatch runs `keygen`, `doctor`,
   `man`, `status`, `config`, `agent` and `update` through it.
2. A stdout closed at the start is not told apart: see the Decision.
3. EXIT STATUS gets a row of 74, and `docs/cli.md` ("Exit codes") its rule.

## Decision

74, sysexits' `EX_IOERR`, which no class of pod-core gives (`each_sysexits_value_is_pod_core_s_where_a_class_has_it`
holds that): an output that cannot be written is neither a destination that cannot be made (73) nor a fault of
podssh (70). Lost: 73, which `node --print-unit` keeps for now (that file is of the node's area; one line moves it
to `deliver` later). A stdout closed at the start (`>&-`) is not told apart. The draft read it by its mode (descriptor 1 is /dev/null
opened for reading and writing, as Rust's runtime opens it there) and failed each write of every command; the merge
dropped that, because a daemon, systemd's `StandardOutput=null` and `--detach`'s own child
(`crates/podssh-cli/src/detach/child.rs:340`) each open /dev/null so for a stdout meant to be thrown away, so that each
write of a detached run would fail. Lost: that check; `keygen -l >&-` stays exit 0 with
its output lost, as in OpenSSH's `ssh-keygen`.
Asked of podcrates (a COORD issue for the lead): a class of pod-core for an output that could not be written.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib output::
cargo test -p podssh-cli --lib exitmap
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --test output_full
```

The table of `output::tests`: each failure kind and the command's code, the line said once with no `(os error N)`;
on Linux, `man doctor`, `keygen -l` and `keygen -y` to /dev/full give 74 and the line, and a reader that takes one byte of `man` leaves 0 and no line.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: new `crates/podssh-cli/src/output.rs`, `crates/podssh-cli/src/lib.rs`, `crates/podssh-cli/src/dispatch.rs`,
  `crates/podssh-cli/src/dispatch/command.rs`, `crates/podssh-cli/src/exitmap.rs`, `crates/podssh-cli/src/exitmap_tests.rs`,
  `crates/podssh-cli/src/man/data.rs`, new `crates/podssh-cli/tests/output_full.rs`, `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again. The merge dropped the draft's reading of a stdout closed at the start (see the Decision): `--detach`'s child opens /dev/null for reading and writing, so each write of a detached run would have failed with it. `cargo test -p podssh-cli --test output_full`: 1 passed.


# T-966: A key, a certificate or a signature file is read with no bound

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`keygen -l -f /dev/zero` (and `-L`, `-s /dev/zero`, `-Y verify -s /dev/zero`) grew to gigabytes of memory.

## Premise

- Read, at `07d7d9b`: each reader of `keygen` (`keygen_convert`, `keygen_cert`, `keygen_change`, `keygen_sign`,
  `keygen_tpm`) and `podssh_ssh::key_file::load` and `keygen::read_key_file` read the whole file with
  `std::fs::read_to_string` or `std::fs::read`.
- Read: the reader of `known_hosts` takes 16 MiB at most (`crates/podssh-ssh/src/known_hosts.rs:25`).

## Approach

`podssh_ssh::key_text` (`crates/podssh-ssh/src/key_text.rs:15`): 1 MiB at most, read with `take`, and a larger file
refused ("it is larger than 1 MiB, which no key, certificate or signature is"); text that is not UTF-8 refused as no
key file. Each reader of a key, a certificate or a signature takes it (`read`, `read_text`, `text_of`,
`bytes_of`), and so do `key_file::load` and `keygen::read_key_file`. The file of allowed signers and the data that
`-Y sign` signs keep their readers: neither is a key.

## Decision

1 MiB: an RSA key of 16384 bits is under 13 KiB, a certificate with many principals a few KiB, so the bound refuses
no real file and stops a device or a wrong file at once. Lost: nothing a user has.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib key_text
cargo test -p podssh-cli --test keygen
```

`key_text`'s table: a small file, one of 1 MiB exactly, one past it and bytes that are not text; /dev/zero is
refused at the bound. The binary: `-l`, `-y` and `-L` of a file of 1 MiB and a byte exit 1 with the line.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: new `crates/podssh-ssh/src/key_text.rs`, `crates/podssh-ssh/src/lib.rs`, `crates/podssh-ssh/src/key_file.rs`,
  `crates/podssh-ssh/src/keygen.rs`, `crates/podssh-cli/src/keygen_convert.rs`, `crates/podssh-cli/src/keygen_cert.rs`,
  `crates/podssh-cli/src/keygen_change.rs`, `crates/podssh-cli/src/keygen_tpm.rs`, `crates/podssh-cli/src/keygen_sign.rs`
  and new `crates/podssh-cli/src/keygen_signer.rs` (the key that signs, moved out of `keygen_sign.rs` at its 500
  lines), `crates/podssh-cli/tests/keygen.rs`, the manual's notes of keygen, `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again.


# T-967: `update --version` of a release before the move fails with the hint of Sigstore's roots

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh update --version TAG` installs no older release: the check wants the leaf of PodUtils/podssh's workflow at
the tag, and each release through `v1.1.0-beta.3` was signed under the repository's old name. The failure ends with
"If Sigstore changed its roots, download the release by hand", which is not the cause.

## Premise

- Read: `crates/podssh-cli/src/update/mod.rs:286` (the last release before the move) and T-683's Decision: "No
  bridge release and no second signer" (the operator, 2026-11-05).
- Read: pod-release (PodUtils/podcrates:crates/pod-release/src/update.rs at `v0.85.0`) makes the identity from the
  repository that it downloads from (`Source::identity`), and adds the hint of Sigstore's roots to each refusal of
  the signature.

## Approach

1. podssh's part, now: a refusal of a release through `v1.1.0-beta.3` whose cause names this build's identity is
   said as it is (`moved`, `crates/podssh-cli/src/update/mod.rs:291`): the release was signed under the repository's
   old name, before it moved, this build takes only PodUtils/podssh's signature, and its page; with no hint of the
   roots. 65 as before.
2. The operator's question (a change of T-683's ruling): should this build take the old signer for the tags through
   `v1.1.0-beta.3`, and only those? If yes, the ask of podcrates below, then a table of accepted identities here.
3. Asked of podcrates (a COORD issue `(to podcrates)` for the lead): `Source` of pod-release with a list of former
   signers, each a repository and the last tag that it signed, which `signed` accepts for those tags while the files
   still come from the current repository; and the hint of Sigstore's roots only when the chain fails, not when the
   identity differs.

## Decision

podssh does not take the old signer on its own: T-683's Decision is a ruling of the operator (no second signer), so
the change is the operator's (AGENTS.md, "When you need a decision"). Recommendation for the operator: take it, for
the tags through `v1.1.0-beta.3` alone, from the files of PodUtils/podssh, never through the old name's URLs (a
repository that took the old name could serve its own files). Lost meanwhile: an update to a release before the
move; the line says how to download one by hand. Considered and lost: the old repository's URLs in place of the new
(GitHub's redirect is a time's; the files would come from whoever holds the name next).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test update
```

`this_build_takes_the_leaf_of_podutils_alone`: a leaf of the old name at `v1.0.0-beta.3` is still refused, and its
line says the release was signed under the repository's old name, with its page and no hint of Sigstore's roots.

## Correction

Drafted 2026-11-25 by a drafting agent.

- Changed: `crates/podssh-cli/src/update/mod.rs`, `crates/podssh-cli/tests/update.rs`, the manual's notes of update,
  `docs/cli.md`.
- Waits: the operator's answer to the question of the Approach, and pod-release's list of former signers.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again. The true line for a release signed under the former name is in; accepting that signer waits for the owner's ruling (`TODO/PROGRESS.md`, "Questions for the operator") and pod-release's list of former signers (COORD-153, #363).

2026-11-27: podcrates `v0.86.0` (PodUtils/podcrates@T-1411) delivered `Source::former` and limited the Sigstore roots hint to `Unverified::Chain`. `moved` (`crates/podssh-cli/src/update/mod.rs:291`) still finds `"; nothing was replaced"`, `Source::former` stays empty until the owner rules, and `crates/podssh-cli/tests/update.rs` (18 passed) verifies both `Unverified::Bundle` (no roots hint) and `Unverified::Chain` (`"download the release by hand"`).

## Done

Done 2026-12-09 by the owner's ruling "No legacy baggage before stable" (`docs/decisions.md`): this build accepts no
former signer. `update --version` of a tag before the move stays refused with the line that says it was signed under
the repository's former name, with its page and no hint of Sigstore's roots, as `this_build_takes_the_leaf_of_podutils_alone`
pins (`cargo test -p podssh-cli --test update`). Nothing else changes.

# T-968: `update` takes a stray word

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh update extra --check` ran the check and exited 0; the help listed `[ARGS]...`.

## Premise

- Read, at `07d7d9b`: `positionals::add` gave each verb with no row of its own the positional `args` of any number
  (its last arm, `crates/podssh-cli/src/positionals.rs` at that commit); `update` had none, and `UpdateArgs` read no
  `args`.

## Approach

`update` takes no positional (`crates/podssh-cli/src/positionals.rs:315`), as `doctor`: clap refuses a stray word,
which dispatch makes a usage error (64), and the help lists no `[ARGS]`.

## Decision

A refusal, as each verb that takes no word refuses one. Lost: nothing; `update` reads no word.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test update_offline
cargo test -p podssh-cli --test man_flag_parity --test man_page
```

`update extra --check` and `update --check extra` exit 64 and name the word, with nothing on stdout.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `crates/podssh-cli/src/positionals.rs`, `crates/podssh-cli/tests/update_offline.rs`, the manual's notes of
  update, `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again.


# T-970: `keygen`'s files: an empty `-f`, a lone `FILE.pub` replaced, and `.pub` under a umask

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`keygen -f ''` printed "Generating..." and then failed. `keygen -f only -N ''` replaced an existing `only.pub` where
`only` did not exist, though "a new key never replaces a file that exists". Under umask 077 `keygen` wrote
`FILE.pub` as 0600, though the manual says that others may read it; `-s` wrote its certificate 0644.

## Premise

- Read, at `07d7d9b`: `generate` checked that `path` exists, not `FILE.pub`; `write_public`
  (`crates/podssh-ssh/src/keygen.rs`) removes a `FILE.pub` before it writes one, for `-c`'s sake.
- Read: `create_new_public` (`crates/podssh-relay/src/cache.rs:285`) opens with mode 0644, which the umask masks.

## Approach

1. An empty `-f` is a usage error (64) before any line (`crates/podssh-cli/src/keygen.rs:150`).
2. A new key is refused when `FILE` or `FILE.pub` exists, a link too, before any question
   (`crates/podssh-cli/src/keygen.rs:326`).
3. `create_new_public` sets the mode 0644 again once the file is open, so the umask leaves it as the manual says.
   `FILE.old` of `-R` and `-H` keeps the original's mode, as the manual says already.

## Decision

The mode is set, not the umask documented: the manual and OpenSSH's own `.pub` (0644) agree, and `-s` already writes
its certificate 0644 under any umask. Lost: a user's umask that wants `.pub` closed; `chmod` does it after.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test keygen
```

`a_lone_public_file_blocks_a_new_key_and_an_empty_file_is_refused`: a lone `only.pub` stays and no key is made (1);
`-f ''` is 64 with nothing on stdout; under `umask 077` the new key is 0600 and its `.pub` 0644.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `crates/podssh-cli/src/keygen.rs`, `crates/podssh-relay/src/cache.rs`, `crates/podssh-cli/tests/keygen.rs`,
  the manual's notes of keygen, `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again.


# T-971: `keygen`'s lines: `-U` with no agent, `-p`'s hint, and `-q` with `-R` and `-H`

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`keygen -U -f k1 -Y sign ...` with no agent said "the agent does not hold the key of -f", where `-s -U` says that no
agent runs. `keygen -p` with no terminal and no `SSH_ASKPASS` hinted "use -N ''" alone, for a new key. `keygen -q
-R` and `-q -H` still printed "kh updated." and "Original contents retained as kh.old".

## Premise

- Read, at `07d7d9b`: `agent_has` of `keygen_sign.rs` read "no agent" and "an agent without the key" as one false;
  `podssh_ssh::keys::agent_keys` gives an empty list when no agent runs.
- Read, at `07d7d9b`: `ask_new_passphrase` named `-N ''` for a key without one, for `-p` too.
- Read, at `07d7d9b`: `remove` and `hash` of `keygen_hosts.rs` printed both lines whatever `-q` said.

## Approach

1. `podssh_ssh::keys::held_keys` (`crates/podssh-ssh/src/keys.rs:381`): the agent's keys, `None` when none runs;
   `agent_holds` and `not_held` (`crates/podssh-cli/src/keygen_signer.rs:130`) say "-U signs with the agent alone,
   and no agent runs: SSH_AUTH_SOCK names none", as `-s -U`.
2. `ask_new_passphrase` takes the hint of its caller: `-p`'s names `-N ''` and `-P ''`
   (`crates/podssh-cli/src/keygen.rs:415`).
3. `-q` prints nothing but a failure for `-R` and `-H`; `-H`'s warning that `FILE.old` holds the names stays, on
   stderr (`crates/podssh-cli/src/keygen_hosts.rs:129`).

## Decision

`-H`'s warning stays under `-q`: it says that a file now holds the names that the user asked to hide, a fact that a
quiet run must not lose. Lost: a fully silent `-q -H`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test keygen --test keygen_known_hosts
cargo test -p podssh-cli --test agent_cli
```

`-q -R` prints nothing and changes the file; `-q -H` prints nothing on stdout and no "updated."; `-p` with nothing to
ask on names `-N ''` and `-P ''`; `-Y sign -U` with no `SSH_AUTH_SOCK` says that no agent runs.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `crates/podssh-ssh/src/keys.rs`, `crates/podssh-cli/src/keygen_signer.rs`, `crates/podssh-cli/src/keygen.rs`,
  `crates/podssh-cli/src/keygen_sk.rs`, `crates/podssh-cli/src/keygen_change.rs`, `crates/podssh-cli/src/keygen_hosts.rs`,
  `crates/podssh-cli/tests/keygen.rs`, `crates/podssh-cli/tests/keygen_known_hosts.rs`,
  `crates/podssh-cli/tests/agent_cli.rs`, the manual's notes of keygen, `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again. `-U` whose agent does not answer says "no agent answers at SSH_AUTH_SOCK (PATH)", not the client library's words; `tests/keygen_sign.rs` holds that for whatever agent the environment names.


# T-972: `doctor`'s flags: `--tier` passes others over, `--h2-shape` names the variable, a bad `--hop` runs

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`doctor --tier` passed over `--hop`, `--policy` and `--dns-zone` in silence. `doctor --h2-shape bogus` named the
variable `PODSSH_H2_SHAPE` for the flag, and a bad word of the variable was 64 where the manual's table gives 78 for
a variable. `doctor --hop 'bad host!:22'` ran nine tries and failed, where a bad port is a usage error.

## Premise

- Read: `crates/podssh-cli/src/doctor/mod.rs:267` returns the tier before the hop's section.
- Read: `podssh_ws::h2_road::choose` words its refusal with `SHAPE_ENV` for both; `crates/podssh-cli/src/h2_choice.rs:46`
  (64 at `07d7d9b`).
- Read, at `07d7d9b`: doctor checked a hop with `parse_hop` alone, whose host rule refuses only an empty name and a
  leading `-`.

## Approach

1. `--tier` with `--hop`, `--policy`, `--dns-zone` or `--dns-server` is a usage error (64), before any probe
   (`crates/podssh-cli/src/doctor/mod.rs:155`).
2. A word of `--h2-shape` is 64 and its line names the flag (`crates/podssh-cli/src/h2_choice.rs:27`); a word of
   `PODSSH_H2_SHAPE` is 78 and names the variable.
3. A hop whose host no direct dial takes (`podssh_ws::names::check_direct_target`, as `podssh ssh --direct` checks it)
   is 64 (`crates/podssh-cli/src/doctor/mod.rs:146`).

## Decision

Refused, not documented: a flag that changes nothing is the kind of silent drop that the exit codes forbid (a usage
error is 64, `docs/cli.md`, "Exit codes"). The same fault of `--early-data` (its line names
`PODSSH_VLESS_EARLY_DATA`, `crates/podssh-cli/src/vless/mod.rs:164`) is of the VLESS road, another area; it is left
for that area's next entry and named here so that nobody finds it again.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test doctor_hop
cargo test -p podssh-cli --lib dispatch::
```

`a_flag_that_cannot_be_used_is_refused_before_any_probe`: each case 64 with its line and nothing on stdout, no
`PODSSH_H2_SHAPE` in a line of the flag; `PODSSH_H2_SHAPE=bogus doctor --tier` is 78 with the variable named.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `crates/podssh-cli/src/doctor/mod.rs`, `crates/podssh-cli/src/h2_choice.rs`,
  `crates/podssh-cli/src/dispatch/tests.rs` (its assertion of the variable's name for the flag, which pinned the
  defect), `crates/podssh-cli/src/flags/relay.rs` (the help of `--hop` and `--tier`),
  `crates/podssh-cli/src/man/notes_doctor.rs`, `crates/podssh-cli/tests/doctor_hop.rs`, `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again.


# T-973: `config import`'s formats: the help names one, and MobaXterm's reader takes any file

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`config import --help` listed only `ansible` as FORMAT. `config import mobaxterm` of a file that is not MobaXterm's
exited 0 with 0 hosts, where the readers of Remmina and mRemoteNG exit 65.

## Premise

- Read, at `07d7d9b`: the positional's help of `config` said "the format, ansible (an INI inventory)", and the
  refusal of another word named the five in its own text.
- Read, at `07d7d9b`: MobaXterm's reader read sections and passed over a file with none; PuTTY's reader of a Unix
  session file took any text as a session.

## Approach

1. One table, `config_import::FORMATS` (`crates/podssh-cli/src/config_import/mod.rs:48`), each format with what it
   reads: the help (`formats_help`, `crates/podssh-cli/src/positionals.rs:298`) and the refusal of another word
   (`format_names`) take it.
2. MobaXterm's reader refuses a file with no `[Bookmarks]` section (65,
   `crates/podssh-cli/src/config_import/mobaxterm.rs:71`); PuTTY's a session file with no `key=value` line.

## Decision

PuTTY's reader is held to the same rule, as the finding's class is "a file of another program is taken": a session
file of PuTTY on Unix always has many `key=value` lines. Lost: nothing real.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test config_import
cargo test -p podssh-cli --test man_flag_parity --test man_page
```

The help names each format of the table; each reader but Ansible's refuses a line of words on stdin (65) with
nothing on stdout; the real exports still read.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `crates/podssh-cli/src/config_import/mod.rs`, `crates/podssh-cli/src/config_import/mobaxterm.rs`,
  `crates/podssh-cli/src/config_import/putty.rs`, `crates/podssh-cli/src/positionals.rs`,
  `crates/podssh-cli/tests/config_import.rs`, `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again. The help of `import` is one sentence for each format, as the manual's sentences hold 25 words at most.


# T-974: A library's words in a line of `keygen`, `agent` and `status`

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Lines carried a library's text: "Base64 decoding error: invalid length at 160" (`keygen -y` of a cut key),
"SshKey: length invalid", "stream did not contain valid UTF-8"; and `podssh status ''` said `podssh status: : "": no
host`, with two colons.

## Premise

- Read: russh's errors say the library's name first (`vendor/russh/src/keys/mod.rs:154`, "Base64 decoding error",
  and "SshKey: ..."); `keygen`'s readers printed them as they came.
- Read, at `07d7d9b`: `destination` of `status.rs` put `TEXT: ` before the refusal of `parse_hop`, which names the
  word itself (`crates/podssh-cli/src/ssh/hop.rs:106`).

## Approach

1. `podssh_ssh::key_text::why` (`crates/podssh-ssh/src/key_text.rs:173`): one table of a library's marks and
   podssh's words ("its base64 text is cut or damaged", "a length inside it is wrong: the file is cut or damaged",
   "it is not text, as a key file is"), else the text without the library's name. `keygen`'s readers of a key
   take it; a file that is not UTF-8 is refused by `key_text` itself (T-966).
2. `status` takes `parse_hop`'s refusal as it is (`crates/podssh-cli/src/status.rs:261`).
3. "SshKey: length invalid" of `agent list` was T-963's malformed blob; its line now names the lock or the error.

## Decision

A table of marks, not a match of each error's type: russh wraps the errors of five crates, and their texts are what
a user saw. A row's mark that a library changes falls back to the text without the library's name.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --lib key_text
cargo test -p podssh-cli --test keygen --test status
```

`a_library_s_error_is_said_in_podssh_s_words`: each row; `-y` of a cut key names no library and no `(os error N)`;
`status ''` says `podssh status: "": no host`.

## Done

Drafted 2026-11-25 by a drafting agent.

- Changed: `crates/podssh-ssh/src/key_text.rs`, `crates/podssh-ssh/src/keygen.rs`, `crates/podssh-cli/src/keygen_convert.rs`,
  `crates/podssh-cli/src/keygen_change.rs`, `crates/podssh-cli/src/keygen_signer.rs`, `crates/podssh-cli/src/status.rs`,
  `crates/podssh-cli/tests/keygen.rs`, `crates/podssh-cli/tests/status.rs`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-relay -p podssh-cli --no-fail-fast` 374 binaries passed after the merge's repairs (below); `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`; `llms.txt` and `llms-full.txt` made again.


# T-975: A pager that fails leaves `podssh man` with no output and exit 0

**Source:** the black-box pass of 2026-11-25 (the binary and the documents only).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`PAGER=false podssh man man` on a terminal printed nothing and exited 0.

## Premise

- Read: `crates/podssh-cli/src/pager.rs:17` hands the text to `pod_manual::pager::show_with` (PodUtils/podcrates:crates/pod-manual/src/pager.rs
  at `v0.85.0`): its `run_program` returns `Ok` once the program started, whatever
  its exit, and `show_with` falls back to its own pager only when the program did not start.

## Approach

1. Asked of podcrates (a COORD issue `(to podcrates)` for the lead): `run_program` gives the program's exit status,
   and `show_with` reports a program that ended not 0 before it read the whole text, and writes the text with no
   pager then, saying so on stderr.
2. podssh's part once the crate has it: `podssh man` says "the pager PAGER failed (exit N); the manual follows
   without it" and writes the manual; its exit stays 0, as the manual was shown.

## Decision

The manual is printed with no pager and a line, not a failure: the user asked for the manual, and a pager that a
setting names wrongly should not hide it. A copy of the crate's `run_program` here, to read the status now, would be
a second copy beside the crate (AGENTS.md, "Shared code first"), so podssh waits for the crate. Lost meanwhile:
nothing new; the defect stays until podcrates' release.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib man::
```

Once the crate has it: with `PAGER=false` and a terminal (`scripts/interop-pty.py`), the manual is written and the
line names the pager; with a pager that reads it all and ends 0, nothing is said.

## Correction

Drafted 2026-11-25 by a drafting agent; no code: the change is pod-manual's (the ask above), asked as COORD-153 (#363).

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0): podcrates `v0.86.0` (PodUtils/podcrates@T-1412, COORD-153 #363)
updated `pod_manual::pager::run_program` and `show_with` so a pager program that fails before reading all text
(`PAGER=false`) writes its error line to stderr (`The pager ... failed (exit N). The text follows with no pager.`) and
prints the text unpaged. `crates/podssh-cli/src/pager.rs` delegates `show` to `pod_manual::pager::show_with` and
re-exports `Paged` and `status_words`; `crates/podssh-cli/src/man/mod.rs` adds
`a_pager_that_fails_says_so_and_writes_the_manual_without_it` covering `PAGER=false` and a pager that reads all input
and exits 0 (`cargo test --locked -p podssh-cli --lib man::`: 120 passed across the `v0.86.0` CLI lib suite; clippy and
rustfmt clean).

# T-979: `ssh -f`: a command's first output reaches the caller's stdout, not the log

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh ssh -f HOST 'echo out-to-log; sleep 120'` wrote `out-to-log` on the caller's stdout, and the run's log stayed
empty; later output went to the log. The manual says that a detached run's output goes to the log.

## Premise

- Read, at `07d7d9b`: the detached child leaves the caller's streams at ready, which a thread found by reading the
  run's phase each 50 ms (line 85 of `crates/podssh-cli/src/detach/mod.rs`); the parent copies each line that comes
  before the line of ready to its own stdout (line 193 of the same file). So a command's output that came in those
  50 ms went to the caller.
- Read: the phase reaches `Requested` in the task that sends the request, before it goes
  (`crates/podssh-ssh/src/session.rs:130`).

## Approach

1. `podssh_ssh::retry::on_request(hook)`: a hook that runs once, in that task, when the run first reaches
   `Requested`, before the request goes.
2. `detach::when_requested` sets the hook to the child's ready step, so the streams go to the log before any byte of
   the command can come; the thread that reads the phase stays as a second path, and the step runs once.

## Decision

The step moves to the one place that comes before the request, not a shorter poll: any wait leaves a window. The
hook is a plain `fn()` set once, so `podssh-ssh` keeps no state of the detached run. The code is in the detach
module (and one hook of `podssh-ssh`), not in the SSH client's own flags, so it is this area's. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test detach
```

A live check: `podssh ssh -f HOST 'echo out; sleep 30'` writes nothing on stdout, and the log holds `out`.

## Done

Drafted 2026-11-25 (a worker's draft, not built): `on_request` in `crates/podssh-ssh/src/retry.rs`, the hook in
`when_requested` (`crates/podssh-cli/src/detach/mod.rs`). A test of the binary that reads the log of a detached run
against the test's server waits for the lead.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. Live, against this host's sshd: `ssh -f 'echo out-to-log; sleep 3'` printed nothing on the caller's stdout, and its log held `out-to-log`. The planted run waits for T-251.


# T-980: `podssh mcp` gives no answer to a message with an id and no method

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A line `{"jsonrpc":"2.0","id":1}` got no reply: the client waits for an answer that never comes. JSON-RPC 2.0 answers
a message that is neither a request nor a response with -32600, Invalid Request.

## Premise

- Read, at `07d7d9b`: each message with no `method` was taken for a response of the client and got nothing (line 87
  of `crates/podssh-cli/src/mcp/protocol.rs`).

## Approach

A message with no `method` and neither `result` nor `error` gets -32600 with its id when it has a valid one; a
response still gets nothing. Rows of the table test of bad lines.

## Decision

Lost: nothing; this server sends no request, so no response of the client is awaited.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib mcp::protocol
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `crates/podssh-cli/src/mcp/protocol.rs`, the rows in
`crates/podssh-cli/src/mcp/protocol_tests.rs`, the manual's note (`crates/podssh-cli/src/man/notes_mcp.rs`) and
`docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-984: `podssh play` takes a time below 0, and says nothing of a time that goes back

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

An event of a time below 0 played as if it were 0, and an event earlier than the one before it played with a wait
counted from it, which the manual did not say.

## Premise

- Read, at `07d7d9b`: the gap of each event is `(at - last).max(0.0)`, and `last` takes each event's time (line 69 of
  `crates/podssh-cli/src/play.rs`).

## Approach

1. A time below 0 is a bad line: `FILE:LINE: a time below 0 (T)`, exit 1, as a line that is no event.
2. An event before the latest plays at once, and the clock goes on from the latest, as asciinema's player waits only
   for a later time; the manual and `docs/cli.md` say so.
3. A table-driven test of the three cases.

## Decision

asciinema 2's player sleeps only while an event's time is ahead of the clock, so an earlier event plays at once; podssh
does the same and documents it, rather than refuse files that other tools play. A time below 0 has no meaning in
asciicast v2 and is refused. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib play
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `crates/podssh-cli/src/play.rs` and its test
`a_time_below_0_is_refused_and_one_out_of_order_plays_at_once`, the manual's note
(`crates/podssh-cli/src/man/notes_play.rs`) and `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-985: `mcp --client-config` does not keep the flags in the order typed

**Source:** the sixth black-box pass (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The printed entry's `args` gave the flags in a fixed order of their kinds, not the order the user typed them, so
the entry did not read as the command line that made it.

## Premise

- Read, at `07d7d9b`: `arguments` writes each kind in turn (line 29 of `crates/podssh-cli/src/mcp/client_config.rs`).

## Approach

1. `McpArgs::typed`: the id of each flag of a server, once for each time, in the order of clap's indices.
2. `arguments` follows it, each value of a kind in its own order, and appends what the order did not name, so that no
   flag is lost; with no order (a caller that builds `McpArgs` by hand) it keeps the fixed order.
3. A unit table and a test of the binary that reads the entry back.

## Decision

Lost: nothing; the server reads the flags in any order.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib mcp::client_config
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test mcp_client_config
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `typed` and `from_matches` in `crates/podssh-cli/src/mcp/mod.rs`,
`arguments` in `crates/podssh-cli/src/mcp/client_config.rs` and its test, the binary test
`the_entry_keeps_the_flags_in_the_order_typed`, the manual's note and `docs/cli.md`.

Merged 2026-11-25 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 309 binaries passed, and the lib (1374) once a note of mcp named no code as a flag and `llms-full.txt` was made again; `cargo clippy --locked --all-targets -- -D warnings` clean, also for `x86_64-pc-windows-gnu`. The planted run waits for T-251.


# T-987: `node --print-unit` exits 73 when its stdout write fails, where an output that cannot be written is 74

**Source:** T-965's helper read against `podssh node NAME TARGET --print-unit >/dev/full` (2026-11-25).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-965 made 74 (`EX_IOERR`) the exit of a command whose answer is its stdout and whose write failed, with one line
`podssh VERB: the output could not be written: WHY`, through one helper (`crate::output::deliver`). `podssh node
--print-unit` (and `podssh serve --print-unit`, which shares its writer) kept a check of its own: a failed write was
said as `stdout: WHY` and exited 73 (`EX_CANTCREAT`), the code of a file that cannot be made. A script that tests for 74
after a print of a unit sees another code, and the manual's EXIT STATUS row of 74 did not name the command.

## Premise

- Read, at `ec33fd8`: `say` of `crates/podssh-cli/src/node_install/print.rs` wrote the unit with `write_all` and gave
  `Refusal { code: EX_CANTCREAT }` for a failed write, the one line `stdout: WHY`.
- Read: `deliver` of `crates/podssh-cli/src/output.rs` is the helper that every other command of the kind uses: it keeps
  the first failure, says it once, gives 74 where the command's code was 0, and leaves a closed pipe (`| head`) with no
  failure.
- Read: the row of 74 of `crates/podssh-cli/src/man/data.rs` names `keygen`, `doctor`, `man`, `status`, `config`,
  `agent` and `update` only; `docs/cli.md` says the same.

## Approach

1. `say` of `node_install/print.rs` runs through `crate::output::deliver(verb, out, err, ...)`: the unit is written
   inside the closure, the closure gives 0 (or the refusal's own code for a refusal), and the helper turns a failed
   write into 74 with the line `podssh node: the output could not be written: WHY` (`serve` for serve).
2. The manual's row of 74 names `podssh node --print-unit` and `podssh serve --print-unit`, in sentences of at most 25
   words; `llms-full.txt` takes the same words, and `docs/cli.md` the same list.
3. Tests: the row's words in `exit_status_names_the_codes_of_agent_and_of_an_output_that_failed`
   (`crates/podssh-cli/src/man/notes_tests.rs`), and two cases of `each_command_says_that_its_output_could_not_be_written`
   (`crates/podssh-cli/tests/output_full.rs`: `node lab 127.0.0.1:22 --print-unit` and a `serve lab` of the same
   flags, each to `/dev/full`: 74 and the line).

## Decision

Lost: 73 for this command alone; one code for each output that cannot be written is what a script can test, and the
same line form is what T-965 documented.
`serve --print-unit` goes with `node`: they share one writer, and two codes for one fault would be a new defect.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib notes_tests
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test output_full
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test node_install
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `say` in `crates/podssh-cli/src/node_install/print.rs` (the
`EX_CANTCREAT` import is gone with it), the row of 74 in `crates/podssh-cli/src/man/data.rs` and in `llms-full.txt`
(wrapped by hand at the width of the file), the list of `docs/cli.md`, the test of the row and the two cases of the
binary test.

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-cli --no-fail-fast` 264 binaries passed; clippy clean, also for `x86_64-pc-windows-gnu`. Live: `podssh node lab 127.0.0.1:22 --print-unit > /dev/full` says "the output could not be written: No space left on device" and exits 74. The planted run waits for T-251.


# T-988: A bad word of `--early-data` is said with the variable's name

**Source:** T-972's fix of `--h2-shape` read against `--early-data` (2026-11-25): `podssh doctor --vless FILE --early-data
2rtt` and `podssh ssh --vless FILE --early-data 2rtt`.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-972 made each refusal name the source of the word: a word of `--h2-shape` is refused with 64 and names the flag, a
word of `PODSSH_H2_SHAPE` is 78 and names the variable. `--early-data` does the same work with one check
(`early_word`), which always names `PODSSH_VLESS_EARLY_DATA`; a user who typed the flag reads a line about a variable
that was never set: "PODSSH_VLESS_EARLY_DATA: 0rtt, 1rtt or off, not 2rtt".

## Premise

- Read: `early_word` of `crates/podssh-cli/src/vless/mod.rs` builds both of its refusals with `EARLY_ENV`, and its
  callers for the flag (`crates/podssh-cli/src/ssh/servers.rs`, `crates/podssh-cli/src/vless/pipe.rs` and
  `crates/podssh-cli/src/doctor/mod.rs`) passed the text on unchanged, with 64.
- Read: `crates/podssh-cli/src/h2_choice.rs` is T-972's way: the flag's refusal takes `replacen` of the variable's name
  for the flag's, and the variable's own words are read apart, with 78.
- Read: `early_from` of `crates/podssh-cli/src/vless/mod.rs` gives the flag's word to `early_of`, which names the
  variable too (the second check, at the dial, which a word of the flag no longer reaches).

## Approach

1. `early_flag_word(word)`: `early_word` with the variable's name replaced by `--early-data`; the three callers of the
   flag use it. `early_from(Some(word))` says the flag's name by the same replacement. The variable's checks
   (`early_from_env`, doctor's second branch with 78) stay as they are.
2. A table test of both sources and both words (`a_refused_word_names_the_flag_or_the_variable_it_came_from` in
   `crates/podssh-cli/src/vless/mod.rs`), and the doctor table of T-972 (`crates/podssh-cli/tests/doctor_hop.rs`)
   takes the flag's two words (64, no variable named) and the variable's (78, no flag named).
3. `docs/cli.md` says that the flag's refusal is 64 in its name, and the variable's 78 in its name.

## Decision

Lost: one text for both sources (the old words, which named a source that the user did not use); a new error type
that carries its source (a replacement of the one word that differs is what T-972 chose and is enough for a message
of one line).

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib vless::tests
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test doctor_hop
```

## Done

Drafted 2026-11-25 (a worker's draft, not built): `early_flag_word` and `flag_words` in
`crates/podssh-cli/src/vless/mod.rs` (and `early_from`'s flag branch), the three callers, the table test, two rows and
the variable's case in `crates/podssh-cli/tests/doctor_hop.rs`, and the paragraph of `docs/cli.md`.

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-cli --no-fail-fast` 264 binaries passed; clippy clean, also for `x86_64-pc-windows-gnu`. Live: `podssh ssh --early-data 2rtt --vless x.list h` says "--early-data: 0rtt, 1rtt or off, not 2rtt" (64) before the file is read. The planted run waits for T-251.


# T-1005: `config import mremoteng` of a file that is not XML says the parser's words

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh config import mremoteng FILE` of a file that is not XML said "unknown token at 1:1", roxmltree's text.

## Premise

- Read, at `58a21c1`: the parser's error is shown by its `Display` (line 30 of
  `crates/podssh-cli/src/config_import/mremoteng.rs`), which was in `NOT_IO` of
  `crates/podssh-cli/tests/io_error_lines.rs`.

## Approach

`mremoteng::not_xml`: "not well-formed XML at line R, column C, so not mRemoteNG's connections" from the error's
position; its own words for a file with no element, one that ends early, a DTD, and one past the parser's bounds. A
table-driven test; the line leaves `NOT_IO`, as it shows no error value any more.

## Decision

The position, not the parser's name of the fault: a user finds the line, and the name is the crate's. Lost: the name
of the fault (an unknown token, a bad attribute).

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib config_import::mremoteng
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test io_error_lines
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1006: A record of `detached` that cannot be read is listed as ended, and its status says it is not known

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

With a garbage `broken.json` beside `broken.lock`, `detached list` showed "broken ended - -", and `detached status
broken` said "no run named broken is known" (69).

## Premise

- Read, at `58a21c1`: `list` takes each name of a file, and `status` asks for a record that parses (line 226 of
  `crates/podssh-cli/src/detach/control.rs`); a record that does not parse is no record (`read_record` in
  `crates/podssh-cli/src/detach/lock.rs`).

## Approach

`Seen` knows a record file that is there and holds no record: `list` says "ended, its record unreadable", and
`status` gives its state and a line with the file's path, then 69; `stop` says the state, not "not known". A case of
`tests/detach.rs`.

## Decision

Listed in both, not left out: a file of the user's directory is there, and the user may want it gone. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test detach status_and_stop_read_the_lock
```

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1007: `detached status` and `list` do not say how an ended run ended

**Source:** the seventh black-box pass (2026-11-26).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Neither `detached status` nor `list` told how an ended run ended: no exit code and no time of the end.

## Premise

- Read, at `58a21c1`: a run's record holds its pid, words, log and start alone (`enter` in
  `crates/podssh-cli/src/detach/lock.rs`), and the process exits at one place (line 44 of
  `crates/podssh-cli/src/main.rs`).

## Approach

1. `lock::ended(code)`: the record of this process, where it wrote one, gets `ended` (the time) and `exit` as the
   process exits; `main` calls it before `exit`. A process that holds no record writes nothing.
2. `status` of an ended run gives `ended:` and `exit:` (a dash where the run wrote none: killed, or older); `list`'s
   state is "ended, exit N", and `list --json` gives `exit`.
3. A case of `crates/podssh-cli/tests/detach.rs` with a record that holds its end.

## Decision

At the one exit of `main`, not in each verb: each way that a run ends through `main` passes there, and a run that was
killed cannot write, which status says as a dash. A supervisor's record says the supervisor's end, which is the
name's. Lost: nothing.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test detach status_and_stop_read_the_lock
```

By hand: `podssh ssh -f --detach-name t HOST -- 'exit 3'`, then `podssh detached status t` says `exit: 3`.

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ws -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 393 binaries passed, after two repairs of the merge (a lock guard of `serve_share` held across an await, `edit_args` brought to `choose`'s new argument with a row of `--no-terminal`); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1008: An empty `PODSSH_RELAY` is read as unset, and the target goes to the default relays

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`PODSSH_RELAY=` (set and empty) was read as unset: `podssh proxy HOST PORT` then went to the default relays and,
past them, to the forwarders. A variable that names where traffic goes, and that a script set from a variable that
was empty, must not send the target somewhere the run did not name.

## Premise

Read, at `9574133`: `relays_from` in `crates/podssh-cli/src/relay_settings.rs`, the one reader of the variable for
`proxy`, `ssh`, `cp`, `doctor`, `status`, `ping`, `relay` and the others, took an empty value as no value (its
comment "an empty variable as no variable"), and its test `a_bad_variable_is_78_and_a_bad_flag_64` held that.

## Approach

1. `relays_from` refuses a value that is empty or blank when no `--relay-host` is given: 78, "PODSSH_RELAY is set
   and empty: unset it for the default relays, or name a relay host". The flag wins, as beside any value.
2. The manual's row of `PODSSH_RELAY` and `docs/cli.md` ("Exit codes") say so.
3. A unit test of `relays_from` and a case of `crates/podssh-cli/tests/proxy.rs` for `proxy`, `ssh` and `doctor`.

## Decision

Refused at the one reader, so each command that reads the variable refuses it alike. Lost: the old reading
"empty is unset", which PODSSH_TIMEOUT and PODSSH_DIRECT keep: they bound or turn off a road, and an empty value of
them sends nothing anywhere. A node (`node://NAME`, `--exit NAME`) still takes an empty variable as none, as its pair
names the relay and nothing is sent by the variable. Also lost: a refusal at -v only, which would still send.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib relay_settings
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test proxy an_empty_relay_variable_is_refused
```

By hand: `PODSSH_RELAY= podssh proxy example.org 22` exits 78 with the line above.

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Live: `PODSSH_RELAY= podssh proxy 127.0.0.1 2201` and `PODSSH_RELAY= podssh ssh ...` each say "PODSSH_RELAY is set and empty: unset it for the default relays, or name a relay host" (78); `ssh node://lab` takes it as none. The planted run waits for T-251.


# T-1009: A relay that issues no tokens exits 69 for `proxy`, and a mint that a hop reset ends in `(os error 104)`

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Two faults of `podssh proxy` at the mint. A relay that answers the mint `503` ("does not issue tokens") exited 69,
while EXIT STATUS gives 77 for a relay that refused, a token among them. And a mint that a hop reset said
"(reset: Connection reset by peer (os error 104))": Rust's suffix, which each other line of podssh drops.

## Premise

Read, at `9574133`: `sysexit` in `crates/podssh-cli/src/proxy.rs` gave 77 to `TokenError::Failed` of 401 and 403
alone, and `TokenError::NotIssued` (pod-relay's 503) fell to 69. The mint over cleartext of pod-relay
(PodUtils/podcrates:crates/pod-relay/src/cleartext.rs, `post`) words a failed read as `({cut}: {e})` of an
`io::Error`; the opener sends that as a note, and `said` in `crates/podssh-cli/src/send_notes.rs`, which says each
note of `proxy`, of `pipe`'s relay side and of the resumable layer, wrote it as it came.

## Approach

1. `sysexit` maps `TokenError::NotIssued` to 77, beside 401 and 403; EXIT STATUS's row of 77 names it; a row of
   `crates/podssh-cli/tests/proxy_exit.rs`.
2. `send_notes::said` says each note through `podssh_ws::text::plain`, so that no opener's note ends in
   `(os error N)`; a unit test with the reset's line.
3. Ask of PodUtils/podcrates (COORD, by the lead): `post` of `pod-relay`'s `cleartext.rs` words the error by
   `pod_core`'s plain words (or podssh's `said` equivalent) at its source, so that podvm and podnet get it too.

## Decision

77: a relay that issues no tokens refuses each client that has none, which is the refusal that 77 names; 69 says
"try later", and a later try gets the same 503. Lost: a new row for 69 "a relay that issues no tokens", which would
send a script to retry. The plain words at the one sink of the notes, not at each caller: three callers say notes
through it, and a fourth would have to remember.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test proxy_exit
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib send_notes
```

By hand: `podssh relay serve --mint nobody ...`, then `podssh proxy --relay-host 127.0.0.1:PORT ... HOST 22` exits
77.

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1010: Lines of `proxy` and of `relay serve` that start with `podssh:` or `podssh relay:`

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Lines of the same command start with two heads. `podssh proxy --h2-shape bogus`, `proxy --cover-credential
--h2-shape browser` and `proxy --bogus` said `podssh:`, where each other line of proxy says `podssh proxy:`; and
`relay serve --max-connections-per-address -1` said `podssh relay:`, where each other line of serve says `podssh
relay serve:`. A script or a reader that looks for its verb's lines misses these.

## Premise

Read, at `9574133`: `unknown_flag` in `crates/podssh-cli/src/refuse.rs` wrote `podssh: unknown flag` for each verb,
though each other refusal there names the verb; `apply` of `crates/podssh-cli/src/h2_choice.rs` and of
`crates/podssh-cli/src/cover_choice.rs` wrote `podssh:`, before the dispatch, for `ssh`, `proxy` and `doctor` alike;
and `parse_verb` of `crates/podssh-cli/src/tree.rs` gave clap's error the verb `relay` alone, whose subcommand is a
positional word.

## Approach

1. `unknown_flag` heads its line with `podssh VERB:` (with no verb, `podssh:`), as `given_twice` and the others do.
2. `Parsed::head` gives `podssh proxy` and `podssh doctor` for their outcomes and `podssh` for the rest (`ssh`, as
   OpenSSH's lines); `h2_choice` and `cover_choice` write it.
3. `clap_error::rebuild_for` heads a refusal of `relay`'s command line with `podssh relay SUB:` where its words name
   a subcommand (`relay_cmd::SUBCOMMANDS`, one list beside the refusal that names them).
4. One table test in `clap_error.rs`, and a case in `refuse.rs`'s test of an unknown flag.

## Decision

The words of the verb that the user typed, as each other line of it. `ssh` keeps `podssh:`, as its lines mimic
OpenSSH's and scripts of ssh read them. Lost: renaming the verb passed to `rebuild_error` to `relay serve`, which
would also have sent `verb_for` (the rows of the flags) a name that has no row.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib -- clap_error refuse
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test doctor_hop --test cover_credential --test tree --test binary_streams
```

By hand: `podssh proxy --bogus`, `podssh proxy --h2-shape bogus h 22` and `podssh relay serve
--max-connections-per-address -1` each start with their verb.

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1011: `proxy --ca-file` of a file that is not there names its path twice, after a dial

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh proxy --ca-file /nonexistent HOST PORT` said "podssh: CA bundle /nonexistent: /nonexistent: No such file or
directory": the path twice, the head `podssh:` where proxy's lines say `podssh proxy:`, and only after a dial.

## Premise

Read, at `9574133`: `proxy` in `crates/podssh-cli/src/proxy.rs` handed the file to the road as `Trust::File`, and
read nothing first. pod-tls's `load_bundle` (PodUtils/podcrates:crates/pod-tls/src/bundle.rs) words a read that
failed as `PATH: ERROR`, and its `Error::Bundle` (PodUtils/podcrates:crates/pod-tls/src/error.rs) adds `CA bundle
PATH:` again; the relay's failure lines then print with `podssh:`.

## Approach

1. `proxy_alone::ca_readable`: the file that the run trusts (`--ca-file`, else `SSL_CERT_FILE`, else the settings
   file's `CaFile`), opened before any road; one line "--ca-file PATH: no such file" (`podssh_ws::text::file_said`),
   headed `podssh proxy:`. The flag's file is a usage fault (64), a variable's or the settings file's 78, as
   EXIT STATUS's rows give a flag and a setting. A directory is refused too. A carrier takes no TLS of podssh's, and
   `exit_alone` refuses its `--ca-file` in its own words, so it is not read there.
2. `proxy` calls it with the key's check (`proxy_alone::checked`), within the 500 lines of `proxy.rs`.
3. A table test in `proxy_alone.rs`: a missing file, a missing directory, a directory, the variable, a good file.
4. Ask of PodUtils/podcrates (COORD, by the lead): `load_bundle` of pod-tls returns the error without the path, as
   `Error::Bundle` adds it; then each user of pod-tls names it once.

## Decision

Checked by podssh before the road, and asked of pod-tls at the source: the check gives the head and the code of
proxy now, and the ask removes the doubled path for ssh and the other verbs whose road reads the file. Lost:
stripping the doubled path out of the road's line by text, which would hide the next change of pod-tls's words.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib proxy_alone
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test exit
```

By hand: `podssh proxy --ca-file /nonexistent example.org 22` says "podssh proxy: --ca-file /nonexistent: no such
file" and exits 64; `SSL_CERT_FILE=/nonexistent podssh proxy example.org 22` exits 78.

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1012: The manual gives 78 to each proxy URL but http://, and reads as if `--timeout` past a day were cut to a day

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Two rows of the manual that a run disproves. EXIT STATUS gave 78 for "a proxy URL that is not http://", while
`HTTPS_PROXY=socks5://...` is taken and works. And proxy's notes said that `--timeout` takes "a day at most" and
that `PODSSH_TIMEOUT` is "held to a day", which reads as a clamp: `--timeout=2d` exits 64 and `PODSSH_TIMEOUT=2d`
78, as `d` is no unit of a duration.

## Premise

Read, at `9574133`: the row of 78 in `crates/podssh-cli/src/man/data.rs`; the proxy's schemes of pod-proxy
(PodUtils/podcrates:crates/pod-proxy/src/proxy/parse.rs), which take http, socks5 and socks5h and refuse https and
socks4; `flag_bound` and `variable_bound` of `crates/podssh-cli/src/connect_bound.rs`, which refuse a flag past a
day (64) and count a variable past a day as a day; and `parse_duration` of
`crates/podssh-cli/src/non_interactive.rs`, whose units are ms, s, m and h.

## Approach

1. The row of 78 names the schemes that are taken: http://, socks5:// and socks5h://.
2. The notes of `proxy` and `operator` and the row of `PODSSH_TIMEOUT` say that more than a day is refused (64),
   that a unit other than ms, s, m and h is refused, and that a variable's value past a day counts as a day.
   `docs/cli.md` names `2d` beside 0.

## Decision

The manual moves to the code: the code refuses a flag past a day and a bad unit, which is the safe reading, and a
clamp of a typed `2d` would hide the typo. Left as it is: the flag rows of `--timeout` in
`crates/podssh-cli/src/flags/operator.rs` ("a day at most"), as another worker edits the files of `operator` today;
their words are true, and the notes now say what they mean. The lead moves them with the next change of that file.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test man_page --test man_json
```

By hand: `podssh man exit-status` names the schemes; `podssh man proxy` says that 2d is refused.

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1013: `proxy node://NAME` and `proxy --exit NAME` drop `PODSSH_RELAY` with no word, where the manual says they refuse it

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The manual says that node://NAME refuses `PODSSH_RELAY` (78), "as podssh proxy node://NAME does", but `podssh proxy
node://n1` with `PODSSH_RELAY` set took the pair's relay and dropped the variable with no word; so did `proxy --exit
NAME HOST PORT`. `ssh node://NAME` and `ssh --exit NAME` refuse it.

## Premise

Read, at `9574133`: `check` of `crates/podssh-cli/src/node_relay.rs` refuses a flag (64) and the variable (78) for
ssh (`refuse_relay` of `crates/podssh-cli/src/ssh/node.rs` and `crates/podssh-cli/src/ssh/exit_road.rs`); proxy's
`to_operator` in `crates/podssh-cli/src/proxy_node.rs` and `exit_alone` in `crates/podssh-cli/src/proxy_alone.rs`
refused the flags alone. The manual's sentence is in `crates/podssh-cli/src/man/notes_roads.rs`.

## Approach

1. `proxy_alone::no_relay_env(target, carrier, var)`: `node_relay::check` of the variable, not read with a carrier,
   which has no relay. `proxy_node::run` calls it once `to_operator` has passed; `exit_alone` calls it for
   `--exit NAME`.
2. A unit test of `no_relay_env`, and a case of `crates/podssh-cli/tests/proxy.rs` for node:// and `--exit`.

## Decision

proxy agrees with ssh, as the manual says: a variable that a user set for the relay of their other destinations
would otherwise be dropped with no word at a node. An empty variable names no relay, so a node takes it as none, as
ssh does. `podssh operator NAME` keeps reading no relay variable: it takes no relay flag either, names nodes alone,
and its manual promises no refusal, so the variable never seems to apply to it. Lost: refusing at -v only.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib proxy_alone
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test proxy a_node_and_an_exit_refuse_the_relay_variable
```

By hand: `PODSSH_RELAY=relay.example podssh proxy node://lab` exits 78, "PODSSH_RELAY does not apply to node://lab:
the pair names its relay".

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1020: `funnel` says a bad TARGET in the words of `pipe`'s kinds, and `funnel` and `update` refuse offline before their usage's faults

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh funnel 127.0.0.1:0`, `127.0.0.1:99999` and `nothost` said "no such kind of address; the kinds are -, stdio,
fd:N, ...", the list of `pipe`'s kinds, where funnel's TARGET is HOST:PORT, tcp:HOST:PORT, unix-connect:PATH or
exec:CMD, and where the fault was a port that is no port. And with `PODSSH_OFFLINE`, `funnel --opentunnel --warp
...` (64 by its notes) and `update --check --version bogus` exited 69: the offline refusal came before the command
line's checks.

## Premise

Read, at `9574133`: `target_of` of `crates/podssh-cli/src/funnel.rs` tried `pipe`'s parser, then `tcp:` and the
text, and gave back the first refusal, `pipe`'s; `run` there called `crate::pairs::online` with the target, before
`check`. `run` of `crates/podssh-cli/src/update/mod.rs` refused offline before it read `--version`.

## Approach

1. `target_of`: a text of funnel's kinds (`tcp:`, `unix-connect:`, `exec:`) says its own fault; a `HOST:PORT` says
   tcp:'s fault in the words typed (`127.0.0.1:99999: "99999" is not a port`); each other text names funnel's four
   kinds, never pipe's.
2. `funnel`: the target, then `check` (the roads' flags), then `--warp` of a build with no WARP (70), then offline
   (69). `update`: `--version` before offline.
3. A unit test of `target_of`'s lines, and `crates/podssh-cli/tests/offline_order.rs`: one table, offline, of the
   faults of the command line (64) and of the right command lines (69).

## Decision

The command line first, the network after, as each other verb does: a script that runs offline learns of a typo
as a typo. Lost: nothing. The words of a bad port are tcp:'s, which `pipe` gives, with the text as typed, so the two
verbs say a port alike.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib funnel
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test offline_order --test funnel_opentunnel --test update
```

By hand: `podssh funnel 127.0.0.1:99999` says `podssh funnel: 127.0.0.1:99999: "99999" is not a port` (64).

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1024: `node --print-unit` prints a unit for a pair that is not stored, and for a node with no TARGET

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh node nosuchpair TARGET --print-unit` printed a unit, exit 0, for a pair that is not stored; so did `podssh
node nosuchpair --print-unit`, with no TARGET. Such a unit is a service that fails at each start. `--install` of the
same words refuses the pair (78).

## Premise

- Read, at `9574133`: the `prepare` of `crates/podssh-cli/src/node_install/mod.rs` read the pair only for this user's
  own service that is installed (`own` was `Target::User && !print`), and checked no TARGET: `service_args`
  (`crates/podssh-cli/src/node_install/text.rs:37`) copies the words as they are.
- The node's own run refuses a missing TARGET with 64 (`crates/podssh-cli/src/node.rs:261`), and a pair not stored
  with 78 (`crates/podssh-cli/src/pairs.rs:45`).

## Approach

1. `prepare` checks the TARGETs of a node of the pair's road as its run does (`check_targets`,
   `crates/podssh-cli/src/node_install/mod.rs:395`), by `node::targets_of`, before the pair: 64. An exit, the relay
   role, a quick tunnel and a `udp:` TARGET are left to their own checks, as each can serve with no TARGET.
2. The pair is read for this user's unit, printed or installed (`crates/podssh-cli/src/node_install/mod.rs:366`):
   78. A system unit's pair is in USER's cache, which this run does not read, as before.
3. The manual's note of the unit and the help of `--print-unit` say both codes.
4. Tests: `crates/podssh-cli/tests/node_install.rs` stores the pair of its printed unit and gains a table of the refusals (a pair not
   stored, no TARGET, a TARGET that is no HOST:PORT); `crates/podssh-cli/tests/output_full.rs` stores its pair; the lib test of a
   printed unit gives `--pair-file`.

## Decision

- Refuse, as `--install` does, and not print with a warning: `--print-unit` is "the unit that `--install` would
  write", and `--install` writes none of these. The words "on any system" stay: they say that no service manager is
  probed, not that the pair is not read. Lost: a unit printed on a host that holds no pair yet; `--pair-file`, or
  `podssh relay pair NAME` first, gives it.
- The TARGET is checked for the pair's road alone. The other roads (iroh, DERP, the tunnels, the exit, the relay
  role) have rules of their own for a node with no TARGET, which their runs check; a second copy of each here would
  drift.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test node_install
cargo test -p podssh-cli --test output_full
cargo test -p podssh-cli --test serve_install
cargo test -p podssh-cli --lib node_install::
```

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/node_install/mod.rs`, `crates/podssh-cli/src/node_install/system_tests.rs`,
  `crates/podssh-cli/src/man/notes_unit.rs`, `crates/podssh-cli/src/flags/node.rs`,
  `crates/podssh-cli/tests/node_install.rs`, `crates/podssh-cli/tests/output_full.rs`.
-

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 381 binaries passed; clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The record's citations were moved by `cargo todo remap` on `main`, in place of the worker's stand-in script. The planted run waits for T-251.

# T-1030: `doctor` says "TLS with the relay failed" for its handshake with github.com and with a hop

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh doctor`'s line "TLS reference github.com:443: TLS with the relay failed: ..." named the relay for a handshake
with github.com, which is no relay. A `--hop ssh+tls://HOST` whose TLS failed said the same of HOST.

## Premise

- Read, at `9574133`: `ConnectError`'s words of a TLS failure are "TLS with the relay failed: WHY" (`pod-ws`'s
  `client.rs`, at `v0.85.0`), as the relay is its usual peer; the reference check
  (`crates/podssh-cli/src/doctor/diagnosis.rs:125`) and the hop's TLS (`crates/podssh-cli/src/doctor/hop.rs:144`)
  said the error by `said` as it was.

## Approach

`diagnosis::tls_failed(host, e)` (`crates/podssh-cli/src/doctor/diagnosis.rs:134`): a TLS failure is "TLS with HOST
failed: WHY", any other error its own words; the reference and the hop say it. A test: a TLS failure of each cut
names the host and no relay; another error keeps its words.

## Decision

podssh's words at the two places that dial a host that is no relay, not a change of `pod-ws`'s: the crate's words are
right for each connection to a relay, which is each other user. Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib doctor::
cargo test -p podssh-cli --test doctor_tls
cargo test -p podssh-cli --test doctor_hop
```

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/doctor/diagnosis.rs`, `crates/podssh-cli/src/doctor/hop.rs`,
  `crates/podssh-cli/src/doctor/diagnosis_tests.rs`.
-

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 381 binaries passed; clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The record's citations were moved by `cargo todo remap` on `main`, in place of the worker's stand-in script. The planted run waits for T-251.

# T-1031: `status` does not say how it reads a destination of two @, and its `open_files.refused` ends with (os error N)

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`); the second part found in its review.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh status 'x@y@z'` took `x@y` as the user and `z` as the host, with no word of it in the manual. The tester
asked whether that is OpenSSH's reading. In the same command, `open_files.refused` said the system's refusal of a
raise of the limit by `io::Error`'s words, "(os error N)" included.

## Premise

- Measured 2026-11-26: OpenSSH 9.6p1's `ssh -G 'x@y@z'` prints `user x@y` and `hostname z`: its last @ ends the user.
- Read, at `9574133`: `status` reads a destination by `parse_hop` (`crates/podssh-cli/src/ssh/hop.rs:56`), which
  splits at the last @, as OpenSSH; the manual's note of `status` did not say so.
- Read, at `9574133`: `open_files` (`crates/podssh-cli/src/status.rs:299`) wrote `refused` by `to_string()` of an
  `io::Error`, which the scan of `crates/podssh-cli/tests/io_error_lines.rs` does not see (no `{e}`).

## Approach

1. No change of the reading: it matches OpenSSH. The note of `status` says that the destination is read as `podssh
   ssh` reads it, and that x@y@z is the user x@y at the host z; `crates/podssh-cli/tests/status.rs` checks the host.
2. `refused` is said by `podssh_ws::text::said`.

## Decision

- Keep OpenSSH's reading: `status` tells what `podssh ssh` would do with the same word, and `ssh` reads it as
  OpenSSH does. A refusal of a user with an @ would differ from both. Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test status
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --test io_error_lines
```

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/status.rs`, `crates/podssh-cli/src/man/notes.rs`,
  `crates/podssh-cli/tests/status.rs`.
-

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 381 binaries passed; clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The record's citations were moved by `cargo todo remap` on `main`, in place of the worker's stand-in script. The planted run waits for T-251.

# T-1032: The refusal of PODSSH_OFFLINE has three wordings across the commands

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

With `PODSSH_OFFLINE` set, the commands said one fact three ways: "PODSSH_OFFLINE is set, so podssh does not connect
anywhere" (`ping`, `ssh`'s roads, `proxy`), "PODSSH_OFFLINE is set, so no connection goes anywhere" (a relay's open
through `pod-relay`), and "not attempted: PODSSH_OFFLINE is set" (`node`, `operator`, `chat` and `doctor`).

## Premise

- Read, at `9574133`: the second came from `podssh_relay::open::words` (`crates/podssh-relay/src/open.rs:99`), the
  third from `pairs::online` (`crates/podssh-cli/src/pairs.rs:141`) and from each check of `doctor`, and the first was
  written again at each of some thirty places of `podssh-cli`.

## Approach

1. `podssh_relay::open::offline_line()` (`crates/podssh-relay/src/open.rs:31`) is the one line: "PODSSH_OFFLINE is
   set, so podssh does not connect anywhere". `open::words` and `pairs::online` say it.
2. `doctor`'s checks say "not attempted: " and that line, or "not asked: " and it, by `not_attempted` and `not_asked`
   (`crates/podssh-cli/src/doctor/mod.rs:393`).
3. `ping`, and the roads of `ssh` (wstunnel, chisel, the forwarders, shadowsocks, vless, trojan, hysteria, tuic, turn,
   via, `ssh/cloud`, Cloudflare and the transport), call it in place of their copy.
4. The codes stay: 69, and 255 for `ssh` and `health`. The tests that read the old words read the one line.

## Decision

- The first wording: it was the most common, and it names the variable and what follows from it. "not attempted:"
  stays in `doctor`, whose details each say what was done with a check.
- Left with their own copy of the same words, for a worker who holds those files now: `pipe/remote.rs`, `pipe/ws.rs`,
  `update/mod.rs`, `relay_serve.rs` and `proxy.rs` of `crates/podssh-cli/src/`. Their words are the one line already;
  the merge, or a later change of those files, calls `offline_line()` there too.
- `forwarder/fallback.rs`'s reason "PODSSH_OFFLINE is set" stays: it is a clause of another line, why no forwarder
  was tried, not the refusal.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib open
cargo test -p podssh-cli --lib doctor::
cargo test -p podssh-cli --test doctor
cargo test -p podssh-cli --test doctor_nat
cargo test -p podssh-cli --test doctor_dns
cargo test -p podssh-cli --test doctor_hop
cargo test -p podssh-cli --test chat_cli
cargo test -p podssh-cli --test iroh_cli
cargo test -p podssh-cli --test serve_remote_forward
cargo test -p podssh-cli --test net
cargo test -p podssh-cli --test ping
```

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-relay/src/open.rs`, `crates/podssh-cli/src/pairs.rs`, `crates/podssh-cli/src/doctor/`
  (`mod.rs`, `nat.rs`, `gsr.rs`, `dns_zone.rs`, `members.rs`, `tier.rs`, `hop.rs`, `stream/mod.rs`),
  `crates/podssh-cli/src/ping/` (`mod.rs`, `node.rs`, `nodes.rs`), and the roads named in the Approach; the tests
  `chat_cli`, `iroh_cli`, `serve_remote_forward`, `doctor_nat` and `doctor_dns`.
-

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 381 binaries passed; clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The record's citations were moved by `cargo todo remap` on `main`, in place of the worker's stand-in script. The planted run waits for T-251.

# T-1033: `doctor --json` gives an empty `diagnosis` beside a failed check, and the manual does not say why

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh doctor --json` gave `"diagnosis": []` in a run where a check said FAIL. A reader of the JSON took
`diagnosis` for the list of what went wrong.

## Premise

- Read, at `9574133`: `diagnosis` holds the cases that the TLS handshakes of the roads show (`tls-names`,
  `tls-reset`, `tls-dropped`, T-487), one object for each (`crates/podssh-cli/src/doctor/report.rs:184`); a failed
  check is in `checks`, with its `status`. The manual's note (`crates/podssh-cli/src/man/notes_doctor.rs:62`) and
  `docs/cli.md:3656` named its fields, not that it holds those cases alone.

## Approach

The note and `docs/cli.md` say that `diagnosis` holds those cases alone, so it is often empty, and that a failed
check is in `checks` with the status FAIL. No change of the JSON.

## Decision

- Document, not fill: one entry for each failed check would say again what `checks` says, in a list whose objects
  have `kind` and `evidence`, which a check has not; a reader of schema 1 that reads `kind` would meet objects of
  another shape. Lost: a list of the failures alone, which a filter of `checks` by `status` gives.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --test man_page
```

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/man/notes_doctor.rs`, `docs/cli.md`.
-

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` 381 binaries passed; clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The record's citations were moved by `cargo todo remap` on `main`, in place of the worker's stand-in script. The planted run waits for T-251.

# T-1040: `keygen -f /missing/dir/k` makes the missing directories, where `ssh-keygen` fails

**Source:** the ninth black-box pass (2026-11-26, a debug build of `b562ec9`), finding 1.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh keygen -t ed25519 -N '' -f /nonexist/dir/k` exited 0 and made `/nonexist/dir` (mode 0700) with no word. A
typo in `-f` put a key in a tree that nobody meant; `ssh-keygen` fails there.

## Premise

- Read, at `b562ec9`: `write_texts` makes a missing parent of the key's path, whatever named it (line 149 of
  `crates/podssh-ssh/src/keygen.rs`); `keygen`'s `generate` passes `-f`'s path to it unchecked (line 299 of
  `crates/podssh-cli/src/keygen.rs`). The manual says nothing of it; `docs/cli.md` said "A missing directory is made
  private" (T-288), and `tests/keygen.rs` held a key made under a new `sub/` by `-f`.

## Approach

`generate` refuses a directory of `-f` that is missing ("no such directory: DIR") or is no directory ("DIR is not a
directory") with 73, before any line or question; the default `~/.ssh/id_*` keeps making a missing `~/.ssh`, mode
0700, as `ssh-keygen` does. The manual's note of `keygen`, its EXIT STATUS row of 73 and `docs/cli.md` say it. The
test of a new key: `-f` under a missing directory is 73 with the line and makes nothing; the default file under a
new `HOME` makes `~/.ssh` private.

## Decision

- 73, as `cp` gives a missing directory of its destination, not 1: the file cannot be made. Lost: one code for
  each failure of `keygen`.
- The check is the CLI's, and `write_texts` keeps making a directory for its callers (the default path, and the
  crate's own test). Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test keygen a_new_key_is_private
cargo test -p podssh-cli --test man_page
cargo test -p podssh-cli --lib man::
```

## Done

Drafted 2026-11-26 by a drafting agent:

- Changed: `crates/podssh-cli/src/keygen.rs`, `crates/podssh-cli/tests/keygen.rs`,
  `crates/podssh-cli/src/man/notes_keygen.rs`, `crates/podssh-cli/src/man/data.rs`, `docs/cli.md`.

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 317 binaries passed after the merge's repairs (one clone for clippy; a FIFO on the server, which OpenSSH's sftp-server does not write into as it seeks before each write, is refused in its own words, 73, and stays a FIFO, where the test had asked a success); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1042: `podssh play DIRECTORY` says "not an asciicast v2 recording"

**Source:** the ninth black-box pass (2026-11-26, a debug build of `b562ec9`), finding 15.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh play DIR` exited 1 with "DIR: not an asciicast v2 recording": the line called a directory a file of another
format.

## Premise

- Read, at `b562ec9`: on Unix a directory opens, and the first read fails with EISDIR, which the header's read
  dropped (line 56 of `crates/podssh-cli/src/play.rs`), so the run said the header was missing. EXIT STATUS gives
  `play` 1 for a recording that cannot be read; 66 is not `play`'s.

## Approach

A directory is said before the open ("DIR: a directory, not a recording", 1), on Windows too, where its open fails;
a failed read of the first line is said in the system's words, not as a missing header. The manual's note says it.
A table test: a directory, an empty file and a header of version 1, each with its line.

## Decision

- Exit 1, as EXIT STATUS gives `play` for a recording that cannot be read. Lost: 66, which no row gives `play`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib play::
cargo test -p podssh-cli --test man_page
```

## Done

Drafted 2026-11-26 by a drafting agent:

- Changed: `crates/podssh-cli/src/play.rs`, `crates/podssh-cli/src/man/notes_play.rs`.

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-ssh -p podssh-cli --no-fail-fast` 317 binaries passed after the merge's repairs (one clone for clippy; a FIFO on the server, which OpenSSH's sftp-server does not write into as it seeks before each write, is refused in its own words, 73, and stays a FIFO, where the test had asked a success); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1046: A write of the output that fails exits 0 for the commands that T-965 did not route

**Source:** the black-box pass of 2026-11-26 (a debug build of `b562ec9`), finding 3.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

With stdout on `/dev/full`, `sftp -b FILE`, `health`, `job list` and `job log`, `run`, `relay info`, `pipe stdio
tcp:...`, `pipe stdio exec:cat`, `play rec.cast`, `--help`, `--version` and `ssh HOST 'echo hi'` each lost their
output and exited 0 with no line. T-965 gave 74 to keygen, doctor, man, status, config, agent and update only.

## Premise

- Read, at `b562ec9`: `crates/podssh-cli/src/output.rs` holds `deliver`, which dispatch used for seven verbs; the
  arms of `--help` and `--version` wrote with `let _ = s.out.write_all(...)`, and `health`, `ping`, `play`, `relay`,
  `job`, `net`, `share`, `session`, `detached`, `containers` and `sftp` got the process's stdout unchecked.
- Read, at `b562ec9`: the pump of `pipe` and `proxy` (`crates/podssh-cli/src/pipe/pump.rs`) read each write that
  failed as `Flow::Gone`, a reader that went away, so a full disk ended the pipe with its child's status.
- Read, at `b562ec9`: `job log --follow` said its failed write and ended 255 (`gone` in
  `crates/podssh-cli/src/job/follow.rs`), not 74.
- Read: `job wait` writes nothing to stdout (`crates/podssh-cli/src/job/queue.rs:99`): its exit 0 lost nothing.
- `run` and `ssh HOST CMD` write the channel's data in `podssh-ssh`: T-1047.

## Approach

1. Dispatch hands each answer of stdout to `deliver` through one helper, `answer`
   (`crates/podssh-cli/src/dispatch.rs:416`): `health`, `ping`, `play`, `relay`, `net`, `share`, `session`,
   `detached`, `containers`, `serve --audit-verify` and `serve --totp-new`; `--help` and `--version` move to
   `crates/podssh-cli/src/dispatch/command.rs:113`, and `sftp` goes through `deliver` there.
2. `job` goes through `deliver` for each call but `log --follow`, which checks its own writes and now ends 74.
3. The pump tells a reader that left (a broken pipe, a reset, an abort, no connection;
   `crates/podssh-cli/src/pipe/pump.rs:94`) from any other failure of a write, which ends the pipe with one line,
   "B's output could not be written to A after N bytes: WHY", and 74 in `report`, after a road's own verdict.
4. EXIT STATUS's row of 74 names the commands; `docs/cli.md` ("Exit codes") too.

## Decision

- `funnel` stays out of `deliver`: its run goes on for hours after its URL's line, and `deliver` says a failure only
  at the end. Lost: a 74 for a URL that could not be shown; its line on stderr names the URL too.
- `relay serve` writes its log lines to the process's stdout itself, as a server; it is not given `deliver`'s
  stdout. `cp --dry-run` and `cp --jsonl` belong to the other worker's area of the copy's writers, and are left there.
- A reader that left stays no failure (0), as T-965 ruled. Lost: telling a reset socket under `pipe` from a reader
  that went; a reset read stays 69 (T-465).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test output_full
cargo test -p podssh-cli --lib pipe::pump
cargo test -p podssh-cli --lib job::follow
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --lib dispatch
```

On Linux, `--help`, `ssh --help`, `--version`, `play FILE` and `pipe stdio exec:cat` to `/dev/full` give 74 and one
line with no "(os error N)"; the pump's table: a broken pipe and a reset are `Gone`, a full disk and another error
`Unwritten`.

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/dispatch.rs`, `crates/podssh-cli/src/dispatch/command.rs`,
  `crates/podssh-cli/src/job/mod.rs`, `crates/podssh-cli/src/job/follow.rs`, `crates/podssh-cli/src/pipe/pump.rs`,
  `crates/podssh-cli/src/pipe/mod.rs`, `crates/podssh-cli/src/output.rs`, `crates/podssh-cli/src/man/data.rs`,
  `crates/podssh-cli/tests/output_full.rs`, `docs/cli.md`.
- Result:

Merged 2026-11-26 from the worker's draft and built: the relay's tests with the role's features and `cargo test --locked -p podssh-ws -p podssh-ssh -p podssh-cli --no-fail-fast`, 398 binaries passed after the merge's repairs (`each_refusal_is_a_line_with_its_client` took the wrong token's line for port 25's, and now finds each case's line by its target too; `ssh_record` held 255 for a recording that exists, which T-1048 makes 73; one table line of EXIT STATUS joined with the file commands' merge); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Live: `podssh --version > /dev/full` says "the output could not be written: No space left on device" and exits 74. The planted run waits for T-251.


# T-1053: `--pair-file` names its file twice, and `net add` says "0 words given" for what it needs

**Source:** the black-box pass of 2026-11-26 (a debug build of `b562ec9`), findings 12 and 17.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh operator --pair-file nonexist.op x` said "--pair-file nonexist.op: nonexist.op: No such file or directory",
the name twice. `podssh net add` said "podssh net add NAME KEY: 0 words given", where the user needs to hear what is
missing; `share` said its count the same way.

## Premise

- Read, at `b562ec9`: `from_file` and `operator_part` of `crates/podssh-cli/src/pairs.rs` put `--pair-file PATH:`
  before the reader's error, whose words (pod-relay's `read_file` and `read_operator_file`) begin with the path.
- Read, at `b562ec9`: `checked` of `crates/podssh-cli/src/net/mod.rs` and of `crates/podssh-cli/src/share/mod.rs`
  said each wrong count as "N words given".

## Approach

1. `pair_file_said` (`crates/podssh-cli/src/pairs.rs:69`) names the file once: the reader's leading path is taken
   off, and "(os error N)" too.
2. `crate::refuse::word_count` (`crates/podssh-cli/src/refuse.rs:276`), one wording for `net` and `share`: "needs
   NAME and KEY" by the names of the form that are missing, or "1 word too many".
3. Asked of podcrates (a COORD issue for the lead): pod-relay's readers of a pair file say the system's words alone,
   so that each caller names the file once in its own words.

## Decision

- Strip the path where podssh shows it, until pod-relay changes: the line must hold for each version of the crate.
  Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib refuse::
cargo test -p podssh-cli --lib pairs::
cargo test -p podssh-cli --test net_invite
cargo test -p podssh-cli --test share
cargo test -p podssh-cli --test net
```

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/pairs.rs`, `crates/podssh-cli/src/refuse.rs`, `crates/podssh-cli/src/net/mod.rs`,
  `crates/podssh-cli/src/share/mod.rs`, `crates/podssh-cli/tests/net_invite.rs`, `crates/podssh-cli/tests/share.rs`,
  `crates/podssh-cli/tests/net_policy/mod.rs`.
- Result:

Merged 2026-11-26 from the worker's draft and built: the relay's tests with the role's features and `cargo test --locked -p podssh-ws -p podssh-ssh -p podssh-cli --no-fail-fast`, 398 binaries passed after the merge's repairs (`each_refusal_is_a_line_with_its_client` took the wrong token's line for port 25's, and now finds each case's line by its target too; `ssh_record` held 255 for a recording that exists, which T-1048 makes 73; one table line of EXIT STATUS joined with the file commands' merge); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

2026-12-03: the podcrates `v0.88.0` answer to ask 2 of COORD-155 (#368): `PairError::File { path, why }` keeps the path apart, so `pair_file_said` no longer strips it; T-1120.

# T-1055: `status` with `PODSSH_RELAY` set and empty exits 0, where each other verb refuses it with 78

**Source:** the black-box pass of 2026-11-26 (a debug build of `b562ec9`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`PODSSH_RELAY= podssh status` exited 0 and named the default relays, where each other verb that reads the relay list
refuses the variable set and empty (78, T-1008). `status` tells what a run would do, so it said what no run does.

## Premise

- Read, at `b562ec9`: `run_status` (`crates/podssh-cli/src/status.rs`) read the variable by its `var`, which drops a
  value that is empty or blank, before `relay_settings::relays`, whose check of an empty value never saw it.

## Approach

1. `status` reads `PODSSH_RELAY` as it is (`crates/podssh-cli/src/status.rs:69`), so that `relays` refuses it set
   and empty with the words of each verb, and 78; beside `--relay-host` it is not read, as for each verb.

## Decision

- 78, as for each verb: `status` says what a run would do, and a run refuses. Lost: a `status` that lists the
  default relays while the variable is set and empty.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test status
```

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-cli/src/status.rs`, `crates/podssh-cli/tests/status.rs`.
- Result:

Merged 2026-11-26 from the worker's draft and built: the relay's tests with the role's features and `cargo test --locked -p podssh-ws -p podssh-ssh -p podssh-cli --no-fail-fast`, 398 binaries passed after the merge's repairs (`each_refusal_is_a_line_with_its_client` took the wrong token's line for port 25's, and now finds each case's line by its target too; `ssh_record` held 255 for a recording that exists, which T-1048 makes 73; one table line of EXIT STATUS joined with the file commands' merge); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. Live: `PODSSH_RELAY= podssh status` is refused, 78. The planted run waits for T-251.


# T-1057: `podssh play --speed 1e-320` panics, where a wait cannot be a Duration

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 1.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh play --speed 1e-320 rec.cast` (also `5e-324`, and `--speed 1e-310 --idle-limit 1`) ended 101 with a panic
of the standard library, "cannot convert float seconds to Duration", and its backtrace. The check of `--speed` took
the value, as it is above 0 and finite.

## Premise

- Read, at `40a83e5`: `run` of `crates/podssh-cli/src/play.rs` refuses only a speed that is not finite or not above 0
  (`positive`, line 97), and each wait is `start + Duration::from_secs_f64(clock)` (line 87), which panics for a
  value that no Duration holds (`1.0 / 1e-320` is infinite), and `Instant + Duration` panics past the host's clock.

## Approach

1. `run` refuses a `--speed` under which one second of the recording is no Duration: one line, 64.
2. `play` makes each wait by `deadline`, `Duration::try_from_secs_f64` and `Instant::checked_add`: a sum of waits that
   neither holds is a bad line, named, exit 1, with what plays it (a larger `--speed`, an `--idle-limit`).
3. The note of `play`, EXIT STATUS's row of 1 and `docs/cli.md` say so; a table-driven test of the speeds.

## Decision

- Refuse, not saturate. A wait saturated at `Duration::MAX` is a process that waits 584 billion years with no word,
  which no user asked for; a refusal says what happened and what plays the file. Lost: a play that would never end.
- 64 for the speed itself, as for each other bad value of the flag; 1 for a sum of good waits that grew past any
  clock, as it depends on the file, as a bad line does.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib play::
cargo test -p podssh-cli --test man_page --test man_json --test man_flag_parity
```

Then by hand: `podssh play --speed 1e-320 FILE` exits 64 with one line and no backtrace.

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0).

- Changed: `crates/podssh-cli/src/play.rs` (the test `a_wait_past_any_clock_is_refused_not_a_panic`),
  `crates/podssh-cli/src/man/notes_play.rs`, `crates/podssh-cli/src/man/data.rs`, `docs/cli.md`.
- Result: `cargo test --locked -p podssh-cli --lib -- play::` (150 passed with QA10 batch A lib filters),
  `man_page` 11, `man_json` 4, `io_error_lines` 6, clippy and rustfmt clean; by hand `podssh play --speed 1e-320`
  exited 64 with one line and no backtrace.


# T-1058: `podssh play` of an event at 1e300 seconds panics, where 1e400 is a bad line

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 2.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A recording with the event `[1e300,"o","x\n"]` ended 101 with a panic, "cannot convert float seconds to Duration";
the time 1e400 (no finite number) was refused as "not an event", exit 1. The manual gives exit 1, one line, for a
file that cannot be played.

## Premise

- Read, at `40a83e5`: `play` of `crates/podssh-cli/src/play.rs` refused a time below 0 or not finite (line 78), and
  made each wait with `Duration::from_secs_f64` (line 87), which panics for a finite time past `Duration::MAX`.

## Approach

1. A time that `Duration::try_from_secs_f64` does not take is a bad line: `FILE:LINE: a time too large to wait for
   (T s)`, exit 1, of an output event or another; T-1057's `deadline` keeps any sum of waits from a panic.
2. The note of `play` and `docs/cli.md` say so; two cases join the table test of the times (T-984).

## Decision

- A bad line, exit 1, as a time below 0 is (T-984), not a wait saturated at `Duration::MAX`: no recording holds an
  event 584 billion years in, so the file is bad, and the line says which. A time past what this host's clock holds,
  but within a Duration, is T-1057's "a wait too long for any clock", also exit 1. Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib play::
cargo test -p podssh-cli --test man_page --test man_json
```

Then by hand: the finding's `huge.cast` exits 1 with `huge.cast:2: a time too large to wait for (1e300 s)`.

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0).

- Changed: `crates/podssh-cli/src/play.rs` (two cases of `a_time_below_0_is_refused_and_one_out_of_order_plays_at_once`),
  `crates/podssh-cli/src/man/notes_play.rs`, `docs/cli.md`.
- Result: `play::`, `man_page` 11, `man_json` 4, clippy and rustfmt clean; by hand `huge.cast` exited 1 with
  `huge.cast:2: a time too large to wait for (1e300 s)`.


# T-1062: `mcp --allow-command` limits `ssh_exec` alone, and the manual's risk does not say that `job_start` runs any command

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 10.
**Category:** docs
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh mcp --allow-host tbox --allow-command 'ls *'` refused `ssh_exec` of `ls; echo x`, and ran `job_start` of
`echo x`. The help of `--allow-command` says that it names what `ssh_exec` may run, which is exact; but THE RISK of
the manual did not say that the other tools that run a command are open, so an operator who wants "an agent that
may only run `ls`" leaves `job_start` open unless he also reads that `--read-only` removes it.

## Premise

- Read, at `40a83e5`: `settings.commands.check` is called by `ssh_plan` alone (`crates/podssh-cli/src/mcp/tools.rs`);
  `job_start` (`crates/podssh-cli/src/mcp/verbs.rs`) and `session_start` (`crates/podssh-cli/src/mcp/sessions.rs`)
  take any `command`, `session_send` any text, and `cp_put` writes any path of the host.
- Read: `changes` withholds `job_start`, `job_stop`, `cp_put` and each `session_` tool under `--read-only`.

## Approach

1. THE RISK (`crates/podssh-cli/src/man/notes_mcp.rs`) says that a pattern limits `ssh_exec` alone, which tools it
   leaves open, and that `--read-only` removes them; `docs/cli.md` the same.
2. At the start, with patterns given, a line on stderr names each tool offered that they leave open
   (`tools::unconfined`), as each gate of T-488 says what it opened.
3. A table test of `unconfined`: a host, each gate, `--read-only`, no pattern, no host.

## Decision

- Say it, and do not make `--allow-command` gate `job_start` and `session_start`: the patterns are words of one
  command for `ssh_exec`, and a session's `session_send` types text that no pattern can judge; holding half the
  tools would read as holding all. `--read-only` is the one switch that removes them, and both the manual and the
  line at the start now name it. Lost: nothing; the line is one more on stderr when patterns are given.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib mcp::
cargo test -p podssh-cli --test mcp --test man_page --test man_json
```

Then by hand: `podssh mcp --allow-host h --allow-command 'ls *' < /dev/null` names `job_start` on stderr; with
`--read-only` it does not.

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0).

- Changed: `crates/podssh-cli/src/mcp/tools.rs`, `crates/podssh-cli/src/mcp/tools_tests.rs`,
  `crates/podssh-cli/src/mcp/mod.rs`, `crates/podssh-cli/src/man/notes_mcp.rs`, `docs/cli.md`.
- Result: `mcp::`, `tests/mcp.rs` 7, `man_page` 11, `man_json` 4, clippy and rustfmt clean; by hand `--allow-command`
  alone named `job_start` and `--read-only` omitted it.


# T-1063: The manual of `podssh status` does not name its `settings` field

**Source:** the black-box pass of 2026-11-26 (QA pass 10), finding 11.
**Category:** docs
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The line of `podssh status` has a key `settings`, the path of podssh's settings file, which the manual's list of
fields (`podssh man status`) left out; `docs/cli.md` names it.

## Premise

- Read, at `40a83e5`: `run_status` writes `"settings": settings.path` (`crates/podssh-cli/src/status.rs:101`), the
  file that `settings::locate` found, which exists, or null with none; the first note of `status`
  (`crates/podssh-cli/src/man/notes.rs`) names each other key.

## Approach

1. The note names `settings` after `deployments`, in the order of the line: the path of the settings file that was
   found, or null with none.
2. A test of the binary pins the class: each key of the line is a word of `podssh man status`
   (`each_key_of_the_line_is_named_in_the_manual`).

## Decision

- A test of each key against the page, not a row for `settings` alone: the next key that the code adds fails it.
  Lost: nothing.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test status
cargo test -p podssh-cli --test man_page --test man_json
```

## Done

Merged and verified 2026-11-27 (Antigravity Linux x86_64, Rust 1.99.0).

- Changed: `crates/podssh-cli/src/man/notes.rs`, `crates/podssh-cli/tests/status.rs`.
- Result: `tests/status.rs` 12 passed (including `each_key_of_the_line_is_named_in_the_manual`), `man_page` 11,
  `man_json` 4, clippy and rustfmt clean.


# T-1073: The gate is red: the manual's check of variables reads `AF_NETLINK` as one

**Source:** the gate of `main` at `2af14f3` (2026-11-28, workflow `build`)
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The test `man::facts::tests::each_variable_in_the_source_is_documented` fails in each job of `build` that runs the
library tests of `podssh-cli` (`macos`, `windows`, `gate (ssh)`, `gate (iroh)`, `gate (ts)`, `gate (tor)`,
`gate (gsr)`): "read but not in ENVIRONMENT", for `AF_NETLINK` in `crates/podssh-cli/src/node_install/system_text.rs`.
The gate is red on `main`, which rule 1 of the work order puts before any other work.

## Premise

- `crates/podssh-cli/src/node_install/system_text.rs:161` passes the quoted address family `"AF_NETLINK"` to
  `hardening.family(...)`; the line came with T-820's move of `node_install/` onto `pod-unit` (`ccc5a72`).
- The reader of the test, `variables_read` in `crates/podssh-cli/src/man/facts/tests.rs`, takes each quoted word that
  holds a `_` and is upper case, digits and `_` alone as a variable's name; `AF_NETLINK` is shaped so, and the test
  (`crates/podssh-cli/src/man/facts/tests.rs:128`) finds no row of ENVIRONMENT for it.

## Approach

Make the reader of the test tell a name that the code reads from the environment from a constant of the host's
interfaces, without a list of exceptions that grows by hand: a family of names that is no variable (`AF_*`, and the
other names of `systemd.exec(5)` that the unit's text writes) is the test's table, with a planted variable that the
reader still finds. Do not document `AF_NETLINK` as a variable. The control test beside it keeps failing on a
planted variable.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib man::facts::tests
```

## Done

2026-12-02, Rust 1.100.1, on a Linux host: the reader of the test passes over the names of `NO_VARIABLE`, the families
that a unit's text writes from the source and that are the host's constants: `AF_*` (`RestrictAddressFamilies=`) and
`CAP_*` (`CapabilityBoundingSet=`, `AmbientCapabilities=`), unless the source reads the name by `var`
(`crates/podssh-cli/src/man/facts/tests.rs`). `AF_NETLINK` is not documented as a variable. The control
`a_unit_s_constant_is_no_variable_and_a_planted_one_beside_it_is` holds an address family and a capability, which are
passed over, and a name beside them and a name of the family `AF_` that is read by `var`, which are found.

`CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib man::facts::tests`: 10 passed. Planted: no family (`NO_VARIABLE`
empty) fails `each_variable_in_the_source_is_documented` on `AF_NETLINK`, as the gate did, and the new control; every
name taken as a constant (the family `""`) fails `the_reader_finds_a_planted_variable`, the new control and two more.
`-p podssh-cli --lib` under umask 022: 1426 passed, none failed. `cargo clippy --locked --all-targets -p podssh-cli --
-D warnings -A clippy::collapsible_if`: clean; `cargo fmt -p podssh-cli -- --check`: nothing in the file. The entry is
done.

# T-1120: podssh takes the lines of podcrates `v0.88.0`: forwarder and pair-file words, DNS causes as kinds, lower-case node names, and `Class::IoErr`

**Source:** the take of podcrates `v0.88.0` (2026-12-03): the answers to COORD-155 (#368, asks 1 to 3) and COORD-153 (#363, ask 3), and PodUtils/podcrates@T-1682 (node names)
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh holds a local workaround for each of five asks that podcrates now answers. Each workaround reads or repairs the
words of a crate, so it breaks when the crate's words change:

1. The line of no forwarder removed "(os error N)" by `podssh_ws::text::plain` (T-1049).
2. The line of a `--pair-file` cut the file's path off the reader's words (T-1053).
3. A name that did not resolve was said from a parse of pod-dns's line, by a search for "DNS over HTTPS: " (T-1054).
4. Each output that could not be written exited with podssh's own copy of 74, `EX_IOERR`.
5. `podssh_ws::names::check_node_name` was a copy that took an upper-case letter, which the live relay refuses with
   HTTP 400. A name with `Lab` passed podssh's check and failed at the relay.

## Premise

Read, in PodUtils/podcrates at `v0.88.0` (`PodUtils/podcrates:docs/releases/v0.88.0.md`, "Breaking changes" and the table of lines):

- `PodUtils/podcrates:crates/pod-egress/src/forwarder/mod.rs`: `ForwarderError::line` ends in `pod_core::text::plain`,
  and the lines of wstunnel, VMess, VLESS, Trojan and Shadowsocks do the same (PodUtils/podcrates@T-1691).
- `PodUtils/podcrates:crates/pod-relay/src/pair/error.rs`: `PairError::File { path, why }` is what `pair::read_file` and
  `pair::read_operator_file` give; `why` does not name the path, and its class is `Config`, as `Store`'s (PodUtils/podcrates@T-1692).
- `PodUtils/podcrates:crates/pod-dns/src/cause.rs`: `Resolver::lookup` gives `Result<Found, Unresolved>`, with a
  `Cause { source, kind, words }` for each source and a `Kind` (`NoAddress`, `Said`, `Unreachable`, `Timeout`,
  `Unreadable`, `NotAsked`). `Failure` of `Stage::Dns` and `DialError::Resolve` keep it as their typed cause;
  `Unresolved::of_error` reads it from any chain. `Resolver::find` and `Resolver::ips` keep the line as a `String`.
- `PodUtils/podcrates:crates/pod-core/src/failure.rs`: `Class::IoErr` (74, `ioerr`) is a failed write to an output that is
  open. `EPIPE` is not in it. `Class::ALL` has 17 items, so a `match` with no `_` arm on a class needs it.
- `PodUtils/podcrates:crates/pod-core/src/names.rs`: `check_node_name` refuses an upper-case ASCII letter (PodUtils/podcrates@T-1682).
  `podssh-relay`'s server already takes this function through `pod_relay::relay`, so only `crates/podssh-ws/src/names.rs`
  kept the old rule.
- In podssh at `d434da877`: `failed_line` in `crates/podssh-cli/src/forwarder/fallback.rs`, `pair_file_said` in
  `crates/podssh-cli/src/pairs.rs`, `unresolved` in `crates/podssh-ws/src/text.rs` (called by `said` in
  `crates/podssh-cli/src/ssh/tries.rs` and by `report` in `crates/podssh-cli/src/pipe/mod.rs`),
  `EX_IOERR` in `crates/podssh-cli/src/output.rs`, `crates/podssh-cli/src/pipe/mod.rs`,
  `crates/podssh-cli/src/job/follow.rs`, `crates/podssh-cli/src/run_cmd/mod.rs` and
  `crates/podssh-cli/src/run_cmd/dry.rs`, and the copy `check_node_name` in `crates/podssh-ws/src/names.rs`.
- The `match` of `code_of` in `crates/podssh-cli/src/ssh/cloud/devtunnel.rs` (feature `devtunnel`) names each class
  with no `_` arm, so it would not build with `Class::IoErr`. The release note says that podssh has no such `match`;
  that is true of the default build only.

## Approach

1. Forwarders: `failed_line` is `ForwarderError::line`; `none_carried` joins the lines and no longer plains them.
2. Pair files: `pair_file_said` takes the `PairError` and says `--pair-file PATH: WHY` from `PairError::File`; the strip
   of the path is gone. `refusal` maps `PairError::File` to Config (78), as `Store`.
3. DNS causes: `crates/podssh-ws/src/unresolved.rs` words each `Cause` by its kind (one clause for each kind and
   source) and keeps the source's own words for `-v` (`details`). `told` replaces the line that the crate wrote for an
   `Unresolved` in the words of an error that holds it; `said` and `detail_of` do it from the chain of an error.
   `podssh_relay::open::words` says a relay host's failure so, and `details` gives what `-v` adds;
   `crates/podssh-cli/src/ssh/transport.rs` logs those at `-v`. The direct road of `crates/podssh-cli/src/ssh/transport/after.rs`
   (`-4` and `-6` too) takes `podssh_ws::resolve::lookup`. `proxy` and `pipe` say the relay's failure by `words` too.
   `text::unresolved` and the two parses of its result are gone.
4. `Class::IoErr`: `crate::exitmap::ioerr()` is `Class::IoErr.exit_code()`; the five sites of `EX_IOERR` use it. The
   constant stays for the manual's row and the match of `EX_IOERR` in tests; the test of `sysexits` holds it to the
   class, and `podssh_ssh::session::UNWRITTEN` too. `devtunnel`'s `code_of` and `refusal_of` of `node_install` take
   the class. The manual's row 74 is podssh's own words, which `pod_manual::facts::failure_classes` does not replace
   (podssh does not call it); it says the same: a write to an open output that failed, and a reader that left is no
   failure.
5. Node names: `podssh_ws::names::check_node_name` is `pod_core::names::check_node_name` (a re-export), so the copy cannot
   differ again. The words of each refusal say "lower-case letters" from `podssh_ws::names::NODE_NAME_RULE`; the manual
   (`podssh node`'s Routes note) and `docs/reverse.md` say it.

## Decision

- DNS: the user line says each source by its kind and never by the TLS library's words; the words stay for `-v`. Lost:
  the system resolver's "found no address" had its own words (`the system resolver: no addresses`), which the clause
  replaces; and a name whose only failure is the system resolver's is said by the clause too ("the system's resolver
  said: ..."), where the old parse left such a line as it came. Both lines are truer, and no test or script read them.
- `-v` shows the details when the failure happens, not at the end of the run, because the typed cause lives where
  the failure is made and `NotReached` carries lines alone (75 constructors). Lost: the order of the detail after the
  error line.
- The lines of `NotReached` stay `String`s: a typed hand-off would change each constructor. The shaping is where the
  typed cause is at hand (`open::words`, the direct road's dial).
- `EX_IOERR` stays a constant (the manual's row and tests read it as a pattern value); code takes the class by
  `ioerr()`. The alternative, no constant, would put `i32::from(Class::IoErr.exit_code())` into each test and the row.
- `check_node_name` is re-exported, not aligned by hand: one definition.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib unresolved::
cargo test -p podssh-ws --lib names::
cargo test -p podssh-relay --lib open::
cargo test -p podssh-ssh --lib session::
cargo test -p podssh-cli --lib ssh::transport
cargo test -p podssh-cli --lib forwarder::fallback
cargo test -p podssh-cli --lib pairs::
cargo test -p podssh-cli --lib exitmap
cargo test -p podssh-cli --lib job::follow
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --test node
cargo test -p podssh-cli --test forwarder_cli
cargo test -p podssh-cli --features devtunnel --lib ssh::cloud::devtunnel
```

`podssh man --llms index > llms.txt` and `podssh man --llms full > llms-full.txt` again, as the manual changed.

## Done

Drafted 2026-12-03 by a drafting agent, with no build, beside the take of `v0.88.0` (another worker's); merged, built
and run by the main session the same day.

- Changed: `crates/podssh-ws/src/unresolved.rs` (new), `crates/podssh-ws/src/text.rs`, `crates/podssh-ws/src/resolve.rs`,
  `crates/podssh-ws/src/names.rs`, `crates/podssh-ws/src/lib.rs`, `crates/podssh-relay/src/open.rs`,
  `crates/podssh-ssh/src/session.rs`, `crates/podssh-cli/src/ssh/transport.rs`,
  `crates/podssh-cli/src/ssh/transport/after.rs`, `crates/podssh-cli/src/ssh/transport/after/words_tests.rs` (new),
  `crates/podssh-cli/src/ssh/tries.rs`, `crates/podssh-cli/src/pipe/mod.rs`, `crates/podssh-cli/src/pipe/relay.rs`,
  `crates/podssh-cli/src/proxy.rs`, `crates/podssh-cli/src/forwarder/fallback.rs`, `crates/podssh-cli/src/pairs.rs`,
  `crates/podssh-cli/src/exitmap.rs`, `crates/podssh-cli/src/exitmap_tests.rs`, `crates/podssh-cli/src/output.rs`,
  `crates/podssh-cli/src/job/follow.rs`, `crates/podssh-cli/src/run_cmd/mod.rs`, `crates/podssh-cli/src/run_cmd/dry.rs`,
  `crates/podssh-cli/src/ssh/cloud/devtunnel.rs`, `crates/podssh-cli/src/node_install/mod.rs`,
  `crates/podssh-cli/src/node_install/ssh.rs`, `crates/podssh-cli/src/node.rs`, `crates/podssh-cli/src/node_unix.rs`,
  `crates/podssh-cli/src/share/file.rs`, `crates/podssh-cli/src/share/mod.rs`, `crates/podssh-cli/src/net/edit.rs`,
  `crates/podssh-cli/src/man/notes_pair.rs`, `docs/reverse.md`.
- Tests: `unresolved::` (one table of each kind and source, the sources joined, a real lookup through a dial's failure),
  `names::a_pair_name_takes_lower_case_letters_alone`, `open::words` through a real resolver
  (`crates/podssh-cli/src/ssh/transport/after/words_tests.rs`), `pairs::tests::a_pair_file_is_named_once` (a real
  missing file, a directory and a file of junk, through both readers; 78), `forwarder::fallback` (one table over each
  `ForwarderError`), `exitmap_tests` (`EX_IOERR` is `Class::IoErr`'s), `session` (`UNWRITTEN`).
- The merge over the take of `v0.88.0` (`846f7f31f`), which had made `check_node_name` a re-export, written "lower-case
  letters" into each refusal and given `devtunnel`'s `code_of` the arm `Class::IoErr => EX_IOERR` (the fix of the gate
  on `main`, `82a0b025b`): one version of each. `names.rs` keeps the take's comment, adds `NODE_NAME_RULE`, and holds
  one test, the draft's table with the take's cases (`web-1`, `0x`) and its words ("only lower-case letters"). The
  refusals of a route, a share and a label say `NODE_NAME_RULE` (the draft's side; the take's text was the same words,
  and a share's had lost "not first '-' or '.'"). `devtunnel.rs`, `node_install/ssh.rs` and `docs/reverse.md` keep
  `main`'s side. Clippy asked for `std::slice::from_ref` in a test of `unresolved.rs`; rustfmt reflowed five files.
- Results (2026-12-03, Linux x86_64, Rust 1.99.0): `cargo test -p podssh-ws --lib`, 75 passed; `-p podssh-relay --lib
  open::`, 1; `-p podssh-ssh --lib session::`, 6; `-p podssh-cli --lib`, 1,525 (the first run found `llms-full.txt`
  behind the manual's new words on routes; made again by `podssh man --llms index` and `--llms full`, `llms.txt`
  unchanged); `--lib ssh::transport` 8, `forwarder::fallback` 5, `pairs::` 12, `exitmap` 17, `job::follow` 4, `man::`
  79; `--test node` 18, `--test forwarder_cli` 16; `--features devtunnel --lib ssh::cloud::devtunnel` 2. The suites of
  `podssh-cli`, `podssh-relay`, `podssh-ssh` and `podssh-ws` whole (`--no-fail-fast`): 4,633 passed, 3 failed
  (`job_far`'s three, the `rm` stand-in of this host). Clippy `-D warnings` of the four packages, and of `podssh-cli`
  with `devtunnel`, `iroh-test` and `warp`: clean. `cargo fmt -- --check` of the four: clean.
- Left: the gate's jobs on macOS and Windows (the push).

# T-1124: `ping` drops `--iroh-ticket` with no destination, refuses iroh with 64 in a build without it, and five lines that are not true

**Source:** the outside black-box pass of 2026-12-04 (a debug binary of `main` at `86294a7`, the documents alone), findings 3, 4 and 14
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

1. `podssh ping --iroh-ticket garbage`, with no destination, measured the relay leg and exited 0, also with `--json`.
   The ticket was dropped in silence. With a host it is 64, with `--nodes` 64, and `--direct` with no destination 64.
2. In a build without the feature `iroh`, `podssh ping node://lab --iroh-ticket abc` and `podssh ping iroh:abc` exit 64
   with "the iroh road is not in this build". `podssh ssh` and `podssh node --iroh` exit 70 for the same condition, and
   the manual says "A build with no iroh road refuses iroh (70)".
3. `ping --nodes Lab,lab` writes `node://Lab: "node://Lab": the label ...` (the node twice), and counts the bad name as
   a node that did not answer (exit 1); `--nodes ,` is 64 before anything.
4. The login line reads `ssh root@node://lab`; a user writes `node://root@lab`.
5. `connect and true, 1 runs`.
6. `the Piping Server road: failed after 0.0 ms, ... not tried: ...`: a road that was not tried did not fail after a time.
7. `podssh help ping >/dev/full` says `podssh --help: the output could not be written`, where each other verb names
   itself (`podssh man:`, `podssh play:`).

## Premise

- `run` in `crates/podssh-cli/src/ping/mod.rs` refused `--direct` alone among the flags of a destination when no
  destination was given; `--iroh-ticket`, `-p`, `-l`, `-i` and `-J` were read by nothing on that path.
- `crates/podssh-cli/src/ping/node.rs` (`run`, the entry of dispatch) had no check of the build; the 64 came from the
  resolution, which makes each refusal a usage error. `crates/podssh-cli/src/ssh/mod.rs` checks `iroh::is_iroh` and
  `--iroh-ticket` against `cfg!(feature = "iroh")` first and gives `EXIT_NOT_IMPLEMENTED` (70), as
  `crates/podssh-cli/src/node.rs` (`iroh`) does.
- `listed` in `crates/podssh-cli/src/ping/nodes.rs` refused an empty name alone; a name that the label check refuses
  went to the resolution of each node, and its refusal, which quotes the destination (`"node://Lab": ...`), passed
  `crate::each::unlabeled`, which strips the bare name only.
- `destination` in `crates/podssh-cli/src/ping/mod.rs` wrote `USER@HOST`, and the host of a node is its shown name,
  `node://NAME`. `misplaced_user` in `crates/podssh-cli/src/ssh/cloud.rs` refuses that form as a destination (T-828).
- `Cold::line` in `crates/podssh-cli/src/ping/cold.rs` wrote "runs" for each count.
- `piping_link` in `crates/podssh-cli/src/ssh/road_pair.rs` ends the unasked Piping Server road with an error that
  begins "not tried: ", and `road_line` in `crates/podssh-cli/src/ping/node.rs` wrote each error after "failed after".
- `Parsed::Help(section)` in `crates/podssh-cli/src/dispatch.rs` went to `output::deliver` as the verb `--help`, for
  the top help and for a verb's alike.

## Approach

1. `crates/podssh-cli/src/ping/early.rs` (new): `unbuilt`, the 70 of an `iroh:TICKET` destination or `--iroh-ticket`
   in a build with no iroh road, in the words of `crate::ssh::iroh::refusal` and `not_built`, called first in
   `ping::node::run` (before `--nodes` too, as `podssh ssh` checks the build before anything); and
   `without_destination`, one table of the flags of a destination (`--direct`, `--iroh-ticket`, `-p`, `-l`, `-i`,
   `-J`), each refused with 64 when no destination is given, in the place of the check of `--direct` alone.
2. `listed` checks each name of `--nodes` with `crate::ssh::node::destination`, the check of `ping node://NAME`, and
   refuses `--nodes TEXT: WHY` with 64 before anything. `Outcome::failed` strips the quoted name too. The last line
   says "1 of 1 node answered".
3. `login_shown` in `crates/podssh-cli/src/ping/mod.rs`: the user after `SCHEME://` (`node://root@lab`), else before
   the host (`root@iroh:TICKET`, as that form takes it).
4. `Cold::line`: "1 run".
5. `NOT_TRIED` and `Measured::not_tried` in `crates/podssh-cli/src/ssh/road_probe.rs`; `piping_link` writes its error
   with that head, and `road_line` says `ROAD: not tried: WHY` with no time.
6. A verb's help is delivered under the verb's name (`podssh ping:`); the top help keeps `podssh --help:`.
7. The manual (`crates/podssh-cli/src/man/notes_ping.rs`) and `docs/cli.md` say the new refusals and the 70.

## Decision

- The flags of a destination refused with none are those whose row says they are a destination's (`-p`, `-l`, `-i`,
  `-J`) or a node's (`--iroh-ticket`), with `--direct`. `-F` and `-o` are not refused: a file of `ssh_config` and an
  option can name what the relay leg reads, so a refusal could break a run that works. Lost: one row for each flag of
  `ping` that would never be read with no destination; that would refuse `-F none`, a common guard in scripts.
- The 70 comes before `--nodes` and before the flags of a destination, as in `podssh ssh`: no flag of the run makes the
  road, and the user's remedy is the build. Lost: 64 for `--iroh-ticket` with no destination in that build, which names
  a fault that the user would hit next.
- A bad name of `--nodes` is said in the words of `node://NAME` (`--nodes Lab,lab: "node://Lab": the label ...`): the
  words of a label are T-1123's, and the line names which name of the list is bad. Lost: a line of its own for
  `--nodes`, which would be a second copy of the label's rule.
- The JSON of a road not tried keeps `started: true` and its error, which begins "not tried: ". Lost: a field `tried`,
  a change of the schema for a road that the error names already.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib ping::
cargo test -p podssh-cli --lib man::
cargo test -p podssh-cli --test ping bad_flags_are_refused_before_anything_connects
cargo test -p podssh-cli --test output_full
cargo test -p podssh-cli --features iroh-test --test ping bad_flags_are_refused_before_anything_connects
cargo test -p podssh-cli --test ping_nodes --test net
cargo clippy --locked --all-targets -p podssh-cli -- -D warnings
```

## Done

Drafted 2026-12-04 by a drafting agent. Files:
`crates/podssh-cli/src/ping/early.rs` (new), `crates/podssh-cli/src/ping/mod.rs`, `crates/podssh-cli/src/ping/node.rs`,
`crates/podssh-cli/src/ping/nodes.rs`, `crates/podssh-cli/src/ping/nodes_tests.rs`, `crates/podssh-cli/src/ping/cold.rs`,
`crates/podssh-cli/src/ssh/road_probe.rs`, `crates/podssh-cli/src/ssh/road_pair.rs`, `crates/podssh-cli/src/dispatch.rs`,
`crates/podssh-cli/src/man/notes_ping.rs`, `crates/podssh-cli/tests/ping.rs`, `crates/podssh-cli/tests/output_full.rs`,
`docs/cli.md`. Tests: `ping::early::tests::each_early_refusal_has_its_code_and_its_flag` (one table: the flags, the
destination and the build, then the code and the words; the 70 of the no-iroh build holds in either build),
`ping::node::tests::a_road_not_tried_says_no_time`, `ping::joined_tests::the_login_is_shown_in_the_form_of_its_destination`,
rows of `ping::nodes::tests` and `ping::cold::tests`, the table of `bad_flags_are_refused_before_anything_connects`
(each row's code, 64 or 70 by `cfg!(feature = "iroh")`, and one line), and rows of `output_full`.

Merged and run 2026-12-04 by the main session (Linux x86_64, Rust 1.99.0): `cargo test -p podssh-cli --lib` 1532
passed, 1 ignored (its `ping::` and `man::` among them, `man::` 79; after `llms-full.txt` was written again);
`--test ping` 17 passed, its table with one line for each row, the old rows too; `--features iroh-test --test ping
bad_flags_are_refused_before_anything_connects` passed; `--test output_full` 1, `--test ping_nodes` 3, `--test net`
13, each passed. Clippy (`-D warnings -A clippy::collapsible_if`) asked for a type of the table's row in
`each_early_refusal_has_its_code_and_its_flag` (`type_complexity`); with it, clippy and `cargo fmt -p podssh-cli --
--check` are clean. `llms.txt` did not change.

Added at the merge, from T-1123: `ping/node.rs`'s `is_node` read the refusal of a node's name as "not a node", so
`podssh ping Lab`, a member of an older owner's net that no pair can take, went on to be measured as a host named
`Lab`. `is_node` now gives the refusal, and `ping` refuses it (64) in the words of `podssh ssh`, for `node://Lab` too:
a row of `bad_flags_are_refused_before_anything_connects`, and `ping Lab` and `ping node://Lab` in T-1123's
`a_member_named_in_upper_case_is_refused_before_any_road` (`tests/names.rs`, 2 passed). The planted defects wait for
the release checks (Q88).

# T-1199: The smaller lines and documents of the third outside black-box pass

**Source:** the third outside black-box pass of T-809 (two testers with a debug binary of `main` at `7930635`, README, `docs/` and `podssh man`, no source; this host's loopback, the default relay and OpenTunnel), 2026-12-09
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The pass found lines that are not true or not clear, and documents that leave a case out (each reproduced unless said):
1. `share`'s refusals of a non-regular `--shares` suggest a process substitution, `<(...)`, which `share` then refuses as a
   symbolic link (78).
2. `chat --timeout abc` and `--timeout 0` say `podssh: bad --timeout`, where each other refusal of `chat` says `podssh chat:`.
3. `keygen -R x -f FILE -q` prints "Host x not found in FILE" (0), where the manual says `-q` prints nothing but a failure.
4. `chat --listen` with stdin at `/dev/null` leaves as its first peer comes, so that peer's message is not delivered (the
   peer exits 75); the manual should say that `--linger` is needed to receive it. Seen once.
5. With `https_proxy` and `HTTPS_PROXY` both set, the lowercase one wins; the manual says only "through HTTPS_PROXY".
6. `funnel unix-connect:/nonexistent` publishes and fails at each visitor (502), where `pipe` refuses a missing socket at
   once (69); say so, or check the socket at the start as `pipe` does. Seen once.
7. `pipe tcp-listen:ADDRESS:0` with an address of another host gives 69, "Cannot assign requested address"; EXIT STATUS names
   77 for a bind that the host refuses only.
8. `keygen -y` reads a private key that others may read and prints its public key; OpenSSH refuses such a key. Decide
   whether to say a line (a warning) or refuse, as `ssh -i` does (T-822's rule for a key file).

## Premise

- Each item quotes the testers' runs; UNVERIFIED against the code until each is read.

## Approach

1. Each item: fix the line or the manual, or record a `## Decision` where the behaviour stays.
2. One test where a family of lines has one rule (the prefix of a command's refusals).

## Prove

`cargo test -p podssh-cli --lib` (the manual's rules) and the tests of each command changed.

## Correction

- Item 8: `podssh ssh -i` does not refuse a key that others can read; it says a warning and uses it
  (`podssh-ssh/src/keys_words.rs`, `warn_if_readable_by_others`). `keygen -y` now says the same line and prints.
- Item 1: the hint comes from `pod-core`'s `read_own` (PodUtils/podcrates), not from podssh; `share` strips it.

## Done

2026-12-09, Linux x86_64. 1. `share`'s refusal of a pipe or a link no longer offers `<(...)`, which a node that reads its
share file for each session cannot use (`share/file.rs`, `plain`; the words are pod-core's, asked in COORD-178 item 4,
#416). 2. A bad `--timeout` of a verb of the gate says the verb: `podssh chat: bad --timeout "abc": ...`
(`dispatch/command.rs`). 3. `keygen -R x -f FILE -q` says nothing of a host not found (`keygen_hosts.rs`). 4. The manual
says that a chat listener with stdin at /dev/null does not deliver the first peer's message, and that `--linger` does.
5. The manual says that `https_proxy` wins over `HTTPS_PROXY`. 6. `funnel unix-connect:PATH` with no such socket ends at
once, exit 69, `unix-connect:PATH: No such file or directory` (`funnel.rs`). 7. The manual says that a bind of
`pipe tcp-listen` to an address that is not this host's is 69. 8. `keygen -y` on a key file that others can read warns once
and goes on, as `ssh -i` does (`keygen_mode.rs`; the Correction). `cargo test -p podssh-cli --lib` (1658 passed),
`--test keygen --test keygen_known_hosts --test share --test non_interactive` and the `chat_*` and `funnel_opentunnel`
targets (75 passed, 0 failed); clippy and fmt of the gate clean; the binary: items 2, 6 and 8 as written.

# T-1410: podssh started under the names `ssh`, `scp` and `sftp` does not act as those programs

**Source:** a user's request of 2026-12-29, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A tool that runs `ssh`, `scp` or `sftp` by name cannot use podssh with no change of its own.

## Premise

- Asked 2026-12-29: podssh in the place of `ssh`, `scp`, `sftp` and `rsync`. The list of what such a caller needs is not drafted.

## Approach

Draft the list of needed behaviour first. Then take the verb from the name that started the program.

## Prove

Under each name, the calls of the list behave as OpenSSH's, against OpenSSH as the judge. A unit test with a stand-in: `cargo test -p podssh-cli`.

## Correction

2026-12-31: the same wish as T-1418. Its points are in T-1418.

## Done

2026-12-31: closed as a duplicate of T-1418, with no code. The Prove above is not run here; it is the one of T-1418.

# T-1418: podssh does not act as `ssh`, `scp` or `sftp` when it is started under that name

**Source:** the nine points of a user's agent on a drop-in for OpenSSH, 2026-12-29, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

Programs and people type `ssh`, `scp` and `sftp`, and `rsync -e` and `GIT_SSH` start a program by one name. podssh needs its verb first, so
it is no drop-in for them without a script.

## Premise

- Read: `crates/podssh-cli/src/main.rs` and the dispatch look at no name of the program.

## Approach

A link or a copy named `ssh`, `scp` or `sftp` runs that verb. An option that podssh refuses names the real program, which is started only
where the user asked for that way back. Never a loop where podssh finds itself as the real program.

Also: `rsync` is asked (`rsync -e` above), and the list of the needed behaviour is drafted first (merged from T-1410, 2026-12-31).
From the gap list of ToolKit's wrappers: under the name `ssh`, a name of a mux home goes through that warm connection, as a user of
`ssh NAME COMMAND` expects.

## Prove

`rsync -e`, `git` and `scp` through links in a PATH of their own against `sshd`: the same exit codes and bytes as with OpenSSH.

# T-1427: No one document gives the capabilities, the JSON versions and the exit codes of this podssh

**Source:** the gap list of ToolKit's wrappers, 2026-12-31, no issue
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A program probes flags with `--help` and reads stderr to learn what a version of podssh can do. An update can change what it parses.

## Premise

- Read: each object has its own `schema` number (`crates/podssh-cli/src/mux/outcome.rs:86`); no command lists them.
- Read: no directory of JSON schema files is in the repository.

## Approach

`podssh compat --json`: the verbs and flags that a program may rely on, the `schema` of each JSON form, the reason words and the exit
table. A JSON schema file for each form, held to the code by a test. `--json` on `mux exec`, `check`, `list` and `connect`
(T-1364 holds the failure line).

## Prove

A test that a form which changes without a new `schema` number fails. Run with `cargo test -p podssh-cli`.

## Done

2027-01-01. The compat command reads the build's flag, reason and exit tables before
process setup. The versioned forms have schema files under docs/schemas.
Mux list has a document and exec and connect keep their stdout streams.
