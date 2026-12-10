This file holds the work that makes podssh usable by programs and agents: JSON forms of `doctor`,
`man` and the result of `ssh`, `podssh status`, the end-to-end check in the binary, `podssh
ping`, an MCP server, and a log of sessions. stdout carries the answer and nothing else
(`docs/architecture.md:349-350`). `serde` and `serde_json` are already dependencies of the binary
(`crates/podssh-cli/Cargo.toml:205`), so no entry here needs a new crate for JSON.

# T-049: `podssh doctor --json` (GitHub #9)

**Source:** GitHub #9 (Nemo-010, 2026-10-08); the `--format json` of TeddyHuang-00/sshping and
Petyok/SSHub (GitHub #22, #23; read in the reports, not verified here). Measured on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh doctor` is the first command that an agent runs on a new host, and its report is text
with `ok`, `FAIL` and `????` labels. To branch on one check, an agent must parse English text.
`--json` is refused.

## Premise

Measured with `target/debug/podssh.exe`: `podssh doctor --json` exits 64 with "unknown flag
'--json'" before any check runs.

Read, at `bc13eee`: each check goes through `Report::line` with a name and a `Verdict`
(`crates/podssh-cli/src/doctor/mod.rs` lines 115-135), which prints it at once and cleans the detail
with `podssh_ws::text::one_line` (line 138). `finish` prints the counts and exits 1 when a check
failed (lines 156-168). The sections are "this host", "egress" and "relay" (lines 76-100).
`doctor` already parses JSON with `serde_json`
(`crates/podssh-cli/src/doctor/relay_checks.rs`, line 119 at `24f3e2a`).

## Approach

1. Make `Report` keep each line (section, name, `Verdict`, the cleaned detail)
   (`crates/podssh-cli/src/doctor/mod.rs` lines 97-162 at `bc13eee`). The text renderer still prints each line
   when its check ends.
2. With `--json`, print nothing until the end; then write one JSON object to stdout: `schema`
   (1), `podssh` (the version), `os`, `arch`, `checks` (each with `section`, `check`, `status`
   and `detail`) and `counts` (`ok`, `fail`, `unknown`). `status` is "ok", "FAIL" or "unknown",
   the shape of GitHub #9. The exit code does not change.
3. One model and two renderers, as `podssh man` has (`crates/podssh-cli/src/man/model.rs`).
4. Add the row to `DOCTOR_FLAGS` (`crates/podssh-cli/src/flags/relay.rs:227-304`), read it into
   `Parsed::Doctor` (`crates/podssh-cli/src/tree.rs` lines 172-181 and 384-392 at `c6f09a8`), and pass it on in
   `crates/podssh-cli/src/dispatch.rs:267-333`. `tree.rs` has 454 lines and `dispatch.rs` 448:
   keep the additions small, or split first.
5. The JSON carries the same detail strings as the text, which hide proxy credentials and
   tokens today (`crates/podssh-cli/tests/doctor.rs:142-167`).
6. Change the `doctor` notes (`crates/podssh-cli/src/man/notes.rs:313-408`) and
   `docs/cli.md` lines 1329-1347 at `48a8744` in the same commit.

## Decision

Recommendation: `--json` writes one JSON document when a one-shot report is complete (`doctor`,
`man`, `status`, `relay`, `ping`); `--jsonl` stays for the events of a long run (`chat`, `cp`,
`ts`: `crates/podssh-cli/src/flags.rs`, lines 272-273 at `7aa955a`, `crates/podssh-cli/src/flags/copy.rs:71-72`,
`crates/podssh-cli/src/flags.rs:411-412`). `--jsonl` also makes the run
non-interactive and starts the `--timeout` rule
(`crates/podssh-cli/src/non_interactive.rs:56-64`, 187-203), which a bounded report does not
need. `--jsonl` everywhere lost for that reason. `--format json` lost because podssh's other
output choices (`--roff`, `--no-pager`) are plain switches.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test doctor -- json      # new tests in crates/podssh-cli/tests/doctor.rs
PODSSH_OFFLINE=1 target/debug/podssh doctor --json </dev/null >doctor.json
echo "exit=$?"
cargo test -p podssh-cli --test doctor -- --ignored  # the live relay, on request
```

The new tests run the binary offline, as `crates/podssh-cli/tests/doctor.rs:110-131` does: stdout
is one JSON object; each text line has an item with the same check, status and detail; the
counts agree; a planted proxy password and a planted token do not appear. Planted defect: leave
the last check out of the JSON; the parity test fails.

## Done

2026-10-09, in the commit "podssh doctor --json".

- `Report` (`crates/podssh-cli/src/doctor/mod.rs`) keeps each line: section, check, status and
  the cleaned detail. Without `--json` it prints each line when its check ends, as before;
  with `--json` it prints nothing until `finish`, then one object: `schema` 1, `podssh`, `os`,
  `arch`, `checks` and `counts`. The flag is a row of `DOCTOR_FLAGS`, read into
  `Parsed::Doctor` and passed in `DoctorArgs`. The manual's note and `docs/cli.md` say the
  same.
- Prove: `cargo test -p podssh-cli --test doctor -- json`: 2 passed.
  `json_has_each_check_of_the_text` runs the text and `--json` offline with one HOME: each
  text line is rebuilt from its item (status, check and detail) and equals it, in order, with
  its section, and the counts agree. `json_shows_no_proxy_password_and_no_token` plants both.
  `PODSSH_OFFLINE=1 target/debug/podssh doctor --json` printed one object, exit 0 (7 ok, 1
  unknown on Windows).
- Plant: the last check left out of the JSON; the parity test failed (7 items for 8 lines).
- In the container gate, the parity test first failed: two runs bound different ports, and the
  doctor runs of parallel tests each copied the debug binary into `/dev/shm` and filled it, so
  one run reported it full. The test now masks digits, and the doctor runs of the test file
  take turns; it then passed 3 times of 3 in the container. That gate run had interop 103 of
  103 and 65 flag spellings in groff and mandoc.

# T-050: `podssh man --json`: the commands, flags, keywords, variables and exit codes as data (GitHub #10)

**Source:** GitHub #10 (Nemo-010, 2026-10-08); GitHub #23 (a table of flags and commands that an
agent can read). Measured here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

An agent that has only the binary cannot list which flags work, which are accepted with no
effect, and which are refused, without parsing the help or the man page. The tables that hold
these facts have no renderer for programs.

## Premise

Measured: `podssh man --json` exits 64 ("unknown flag '--json'"). `podssh --help --json` exits 0
and prints the text help, so it drops `--json` silently (T-010).

Read: the data is in tables already. Commands and flags: `VERBS`
(`crates/podssh-cli/src/flags.rs:409-488`), each row with its kind and `instead` (lines 19-47 at `22c3b88`),
and the availability (lines 443-451 at `22c3b88`). Arguments: the parser
(`PodUtils/podssh:crates/podssh-cli/src/man/model.rs:204-208`). Keywords:
`crates/podssh-cli/src/ssh/keywords.rs:25-147`, with the stated defaults (lines 99-104 at `22c3b88`).
Variables: `crates/podssh-cli/src/man/facts.rs:46-291`. The files and the exit codes were text
blocks only (`crates/podssh-cli/src/man/facts.rs` lines 100-145 and 231-271 at `332ee58`), and the blocks of the
manual do not keep the kind and the `instead` of a flag.

## Approach

1. A third renderer (new: crates/podssh-cli/src/man/json.rs) walks the tables, not the blocks.
2. Move the exit codes into a table that both `exit_status`
   (`crates/podssh-cli/src/man/facts.rs` lines 239-280 at `332ee58`) and the JSON read; the test at lines 379-393
   keeps checking the constants. Do the same for FILES.
3. The shape: `schema`, `podssh`, `commands` (name, aliases, about, availability "works",
   "not-implemented" or "not-in-build", arguments, and flags with short, long, value, kind
   "supported", "accepted" or "refused", help and instead), `ssh_keywords` (honoured, with
   value, help and default; ignored; refused, with the reason), `variables`, `files` and
   `exit_codes`.
4. `podssh man --json` writes all; `podssh man --json SECTION` writes one command; `--json` with
   `--roff` is a usage error (64). No pager for JSON
   (`crates/podssh-cli/src/man/mod.rs` lines 73-78 at `332ee58`).
5. The JSON is the same on each host: no path from `HOME` (`docs/cli.md:58-59`).
6. Add the row to `MAN_FLAGS` (`crates/podssh-cli/src/flags.rs:424-431`), the field to
   `man::Request` (`crates/podssh-cli/src/man/mod.rs:160-167`), and the parse
   (`crates/podssh-cli/src/tree.rs:274-283`). JSON for `--help` stays with T-010.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test man_json   # new: crates/podssh-cli/tests/man_json.rs
cargo test -p podssh-cli --test man_flag_parity
target/debug/podssh man --json </dev/null >man.json
echo "exit=$?"
```

The new test reads the JSON and requires each flag that `--help` shows, with the same kind and
value name, through the readers of `crates/podssh-cli/tests/man_extract/mod.rs`; each keyword of
the three lists; each variable; and each exit-code constant. The bytes are the same with an
empty environment and with a planted token. Planted defect: drop the `instead` of the refused
rows; the test fails.

## Done

2026-10-09, in the commit "podssh man --json".

- `PodUtils/podssh:crates/podssh-cli/src/man/json.rs` (new) walks the tables: `schema` 1, `podssh`, `options`,
  `commands` (name, aliases, about, `availability` works, not-implemented or not-in-build, usage,
  `arguments` from the parser, and `flags` with short, long, value, `kind` supported, accepted,
  refused or not-in-this-release, help and `instead`), `ssh_keywords` (honoured with value, help
  and default; ignored; refused with the reason), `variables`, `files` and `exit_codes`. A
  command that does not work has no option but `--help`, as in `--help` and the manual (T-233).
- `crates/podssh-cli/src/man/data.rs` (new) holds FILES and EXIT STATUS as data; the text and the
  man page render them from there, byte for byte as before (compared with `cmp`).
- `--json SECTION` takes a command (or an alias) or the tables `environment`, `files` and
  `exit-status`; a prose topic is refused with exit 64 and the text to read; so is `--json
  --roff`. JSON is never paged. The flag is a row of `MAN_FLAGS`; the manual's note and
  `docs/cli.md` describe it. The readers of the tests give each `--help` row with its
  description now (`option_rows`, `help_descriptions`).
- Prove: `cargo test -p podssh-cli --test man_json`: 4 passed (each flag of each working
  command's `--help`, with its value name, kind and what to use instead; each keyword of the
  three lists, each variable and each exit-code constant; the same bytes with an empty
  environment and with a token and another HOME; one section, and the refusals).
  `cargo test -p podssh-cli --test man_flag_parity`: 5 passed. `target/debug/podssh man --json`:
  one object, exit 0.
- Plant: `instead` dropped; the test failed at `ssh: --background` (none for `& in the shell`).
- `sh scripts/dev.sh check`: green; interop 103 of 103, 65 flag spellings in groff and mandoc.

# T-051: `podssh status`: one line of JSON about the state of this host (GitHub #11)

**Source:** GitHub #11 (Nemo-010, 2026-10-08); GitHub #23 ("machine-readable config and
state"). The operator's ruling on Q8 (2026-10-08): after M3 and before M4, with T-049,
T-050, T-012 and T-052. Measured here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The help shows `podssh status` as "one-shot state, one line, machine-readable", but it exits
70. An agent wants a cheap call before anything else: the relay hosts in effect, whether a
token is cached and for which host, whether a host key is known, and whether podssh has a
terminal.

## Premise

Measured: `podssh status` exits 70 with "'status' is not implemented yet; nothing was done.";
`podssh status --json` exits 64 (unknown flag).

Read, at `c6f09a8`: the verb has no flags (`crates/podssh-cli/src/flags.rs` lines 409-410), an
owner row (line 429) and no arguments (`crates/podssh-cli/src/positionals.rs` line 50). Each fact
has a local source that
opens no connection: the relay list (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:134-152`,
`PodUtils/podssh:crates/podssh-relay/src/pool.rs:109-122`); the token cache
(`PodUtils/podssh:crates/podssh-relay/src/cache.rs:86-106`, which returns the token itself in `Cached`, lines
29-33); a host key (`crates/podssh-ssh/src/known_hosts.rs:90-96`, 90-98); the attachment
(`crates/podssh-cli/src/non_interactive.rs:68-70`); the proxy, shown with no credentials
(its `Display`, `PodUtils/podssh:crates/podssh-ws/src/proxy.rs:70-75` since T-070).

## Approach

1. The syntax: `podssh status [OPTIONS] [[user@]host[:port]]`, with the relay flags of `doctor`
   (`crates/podssh-cli/src/flags/relay.rs:227-304`). Remove the owner row, and add "status" to
   `DISPATCHED` (`crates/podssh-cli/tests/flag_table.rs:110-152`).
2. Write one line of JSON to stdout and exit 0 (64 for a usage error). No text form: `doctor`
   is the report for people.
3. The fields: `schema`; `podssh`; `relays` (host, port) and `relays_from` ("--relay-host",
   "PODSSH_RELAY" or "default and pool"); `pool` (cached, fetched, hosts); `token` (`source`
   "PODSSH_RELAY_TOKEN", "cache" or "none", the host it is cached for, the expiry), never the
   token; `proxy` (the variable and host:port) or null; `offline`; `attachment` and the
   terminal state of stdin and stdout; and `host` (the name filed in `known_hosts`, known or
   not, the key types) when a destination is given.
4. Add `cache::peek`, which gives the expiry and the path and never the token, so `status`
   cannot hold a token at all.
5. No network, no DNS and no write: unlike `doctor`, `status` makes no probe file.
6. Until T-057 is done, the cache key is the first host of the list; show it as it is.
7. Change in the same commit: the manual's notes and examples, `docs/cli.md`, and the command
   table of `docs/STATUS.md`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test status   # new: crates/podssh-cli/tests/status.rs
PODSSH_OFFLINE=1 target/debug/podssh status github.com </dev/null
echo "exit=$?"
```

The tests run the binary with a scratch `HOME` and `XDG_CACHE_HOME`: one line that parses as
JSON; the relay list for the flag, the variable and the default; a planted cached token and a
`PODSSH_RELAY_TOKEN` that never appear; `host.known` true for a fixture `known_hosts` entry and
false without it; the cache directory unchanged after the run. Planted defect: print the
`Cached` value with its token; the secret test fails.

## Done

2026-10-09, in the commit "podssh status: one line of JSON about this host".

- `crates/podssh-cli/src/status.rs` (new): `podssh status [--relay-host HOSTS] [--relay-addr
  HOST=IP] [[user@]host]` writes one line: `schema`, `podssh`, `relays` and `relays_from`,
  `pool` (`pool::cached`: whether, when, how many), `token` (source `PODSSH_RELAY_TOKEN`, `cache`
  or `none`; `for` the deployment key of T-057; `minted_at`, `expires_ms`, `usable`), `proxy`
  (the variable and `host:port`, or the error), `offline`, `attachment`, `stdin_tty`,
  `stdout_tty`, and `host` (the name in `known_hosts`, `known`, `key_types`). The destination
  meets `check_target`, as for `ssh`. A bad flag or destination is 64, a bad variable 78.
- `cache::peek` reads an entry without its token field: the token is never in memory.
- `Parsed` moved to `crates/podssh-cli/src/parsed.rs`, re-exported by `tree.rs` (483 lines,
  now 358), to make room for `Parsed::Status`. The owner row of `status` is gone, and the test
  of the owner rows lists `status` as dispatched; the dispatch test of an unimplemented verb
  uses `relay` now.
- The manual has notes for `status` and an example; `docs/cli.md`, the command table of
  `docs/STATUS.md`, `README.md` and `AGENTS.md` (section 1) list `status` as working.
- Prove: `cargo test -p podssh-cli --test status`: 3 passed (one line of JSON; the relays for
  the flag, the variable and the default; a refused destination; a planted cached token and
  `PODSSH_RELAY_TOKEN` absent, the cache listing equal before and after; `known` true for a
  fixture `known_hosts` entry and false for another host, `[unknown.example]:2222`).
  `PODSSH_OFFLINE=1 target/debug/podssh status github.com` printed one line, exit 0.
- Plant: the token of the cache in the line; the secret test failed.
- `cargo test --no-fail-fast`: 770 passed, 0 failed, 7 ignored. `sh scripts/dev.sh check`:
  green; interop 103 of 103; the man page shows each of 66 flag spellings, `status` included.

# T-052: `podssh doctor --full`: the end-to-end checks of `sandbox-check.sh`, in the binary (GitHub #13)

**Source:** GitHub #13 (Nemo-010, 2026-10-08); the `ping` of lablup/bssh and the `doctor` of
VLOD-ZDOV/quic-ssh (GitHub #22; read in the reports, not verified here). Measured on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The end-to-end check of a host is `scripts/sandbox-check.sh`, which needs a checkout and a
shell. A host that has only the binary cannot show that the SSH handshake and the host-key
check work through the relay.

## Premise

Measured: `podssh doctor --full` exits 64 (unknown flag); `podssh selftest` exits 64 (unknown
subcommand).

Read, at `bd626c7`: the script runs `doctor` (`scripts/sandbox-check.sh` lines 93-97), a banner exchange through
`podssh proxy` (lines 99-109), `keygen` with `podssh ssh -T` and `-tt` to GitHub (lines 111-132),
two prompts with nobody to answer them (lines 134-170), and OpenSSH with podssh as its
`ProxyCommand` (lines 172-185); each step has a verdict since T-006. `doctor` already opens a forward
session to `github.com:22` and checks the host key against GitHub's published keys
(`crates/podssh-cli/src/doctor/relay_checks.rs` lines 170-207 at `bd626c7`, keys at lines 30-34): that covers the
banner step. The script's `ssh` steps trust the key on first use (`accept-new`, line 65), not by
equality, and its `-tt` step never reaches a pty request: GitHub refuses the key before a
channel opens. `keygen::generate` makes a key in memory (`crates/podssh-ssh/src/keygen.rs:80-93`),
and `crates/podssh-ssh/src/keys.rs:170-202` offers a key to the server.

## Approach

1. `--full` adds the check `login` after `forward`: a new forward session (as
   `crates/podssh-cli/src/doctor/relay_checks.rs:194-215`), an SSH handshake that accepts only a
   key of `GITHUB_KEYS` (equality; the probe `crates/podssh-ssh/src/probe.rs:18-28` records a
   key the same way), then public-key authentication as `git` with a throwaway Ed25519 key from
   `keygen::generate`. The key stays in memory and is never written.
2. Verdicts: a refused key is `ok` ("the handshake, the host key and the authentication path
   work through the relay"); another host key is `FAIL`; a transport failure is `FAIL`, with
   the relay's reason (`crates/podssh-ssh/src/relay_stream.rs:51-67`); no relay host is `????`.
3. Bound each step with the doctor's limit (`crates/podssh-cli/src/doctor/relay_checks.rs:30`),
   and the whole check too.
4. No `-tt` line: with GitHub, authentication fails before a channel, so a pty request cannot
   be tested; the notes say so. No OpenSSH step (Decision).
5. The line joins the JSON of T-049. The script can call `doctor --full` and keep its OpenSSH
   step.
6. Change `DOCTOR_FLAGS` (`crates/podssh-cli/src/flags/relay.rs:227-304`), the `doctor` notes
   (`crates/podssh-cli/src/man/notes.rs:313-408`) and `docs/cli.md` lines 1329-1347 at `48a8744` in the same commit.

## Decision

Recommendation: no OpenSSH step in the binary. `AGENTS.md` (section 5, rule 3) allows a program
that a probe found, but the step measures OpenSSH more than podssh. In both measured sandboxes,
OpenSSH stopped at once with "No user exists" (`docs/STATUS.md`, "In the operator's real
sandboxes, measured"), which the `user` check of `doctor` already reports. The alternative, run
`ssh` when `PATH` has it, lost for these reasons; the script keeps the step.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test doctor -- full
cargo test -p podssh-cli --test doctor -- --ignored full   # the live relay and GitHub, on request
sh scripts/test_in_box.sh path/to/static/podssh            # the Podman box: login ok
```

Offline, `--full` adds one `????` line and no `FAIL`. A unit test of the verdict, as
`crates/podssh-cli/src/doctor/relay_checks.rs:408-424` tests the keys: a refused key gives `ok`,
another host key gives `FAIL`. Planted defect: a handshake that accepts any host key; the
wrong-key test fails.

## Done

2026-10-09, in the commits "podssh doctor --full logs in to GitHub with a key made for the
check" (the code) and "T-052 measured in the box: login ok" (this record):

- `podssh_ssh::probe::login` (`crates/podssh-ssh/src/probe.rs`): the key exchange, a host key
  that must have one of the named fingerprints, then public-key authentication with an Ed25519
  key from `keygen::generate`, kept in memory; the whole login is bounded. Its outcome is
  `Refused`, `Accepted` or `WrongHostKey`.
- `--full` (a row of `DOCTOR_FLAGS`, read into `Parsed::Doctor` and `DoctorArgs`) adds `login`
  after `forward`, through the same relay path (`open_github`, shared with `forward`), with the
  host key that `forward` identified. A refused key is `ok`; another host key or a broken link
  is `FAIL` (with the relay's reason); no relay host, no token, or offline is `????`. The doctor
  notes, `docs/cli.md` and `scripts/sandbox-check.sh` (now `doctor --full`) say the same.
- Prove so far: `cargo test -p podssh-cli --test doctor -- full` passed (offline, one more
  `????` line and no `FAIL`); `cargo test -p podssh-cli --test doctor -- --ignored full`
  passed (live: "ok login github.com:22 through tcp.ssh.relay.ajam.dev: ... GitHub refused a key
  made for this check, as it must"; 18 ok, 0 FAIL). The probe's tests run a russh server in the
  process: with its host key named, the key is refused (`publickey` still listed); with another
  named, no key is offered. The verdicts have a unit test (`full_login_verdicts`).
- Plant: the probe's handshake accepts any host key; `login_stops_at_a_host_key_that_was_not_named`
  failed (it got `Refused`).
- The box: `sh scripts/test_in_box.sh` with the gate's binary of `d98d77e` (its CI run): the box
  matched the sandbox on each required property; `sandbox-check.sh` ran `doctor --full`: "ok
  login github.com:22 through tcp.ssh.relay.ajam.dev: ... GitHub refused a key made for this
  check, as it must", 29 ok, 0 FAIL; the script: 7 ok, 0 FAIL, 1 skip (OpenSSH needs a user
  database entry).

# T-053: `podssh ping`: a short check of the path, with latency and throughput

**Source:** GitHub #23 (the echo latency and the throughput of TeddyHuang-00/sshping, and the
`ping` of lablup/bssh; read in the reports, not verified here); the throughput runs of the two
sandboxes (`docs/STATUS.md`, "In the operator's real sandboxes, measured").
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

No short command tells how good the path is: the time of each step, the round trip, and the
throughput through the relay. The testers measured throughput by hand, with `podssh proxy` and
public HTTP servers, and one such target did not work from the relay's edge.

## Premise

Measured: `podssh ping example.org` exits 64 ("unknown subcommand 'ping'. No close subcommand,
so none is guessed.").

Read: the session pings the relay every 10 s and counts the pongs, but it measures no round
trip (`PodUtils/podssh:crates/podssh-ws/src/session.rs:305-333`; the payload is a counter, `:330`). `doctor`
prints the milliseconds of each `/health` request
(`crates/podssh-cli/src/doctor/relay_checks.rs`, lines 130-132 at `24f3e2a`). The relay counts both directions
against 64 MiB for each session (`docs/relay.md:696`). The stand-in relay answers pings
(`scripts/fake-relay.py:359-360`).

## Approach

1. `podssh ping [OPTIONS] [user@]host`, with the relay flags and the `ssh` options that a login
   needs (reuse `resolve`). With no destination, only the relay leg (Decision).
2. The relay leg, for each host of the list: the milliseconds of TCP or CONNECT, of TLS and of
   the upgrade; then 10 WebSocket pings, each with a timestamp in its payload, each matched to
   its pong. Report the minimum, p50, p95 and maximum.
3. With a destination: the time of the SSH handshake; the echo time of single bytes through a
   remote `cat`; the throughput down with `head -c SIZE /dev/zero` and up with
   `cat > /dev/null`. Print the remote commands that ran. A missing command ends with its exit
   status (127), never with a hang.
4. `--size SIZE`: 8 MiB in each direction by default. Refuse more than 30 MiB (exit 64), so both
   directions stay under the relay's 64 MiB.
5. A time limit on each step and on the whole run. `--json` as T-049 decides.
6. Add the verb to the tables (`crates/podssh-cli/src/flags.rs:409-488`), to the help and the
   manual, and to `DISPATCHED` (`crates/podssh-cli/tests/flag_table.rs:110-152`).

## Decision

Recommendation: one verb with two forms. No destination gives the relay leg, which needs no
login and no remote program; a destination adds the SSH measures. A `--relay` flag lost: the
destination already tells the two forms apart. A remote `cat` or `head` is an assumption about
the far host, so they run only when the user gives a destination, and the output names them.

Taken, with these calls made in the work (2026-10-11). The relay leg goes to `--target
HOST:PORT`, else to GitHub's SSH port, the reference of `podssh doctor`; never to the
destination. A leg sends no SSH bytes, and OpenSSH 9.8 and later count such a connection as
`noauth` in `PerSourcePenalties`, against the relay's address, which each user of the relay
shares. The destination's first hop as the target lost for that reason. The steps of the SSH
connection itself lost too: the pool's opener does not report them, and the login time already
holds the relay's steps to the destination. With no destination, the run exits 0 when one relay
host gives its measures, and 69 only when none does: the pool fails over, so one host that is
down does not stop `podssh ssh`, and its line says why. `RelaySession` keeps the last 64 pongs
with the time each came (`take_pongs`, `pong_arrived`), so the leg needs no second reader, and
`podssh_ws::client::upgrade` is public, so the leg times the upgrade apart from TCP and TLS. The
JSON has the shape of `doctor --json` (T-049): `schema` and `podssh` first, and each time in a
key that ends in `_ms`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ping   # new: crates/podssh-cli/tests/ping.rs
sh scripts/dev.sh check                # interop: ping through the stand-in relay to OpenSSH
```

`--size 40M` exits 64 before any connection. In the gate, `podssh ping` through
`scripts/fake-relay.py` gets a pong for each of 10 pings, and with the OpenSSH server of
`scripts/interop.sh` it moves 8 MiB each way and exits 0. Planted defect: remove the size limit;
the 40 MiB test fails.

## Correction

Measured on `2828281`, before this change: `podssh ping example.org` exits 64, as the Premise
says, but the message is now "unknown subcommand 'ping'. Try: podssh pipe": since the verb `pipe`
exists, `ping` is a close name. The other facts of the Premise hold at `2828281`.

## Done

Done on 2026-10-11. `podssh ping` (`crates/podssh-cli/src/ping/`, its flags in
`crates/podssh-cli/src/flags/ping.rs`) measures, with no destination, the relay leg of each relay
host: the token, DNS and TCP or CONNECT, TLS and the upgrade, each timed, then `--count` pings,
each matched to its pong by its payload. With a destination, the run is resolved as `podssh ssh`
resolves it, and adds the login, the echo through `cat` (after one round trip that is not
counted: the first can wait for the shell to start `cat`) and `--size` bytes down
(`head -c SIZE /dev/zero`) and up (`cat > /dev/null`), each command named. `--size` above 30
MiB, a bad `--count` or a bad `--target` exits 64 before any connection, and `PODSSH_OFFLINE` 69.
A program that the host lacks ends the run with 127, also when its status comes before the
server's reply. `RelaySession` keeps the last 64 pongs with the time each came. The manual
(`crates/podssh-cli/src/man/notes_ping.rs`, two examples, the rows of EXIT STATUS),
`docs/cli.md`, `README.md` and `AGENTS.md` name the command.

Prove, on Windows: `cargo test -p podssh-cli --test ping`, 11 passed, the checks through
`scripts/fake-relay.py` included (Python and openssl are here): the refusals, with no connection
to a relay host that counts them or to the SSH server; `PODSSH_OFFLINE`; the lines and the JSON
of `--direct` with 1 MiB each way; 127 for a host with no `cat`, and for one whose status comes
before the reply; a first echo 1 s late, not counted; a pong for each of 10 pings through the
stand-in, and a cached token on the second run; the JSON of the leg; 69 when no relay host
answers; and a destination through the stand-in after its leg. The test server of
`crates/podssh-cli/tests/ssh_harness/mod.rs` runs `cat`, `head -c N /dev/zero` and
`cat > /dev/null` as a POSIX server does. Planted, each caught by its assertion: the size limit
removed (the `--size 40M` case connects), the status before the reply ignored (255, not 127),
the offline check removed, a pong matched to another payload, the first echo counted. The suites
of `podssh-cli` and `podssh-ws`: 676 passed, 0 failed. In the build image, before the warm-up of
the echo: `scripts/interop.sh` 281 passed, 0 failed, with the new `scripts/interop-ping.sh`: a
pong for each of 10 pings through the stand-in relay, then the OpenSSH server through it: the
login, the echo, 8 MiB each way and exit 0, and `--json`. Live, before the tests: the relay legs
of the live relay's hosts to `github.com:22`, each with its steps and 5 pings.

# T-054: A machine-readable result for `podssh ssh`: exit status, signal and byte counts

**Source:** GitHub #23 (the `--json` of sleepinginsummer/agent-ssh-cli with `exitCode`, `stdout`
and `stderr`, and `exec` of Petyok/SSHub; read in the reports, not verified here). Measured on
`3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A script that runs `podssh ssh host command` gets only an exit code. It cannot tell a remote
exit of 255 from a failure of podssh, it must parse stderr for the signal name, and it gets no
byte counts and no name of the relay host.

## Premise

Measured: `podssh ssh --json example.org true` exits 64 (unknown flag).

Read: a session ends as `io::End` (`crates/podssh-ssh/src/io.rs:46-67`). The exit status and the
signal are read in `handle_msg` (`crates/podssh-ssh/src/io/msg.rs:57-75`). The output goes straight to the process's
stdout and stderr in `write_out` (`:156-173`), so nothing counts bytes. `session::run` maps
the end to the exit code (`crates/podssh-ssh/src/session.rs:47-57`). The relay host is known
at `crates/podssh-cli/src/ssh/transport.rs:243`, and the relay's close reason is in `RelayStatus`
(`crates/podssh-ssh/src/relay_stream.rs:69-176`).

## Approach

1. A long flag `--result-file FILE` for `ssh`, a podssh flag as `--relay-host` is. At the end of
   the run, write one JSON object to FILE: `schema`; `exit` (the code that podssh exits with);
   `status` (the remote exit status, or null); `signal` (name and core dump, or null); `end`
   ("status", "no-status", "lost", "escaped", "terminated" or "failed"); the class of a failure
   ("connect", "host-key", "auth", "relay"); `bytes` (stdin, stdout, stderr); `duration_ms`;
   `relay` (host, close code and reason), or null with `--direct`.
2. Count the bytes in one place: make the output sink of `io::pump` a parameter
   (`crates/podssh-ssh/src/io.rs:213-223`, and `write_out` at `crates/podssh-ssh/src/io/msg.rs:156-173`). T-055 needs the same change.
3. stdout and stderr stay byte for byte as now; the command's output never goes into the JSON.
4. Write the file on each path, also after a failure before the session: at the end of
   `run_ssh` (`crates/podssh-cli/src/ssh/mod.rs:338-342`). Mode 0600. Refuse `-`: stdout is data.
5. Add the row to `SSH_FLAGS` (`crates/podssh-cli/src/flags.rs:116-304`; the set of short flags
   does not change), and change the `ssh` notes and `docs/cli.md` in the same commit.

## Decision

Recommendation: a file that the user names. A JSON line on stderr lost: the remote command
writes to the same stderr, and can print a line that looks like the result. A descriptor number
(`--result-fd 3`) lost: Windows passes descriptors to a child in another way, and podssh runs
there too.

2026-10-12, the calls made in the work:

- The record is the process's, in `podssh_ssh::outcome`, as the counts of
  the forwards are (T-041): atomics where the bytes pass, a lock for the
  rest; `run_ssh` writes it at its end, on each path. The sink of
  `io::pump` did not become a parameter (step 2): the bytes are counted
  where they are written, in `write_out` and in the copy of `-W`, which
  changes no signature. T-055 makes the sink a parameter if it needs one.
- `end` takes `signal` too: a command that a signal killed exits with
  128 + its number, as in OpenSSH, and `status` is then null. A run
  through a control master (T-039) ends `shared`: the master tells the
  exit code alone and carries the bytes, which are then null. With no
  session (`-W`) the end is null; `-N` ends `lost` when the server or the
  network ends the connection.
- `failure` takes `forward` and `session` too, and `usage`, `config` and
  `not-built` for the exits 64, 78 and 70 with no session; another failure
  with no session is `connect`. The relay's abnormal close is `relay` in
  place of another cause, as its lines come first (T-024). Each new
  connection of the run, a try again (T-025) or one of `--persist`, starts
  with no cause. On the node and iroh roads, the verdict of the channel
  (T-088) gives `auth`, `relay` or `session`.
- No file is written after a flag that podssh does not know: the command
  line is refused as a whole, and its `--result-file` is not read. None is
  written when a signal kills podssh: to catch SIGTERM and SIGINT with no
  terminal would change how podssh ends, which is how OpenSSH's `ssh`
  ends. A session on a terminal ends at SIGTERM or SIGHUP as `terminated`,
  and writes it.
- A new file gets the mode 0600 on Unix; a file that cannot be written is
  a line on stderr, and the exit stays the run's.
- The notes of `ssh` in the manual moved to
  `crates/podssh-cli/src/man/notes_ssh.rs`: with the note of the flag,
  `notes.rs` would have passed 500 lines.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_result   # new: the JSON shape, offline
sh scripts/dev.sh check                      # interop: against OpenSSH and Dropbear
```

In `scripts/interop.sh`: `exit 3` gives status 3 and exit 3; `kill -TERM $$` gives the signal
TERM and exit 143; 5,000,000 bytes give `bytes.stdout` 5000000 and the same digest of stdout as
now; a refused key gives exit 255, the end "failed" and the class "auth". Planted defect: count
stderr into stdout; the byte test fails.

## Done

2026-10-12. The record of a run in `crates/podssh-ssh/src/outcome.rs:1-366`:
the bytes at `crates/podssh-ssh/src/outcome.rs:258-269`, the end at
`crates/podssh-ssh/src/outcome.rs:279-297`, a run through a control master
at `crates/podssh-ssh/src/outcome.rs:299-310`, and the cause of a failure
at `crates/podssh-ssh/src/outcome.rs:312-333`. The bytes are counted where
they pass: stdin at `crates/podssh-ssh/src/io.rs:292`, stdout and stderr at
`crates/podssh-ssh/src/io/msg.rs:171`, `-W` at
`crates/podssh-ssh/src/forward.rs:113` and
`crates/podssh-ssh/src/forward.rs:130`. The status and the signal at
`crates/podssh-ssh/src/io/msg.rs:58` and `crates/podssh-ssh/src/io/msg.rs:63`,
the end at `crates/podssh-ssh/src/session.rs:45`; the class of a hop's
failure at `crates/podssh-ssh/src/run.rs:152-163` and
`crates/podssh-ssh/src/run.rs:207`, a new connection at
`crates/podssh-ssh/src/run.rs:173`, the relay's close first at
`crates/podssh-ssh/src/run.rs:77-84`; a control master at
`crates/podssh-ssh/src/mux/client.rs:185`,
`crates/podssh-ssh/src/mux/client.rs:221` and
`crates/podssh-ssh/src/mux/client.rs:287-294`. The object in
`crates/podssh-cli/src/ssh/result.rs:18-72`, the channel's verdict at
`crates/podssh-cli/src/ssh/result.rs:159-169`, the file at
`crates/podssh-cli/src/ssh/result.rs:171-199`, written at the end of
`run_ssh` (`crates/podssh-cli/src/ssh/mod.rs:109-157`); the relay host at
`crates/podssh-cli/src/ssh/transport.rs:244` and its close at
`crates/podssh-cli/src/ssh/mod.rs:427`. The flag in `SSH_FLAGS`
(`crates/podssh-cli/src/flags.rs:216`), its note at
`crates/podssh-cli/src/man/notes_ssh_more.rs:187-205`, and `docs/cli.md`.

The test `crates/podssh-cli/tests/ssh_result.rs`, against the test server,
whose `exit N` and `kill NAME` are in
`crates/podssh-cli/tests/ssh_harness/ends.rs`: `exit 3` gives exit 3,
status 3, the end `status` and the bytes 0, 4 and 5, with stdout and stderr
as they were; `kill TERM` gives 143, status null and the signal TERM, and
`kill SEGV` 139 with `core_dumped`; 100,000 bytes through `cat` are counted
each way; a refused login gives `auth`, and a port where nothing listens
`connect`, each with the end `failed`; `-W /echo` carries 10,000 bytes each
way with no end, and a socket that the server refuses gives `forward`; `-`
is refused with 64, and a usage error is written with `usage`. Planted
defect: stderr counted as stdout; the first test failed. In the build
image, the new `scripts/interop-result.sh`, 9 passed, 0 failed: against
OpenSSH and against Dropbear, `exit 3`, `kill -TERM $$` (143 and the signal
TERM), 5,000,000 random bytes up and back through `cat` with the same
SHA-256 and the count 5,000,000 each way, and a login that no key opens
(255, `failed` and `auth`); and a run through a podssh control master,
which gives exit 3, the end `shared` and the bytes null. There, the tests
of the control master and `cargo clippy -p podssh-ssh -p podssh-cli
--all-targets -- -D warnings`: no failure, no warning. Here, clippy with
and without the feature `iroh`: no warning; the suites of `podssh-ssh` and
`podssh-cli`: 774 passed, 0 failed, 31 ignored (the live tests).

# T-055: `podssh mcp`: the commands as tools for an agent, over stdin and stdout

**Source:** GitHub #18 (the MCP interface of mirkobozzetto/bunflared,
`mirkobozzetto/bunflared:src/mcp/mod.rs`); GitHub #20 and #24 (the command line for agents of
l0ng-ai/tty7, `l0ng-ai/tty7:crates/tty7-cli/src/commands.rs`). Read in the reports, not verified
here.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

An agent that speaks MCP must run podssh through a shell and parse its text. An MCP server over
stdin and stdout gives typed tools, with no shell quoting.

## Premise

Measured: `podssh mcp` exits 64 (unknown subcommand).

Read: a prompt goes to the controlling terminal or to `SSH_ASKPASS` (`docs/cli.md:8281-8311`),
and the terminal of an agent can be the user's own. The session output goes straight to the
process's stdout (`crates/podssh-ssh/src/io/msg.rs:156-173`), which an MCP server over stdio uses for
its protocol. podssh never listens (`docs/architecture.md:301-318`), and stdio needs no listener.

## Approach

1. `podssh mcp`: JSON-RPC 2.0 over stdin and stdout, as the MCP specification defines its stdio
   transport (`initialize`, `tools/list`, `tools/call`).
2. The tools: `ssh_exec` (destination, command, time limit, optional stdin; the result has the
   exit, the status, the signal, stdout, stderr and `truncated`); `doctor` (T-049); `man`
   (T-050); `status` (T-051). No `proxy` tool: a byte pipe has no request and answer.
3. Each session forces `BatchMode=yes`: no prompt, ever. An unknown host key is refused unless
   the call names its fingerprint (T-031).
4. Session output goes to buffers through the sink of T-054, capped at 1 MiB for each stream;
   bytes that are not UTF-8 go as base64. Only JSON-RPC lines go to stdout.
5. podssh's own messages go to stderr. Each call has a time limit; a call past it ends its
   session.
6. Destinations only from `--allow-host PATTERN` (Decision).
7. The manual states the risk: the agent can run commands on each allowed host with the user's
   keys.

## Decision

Recommendation: no destination by default; the user names the allowed hosts when podssh starts
(`--allow-host PATTERN`, repeatable). The arguments of a tool call come from a model, and text
that the model read can ask it to reach another host with the user's keys. The alternative,
each host that `podssh ssh` reaches, lost for that reason.

2026-10-12, the calls made in the work:

- Each call runs this binary again, as a child with pipes (`podssh ssh`,
  `status`, `doctor --json`, `man --json`), in place of the sink of step
  4: the records of `podssh-ssh` are the process's (the result of T-054,
  the counts of T-041, the phase of a try, the handler's last error), one
  chain of connections for each process, so one process could not run two
  calls at once. A child per call runs four at once, ends with its call at
  the limit or at a cancellation, and a stray write of the session path
  reaches the call's stdout, never the protocol's. The sink of `io::pump`
  stays as it is.
- The protocol has moved since the entry was written: its revision
  2026-07-28 has no handshake, each request names its version and the
  client's capabilities in `_meta`, `server/discover` is required, and
  each result carries `resultType`. podssh serves both eras, as that
  revision lets a server do: a request with its version is answered by
  itself; `initialize` chooses a revision of the handshake (2025-11-25,
  2025-06-18, 2025-03-26 or 2024-11-05) for the rest of the process; a
  request with neither is refused (-32602), and an unknown version gets
  -32022 with the versions that podssh has.
- The options of each session come before `-F FILE`, as the first value
  of a keyword holds: `BatchMode=yes`, `StrictHostKeyChecking=yes`,
  `ClearAllForwardings=yes`, `ForwardAgent=no`, `ForwardX11=no`,
  `ControlMaster=no`, `ControlPath=none`, `-T` and `-e none`. With no
  forward and no agent, an allowed host cannot carry a call to another;
  with no shared connection, each result has its bytes and its status.
  The server takes `-F FILE` and `--direct` for its sessions, and nothing
  else of `ssh`: the rest is in the user's `ssh_config`.
- A pattern of `--allow-host` is `[USER@]HOST` with `*` and `?`, as a
  `Host` line has them, and `!` excludes; the host is matched as the call
  names it, with no regard to case, before `HostName`. A destination is
  `[user@]host` with no port and no path: the port is the configuration's
  too. A pattern with `USER@` lets in only a destination that names that
  user, and an exclusion with one also excludes a destination that names
  none, whose user the configuration gives.
- `status` takes a destination only within `--allow-host`: it says whether
  `known_hosts` holds a host's key, which `HashKnownHosts` hides.
- An argument that a tool does not have is refused, as a misspelt one
  would be ignored; a wrong argument is the call's error (`isError`),
  which the agent can correct, as the revision 2026-07-28 has it, and an
  unknown tool is a protocol error. `isError` is true when podssh failed
  or the limit passed, not for a command whose status is not 0.
- At the end of stdin, the calls in flight have 2 s, and then end with
  their children: a client that closes stdin waits a short while before
  it ends the server, and no child may outlive it. SIGTERM, SIGINT and
  SIGHUP (Ctrl-C, Ctrl-Break and the close of the console on Windows)
  end them at once.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test mcp   # new: JSON-RPC lines on stdin, PODSSH_OFFLINE=1
sh scripts/dev.sh check               # interop: tools/call ssh_exec to the OpenSSH server
```

Offline: `initialize` and `tools/list` answer; a call to a host outside `--allow-host` gives an
error result and no connection; each line on stdout parses as JSON-RPC. In the gate: `ssh_exec`
of `echo hi; exit 3` gives status 3 and the stdout "hi". Planted defect: a `println!` in the
session path; the test that parses each stdout line fails.

## Done

2026-10-12. `podssh mcp` in `crates/podssh-cli/src/mcp/mod.rs:125-216`, its
lines and its calls in flight at `crates/podssh-cli/src/mcp/mod.rs:223-309`,
the signals that end it at `crates/podssh-cli/src/mcp/mod.rs:313-339`, a
call at `crates/podssh-cli/src/mcp/mod.rs:342-374`. The messages in
`crates/podssh-cli/src/mcp/protocol.rs:70-108`, the two eras at
`crates/podssh-cli/src/mcp/protocol.rs:118-173` and
`crates/podssh-cli/src/mcp/protocol.rs:193-225`, the answers at
`crates/podssh-cli/src/mcp/protocol.rs:237-250`. The tools at
`crates/podssh-cli/src/mcp/tools.rs:55-168`, the command line of a call at
`crates/podssh-cli/src/mcp/tools.rs:227-297`, with the options of each
session at `crates/podssh-cli/src/mcp/tools.rs:197-215`, and its result at
`crates/podssh-cli/src/mcp/tools.rs:342-384`. The child of a call at
`crates/podssh-cli/src/mcp/child.rs:63-122`, its streams at
`crates/podssh-cli/src/mcp/child.rs:125-157`. The patterns of
`--allow-host` at `crates/podssh-cli/src/mcp/allow.rs:42-152`. The flags in
`crates/podssh-cli/src/flags/mcp.rs`, the risk and the rest in the manual
(`crates/podssh-cli/src/man/notes_mcp.rs:4-62`), and `docs/cli.md`.

The test `crates/podssh-cli/tests/mcp.rs`, 4 tests, over the stdin and the
stdout of `podssh mcp`, reads each line of stdout as one JSON-RPC answer:
the handshake of 2025-06-18, the list (`ssh_exec`, `status`, `doctor`,
`man`), `ping`, -32700, -32600, -32601 and -32602, and `server/discover`
and `tools/call` of `man` in the revision 2026-07-28; a host outside
`--allow-host` is refused with an error result, and a listener behind it
gets no connection, nor does one with no `--allow-host`, where `ssh_exec`
is not offered; a bad pattern exits 64, and a missing `-F` file 78.
Against the test's SSH server: an unknown host key fails with `host-key`;
with its fingerprint, `exit 3` gives the exit 3, the status 3, the stdout
`out` and the stderr `err!`, and the same JSON as text; `cat` gives its
stdin back; 1,500,000 bytes are cut at 1 MiB with `truncated`; a call past
its limit of 1 s ends with `timed_out`; a cancelled call gets no answer
while `ping` gets one; and the end of stdin with a call in flight ends the
server with 0. The unit tests: 17, of the patterns, the messages, the
command line of each tool and the results. Planted defects: a `println!`
in the call path failed 3 tests, each at the line that is not JSON-RPC;
a `println!` in the session path reached the call's stdout, not the
protocol's, and failed the test of `ssh_exec`. In the build image, the new
`scripts/interop-mcp.sh`, 4 passed, 0 failed: `ssh_exec` to OpenSSH and to
Dropbear gives the status 3 and the stdout `hi`, a host outside
`--allow-host` gets an error result, and each line of stdout is one
JSON-RPC answer; there, clippy with `-D warnings` and the tests of `mcp`:
no warning, no failure. Here, clippy: no warning; the suites of
`podssh-cli` and `podssh-ssh`: 795 passed, 0 failed, 31 ignored (the live tests).

# T-056: A log of the sessions of this host, when the user asks for it

**Source:** totoshko88/RustConn (connection history and statistics, GitHub #24; read in the
report, not verified here).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A user cannot see which sessions ran from this host, how long they took, through which relay
host, and how they ended. Each of these facts is lost when the process ends.

## Premise

Read: podssh keeps no record of a session. `-E LOGFILE` appends podssh's own messages, which is
another purpose (`crates/podssh-cli/src/flags.rs:145-146`). The cache directories and the rules
for private files are in `crates/podssh-relay/src/cache/dirs.rs:136-241` and
`crates/podssh-relay/src/cache.rs:117-231`. `write_private`
replaces a whole file (lines 178-197 at `22c3b88`), and no function appends to one.

## Approach

1. Off by default. `PODSSH_SESSION_LOG=1` turns it on in the default place; a path turns it on
   there. The settings file of T-048 can also turn it on.
2. One JSON line for each session, at its end: the start time, the duration, the verb (`ssh` or
   `proxy`), the destination host and port, the relay host or "direct", the end, the exit code,
   the bytes and the relay's close code. The fields are the result of T-054, so one record
   serves both.
3. Never a command line, an environment value, a token or a password.
4. The file `sessions.jsonl` in the first usable cache directory, mode 0600, opened to append
   and with no symbolic link followed (the checks of `cache.rs`). One `write` for each line, so
   two processes do not mix their lines.
5. A size limit: at 1 MiB, rename the file to `sessions.1.jsonl`, and start a new one.
6. `podssh status` (T-051) shows the last line in short form.
7. Add the variable to VARIABLES (`crates/podssh-cli/src/man/facts.rs:46-291`; the tests require
   it) and the file to FILES, in the same commit.

## Decision

2026-10-12, the calls made in the work:

- `PODSSH_SESSION_LOG` takes `1` or `yes` (the cache), an absolute path
  (that file; `~` is the home), and `0` or `no` (none), and beats
  `SessionLog` of the settings file, which takes the same values; an
  empty variable is unset. Another value is refused (78) before anything
  connects, as each variable's is, and `podssh status` refuses it alike.
- A line is one of a run that named its destination: an `-O` request,
  `-G` and a usage error add none. `via` is the relay host that answered,
  else the road: `relay` (no relay host answered), `direct`, `node`,
  `iroh` or `cloudflare`.
- `podssh proxy` has no SSH session: its line ends `closed` or `failed`,
  its `failure` is `relay` when no session opened, when the relay closed
  with another code than 1000, or when it exits with another code than 0,
  and its bytes are those of the pump, which counts each way now
  (`stdin` sent, `stdout` received).
- A file that a path names keeps its directory as it is: podssh makes the
  file private when it makes it, and refuses one that is a symbolic link,
  another user's, or that others can read, as the cache's files. A line
  that cannot be written is a line on stderr, and the exit code stays the
  run's.
- The file is moved aside by the run that finds it full, before its line:
  two runs that find it full at the same moment can each move a file
  aside, and the second then replaces `sessions.1.jsonl` with a file of
  few lines. The log is a record for its user, not an audit trail; T-116
  is the audit log of `serve`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test session_log   # new: crates/podssh-cli/tests/session_log.rs
sh scripts/dev.sh check                       # interop: a logged session to OpenSSH
```

Without the variable, no file appears. With it, each run adds one line, the mode is 0600 on
Unix, and two runs at the same time give two whole lines. In the gate,
`podssh ssh host 'echo SECRET-WORD'` adds a line, and the file does not contain `SECRET-WORD`.
Planted defect: log the command; that test fails.

## Done

2026-10-12. The log in `crates/podssh-cli/src/session_log.rs:1-263`: its
values at `crates/podssh-cli/src/session_log.rs:44-75`, the facts of a run
at `crates/podssh-cli/src/session_log.rs:97-121`, the lines of `ssh` and
`proxy` at `crates/podssh-cli/src/session_log.rs:133-171`, the file, its
checks and its move aside at `crates/podssh-cli/src/session_log.rs:174-243`,
and its last line at `crates/podssh-cli/src/session_log.rs:246-263`. The
line of `podssh ssh` at the end of `run_ssh`, from its result
(`crates/podssh-cli/src/ssh/mod.rs:114-157`), and its destination at
`crates/podssh-cli/src/ssh/mod.rs:307`; that of `podssh proxy` at
`crates/podssh-cli/src/proxy.rs:94-109`, its destination at
`crates/podssh-cli/src/proxy.rs:192` and `crates/podssh-cli/src/proxy.rs:333`,
its session at `crates/podssh-cli/src/proxy.rs:454-461`; the bytes of the
pump at `crates/podssh-cli/src/pipe/pump.rs:165` and
`crates/podssh-cli/src/pipe/pump.rs:175-216`, and the relay's close at
`crates/podssh-cli/src/pipe/relay.rs:251`. `SessionLog` at
`crates/podssh-cli/src/settings.rs:287-290`, and `podssh status` at
`crates/podssh-cli/src/status.rs:163-174`. The variable in VARIABLES, the
two files in FILES, and `docs/cli.md`.

The test `crates/podssh-cli/tests/session_log.rs`, 4 tests, against the
test's SSH server: with no variable and with `0`, no file appears; with
`1` and `yes`, each run adds one line with its verb, host, port, `via
direct`, end, exit and bytes, and the run of `exit 0 SECRET-WORD` leaves no
`SECRET-WORD` and no `exit 0` in the file; the mode is 0600 on Unix;
`podssh status` gives the file and the last line, and null with the log
off; two runs at once give two whole lines in the file that a path names;
`SessionLog yes` in the settings file turns it on and `PODSSH_SESSION_LOG=no`
off; a bad value of either exits 78 and names it; a proxy that could not
open, offline, adds a line that ends `failed` with `relay`, and a usage
error adds none. The unit tests, 5: the values, the order of the variable
and the file, three lines appended at 0600 and a full log moved aside, a
symbolic link and a file that others read refused (Unix), and the lines of
both verbs. Planted defect: the command line in each line; the test failed
at the check of `SECRET-WORD`. In the build image, `scripts/interop-result.sh`
with the new `result.session_log`, 10 passed, 0 failed: a run of
`echo SECRET-WORD` against OpenSSH adds one line, of `ssh` to port 2201,
`direct`, exit 0, with no `SECRET-WORD`; there, clippy with `-D warnings`
and the tests of the log: no warning, no failure. Here, clippy: no warning;
the suites of `podssh-cli` and `podssh-ssh`: 803 passed, 0 failed, 31 ignored (the live tests).

# T-486: `--result-file` for `cp`, `mv`, `scp`, `run` and `sftp`, in the schema of `ssh --result-file`

**Source:** GitHub #97 (Nemo-010, 2026-11-02): with `podssh 1.0.0 (35a0d19d)` `ssh --result-file`
works, and `cp --result-file` and `run --json` are unknown flags. GitHub #90 of the same tester
asks for the summary of the same facts for people.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A harness that runs `podssh cp`, `mv`, `run` or `sftp` learns what happened from the exit code
alone, or from the lines of `-v` and the events of `cp --jsonl`, which it must put together
itself. `ssh --result-file` gives one object at the end; the verbs that copy give none.

## Premise

- Read: `--result-file` is a row of `ssh` alone (`crates/podssh-cli/src/flags.rs:216-217`); its
  object is `schema`, `exit`, `status`, `signal`, `end`, `failure`, `bytes` (stdin, stdout,
  stderr), `duration_ms` and `relay` (`crates/podssh-cli/src/ssh/result.rs:18-72`), written with
  the mode 0600 (`crates/podssh-cli/src/ssh/result.rs:171-199`).
- Read: `cp`, `mv` and `scp` share one run and one report (`crates/podssh-cli/src/cp/report.rs:1-5`);
  its outcome holds the files done, the failure, the deletes, the actions of a dry run and the
  files that `run` did not send again (`crates/podssh-cli/src/cp/outcome.rs:18-52`, where T-476
  moved it from `cp/mod.rs`); `--jsonl`
  gives an event for each (`crates/podssh-cli/src/flags/copy.rs:71-72`).
- Read: `run` copies, then runs the command as `ssh` does (`crates/podssh-cli/src/run_cmd/mod.rs:1-18`),
  and says its count of files sent and unchanged with `-v` alone
  (`crates/podssh-cli/src/run_cmd/mod.rs`, line 226 at `010abe1`; T-472 makes it a summary at the
  default level).
- Read: `sftp` runs a batch or a prompt, and exits with the code of the first command that fails
  (`crates/podssh-cli/src/sftp/mod.rs:1-9`).
- Read: the record of `ssh` is the process's (`crates/podssh-ssh/src/outcome.rs`, lines 1-6 at
  `b02d8c4`); a copy past the relay's cap opens more than one session.

## Approach

1. One object for each verb, with the keys of `ssh`'s in their meaning, and `verb` (`ssh`, `cp`,
   `mv`, `scp`, `run`, `sftp`): `schema` 1, `verb`, `exit`, `failure` (the classes of T-054, and
   `copy`, and `verify` for a digest that differed), `error` (its words), `duration_ms` and `relay`
   (the host, the close code, the reason, and `sessions`, the relay sessions that the run opened).
2. The verbs that copy add `files` (`sent`, `unchanged`, `skipped`, `deleted`, `failed`) and
   `transferred` (`up` and `down`, the bytes of the files each way); `mv` adds `removed`, the
   sources that it removed. `bytes` keeps its meaning of `ssh`, the command's streams: null for
   `cp`.
3. `run` adds the `status`, `signal`, `end` and `bytes` of its command, as `ssh` gives them, from
   the session's own record (T-484).
4. `sftp` adds `commands` (run and failed) and `failed_command`, the command of the batch that
   failed, as the user wrote it.
5. The row `--result-file FILE` on each of these verbs; the file is written on each path, mode
   0600, and `-` is refused, as for `ssh`; one writer, that of `crates/podssh-cli/src/ssh/result.rs`,
   serves each. The notes of each verb, `docs/cli.md` and `docs/STATUS.md`.

## Decision

- The keys of `ssh` keep their meaning in each verb, and a verb adds keys. A key of the same name
  with another meaning lost: the issue's `bytes` with `up` and `down`, where the `bytes` of `ssh`
  are its three streams; the bytes of a copy are `transferred`.
- A summary at the end in a file, and the stream of `--jsonl` as it is, as the issue asks. `--json`
  on stdout lost: the stdout of `run` is its command's.
- The facts come of the run's own outcome (that of `cp`, and the session's record of T-484 for the
  command of `run`), never of the process's record where the verb opens more than one session.
- 2026-11-03, the draft: `ssh`'s own object keeps its keys, with no `verb` and no `error`
  (step 1 names `ssh` among the verbs): its tests hold the object whole, and the Prove keeps them
  unchanged, as a reader of today's file may. The five verbs add `verb` and `error`; the keys
  that the six share (`schema`, `exit`, `failure`, `duration_ms`, `relay`, and `status`,
  `signal`, `end` and `bytes` of `ssh` and `run`) have one type each. Lost: `verb` in `ssh`'s
  object too, which changes the two objects that `crates/podssh-cli/tests/ssh_result.rs` holds.
- 2026-11-03, the draft: each verb's facts come from a scope of its own around its run
  (`podssh_ssh::outcome::Scope`, T-484), which outlives work that a `--timeout` drops: the relay's
  host and its sessions (each opened session counts, `Facts::relay_sessions`), the close of the
  last one (`Link::close` keeps it), and the class of a connection that failed, which the copies
  now say as `ssh` does (`crates/podssh-cli/src/cp/link.rs`). `run` has one scope for its copy
  and its command (step 3): the copy writes no status, end or bytes, as SFTP takes no channel of a
  session, so those are the command's; and a scope of the command alone would miss the server's
  words of its connection, which the connection's `Client` keeps in the scope that made it. Lost:
  a scope of the command alone.
- 2026-11-03, the draft: the classes of T-054 where the connection failed (`connect`, `relay`,
  `host-key`, `auth`, as the scope's record says), `copy` for a source, a destination or a step
  that the server refused (no SFTP after the login among them), `verify` for digests that differ,
  `session` for a session that broke, and two more: `timeout` after `--timeout` (75) and
  `interrupted` after a signal (130), as `ssh` has `interrupted` as an end; `usage` and `config`
  from the exit code of a refusal before anything connects, as `ssh`'s. Lost: `session` for a
  `--timeout`, which tells a harness nothing of why.
- 2026-11-03, the draft: `transferred` counts the bytes of the files through this host: a file's
  size, with `--delta` the blocks that went, none for a rename or a hard link; between two servers
  through this host both ways, within one server (`copy-data`, a rename) none. `run`'s is the bytes
  of its summary (T-472), up alone. After `--timeout`, `files` and `transferred` are null, as the
  run's counts went with its future (T-472's Decision). Lost: a count of each byte on the wire,
  which needs a counter in each road of the copy.
- 2026-11-03, the draft: `sftp`'s unit is the command, as step 4 names it: no `files` and no
  `transferred`, and `bytes` null. `failed_command` is the line of the batch whose failure ended
  it, trimmed; a line with `-` that fails is counted in `commands.failed` and named nowhere, as it
  ends nothing; a fetch of the destination's file counts as one command. `-` is refused (64) by
  each verb, as stdout is the run's own output (`--jsonl`, the command's, the batch's lines).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test ssh_result    # unchanged
cargo test -p podssh-cli --test result_file   # new: each verb's object against the test's server
```

Against the test's SSH server: `cp -r` of a tree with one file changed gives `files.sent` 1,
`files.unchanged` 2 and `transferred.up` its size; `mv` names its removed sources; `run -- 'exit
3'` gives `exit` 3, `status` 3 and its files; `sftp -b` with a `get` that fails gives
`failed_command`; each file has the mode 0600, and one list of keys and their types holds for the
six verbs. In `scripts/interop-result.sh`, the same against OpenSSH and Dropbear. Planted (new,
t486-bytes-meaning): `cp` writes its transferred bytes under `bytes`; the test of one list of keys
fails.

## Correction

- The Prove's `cp -r` of a tree with one file changed and `files.unchanged` 2: `cp -r` sends each
  file of a tree; only `podssh run` leaves a file that it finds as it is
  (`crates/podssh-cli/src/run_cmd/mod.rs:164`, `changed_only`), and the outcome counts it as
  unchanged for `run` alone (`crates/podssh-cli/src/cp/outcome.rs:44`). A copy that leaves the
  unchanged files is `cp -r -u` (`crates/podssh-cli/src/flags/copy.rs:35`), which counts them as
  skipped (T-473). The test measures both: `cp -r -u` with one file newer gives `files.sent` 1 and
  `files.skipped` 2, and a second `run` gives `files.unchanged` 3.
- The Prove's Dropbear in `scripts/interop-result.sh`: `run` and `sftp` need the SFTP of the
  OpenSSH server (as `scripts/interop-run.sh` runs on port 2201), and a copy to Dropbear goes by
  exec where it has no SFTP; the checks are `cp` against both, `run` and `sftp` against OpenSSH.
- The plant's test: the test of one list of keys runs against the test's server only where this
  host has an `sftp-server`; the plant is caught by the unit test of each verb's keys
  (`cp::result::tests::each_verb_gives_its_keys`), and its RUN runs the test of one list after it.

## Done

2026-11-03, drafted by an agent and merged, built and run the same day. It builds on T-484's draft (the scope of a
session's record).

- `crates/podssh-cli/src/cp/result.rs`, new: what a run did (`Did`, `Copied`), the bytes of a file
  through this host (`moved`), the class of a failure (`class`), and the objects of the five verbs
  (`object`, `copy_object`); its tests in `crates/podssh-cli/src/cp/result_tests.rs`.
  `crates/podssh-cli/src/ssh/result.rs` gives the keys that each verb shares (`common`, with
  `relay.sessions`) and the refusal of `-` (`dash`); `crates/podssh-ssh/src/outcome.rs` counts
  the relay sessions of a run (`Facts::relay_sessions`).
- `cp`, `mv` and `scp` (`crates/podssh-cli/src/cp/mod.rs`): `run_cp` writes the record, and its
  copy (`run_copy`) runs in a scope of its own, keeping each refusal's words, the outcome's files,
  and the class of its first failure; `crates/podssh-cli/src/cp/link.rs` says the class of a
  connection that failed and keeps the relay's close; `crates/podssh-cli/src/cp/outcome.rs` and
  `crates/podssh-cli/src/cp/across.rs` mark a copy between servers through this host.
- `run` (`crates/podssh-cli/src/run_cmd/mod.rs`, and `crates/podssh-cli/src/run_cmd/result.rs`,
  new): one scope for the copy and the command, the copy's files and the command's status,
  signal, end and bytes. `sftp` (`crates/podssh-cli/src/sftp/mod.rs`, and
  `crates/podssh-cli/src/sftp/result.rs`, new): each command counted, the line that ended the
  batch, the class of a failure and of the `--timeout`.
- The row `--result-file` of `cp` and `mv` (`crates/podssh-cli/src/flags/copy.rs`), `scp` and
  `sftp` (`crates/podssh-cli/src/flags/scp.rs`) and `run` (`crates/podssh-cli/src/flags/run.rs`);
  the notes of the manual (`crates/podssh-cli/src/man/notes.rs`,
  `crates/podssh-cli/src/man/notes_run.rs`); `docs/cli.md` ("The record of a copy:
  `--result-file`", and `podssh run`), and a row of `docs/STATUS.md`.
- Tests: `cargo test -p podssh-cli --lib cp::result`, 5 passed (the bytes of a file, a rename,
  a link and a delta; up, down and between servers; each class; each verb's keys, `bytes` null;
  the relay's sessions); `--lib run_cmd::`, 7 passed (the command's end beside the copy; a
  failed copy with no bytes); `--lib sftp::`, 10 passed (the command that ended the batch);
  `cargo test -p podssh-cli --test result_file`, 5 passed (Unix, with an `sftp-server`: `cp -r`
  of three files and 9 bytes up, `cp -r -u` with one changed, 1 sent, 2 skipped and 13 bytes up,
  2 bytes down, a missing source `copy` with its words, `mv`'s `removed`, `scp`'s object; `run` of
  `echo ran; exit 3`, status 3 and 4 bytes of stdout beside 3 files, then 3 unchanged; an `sftp`
  batch, `commands` 3 and 2, `failed_command` `get nosuch`; one list of keys and types for the six
  verbs; `-` refused by each, 64; each file mode 0600); `--test ssh_result`, unchanged,
  5 passed; the library of `podssh-cli`, 772 passed, and `--test run` 3, `run_far` 4, `cp_tree`
  12, `cp_args` 10, `copy_pipeline` 4; `man_page` 11, `man_flag_parity` 6, `flag_table` 9,
  `man_json` 4; clippy `-p podssh-cli -p podssh-ssh --all-targets -D warnings`: clean.
- The merge repaired the record of a `run` whose command exited with a status: the copies'
  shared object read a non-zero exit with no class as `connect`, so `run` of `exit 3` said a
  failure to connect (`run_cmd::result::tests::a_run_gives_its_command_s_end_and_its_copy`
  failed); a command's status or signal now gives the run no failure, as `ssh`'s record. Merged
  beside T-475's `--dry-run`, which the run's scope carries too.
- Planted, `scripts/plants/t486-bytes-meaning.patch` (a copy's bytes under `bytes`): `git apply
  --check` passes; caught: `cp::result::tests::each_verb_gives_its_keys` failed.
- In the gate (`scripts/interop-result.sh`): `result.cp.openssh` and `result.cp.dropbear` (one file
  of 262145 bytes up, its record), `result.run` (`echo out; exit 3`) and `result.sftp` (a batch
  whose `get` fails), in `scripts/interop-baseline.txt`; the gate's step `release` runs them at
  the push.

# T-488: `podssh mcp` offers `cp`, `job`, `health` and `session` as tools, behind the gate of `ssh_exec`

**Source:** GitHub #101 (Nemo-010, 2026-11-02): with `podssh 1.0.0 (35a0d19d)` `tools/list` gives
`ssh_exec`, `status`, `doctor` and `man`.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

An agent on `podssh mcp` runs one command at a time on an allowed host. To put a file there or
fetch a result, it pipes base64 through `ssh_exec`, which `podssh cp` exists to avoid; a long
build outlives the call's limit; a shell with state has no tool; and whether a host can take the
work is one more command of the agent's own making. Each is a verb of podssh, with its own checks.

## Premise

Read, at `1769d79`, before this entry's work:

- Read: the tools are `ssh_exec` (only when a host is allowed), `status`, `doctor` and `man`
  (`crates/podssh-cli/src/mcp/tools.rs`, lines 35-73 at `1769d79`); each call runs this binary
  again as a child (`crates/podssh-cli/src/mcp/mod.rs`, lines 6-11 at `1769d79`), whose command
  line `plan` makes (`crates/podssh-cli/src/mcp/tools.rs:224-276`).
- Read: `ssh_exec` checks its destination against `--allow-host`
  (`crates/podssh-cli/src/mcp/tools.rs`, lines 170-173 at `1769d79`), and forces no prompt, a
  known host key, no forwarding and no shared connection, before the user's `-F`
  (`crates/podssh-cli/src/mcp/tools.rs`, lines 186-194 at `1769d79`); a call has 60 s by default
  and 3600 s at most (`crates/podssh-cli/src/mcp/tools.rs`, lines 17-19 at `1769d79`).
- Read: `podssh mcp` takes `--allow-host`, `-F` and `--direct`, and no local path
  (`crates/podssh-cli/src/flags/mcp.rs`, lines 8-15 at `1769d79`): no tool reads or writes a file
  of this host.
- Read: `job` has `start`, `list`, `log`, `wait` with `--timeout`, `fetch` and `stop`
  (`crates/podssh-cli/src/job/mod.rs:1-31`); `health --json` gives one object
  (`crates/podssh-cli/src/health/show.rs:81-138`); `session` keeps a shell and its screen in a
  daemon of this host (T-186, T-382).

## Approach

1. Each new tool is a child of one verb, with the forced options of `ssh_exec`, its destination
   checked by `--allow-host`, and a limit of its own; its result is the verb's JSON (those of T-484
   and T-486 once they are done; until then the exit, stdout and stderr).
2. `health`: `podssh health --json`, with `preflight` (T-482).
3. `job_start`, `job_list`, `job_log` (an offset and a cap, as the bytes of one call are bounded),
   `job_wait` (its `timeout_seconds` under the call's limit; a job that has not ended is a result,
   not an error) and `job_stop`.
4. `cp_put` and `cp_get`: a file or a tree between a directory of this host that `--allow-dir DIR`
   names (new, repeated for more; with none, no copy tool is offered) and a path of an allowed
   host, by `podssh cp`, with its digest checked. A local path is resolved, links followed, and
   refused outside each `--allow-dir`, before the child runs. `cp_put` also takes `content` in
   place of a local path: bytes in base64, 1 MiB at most, into a file of the host.
5. `session_start`, `session_send`, `session_wait`, `session_capture` and `session_stop`, with
   `--allow-session` (new) alone. The server stops at its end each session that it started.
6. The notes of `mcp`, `docs/cli.md`, `docs/STATUS.md`, and `SECURITY.md` (the two new gates).

## Decision

- The local side of a copy has a gate of its own: `--allow-host` lets an agent reach a host, not
  read the files of this one, and no tool reads or writes one so far (Premise). A copy with any
  local path lost: it would hand the agent each file that the user can read, `~/.ssh` among them.
  `content` serves the small case with no local file.
- Sessions behind a flag of their own: a session's daemon outlives the call, and would outlive the
  server. The server stops those that it started; leaving them lost, as an agent's sessions would
  stay on the host with no owner.
- `job_wait` gives back the job's state when its time passed, and the agent calls it again under
  each call's own limit.
- 2026-11-03, as drafted, for the operator to confirm (Q86): an `--allow-dir` that holds `~/.ssh`
  or a directory of podssh's cache that is there, or lies inside one, and the root of the file
  system, are refused as the server starts (64), as a copy from them would hand the user's keys to
  the agent; a home with no `.ssh` counts as one that has it. Lost: each directory that the user
  names, which `--allow-dir ~` would make a gate of `~/.ssh`; and a refusal of each path below a
  directory of keys at each call, which leaves the gate looking open in the list of tools.
- 2026-11-03, as drafted, for the operator to confirm (Q86): the session tools drive only the
  sessions that this server started; a name of the user's own sessions is refused, and a second
  start of a name that it holds too. Lost: each session of this user, which would let an agent type
  into a shell that the user keeps for itself.
- 2026-11-03, as drafted: `cp_get` of a tree goes only into a path that is not there, so that each
  path below it is one that the copy makes, and none a link made before the call; a link that
  names nothing is refused as a target. A tree is copied by `podssh cp -r`, a link as a link, never
  by `scp`, which follows links. Lost: a tree into a directory that is there, whose links the check
  of one path cannot see.
- 2026-11-03, as drafted: only `ssh_exec` takes `host_key_fingerprint`; `health`, `job`, `cp` and
  `session start` have no such flag, so their host's key must be in `known_hosts`, which the user
  fills (`ssh_exec` with a fingerprint checks a key and adds none). Lost: a new flag of four verbs,
  whose files other drafts change.
- 2026-11-03, as drafted: `job_wait` takes `wait_seconds` (the wait's `--timeout`), and its call has
  that and 30 s; it takes no `timeout_seconds`, which would be a second clock. `job_log`'s window
  is cut by the server from the child's output, kept up to the window's end and 32 MiB at most, as
  `job log` has no offset; an offset of `job log` itself needs a change to
  `crates/podssh-cli/src/job/`, which waits for the drafts there.
- 2026-11-03, as drafted: the forced options go on each child that reaches a host (`health`, `job`,
  `cp`, `session start`); `session send`, `wait`, `capture` and `stop` reach the session's podssh
  on its socket, and `session` refuses a connection flag there.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib mcp::
cargo test -p podssh-cli --test mcp
cargo test -p podssh-cli --test mcp_tools
```

Through the server against the test's SSH server: `tools/list` gives the tools of `job` and
`health` with a host allowed, those of the copy only with `--allow-dir`, and those of the session
only with `--allow-session`; `cp_put` of a file of the allowed directory arrives with its digest;
a local path outside it, and a link that leads out of it, are refused before any child runs; a
host outside `--allow-host` is refused by each tool; `job_start`, then `job_wait`, gives the job's
status; the server's end stops the sessions that it started. In `scripts/interop-mcp.sh`:
`cp_put`, `cp_get` and `job_start` against OpenSSH. Planted (new, t488-dir-unchecked): the local
path of a copy not held to `--allow-dir`; the test of the path outside fails.

## Done

2026-11-03, drafted by an agent that does not build; merged and run by the main session the same
day.

- `crates/podssh-cli/src/flags/mcp.rs` and `crates/podssh-cli/src/tree.rs`: `--allow-dir DIR`
  (repeated) and `--allow-session`; `McpArgs` keeps them (`crates/podssh-cli/src/mcp/mod.rs`).
- `crates/podssh-cli/src/mcp/tools.rs`: `forced`, the options of `ssh_exec` for each child that
  reaches a host, before `-F` and `--direct`; `destination`, `limit` and `streams`, shared; the
  list puts `health` and the `job_` tools after `ssh_exec` with a host allowed, the copies with
  `--allow-dir` too, the sessions with `--allow-session` too; `plan` and `shape` hand the new tools
  to `verbs`, `copy` and `sessions`, each of which checks its own gate again.
- `crates/podssh-cli/src/mcp/verbs.rs`: `health` (`health --json`), `job_start`, `job_list`
  (`job list --json`), `job_log` (a window cut from the child's output), `job_wait` (`ended`, a job
  that runs on as a result) and `job_stop`; the id is 8 hex digits.
- `crates/podssh-cli/src/mcp/dirs.rs`: `Dirs`, the gate of the local side: each `--allow-dir`
  resolved and checked against the directories of keys (`key_dirs`), each local path of a call
  resolved, its links followed, and held inside one; a tree's target only a new path.
- `crates/podssh-cli/src/mcp/copy.rs`: `cp_put` (a local path, or `content` through a private file
  of the far name beside the call's result file, which the server removes) and `cp_get`, each
  `podssh cp --jsonl --timeout`, with `events`.
- `crates/podssh-cli/src/mcp/sessions.rs`: the five session tools, `Started` (the names that this
  server started, reserved once each check passed, freed by a failed start or a stop), and the
  stops that `serve` runs at its end; the text of `session_send` on the child's stdin.
- Unit tests: `tools_tests.rs` (the list behind each gate, the new `shape`), `verbs_tests.rs`,
  `dirs_tests.rs`, `copy_tests.rs`, `sessions_tests.rs` in `crates/podssh-cli/src/mcp/`.
  `crates/podssh-cli/tests/mcp_harness/mod.rs` holds the client of `crates/podssh-cli/tests/mcp.rs`,
  which gains the tests of the gates and of the paths outside; `crates/podssh-cli/tests/mcp_tools.rs`
  runs the copies and the jobs against `job_harness`'s far host of sh (Unix; the jobs with tmux),
  and the sessions against the pty user of the test's server.
- `scripts/interop-mcp.sh`: `mcp.cp` (`cp_put` of a file's bytes to OpenSSH, `cp_get` back into
  `--allow-dir`) and `mcp.job` (`job_start`, then `job_stop`); `scripts/interop-baseline.txt`
  holds the two ids and the harness's floor of 6.
- The notes of `mcp`, an example, the instructions of the server, `docs/cli.md`, `SECURITY.md`
  (the two gates) and a row of `docs/STATUS.md`.
- Planted defect: `scripts/plants/t488-dir-unchecked.plant` (group `cli-tests`): `holds` lets each
  path in; the unit test of a path outside fails.
- Step 2's `preflight` waits for T-482, and step 1's JSON of the verbs for T-484 and T-486: until
  then a result is the exit, the streams and what the tool reads from them.
- The citations of the changed files are moved in each file of `TODO/` by a port of
  `cargo todo remap` run here; the main session runs `cargo todo remap` on each changed file to
  confirm.

Measured, 2026-11-03: `cargo test -p podssh-cli --lib mcp::`, 34 passed; `--test mcp`, 6
passed; `--test mcp_tools`, 3 passed (with tmux on this host: `cp_put` and `cp_get` with the
digest, `job_start` then `job_wait`, and the server's end stopping its sessions). Each forced
`-o` (`BatchMode`, `StrictHostKeyChecking`, `ClearAllForwardings`, `ControlMaster`, `ControlPath`,
`ForwardAgent`, `ForwardX11`) is taken by `health --json` and `job list --json` (each 255 at a
port that refuses, a failure of the connection, not of the parse) and by `cp --jsonl` (69,
the same); `session start` with its `--` before the host ran in `mcp_tools`. `cargo fmt --check`
(after `cargo fmt`) and `cargo clippy --all-targets -D warnings`: clean; `cargo todo check`,
`cargo todo interop` (720 ids of 55 harnesses) and `python scripts/check-repo.py`: clean. Planted
(`sh scripts/plant-each.sh --here t488-dir-unchecked`): caught. `scripts/interop-mcp.sh`
(`mcp.cp`, `mcp.job` against OpenSSH) runs in the gate's interop at the push; the build image's
own run of it waits for the release check (Q88).
- Repaired after the push, 2026-11-03 (the gate's job `windows` at `0d0c22c`, run 41605642217):
  on Windows a resolved path carries `\\?\`, which the tests' expected operands kept and
  `operand` drops, so two tests of `mcp::copy` now hold the operand that `podssh cp` takes; and
  Windows reads `..` in the text before it opens a path, so that `new/..` named the allowed
  directory there and passed, where it names nothing elsewhere: a path to write now names no
  `..` on any system (`Dirs::target`). The gate at `2e3dcec` (run 41613214239) found the second
  operand of `a_file_of_the_directory_goes_up_with_the_gate_of_ssh_exec`, `cp_get`'s, held the same
  way; it is now `operand`'s too.

# T-511: `doctor` checks each road one after another, 22 to 40 s, roads that the run did not ask for among them

**Source:** the report of the operator's testing agents on `v1.0.0` (`35a0d19`), 2026-11-02 (T-500's
Source): its ledger's L-32, and its findings: `doctor` took 22 to 40 s in each run (37.8 s in the
first steps on a new host), 3.2 s of it the relay's handshake, the rest the iroh relays, the DERP
servers and the quick tunnel's edge, through one proxy. Read at `01e371e`.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`doctor` is the first command on a new host, and an agent may run it at each start. It waits for
each section in turn, so its time is the sum of the limits of each road, of roads that the user
never named among them.

## Premise

- Read: the sections run one after another, each awaited before the next: the network, the quick
  tunnel's UDP and its road over TCP, the relay, the forwarders, the roads of the build (iroh,
  Tor), DERP and the pairs (`crates/podssh-cli/src/doctor/mod.rs` lines 218-259 at `38f424c`,
  which this entry moved to `crates/podssh-cli/src/doctor/sections.rs`); the checks of the relay
  and of the pairs have limits of 10 s (`crates/podssh-cli/src/doctor/relay_checks.rs:30`,
  `crates/podssh-cli/src/doctor/pairs.rs:14`).
- Read: the report prints the sections in a fixed order, which `--json` keeps (T-049).
- Read: rule 2 of `AGENTS.md`: one outbound connection, with the exceptions of the operator's
  decisions; `doctor` makes many, one at a time, and a race of the relay hosts may hold several
  at once (Q10, `docs/decisions.md`, 2026-10-08).
- Not measured here: the report's 22 to 40 s. Its L-31: the same proxy dropped a CONNECT twice in an
  hour, so more CONNECTs at once may meet more drops.

## Approach

1. `doctor --quick`: the host, the network and the relay alone (what each run of `ssh` and `proxy`
   needs), and a line that names the sections that it left out.
2. The sections run at once by default (Q73), each into its own part of the report, and the
   report keeps its order; the time of a run becomes that of its longest sections, not their sum.
   `--jobs N` (and the setting `DoctorJobs`) limits how many run together; `--jobs 1` is one at
   a time, as before.
3. The manual and `docs/cli.md`; `docs/STATUS.md` gets the time of a run before and after.
4. Tests in `crates/podssh-cli/tests/doctor.rs`: `--quick` gives no line of iroh, DERP or the quick
   tunnel's edge, and the line of what it left out; with stand-ins that each wait 3 s, a run at once
   ends within 8 s, its lines in the order of now; with `--jobs 1`, it takes the sum.

## Decision

- Recommendation, for the operator to rule (rule 2 of `AGENTS.md`): sections at once, at most 3
  connections at a time, as many as the relay hosts' race may hold. Lost: one at a time (now),
  which keeps the sum. Lost: all at once, which a proxy that drops CONNECTs (L-31) would answer
  with more failures.
- `--quick` is a flag, and the default stays whole: each road's line serves the host that needs
  that road when the relay fails (Q50, Q58), and `doctor` names each. Lost: the roads in `--full`
  alone.

- **Ruled, Q73 (2026-11-02):** all the sections at once by default, against the cap of 3 above; a flag and a setting limit how many run together, down to one at a time. The Approach says it.
- How many dials go at once (2026-11-03, the draft): each section keeps its own dials one after
  another, as before, and only the sections run together. So a run holds at most one connection
  for each section that runs (three in a run with no flag and no stored pair: the egress, the
  relay and DERP; the quick tunnel's edge dials with `--full` alone; a forwarder, `--via`,
  `--shadowsocks` and `--vless` only when named, and a pair's question only for a stored pair),
  and the relay's forward its race of hosts (Q10). Q73 is the operator's ruling on rule 2 of
  `AGENTS.md` for these, as Q67 was for XHTTP's second connection; no row of
  `docs/decisions.md` changes. Lost: the dials of one section at once too (each relay host, each
  DERP server, each iroh relay together): the time of a section would fall to its slowest server,
  but a run would hold ten connections or more through a proxy that drops CONNECTs (L-31), and
  Q73 named sections.
- The sections are parts of the report, each with its own text and lines; the first part that
  still runs goes out line by line, and each later part once those before it have ended
  (`crates/podssh-cli/src/doctor/parts.rs`). Lost: each section held back until the end, which
  would show nothing for the time of the longest; and lines in the order that they end, which
  would break the order that `--json` and each reader of the text keep (T-049).
- `--quick` keeps the section of each road that the run names (`--forwarder`, `--shadowsocks`,
  `--via`, `--vless`, and the forwarders' line of the fallback, which dials nothing): the user
  asked for those roads. It leaves out the quick tunnel's edge (its roots too, a line of that
  road), iroh's lines (its bind in `this host` too), Tor, DERP and the pairs. The line of what it
  left out is `????`, as a check that did not run, in a section `left out` at the end. Lost: an
  `ok` line, which would count a check that measured nothing (T-509).
- `--jobs N` takes 1 to 64, as `each --parallel` does; more than the sections of a run starts
  each. `DoctorJobs` of the settings file is checked as the file is read (78), as each keyword is.
  The MCP tool `doctor` takes `quick` beside `full`, for an agent that runs it at each start.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test doctor_jobs
cargo test -p podssh-cli --test doctor
cargo test -p podssh-cli --lib doctor
cargo test -p podssh-cli --lib settings
cargo test -p podssh-cli --lib mcp::tools
```

Planted: `--quick` that still runs the road of DERP: the test of `--quick` fails.

## Correction

2026-11-03, the draft: the tests of the Approach's item 4 are in
`crates/podssh-cli/tests/doctor_jobs.rs`, a file of their own, as
`crates/podssh-cli/tests/doctor.rs` is near 500 lines; the Prove names it. A run at once is not
held to 8 s: the egress's own probes (each CONNECT tried nine times) and the system resolver take
a time of their own, which differs between hosts. The test reads the stand-in proxy's log of when
each slow name came, within 3 s of each other at once and 3 s or more apart with `--jobs 1`, and
holds the run at once to 6 s less than the run with `--jobs 1`. The test of the lossy proxy in
`crates/podssh-cli/tests/doctor.rs` (`a_proxy_that_drops_one_connect_in_three_shows_a_loss_of_33_percent`)
counts the proxy's connections, so it runs with `--jobs 1`, where the egress's 27 probes are its
first.

## Done

2026-11-03, drafted by an agent and merged here; the results are the merge's. The Premise holds
at the cited lines (read at `38f424c`).

- `crates/podssh-cli/src/doctor/parts.rs` (new): the parts of a run. `run` starts at most `jobs`
  parts in the order of the report, each with a `Seat`, the writer of its text; the first part
  that has not ended sends its text as it comes, each later part holds it until those before it
  have ended, and one writer of the report writes and flushes it. Each part's lines and counts
  come back in order. Unit tests on a paused clock: three parts of 3 s, 1 s and 2 s take 3 s at
  once and 6 s one at a time, with the same text in the same order; the head's first line goes
  out at once and a later part's text when the head ends; two at once of three parts of 1 s take
  2 s; no part ends at once.
- `crates/podssh-cli/src/doctor/sections.rs` (new): `Checks` (from `mod.rs`, with `quick` and
  `jobs`); `Kind`, each part with its section; `kinds`, the parts in the order of the report,
  `--quick`'s and the roads named; `network`, the parts through `parts::run`; `jobs`, `--jobs`
  before `DoctorJobs` before each at once, 64 for a bad flag and 78 for a bad value of the file;
  `left_out_line`. Unit tests: the order, `--quick`'s parts, the sources of `jobs` and their
  refusals, and the line of what `--quick` left out.
- `crates/podssh-cli/src/doctor/mod.rs`: `DoctorArgs` takes `quick` and `jobs`; `--quick` leaves
  out iroh's bind, the line of the quick tunnel's roots and, offline, the pairs, and ends with the
  line of what it left out; `Report::ended` and `Report::absorb`, a part's lines into the report.
  `crates/podssh-cli/src/parsed.rs`, `crates/podssh-cli/src/tree.rs` and
  `crates/podssh-cli/src/dispatch.rs` carry the two flags.
- `crates/podssh-cli/src/flags/relay.rs`: the rows `--quick` and `--jobs N`.
- `crates/podssh-cli/src/settings.rs`: the keyword `DoctorJobs`, checked as it is read;
  `crates/podssh-cli/src/settings_tests.rs`, its value and two bad ones.
- `crates/podssh-cli/src/mcp/tools.rs`: the tool `doctor` takes `quick`;
  `crates/podssh-cli/src/mcp/tools_tests.rs`, its words.
- The manual: `crates/podssh-cli/src/man/notes_doctor.rs` (new), two notes of `doctor` (the
  sections at once with `--jobs`, and `--quick`), which `crates/podssh-cli/src/man/notes.rs`
  takes; the settings file's keywords in `crates/podssh-cli/src/man/data.rs`.
- `crates/podssh-cli/tests/doctor_jobs.rs` (new): a stand-in proxy that refuses each CONNECT, at
  once or after 3 s for a name that starts with `slow`, and logs when each name came. The four
  slow sections at once and with `--jobs 1`; `--quick` with `--via` and in `--json`; a bad
  `--jobs`. `crates/podssh-cli/tests/doctor.rs`: the lossy proxy's test with `--jobs 1`.
- `docs/cli.md` (doctor's rules, the settings file, the MCP tool) and a row of `docs/STATUS.md`.
- `scripts/plants/t511-quick-derp.patch` and `.plant`: the part of DERP in `--quick`'s parts.
- Results, at the merge (2026-11-03): `cargo test -p podssh-cli --test doctor_jobs`: 3 passed
  (at once, the four slow names came within 5 ms and the run took 4.8 s; one at a time, 16.8 s;
  the test now says these spans with `--nocapture`); `--test doctor`: 13 passed; `--lib doctor`:
  48; `--lib settings`: 9; `--lib mcp::tools`: 6; the lib: 740; `--test man_flag_parity` 6,
  `--test flag_table` 9, `man_page` 10, `man_json` 4, `mcp` 6; `cargo clippy --all-targets -D
  warnings`: clean. The time of `podssh doctor` on this cloud session's host: 22.0 s with
  `--jobs 1`, 18.0 s at once, 18.2 s with `--quick` (42 ok each, 0 FAIL; the sections that
  `--quick` leaves out run beside the others, so the egress's probes are the longest part here).
  Planted (`sh scripts/plant-each.sh --here t511-quick-derp`): caught.

# T-660: What a user feels, measured on each road: a key's echo while a download runs, a cold connect and its first command, a bulk copy while one types

**Source:** the study of osewa, 2026-11-04 (Q99; `docs/research/osewa.md`, `docs/research/osewa-code.md`, `docs/research/osewa-paper.md`).
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

osewa's whole claim is what a user feels: a key's echo while a download runs on the same
connection, the time to a first command, and the rate of a copy while one types. podssh has never
measured any of them, on any road, so no claim against osewa (or against OpenSSH and mosh) can be
made either way, and no change of the flow control below can show its gain.

## Premise

- Read: `docs/STATUS.md` holds throughput and the survival of faults, and no echo under load and no
  cold connect (both studies, sections 4 and 5).
- `podssh ping` logs in, echoes through `cat` and sends `--size` down and up (T-053), and the fault
  harness shapes delay, jitter and rate in user space with no root (T-203).

## Approach

1. `podssh ping DEST` gains `--under-load` (40 keys 150 ms apart, after 3 s of warm-up, while `head
   -c` streams down on the same SSH connection: the echo's p50 and p95, idle and under load),
   `--connect-runs N` (a cold connect and `true`, from the process's start) and the raw samples in
   `--json`.
2. The fault harness gains osewa's four shapes: 120 ms and 50 Mbit/s; 60 ms and 10 Mbit/s with a
   deep buffer (a rate with a queue of seconds); 20 ms, 20 Mbit/s and 1% loss; 100 ms, 1 Mbit/s and
   1% loss.
3. A script runs each road (`--direct`, the relay role, `node://` over the pair, iroh and DERP)
   through each shape, with OpenSSH's client as the reference, and writes each run's raw file;
   `docs/STATUS.md` gets the figures with the command.
4. Later, on a GitHub Actions runner (which has root for `tc netem`), the release binary of osewa
   beside podssh and OpenSSH on the loopback, as a reference only, never a road (Q99: osewa runs no
   public server).

## Decision

2026-11-04, with the draft:

- **The clock of a cold connect** starts with each run's own connection and stops at the exit
  status of `true`, inside `ping` (`crates/podssh-cli/src/ping/cold.rs`); the destination is
  resolved once before the runs, as each `podssh ssh` resolves it in a few milliseconds. The script
  of item 3 also times `podssh ssh DEST true` as a process, from its spawn to its exit, as OpenSSH's
  reference and osewa's `vs` are timed: both figures are in each cell. Lost: `ping` starting this
  binary again for each run (rule 3: only at the user's request); one clock from the process's
  start, which only the first run would hold.
- **The load** is one `head -c 62914560 /dev/zero` (60 MiB, under the relay's 64 MiB for one
  session with the keys) on a second channel of the run's one connection, read by a task of its
  own, and stopped once the last key came back (`crates/podssh-cli/src/ping/load.rs`). A key whose
  echo came after the download ended is not counted beside it; a download that ended within its
  3 s is said, with no figure. Lost: `cat /dev/zero` with no end, as osewa's `vs` runs `cat
  /dev/urandom`, which passes the relay's 64 MiB on a fast road and ends the session; a new `head
  -c` each time one ends, which costs a round trip with no load and passes the 64 MiB too;
  `--size` as the load's size, as the download is stopped long before 60 MiB on each of osewa's
  links but the bare one.
- **The keys** go on a beat, 150 ms apart, each sent whether or not the one before came back, as a
  user types; the n-th byte back answers the n-th key, as `cat` keeps their order
  (`crates/podssh-cli/src/ping/keys.rs`). Through `cat` with no pty, as T-053's echo: a pty's own
  echo would double each key. Lost: one key at a time, as T-053's echo, which hides the queue
  behind a slow echo.
- **`--under-load` replaces the plain echo, down and up**, and refuses `--count` and `--size` (64):
  the plain measures beside the load would pass the relay's 64 MiB, and their figures would be of
  another run. `--connect-runs` comes first and keeps the plain measures. Both need a destination
  (64 without one). With a node (`node://NAME`, or a member's name), either flag measures it as a
  host, through the road that `podssh ssh` takes to it, as `podssh cp` reaches a node; `ping` with
  neither still races the roads and logs in to nothing (T-435).
- **The shapes are links in user space**, `link:DELAY:RATE:QUEUE:LOSS:SEED` of
  `scripts/fake_shape.py`, each way: the bytes wait for the rate behind those before them, then
  the delay; `profile:far`, `cellular`, `wifi` and `slow` are osewa's four. The stand-in relay's
  `--mode` and the stand-in proxy's new `--shape` (`scripts/fake-proxy.py`) take them, and through
  the proxy each road of podssh is shaped as its `HTTPS_PROXY` carries it (rule 2), OpenSSH through
  a CONNECT as its ProxyCommand. Where osewa names no buffer, the queue is netem's default limit of
  1000 full packets (1.5 MB); its deep buffer is 5 MB, 4 s at 10 Mbit/s. A full queue makes the
  reader wait where netem would drop: the kernel's buffers then hold the rest, as a sender's own
  buffer holds what its window let out, so on one SSH connection a key waits behind the same bytes,
  the SSH window's. A lost segment arrives a round trip late when bytes follow it, else after the
  larger of two round trips and 200 ms, and each byte after it waits, as in one TCP stream; the
  halving of the sender's window is not shaped, so a lossy link's bulk reads faster here than
  through netem, and item 4's run is the reference for it. Lost: `tc netem` (root and
  `CAP_NET_ADMIN`, T-203's Decision); a loss that drops bytes, which a TCP stream never shows.
- **The rows of iroh and DERP** are not run by `scripts/feel-matrix.py`, which says so in each row:
  `ping` reaches a host through `transport::reach` or a node's roads, an `iroh:` or `derp:` ticket
  runs its whole session in `podssh ssh`'s own code, and a local iroh relay or DERP server is a
  Rust test's alone. They wait in this entry (item 3).

2026-11-05, with the draft of item 4 (`.github/workflows/feel-netem.yml`):

- **The links in the kernel** are `tc netem` on the loopback, each profile read from
  `scripts/fake_shape.py` (`scripts/feel_netem.py`), so the delay each way, the rate, the loss and
  the queue (in packets of 1500 bytes) are the fake links' own. Only the packets of the far ends'
  ports are shaped, by a u32 filter on each port, TCP and UDP, each way on a netem of its own under
  one prio qdisc, as the stand-in proxy shapes each way of the client's first hop alone; the
  loopback's MTU is 1500 and its offloads are off where ethtool can, as netem queues, delays and
  loses a packet whole. Lost: one netem on the whole loopback (both ways would share one rate and
  one queue, and each other packet of the runner would be shaped too); a pair of veth between two
  network namespaces (a device for each way, but each far end in a namespace of its own and each
  client started as root in its own; the filters give each way its own netem on one host);
  `ubuntu-latest` (the repository names its runners, so the reference's kernel moves only by a
  change of the workflow). The roads of the relay role and of a node do not run with netem: each
  of their legs is on the loopback, and a filter by port would shape the role's leg to the sshd as
  well as the client's; they run through the stand-in proxy, and osewa, which has no proxy client,
  runs with netem alone.
- **osewa's row** is one `osewa exec` for each run (`scripts/feel_osewa.py`): the keys go to its
  stdin, one byte each, and the far end (that file with `--far`) echoes each on its stdout and, on
  the byte L, writes the 60 MiB of the download on its stderr, in random bytes. osewa's server
  holds a download to a round trip and 40 ms of queue only while someone types on the same
  connection (a session's INPUT, or an exec's DATA of at most 256 bytes, read in
  `rjyo/osewa:crates/server/src/client.rs` at `0bab3a0`), and its command line opens one connection
  for each process, so this is the one way of its release binary to put the keys and the download
  on one connection, as each other row does. Two rows, as osewa's lab has two: `osewa-quic` and
  `osewa-ws`, each forced by `OSEWA_CARRIER`. Lost: `osewa-bench vs` (not in the release, its build
  needs Zig and libghostty-vt, and it types one key after the last one's echo where the matrix types
  on a beat); `osewa attach` in a pty (its keys are a session's, of a higher class than an exec's,
  as in `vs`, but `attach` takes no forward, and a terminal's output that lags is dropped for its
  latest screen, so no download shares its connection); two `osewa exec` (two connections: the
  download's is never typed on, so its server allows it 200 ms of queue, which measures osewa's
  idle bound and not its design); one `osewa forward` of two forwards (a forward's data never counts
  as typing); zeros as the download (osewa's server deflates what it sends by default, so zeros
  would put almost nothing on the link; `--no-compress` would measure a configuration that nobody
  runs). The cost: the echo shares the exec's stream with the download (its channels 1 and 2), so
  it can wait behind one frame of up to 32 KiB that `vs`'s terminal would pass, about 260 ms at
  1 Mbit/s; a bias against osewa, said beside its figures.
- **osewa's setup**: its server in the foreground on a port of the loopback, each of its files and
  its client's under the run's scratch directory (`OSEWA_HOME`, `OSEWA_CONFIG_DIR`,
  `OSEWA_RUN_DIR`, `XDG_STATE_HOME`), with `OSEWA_AUTO_UPDATE=off` (and a server with `OSEWA_HOME`
  never checks for a release); `osewa login --no-install --addr` enrolls the device through an ssh
  of the harness that runs the far end's command on this host, where login's own `server --daemon`
  finds the server running and leaves it. Lost: login through the run's sshd (sshd sets the
  account's HOME and PATH, so the device would go into the runner's own home, and no `osewa` is on
  sshd's PATH); `hosts.json` and the device's key written by hand (their formats are osewa's, and
  login writes them as osewa does); login's own daemon (detached, on 7322 of each address, and
  stopped only by its pid file).
- **The binaries**: podssh is a release by its tag (`v1.1.0-beta.3` by default), checked against
  that release's `SHA256SUMS` as its notes check a download, or a run's artifact
  `podssh-x86_64-unknown-linux-musl` (of `build.yml` or `release.yml`), for a candidate before its
  tag. osewa is `v0.1.0`, its one release (Apache-2.0; its NOTICE names libghostty-vt, MIT),
  downloaded and run on the runner and never redistributed, pinned by the SHA-256 of
  `osewa-linux-amd64.gz` (`8c7e90ff...a2f3`: the release's own `SHA256SUMS` and GitHub's digest of
  the asset agree) and of the static binary inside it (`db832d9d...d5b2`, of the checked file).

2026-12-03, with the draft of the rows iroh and DERP (item 3):

- **The bullet "The rows of iroh and DERP" of 2026-11-04 no longer holds.** Both of its reasons went
  away after it: `ping` reaches the node of an `iroh:` or a `derp:` ticket through the road that
  `podssh ssh` takes, since T-782 (2026-11-14) made `node_roads::reach_any` carry both
  (`crates/podssh-cli/src/ssh/node_roads.rs`, its arms `Transport::Iroh` and `Transport::Derp`,
  which `ping/feel.rs`'s `reach` calls); and the far ends need no Rust test, since T-720 made
  `podssh relay serve --relay-roads iroh,derp` serve iroh's relay protocol at `/relay` and DERP at
  `/derp` on the role's one listener.
- **So: option A, with no change to `ping`.** The rows drive `podssh ping USER@iroh:TICKET` and
  `podssh ssh USER@iroh:TICKET true` (and `derp:`) as each other row of podssh
  (`scripts/feel_meet.py`, called from `scripts/feel-matrix.py`). The Rust change is a test on each
  road, which no test held before: `ping --under-load --connect-runs 2` over the iroh road
  (`crates/podssh-cli/tests/iroh_ping/`, feature `iroh-test`) and over the DERP road
  (`crates/podssh-cli/tests/derp_ping/`), each with 40 idle keys and two cold connects. Lost:
  option B, `podssh ssh` driven through a pty, as no other row is (the echo would be a pty's, and
  the 40 keys on a beat, the warm-up and the download beside them would be a second implementation
  in Python of `ping/load.rs`); a `ping` flag of its own for a ticket (`--iroh-relay`,
  `--derp-server`), as the variables `PODSSH_IROH_RELAY` and `PODSSH_DERP_SERVER` already name
  them.
- **The far ends are the binary's own**: the bench's relay role gains `--relay-roads iroh,derp`
  (`--mint anyone` admits each key on both); a node with no pair for each road, `podssh node NAME
  127.0.0.1:SSHD --iroh --iroh-relay https://relay-a.test:PORT/` and `--derp --derp-server
  relay-a.test:PORT`, each with an allowlist of one throwaway client key of the run. The client's
  key file holds that key's seed (read from ssh-keygen's file in Python, 32 bytes in hex, as
  pod-identity keeps a key), in a private `PODSSH_CACHE_DIR` of the run. Lost: n0's iroh relays and
  Tailscale's DERP fleet (a third party's hosts, and not on the loopback); `pod_iroh::test_relay`
  and podssh-relay's DERP stand-in (a Rust test's alone); one node with both roads (a node with no
  pair takes DERP unasked, and two nodes keep each row to its road).
- **What is shaped: the client's first hop alone**, through the stand-in proxy of the shape, as on
  the rows of the role and of a node; each node reaches the role straight. `PODSSH_IROH_UDP=off` at
  both ends makes iroh's relay carry each byte, as on a host whose only way out is HTTPS, so no
  direct UDP path on the loopback goes around the shaped hop. Each road that a node with no pair
  takes unasked is off, as the Rust tests of each road turn them off, and the client's proxy
  refuses each name but the bench's. Lost: the rows under netem, where the client's leg and each
  node's leg end at the role's one port and the node's leg to the sshd at the sshd's shaped port,
  so a filter by port would shape them all (they say so in the row, as role and node do); iroh's
  direct UDP path (its port is iroh's choice, and no filter or proxy shapes it).
- **A binary with no iroh road** says so in the row: `podssh ssh iroh:0 true` is refused before
  anything connects with the words of a build without it, and the role then serves DERP alone.
- **On a runner**, `feel-netem.yml` gains the input `links` (`netem` by default, or `proxy`), and
  its binary is the gate's artifact (`run=`, built with the release's features, the iroh road
  among them): `v1.1.0-beta.3`, the default tag, is older than T-782 and T-720.

## Prove

```sh
cargo test -p podssh-cli --test ping
cargo test -p podssh-cli --lib ping::
sh scripts/plant-each.sh --here t660-samples-dropped t660-warmup-counted
python3 scripts/feel-matrix.py target/release/podssh
gh workflow run feel-netem.yml --ref main -f tag=v1.1.0-beta.3
cargo test -p podssh-cli --features iroh-test --test iroh_road iroh_ping
cargo test -p podssh-cli --test derp_road derp_ping
python3 -I scripts/feel_meet.py --self-test
gh workflow run feel-netem.yml --ref main -f run=RUN -f links=proxy -f roads=openssh,direct,node,iroh,derp
```

A new test: `--under-load` through a shaped stand-in reads an echo above the idle one, and the
plants (the samples dropped, the warm-up counted) are caught. The matrix writes each cell's raw
file under `.work/feel/`, and `docs/STATUS.md` gets its figures with the command. Item 4: the
workflow's run passes, each row of OpenSSH, `--direct` and osewa has its figures on each link of
netem, and its artifact keeps the raw files and `netem.SHAPE.txt`, whose counts show packets sent
through each netem (and dropped on the lossy links).

## Done

Partial, 2026-11-04 (merged from its draft, `2430fac`; the draft's notes, in its words: "the link
and the profiles of `scripts/fake_shape.py` (its timing model checked with Python alone: a key
behind 512 KiB at 10 Mbit/s came after 450 ms, an idle one after 30 ms, a bounded queue held its
reader)").

- `cargo test -p podssh-cli --lib ping::`: 14 passed. `cargo test -p podssh-cli --test ping --test
  man_flag_parity --test man_page --test flag_table`: 9, 6, 11 and 16 passed. `sh
  scripts/plant-each.sh --here t660-samples-dropped t660-warmup-counted`: 2 caught. `cargo clippy
  -p podssh-cli --all-targets -D warnings`: clean; rustfmt: one test's lines joined.
- `python3 scripts/feel-matrix.py target/x86_64-unknown-linux-musl/release/podssh --runs 3` (a
  release build of this commit, OpenSSH 9.6p1 as the reference, on a cloud session's loopback):
  each row of podssh and OpenSSH ran, exit 0. The echo's p50 beside the download, against
  OpenSSH's on the same link: cellular (60 ms, 10 Mbit/s, a deep buffer) 300 ms by `--direct`, 254
  ms through podssh's relay role and 255 ms through a node, against 1,631 ms; slow (100 ms, 1
  Mbit/s, 1% loss) 2,963 ms, 2,779 ms and 2,666 ms, against 16,277 ms; wifi 148 ms, 124 ms and 121
  ms, against 809 ms; far (120 ms, 50 Mbit/s) 122 ms by each, against 326 ms. Idle, each road's
  echo is the link's round trip. A cold connect with `true`, p50: cellular 514 ms `--direct`, 771
  ms through the role, 946 ms through a node, against OpenSSH's 614 ms. So podssh's 512 KiB window
  already holds a key four to six times nearer the idle echo than OpenSSH's 2 MiB, and still five to
  forty times the idle echo on the slow links: T-661's work. The raw files are under `.work/feel/`.
- Waits, so the entry stays partial: the rows of iroh and DERP (the matrix says why each did not
  run), and item 4, osewa's release binary beside podssh and OpenSSH on a GitHub Actions runner
  with `tc netem`.

Item 4, drafted on 2026-11-05 (unbuilt, unrun: no workflow was dispatched): the workflow
`.github/workflows/feel-netem.yml`, by hand, on `ubuntu-24.04`, takes podssh from a release (its
input `tag`, `v1.1.0-beta.3` by default, checked against the release's `SHA256SUMS`) or from a
run's artifact (its input `run`); downloads osewa's `v0.1.0` from its GitHub release and checks
both pinned SHA-256; installs sshd, ethtool and netem's module where the runner lacks them; then
runs `python3 -I scripts/feel-matrix.py PODSSH --links netem --osewa OSEWA` within 75 minutes:
OpenSSH's sshd for the runner's user on the loopback with a throwaway key, osewa's server for the
run, then for each link (none, far, cellular, wifi, slow) netem set on the far ends' ports and the
rows OpenSSH, `--direct`, `osewa-quic` and `osewa-ws`, each with the echo idle and beside a
download, and cold connects. The raw files are the artifact `feel-netem` (each cell's JSON,
`summary.tsv`, `netem.json`, `netem.SHAPE.txt`, `osewa-server.log`, `versions.txt`), the summary
goes into the step summary, and the loopback is put back by the matrix and again by the last step.
`scripts/feel-matrix.py` gains `--links netem` and `--osewa`, with `scripts/feel_netem.py` and
`scripts/feel_osewa.py`; each file stays under 500 lines, and the default run through the proxy is
the run that it was. `docs/development.md` ("What a user feels") tells both ways.

- Merged on 2026-11-05 (`cbaa806`), and its first run passed: `feel-netem.yml` run 41961591548 on
  `ubuntu-24.04`, `v1.1.0-beta.3` checked against its `SHA256SUMS`, osewa 0.1.0 checked against its
  pins, `--runs 3`, each cell exit 0. The p50 of the echo beside a 60 MiB download (the idle echo is
  the link's round trip), and of a cold connect:

  | Link | OpenSSH | podssh `--direct` | osewa over QUIC | osewa over WebSocket |
  | --- | --- | --- | --- | --- |
  | far, 120 ms, 50 Mbit/s | 340.6 ms; connect 1,641 ms | 120.5 ms; 1,147 ms | 183.5 ms; 369 ms | 155.5 ms; 727 ms |
  | cellular, 60 ms, 10 Mbit/s | 1,681.5 ms; 925 ms | 119.7 ms; 609 ms | 131.5 ms; 193 ms | 72.1 ms; 369 ms |
  | wifi, 20 ms | 346.0 ms; 442 ms | 131.1 ms; 247 ms | 87.8 ms; 70 ms | 90.7 ms; 127 ms |
  | slow, 100 ms, 1 Mbit/s, 1% loss | 7,025.2 ms; 1,460 ms | 565.3 ms; 1,315 ms | 329.8 ms; 370 ms | 161.2 ms; 1,046 ms |

  The download while typing on the far link: OpenSSH 5.7 MiB/s, podssh 3.1, osewa 5.6 and 5.5 (T-670).
- So, through real netem: podssh's echo beside a download is 3 to 14 times nearer the idle echo than
  OpenSSH's, and the far link's is the idle echo, under osewa's; on the cellular, wifi and slow links
  osewa's is 1.5 to 3.5 times nearer the idle echo than podssh's, and its cold connect takes 3 to 4
  times fewer milliseconds on the long links (osewa's client keeps its server's session, and its
  connect is its own protocol's). The gaps are T-670 (the download while typing), T-680 (the cold
  connect on a long path) and T-681 (the echo beside a download on cellular, wifi and the slow
  link). The fake links of the loopback, the same build: cellular 122 ms by `--direct`, OpenSSH
  1,629 ms.

2026-11-25, the matrix at `1d39c43` (`feel-netem.yml`, run 45637970311, `roads=openssh,direct`,
`shapes=far,cellular,slow`, 3 runs): the echo beside a download stays near the idle echo by `--direct` on each link
(far 120.5 ms, cellular 84.3, slow 486.1, against OpenSSH's 339.6, 1,680.2 and 2,226.0); the download while typing on
the far link is 3.1 MiB/s against OpenSSH's 5.7 (T-670).

2026-12-03: item 4 ran twice, on `ubuntu-24.04` runners with `tc netem` and osewa's release binary (v0.1.5, its
SHA-256 checked) beside podssh and OpenSSH, each shape and 5 runs: run 47049417401 (podssh at `bb30d38`, roads
`openssh,direct,osewa-quic,osewa-ws`) and run 47095072582 (`63ab1de`, `openssh,direct,osewa-ws`). Their figures are
in T-670's Done and in `docs/STATUS.md`; on each shape podssh's `--direct` echo beside a download is under
OpenSSH's, and at `63ab1de` within twice the idle echo on the slow link. Item 4 holds; the entry waits for the rows of
iroh and DERP alone.

2026-12-03, drafted (unbuilt, unrun; the lead dispatches the run): the rows iroh and derp of
`scripts/feel-matrix.py` (option A, the Decision of this date). `scripts/feel_meet.py` makes the far
ends of the binary alone (the role with `--relay-roads iroh,derp`, a node with no pair for each road,
a throwaway client key in a private cache), and each row runs through the stand-in proxy as the rows
of the role and of a node; under netem each says why it did not run. `feel-netem.yml` takes
`links=proxy`. New tests: `ping --under-load --connect-runs 2` over each road
(`crates/podssh-cli/tests/iroh_ping/`, `derp_ping/`). `python3 -I scripts/feel_meet.py --self-test`:
ok on this host, which has no ssh-keygen (the keys built in the script were read; a key whose parts
differ, an encrypted one and a cut one were refused, and each of two planted defects in the reading
was caught); its plumbing ran once against a stand-in podssh of a script (the probe, both nodes'
arguments and tickets, the client's private key file).

Merged, built and run by the main session on 2026-12-03 (Linux x86_64, Rust 1.99.0, OpenSSH 9.6p1):

- `cargo test -p podssh-cli --features iroh-test --test iroh_road iroh_ping`: 1 passed in 91.9 s; the whole
  `iroh_road` with `derp_road`: 5 passed (1 ignored) and 13 passed.
- `cargo test -p podssh-cli --test derp_road derp_ping`: 1 passed in 76.5 s.
- `python3 -I scripts/feel_meet.py --self-test`: ok. Clippy `-D warnings` of `podssh-cli` with no feature and with
  `iroh-test`: clean; `cargo fmt -p podssh-cli -- --check`: clean.
- `python3 scripts/feel-matrix.py target/debug/podssh --roads openssh,node,iroh,derp --shapes none,slow --runs 1`
  (a debug build with `--features iroh`, the stand-in proxy, no netem): exit 0, each cell passed. The echo idle and
  beside a download (p50, ms), the cold connect (p50, ms):

  | road | shape | idle | beside a download | connect |
  | --- | --- | --- | --- | --- |
  | openssh | none | 0.8 | - (no key beside) | 215.6 |
  | node | none | 3.9 | 96.0 | 462.9 |
  | iroh | none | 6.6 | 105.2 | 541.7 |
  | derp | none | 3.7 | 63.6 | 428.3 |
  | openssh | slow | 103.7 | 16,267.5 | 976.1 |
  | node | slow | 107.7 | 341.9 | 1,409.3 |
  | iroh | slow | 112.3 | 398.8 | 2,205.1 |
  | derp | slow | 111.4 | 587.5 | 1,807.3 |

  On the slow link, iroh's and DERP's echo beside a download is within six idle echoes, as the node's; a cold
  connect over iroh takes 1.6 times the node's. One run of a debug build: a figure of this host, not the proof.
- `feel-netem.yml` (run 47295895208, 2026-12-04, `links=proxy`, `roads=openssh,direct,node,iroh,derp,iroh-lease,iroh-apart`,
  each shape, 5 runs) on the gate's static release binary of `8b37636` (run 47273230287): 35 cells, each exit 0, each
  with 40 keys beside the download. Key echo, idle p50 and loaded p50/p95, in ms, and a cold connect's p50:

  | road | shape | idle p50 | loaded p50 | loaded p95 | connect p50 |
  | --- | --- | --- | --- | --- | --- |
  | openssh | slow | 103.4 | 16,276.1 | 16,727.8 | 1,001.9 |
  | direct | slow | 103.2 | 204.1 | 998.0 | 547.3 |
  | node | slow | 103.8 | 189.8 | 1,004.5 | 1,391.4 |
  | iroh | slow | 107.0 | 228.3 | 1,257.6 | 2,038.1 |
  | derp | slow | 110.4 | 256.8 | 968.2 | 1,416.4 |
  | openssh | cellular | 62.2 | 1,631.1 | 1,675.8 | 646.0 |
  | node | cellular | 63.9 | 101.8 | 161.6 | 747.5 |
  | iroh | cellular | 63.7 | 116.8 | 155.2 | 1,275.4 |
  | derp | cellular | 63.0 | 120.9 | 152.6 | 928.1 |

  On each link every road of podssh keeps the loaded echo within three idle echoes at p50 where OpenSSH's beside its
  own download reaches 16 s on the slow link; iroh's cold connect is 1.5 times the node's on each shaped link. The
  run's raw files are its artifact. The plants wait for the release check (Q88).
- T-666's figure (the echo beside a copy on its own QUIC stream, against one stream) still waits:
  `ping` puts its download on a second channel of its one SSH connection, and a ticket's session
  takes no lease of the shared iroh connection (T-666's Decision, item 1); that row needs `ping`'s
  download on a second SSH connection of a `node://` lease. Drafted in T-666 (2026-12-03): `ping
  --load-apart` and the rows `iroh-lease` and `iroh-apart`.

# T-680: A cold connect on a long path takes nine round trips, where osewa's takes three

**Source:** T-660's run of `feel-netem.yml`, 2026-11-05.
**Category:** measurement
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Through netem on a runner, a cold connect and its command by `podssh ssh --direct` took 1,147 ms on a
path of 120 ms (about nine round trips) and 1,315 ms on the slow link; osewa's took 369 ms and 370 ms,
and OpenSSH's 1,641 and 1,460 ms.

## Premise

- T-660's Done gives the run (`feel-netem.yml` run 41961591548) and its table.

## Approach

1. Count the round trips of a cold connect on the far link, step by step (TCP, the banner, the key
   exchange, the service request, the authentication, the channel, the command), from the run's raw
   files, against the loopback's fake link of the same shape.
2. Each round trip that podssh can save without a change of the protocol, as T-664 saved two; what
   osewa does in its own protocol (a session kept with its server) is podssh's resumable layer and
   `podssh session`, so the entry says which of podssh's ways gives a connect of osewa's kind.

## Prove

```sh
gh workflow run feel-netem.yml -f tag=TAG
```

A cold connect on the far link in fewer round trips than before, with its count.

## Done

2026-11-11. Counted on this host's loopback with a forwarder that delays each direction 60 ms (a
path of 120 ms) and logs each flight, a cold `podssh ssh --direct ... true` to OpenSSH 9.6p1's sshd:

| Step | Before | After |
| --- | --- | --- |
| TCP | 1 | 1 |
| The banner, then the server's KEXINIT (OpenSSH sends it only once the client's banner came) | 1 | 1 |
| The key exchange's ECDH_INIT and its reply | 1 | 1 |
| SERVICE_REQUEST, then its SERVICE_ACCEPT | 1 | 0: the auth request follows it at once |
| The auth: `none` and a query, then the signed request; the signed request alone for a host whose key is kept (T-664) | 3, or 1 | 3, or 1 |
| CHANNEL_OPEN, then the exec request (the pty's goes with it, T-664) | 2 | 2 |
| **A cold connect and `true`**, a kept key | **7**: 791 and 804 ms | **6**: 664 and 667 ms |
| The same, the first login to the host | **9**: 1,060 ms | **8** |

- `vendor/patches/russh/0007-auth-behind-service-request.patch`: russh's client writes its first
  `USERAUTH_REQUEST` behind its `SERVICE_REQUEST` with no wait for `SERVICE_ACCEPT` (RFC 4253, section
  10, names none; a server reads its packets in order), and takes that one `SERVICE_ACCEPT` in the
  auth's state. Dropbear 2022.83 takes it too: 850 ms for a first login, then 591 and 599 ms (Dropbear
  sends its KEXINIT with its banner, a round trip less again).
- `cargo test -p podssh-ssh --test cold_connect`: 4 passed, with the new
  `the_auth_request_follows_the_service_request_with_no_wait` (the server's bytes 400 ms late: three
  waits). Planted: russh's own way back, and the test fails ("the login took 1.63 s, 4.1 answers
  late").
- A connect of osewa's kind (a session kept with its server): podssh's `-M`/`ControlPath` master,
  through the same link: a command through the master took 268, 267 and 260 ms, 2.2 round trips (the
  channel and the exec), where osewa takes three. `podssh session` keeps a pty's session the same way,
  and the resumable layer keeps a session over a lost link.
- Two more round trips would need the far end's help, and are T-752: the key exchange's guess
  (`first_kex_packet_follows`, right only when the client's first key exchange and host key name are
  the server's, which a stock sshd orders by its host key files, RSA first), and a CHANNEL_OPEN behind
  the auth request, which OpenSSH drops while the auth runs and Dropbear ends the connection for.
- The Prove's run, `feel-netem.yml` run 43127674908 on the release dry run's binary at `f029594d`
  (run 43103633849), a cold connect and `true` by `--direct` (p50) against T-660's run: far 1,147 to
  1,013 ms, one round trip of 120 ms less; cellular 609 to 535, wifi 247 to 212, slow 1,315 to 885.

# T-681: The echo beside a download on cellular, wifi and the slow link is 1.5 to 3.5 times osewa's

**Source:** T-660's run of `feel-netem.yml`, 2026-11-05.
**Category:** measurement
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Through netem, a key's echo beside a download (p50) by `--direct`: cellular 119.7 ms (idle 60.8),
wifi 131.1 ms (idle 20.7), slow 565.3 ms (idle 102.2); osewa over its WebSocket 72.1, 90.7 and 161.2
ms. On the far link podssh's is the idle echo, under osewa's. The fake links read podssh's near
netem's on cellular (122 ms), not on the slow one, where a loss halves a real sender's window.

## Premise

- T-660's Done gives the run and its table.

## Approach

1. Read the run's raw files per key: where each key's echo waited (the window, the drain, the
   socket's 16 KiB unsent, netem's queue).
2. Make the fake links of `scripts/fake_shape.py` halve a sender's window at a loss, so that the
   loopback's matrix reads the slow link as netem does.
3. Tune the pace (T-661, T-670, T-673) against the run, and measure again.

## Prove

```sh
gh workflow run feel-netem.yml -f tag=TAG
```

The echo beside a download on each of the three links nearer the idle echo than this run's.

## Done

2026-11-11. Read T-660's run (`feel-netem.yml` run 41961591548, its artifact) key by key, then traced the
pace's inputs on this host's loopback links (`scripts/feel-matrix.py --roads direct`, a debug build, the
links of `scripts/fake_shape.py`, which read cellular as netem did: 120 ms). Three causes, each repaired in
`crates/podssh-ssh/src/pace/`:

- **A round trip of 1 ms stood as the least.** A rate sample came from intervals of a few keys' echo
  (20 kB/s), and the bytes behind a timed byte, at that rate, made 8 KiB "sending" for 400 ms, more
  than the 124 ms that the sample took: the round trip floored to 1 ms and stood for 10 to 20 s, so the
  window while typing was the margin's bytes alone, and only the 40 ms margin kept the far link moving.
  Now a rate sample needs `BUSY` (8 KiB) bytes in its interval (`path.rs`), and a correction of half the sample
  or more is not made (`mod.rs`): the far link's least round trip reads 115 ms.
- **With no round trip timed, a slow link held START's 512 KiB, 4 s of queue,** and a window that never
  gates a byte never times one: the first key waited 3.4 s. Now, idle, with a rate and no round trip,
  the window is 0.5 s of the rate, at most START (`target.rs`, `UNTIMED`): the first key waits 1.3 s.
- **The margin while typing, 40 ms,** held a queue of 40 to 73 ms in front of each key on cellular (the
  run's 97 to 137 ms sawtooth over an idle 61 ms); osewa holds about 11 ms. Now 10 ms, or one message at
  the rate where that is longer, so a slow path never runs dry (`TYPING_MARGIN`).

The echo beside a download (p50, ms) and the download while typing, before and after, on the same links:

| Link | Before | After | osewa (T-660's netem) |
| --- | --- | --- | --- |
| far | 123.5, 1.2 MiB/s | 123.2 to 123.5, 1.9 to 2.6 MiB/s | 155.5 |
| cellular | 120.2 | 85.6 | 72.1 |
| wifi | 83.7 | 44.1 | 90.7 |
| slow | 392.4 | 238.2, 293.5, 351.6 | 161.2 |

`cargo test -p podssh-ssh --lib pace`: 50 passed, with `a_few_keys_echo_is_no_rate`,
`untimed_a_window_is_half_a_second_of_the_rate` and `on_a_slow_path_the_margin_is_a_message`; planted,
each of the three repairs undone, its test fails (and `on_a_slow_long_path_too` for the margin). `cargo
test -p podssh-ssh`: each passed. Not done here: the fake links' halving of a sender's window at a loss
(the Approach's step 2), as the three causes were the pace's own; wifi's download reads 2.2 MiB/s here
and 0.7 on netem. The Prove's run, `feel-netem.yml` run 43127674908 on the release dry run's binary at
`f029594d`, the echo beside a download by `--direct` (p50) against T-660's run, with osewa's WebSocket of
the same run: cellular 119.7 to 82.0 ms (osewa 83.6), wifi 131.1 to 30.5 (81.3), slow 565.3 to 239.0
(161.3); far 120.5, its download while typing 3.1 MiB/s, as before. Each link's is nearer its idle echo.

The gate at `f029594d` (run 43103626415): Windows failed `ping_feel`'s test, which asked that the echo beside
the download read above the idle echo's p95, the queue that this entry removes (75.0 ms beside it, idle p50
73.6, p95 94.5). The test now asks that it read no quicker than the idle echo's least, and is named
`under_load_through_a_shaped_stand_in_reads_the_echo_beside_the_download`; its two plants (`t660-*`) still fail it.


# T-705: `doctor --full` names a QUIC handshake and stream probes that `--quick` does not run, in the help, the manual and the MCP schema

**Source:** GitHub #173
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`--full` is described as a run of the QUIC handshake with the quick tunnel's edge and of the stream
probes. `podssh doctor --quick --full` runs neither. It runs the GitHub login only. The report is
right: its `left out` line names the edge. The three descriptions of `--full` are wrong for this
case, and neither flag's help names the other. The MCP tool takes both flags, so an agent can set
both from the schema alone.

## Premise

- Read, at `47e1eba`: `crates/podssh-cli/src/flags/relay.rs:247-249` is the `--full` row, with the QUIC
  handshake. `crates/podssh-cli/src/flags/relay.rs:262-264` is the `--quick` row, which names no
  probe of `--full`.
- `crates/podssh-cli/src/doctor/mod.rs:301-303` guards the whole section of the quick tunnel with
  `if !args.quick`. That section holds `udp_out` (`crates/podssh-cli/src/doctor/quick.rs:55`) and
  `edge_road` (`crates/podssh-cli/src/doctor/quick.rs:85`).
- `crates/podssh-cli/src/doctor/stream/mod.rs:103` returns `Asked::Nothing` when `args.quick` holds.
- `crates/podssh-cli/src/man/notes_doctor.rs:139-165` (`DOCTOR_STREAM`) says that `--full` runs the
  stream section. `crates/podssh-cli/src/man/notes_doctor.rs:17-22` (`DOCTOR_QUICK`) lists what
  `--quick` leaves out and names no probe of `--full`.
- `crates/podssh-cli/src/mcp/tools.rs:86` repeats the QUIC handshake. Line 79 offers `quick`.
  `crates/podssh-cli/src/mcp/tools.rs:244-253` builds `--full --quick` when both are true.
- `crates/podssh-cli/src/doctor/sections.rs:354-360` already names the quick tunnel's edge among the
  sections that `--quick` leaves out.
- T-511's Decision (`TODO/machine.md:1368-1373`) records that `--quick` leaves the edge out.

## Approach

1. Add one clause to the `--full` row of `crates/podssh-cli/src/flags/relay.rs`: the QUIC handshake
   and the stream probes do not run with `--quick`. Name `--full` in the `--quick` row.
2. Make the same change in the `full` description at `crates/podssh-cli/src/mcp/tools.rs:86`.
3. Make the same change in `DOCTOR_QUICK` and `DOCTOR_STREAM` of
   `crates/podssh-cli/src/man/notes_doctor.rs`.
4. Do not change the behaviour, and add no line on stderr. Run `cargo todo remap` for each file
   that changed.

## Decision

Q-173 (the call of the triage, 2026-11-09): `--quick` wins over `--full` for the edge and the stream
probes. Change the words only, and add no line on stderr: the `left out` line of the report already
says what was skipped.
Lost: `--full` beats `--quick` for the two probes (a change of the guard at `doctor/mod.rs:222-224`).
It makes `--quick` slow, and T-511 made `--quick` to be short. Lost: one extra stderr line when both
flags are set. The report names the edge already.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli
python scripts/check-repo.py
cargo todo check
```

The parity tests of the help, the manual and the flag table pass. A new test: `doctor --quick --full`
gives the same sections and the same `left out` line as before, and the MCP schema, the help and
the manual each hold the clause. The MCP command line for both flags stays `doctor --json --full
--quick`.

## Done

2026-11-09: drafted (DRAFT T-705, `8bf4013a`) and merged by the main session, with no repair. The
Premise held; words only: the guard at `doctor/mod.rs`, `doctor/stream/mod.rs` and the report are
unchanged, and no line goes to stderr.
- `flags/relay.rs`: the `--full` row says that with `--quick`, which wins, the handshake and the stream
  probes do not run; the `--quick` row names what `--full` adds and `--quick` leaves out.
- `mcp/tools.rs`: the `full` and `quick` descriptions say the same; the argv `--full --quick` is unchanged.
- `man/notes_doctor.rs` (`DOCTOR_QUICK`, `DOCTOR_STREAM`), `man/notes.rs` and `docs/cli.md`: the same clause.
- Tests: `doctor_schema_says_quick_wins_over_full` (`mcp/tools_tests.rs`) and
  `quick_and_stream_notes_name_the_other_flag` (`man/notes_doctor.rs`); planted, the old words, both fail.
  `cargo test -p podssh-cli --lib`: 1,008 passed; `--test man_page`, `man_flag_parity`, `mcp`, `doctor`,
  `doctor_stream`: passed. `cargo todo check` and `python scripts/check-repo.py`: ok.
- Not changed, as they are true: `NOT_PROBED` and `EDGE_NOT_PROBED` of `doctor/quick.rs` ("a run without
  `--full`") appear only where the section runs, and `--quick` does not run it; its `left out` line names
  the edge.

# T-716: The public parts of each key of this host as JSON, offline: `podssh status --keys`

**Source:** PodUtils/podcrates#35, cfb's ask A-S-09 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A fleet tool needs the public key and the fingerprint of each key that podssh keeps on a host, to fill an
allowlist or a net document. `keygen -y` and `-l` read one file that the user names; podssh's own keys (the
node's, the client's, the iroh key, the net owner's) sit in the cache, and the tool must find them.

## Premise

- Read: `keygen -y` and `-l` take one file (`crates/podssh-cli/src/flags/keygen.rs:23-28`), with no JSON.
- Read: `status` is one line of JSON that opens no connection and writes nothing
  (`crates/podssh-cli/src/status.rs:1-10`); `--net` is its precedent for a flag (`status.rs:26`).
- Read: the key files and places are in `pod-identity`, taken
  (`crates/podssh-relay/src/identity.rs:5-29`, `Place`, `existing`, which reads and never makes a key); the
  iroh key reuses them (`PodUtils/podcrates:crates/pod-iroh/src/keys.rs`); the net owner's key is in the net's store
  (`crates/podssh-cli/src/net/store.rs`).

## Approach

1. `podssh status --keys`: add to the line a member `keys`: a list of `{role, path, type, public, fingerprint,
   state}`. Roles: `client`, `node` (each label), `iroh`, `net_owner`, `acme`, `warp`. `state` is `present`,
   `absent`, `encrypted` (the public line is read from a `.pub` file, else `null`), or `unreadable`.
2. It never makes a key (`existing`, not `load`), never reads a private part beyond what derives the public
   key, and prints no private byte. A test greps the output for the private body of a planted key.
3. A key under `PODSSH_CACHE_DIR=none` shows `absent`. `--keys` with a destination is refused.
4. The schema stays 1 (a new member is not a break; `status.rs:25`).

## Decision

- **The rows.** `client` (always one row, `absent` with no file), `node` (one for each label whose file the cache
  holds: `node-LABEL.key` or the old `iroh-node-LABEL.key`), `acme` (one for each CA's directory under `acme/` that
  holds `account.key`; the label is that directory, `HOST-DIGEST`), `warp` (always one row) and `net_owner` (only
  when a net is held). Each row has `role`, `label`, `path`, `type`, `public`, `fingerprint`, `iroh`, `state` and
  `error`, null where it does not apply. Lost: a row of each role always (a node or a CA with no file has no
  label); a separate row `iroh` (the same key twice).
- **The forms.** An Ed25519 key: `public` the OpenSSH line, `fingerprint` as `ssh-keygen -l` prints it (both what
  an allowlist takes), `iroh` its hex. An ACME account (P-256): `public` the JWK, `fingerprint` its RFC 7638
  thumbprint, as the CA knows it. WARP's device (P-256): `public` the base64 SubjectPublicKeyInfo of its
  certificate, as the service enrols it, `fingerprint` `SHA256:` and the base64 of its digest. Lost: an OpenSSH
  line for the P-256 keys, which no reader of these two takes.
- **What is read.** The identity files through `existing` on `Place::File` of the path found (the same search as
  `pod-identity`'s: each name in each directory of `pod_places().read()`, the new name first), so no key is made.
  The ACME key is parsed to derive its public half (pod-acme's `Account::from_pkcs8`), its text in `Zeroizing`.
  WARP's record is parsed as JSON for `cert_pem` alone, and each string of the parsed value is wiped after; its
  private key is never parsed. The net owner's private file is never opened: its `.pub` names it.
- **`state`.** `present`, `absent`, or `unreadable` with `error` (the file's name and the reason, never its text).
  `encrypted` is not used: no key that podssh keeps has a passphrase, and the owner's private file is not opened.
- **Without `--keys`**, `keys` is null (as `net` without `--net` is short), so that the member is always there and
  a run without the flag reads no key file. The schema stays 1.
- **`--keys` with a destination** is a usage error (64), before anything is read.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib status::
cargo test -p podssh-cli --test status
```

New test: in a temp cache with a node key and a client key, `status --keys` lists both with the same
fingerprints as `keygen -l`; the run makes no file (the directory listing is equal before and after); the
private body is not in the output. Planted: a `load` in place of `existing` fails the second check.

## Correction

2026-11-16, read at `5ca8795`.

- `keygen -y` and `-l` are at `crates/podssh-cli/src/flags/keygen.rs:31-34`, not 23-28; the rest holds.
- In `status.rs`, `SCHEMA` was at line 21 at `5ca8795` and `--net`'s field at line 31 at `5ca8795`, not 25 and 26;
  the rest holds.
- The iroh road has no key of its own: `PodUtils/podcrates:crates/pod-iroh/src/keys.rs` reuses the client's and the nodes'
  files (`client_place`, `node_place`). So no row has the role `iroh`; each Ed25519 row carries `iroh`, the key in
  iroh's hex, which is the node's name on that road.
- The net's store holds no key of the owner: the document names the owner's public key (`net/doc.rs`, `owner`),
  and the private key is the user's own, in the agent or `~/.ssh` (`net/sign.rs`, `found`). The row `net_owner` is
  that public key, with the file of `~/.ssh` whose `.pub` is that key as its `path`.

## Done

Partial, 2026-11-16 (drafted on `draft-t716`; not built).

- `crates/podssh-cli/src/status/keys.rs` (new, with `keys_tests.rs`): the rows above. `status.rs`: the flag in
  `StatusArgs`, the refusal with a destination, the member `keys`. `--keys` in `flags/relay.rs` (`STATUS_FLAGS`),
  `parsed.rs`, `tree.rs`, `dispatch.rs`. The manual: `man/notes_keygen.rs` (`STATUS_KEYS`, in the notes of status
  after `STATUS_NET`). `docs/cli.md`, section `podssh status`. `docs/STATUS.md`: a row.
- Tests: `status::keys::tests` (6: the client and a node listed with the fingerprint that OpenSSH's parser gives the
  line, no file made, a bad key file unreadable and kept, an ACME account's JWK and thumbprint with no line of its
  PEM, a bad WARP record, the net owner found by its `.pub` with a planted private body not shown);
  `tests/status_keys/mod.rs`, a module of `--test status` (3: a scratch cache with a client's and a node's key, each
  fingerprint the one that `podssh keygen -l` prints of its `public`, the listing equal before and after, neither
  seed in the output; no key made, `PODSSH_CACHE_DIR=none` absent, `keys` null without the flag; 64 with a
  destination).
- Merged 2026-11-16: `cargo test -p podssh-cli --lib` 1186 passed (`status::` 8); `--test status` 10 passed; `--test
  man_flag_parity --test man_page --test man_json --test flag_table` passed; clippy (the gate's lints) and rustfmt
  clean; the citations moved by `cargo todo remap`. Planted: `status --keys` that first takes the client's key as a
  session does (`channel::client_identity`, which makes a missing key) fails `keys_makes_no_key_and_none_is_absent`;
  the unit test `no_key_is_made` reads its own directories, so it does not see the global cache's file. The planted
  `load` in `identity_row` alone changes nothing, as a row has a path only for a file that is there.
- Not tested: a WARP record with a real certificate (it needs `--features warp` to make one); so the entry stays
  partial for that row.

- 2026-11-17: the WARP row with a real certificate. `a_warp_record_shows_its_certificate_s_public_key`
  (`status/keys_tests.rs`) writes a record of pod-warp's form (`device`, `cert_pem`, `key_pem`, as
  `PodUtils/podcrates:crates/pod-warp/src/store.rs` writes it) with a certificate that rcgen made and a P-256 key of p256
  signed, with no `--features warp` needed. The row's public key equals the SubjectPublicKeyInfo built apart from the
  parser (P-256's fixed head, then the point), and its fingerprint is that key's SHA-256; neither the private key nor
  the device's token is in the output. `cargo test -p podssh-cli --lib status::`: 9 passed. Planted, the row showing the
  bare point in place of the SubjectPublicKeyInfo: caught.

# T-726: A local forward as a service, and the measured rate of the relay role

**Source:** PodUtils/podcrates#35, cfb's ask A-S-18 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

1. A user who keeps `-L`, `pipe LISTEN TARGET` or `proxy` alive as a system service has no unit. The node has
   one (`--install`); a forward has none.
2. Nobody knows how many MiB/s and connects/s one `podssh relay serve` holds on a small host.

## Premise

- `crates/podssh-cli/src/node_install/mod.rs`, `unix.rs`, `launchd.rs`, `windows.rs`: a node installs as a
  service on each system. There is no `--print-unit` for another command (grep, 2026-11-09).
- `.github/workflows/relay-measure.yml`, `scripts/relay-measure.py` (T-605): the harness measures relay
  hosts through the binary. No row names the role's own rate.
- Rule 2: a local forward is a listener that the user asks for; the unit changes nothing of that.

## Approach

1. `podssh pipe --install` / `podssh ssh -N -L ... --install` write a unit (systemd user unit, launchd plist,
   Windows service) with `--print-unit` to show it first. The unit holds no token and no key: only paths.
2. Run `relay-measure.py` against `podssh relay serve` on loopback and on a runner: MiB/s for one and for 16
   streams, connects/s, memory. Record the rows in `docs/STATUS.md` with the command and the host.
3. Write the rate and its limits in `docs/relay-operator.md`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib node_install:: forward_unit
python scripts/relay-measure.py --role --json .work/role-rate.json target/debug/podssh
```

Plant: a unit that holds a token on its `ExecStart`; the test that greps the unit for credentials fails.

## Start condition

Part 1 (the rate) starts now. Part 2 (the unit) uses `pod-unit` of podcrates T-102 when podssh takes it;
until then, write it on the unit code of `node_install/`, and move it at the take.

## Correction

2026-11-17: `podssh ssh --install NAME` exists already (T-393, `crates/podssh-cli/src/node_install/ssh.rs`), so `ssh
-N -L ... --install NAME` is a service today; what part 2 still needs is `pipe`'s. `docs/relay-operator.md` is the page
of the operator's relay, not of podssh's role: the role's rate goes to `docs/relay.md` ("The rate of the relay role").
The Prove's `relay-measure.py --role` takes `--podssh BIN --out FILE`, as the script's other stages do.

## Done

Partial, 2026-11-17. Part 1, the rate: `scripts/relay_measure_role.py` (new), the stage that `scripts/relay-measure.py
--role` runs: an OpenSSH sshd and `podssh relay serve` on the loopback (as `scripts/smoke_servers.py` starts them),
then `podssh ping` through the role for one session, 16 at once, cold connects one at a time and 16 runs at once, and
the role's peak memory. A job `role` of `relay-measure.yml` (input `role: yes`) runs it on a runner with a release
build. `docs/relay.md` has the table of this host's run (a release build, 4 cores, 2026-11-17): one session 49.1 MiB/s
down and 43.2 up; 16 at once 85.4 MiB/s in all; cold connects 191 ms p50; 40.9 connects/s with 16 at once; 65 MiB of
peak memory. The debug build gave 4.7 and 5.2 MiB/s for one session. `python3 scripts/relay-measure.py --self-test`
passes.

Part 2, 2026-11-17: `podssh pipe --install NAME A B`, `--uninstall NAME` and `--env-file FILE`
(`crates/podssh-cli/src/node_install/pipe.rs`, new, and `Kind::Pipe` of `node_install`; the flag rows of
`flags/pipe.rs`; `run_pipe` takes them first). The service runs the typed words but `--install NAME`, after `-o
BatchMode=yes`, `--env-file` and `--keep-listening` where a side listens. A side of `stdio` or `fd:` is refused; so
is a URL with a user and a password. A defect found and repaired: `pipe`'s own refusal of such a `ws://` or `wss://`
URL said the URL whole, the password on stderr; it now shows the user part as `<not shown>` (`pipe/web.rs`,
`masked_user`). `docs/cli.md` says it ("A pipe as a service").

Prove, 2026-11-17: `cargo test -p podssh-cli --lib -- node_install:: man:: pipe::` 143 passed, among them the three of
`node_install/pipe_tests.rs` (the words, the refused sides and a credential, a unit with no credential on its
`ExecStart`) and the masked URL of `pipe::web`. `podssh pipe --install x stdio tcp:127.0.0.1:1`, a name with a
space, and `--install` with `--uninstall` each exit 64 with their words. Clippy (the gate's lints) and rustfmt clean.
Planted: the URL's user part left unmasked fails
`pipe::web::tests::a_websocket_is_its_url_and_ws_listen_a_port_or_a_socket`.

What waits: the runner's run of the rate (`relay-measure.yml` with `role: yes`), its row in `docs/STATUS.md`; and
`pod-unit` of podcrates T-102, to which the unit code moves at its take (the Start condition).

2026-11-17: the gate's `windows` job at `7ae319e` (run 44086827732) failed `a_side_of_the_shell_or_a_credential_in_an_address_is_refused`: Windows refuses `fd:3` first ("descriptors are passed on Unix only"), before the service's check of stdin. Still a refusal; the test now takes those words on Windows (`cargo test -p podssh-cli --lib node_install::pipe`: 3 passed here).

2026-11-17: the runner's run. `relay-measure.yml` with `role: yes` at `7ae319e` (run 44092969731, job `role`, passed):
one session 58.4 MiB/s down and 48.8 up, 16 at once 68.0 MiB/s in all (16 of 16 passed), cold connects 177 ms p50
and 217 ms p95, 40.4 connects/s, a peak of 63.4 MiB; the table in `docs/relay.md` and a row of `docs/STATUS.md`. The
move of the unit code to `pod-unit` goes with that crate's take (T-684), as the Start condition says; nothing of this
entry waits for it.

# T-730: `llms.txt`, `llms-full.txt` and `--help --json`

**Source:** PodUtils/podcrates#35, cfb's ask A-X-19 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

An agent that meets podssh finds no `llms.txt`. `podssh man --json` gives the tables as data, but
`podssh CMD --help --json` does not exist.

## Premise

- No `llms.txt` or `llms-full.txt` in the repository root or `docs/` (checked, 2026-11-09). The relay role
  serves `/llms-full.txt` (`crates/podssh-relay/src/serve/docs.rs:4`) for its own contract only.
- `crates/podssh-cli/src/man/mod.rs:14`, `man/json.rs`: `podssh man --json` writes the commands, flags,
  keywords, variables and exit codes (T-050).
- `crates/podssh-cli/src/help.rs`: the help text is made from the same tables; no `--json` flag.

## Approach

1. `podssh CMD --help --json` (and `podssh --help --json`): the command's flags, usage and exit codes from
   the tables of `man/`, in the shape of `man --json` for that command.
2. `llms.txt` (an index of short lines with links to `docs/`) and `llms-full.txt` (the manual as text) at the
   repository root, made by `podssh man` (`podssh man --llms` writes both) so that no text is kept twice.
3. `scripts/check-repo.py` fails when the files differ from the manual.
4. Shared tools use the same shape; tell podnet and podvm in a COORD issue `(to all)`.

## Decision

2026-11-17. The files are held by a test of the model, `pod_manual::check::generated` in `man::llms`'s tests, not by
`scripts/check-repo.py` (step 3): the check needs the binary's model, which a Python script cannot read without a
build, and it is the crate's own check that T-790 named for a generated file. Lost: a check in `check-repo.py`,
which would parse the manual a second time. `podssh man --llms index|full` prints one file each to stdout (lost: one
flag that writes two files, as a command that writes files in the working directory is a surprise). `llms-full.txt`
holds the text of the short documents (README, SECURITY, the target environment), and the index links the long ones
(`docs/relay.md`, `docs/mesh.md`, `docs/cli.md`) by their URL: `docs/cli.md` alone is 480 KB. Step 4 holds by the
crate: podnet and podvm get the same shape from `pod_manual::llms`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib help:: man::json
python scripts/check-repo.py
```

Plant: edit a flag's text in `llms-full.txt` by hand; the repository check fails.

## Done

Done, 2026-11-17. `podssh COMMAND --help --json` and `podssh --help [COMMAND] --json` print that command's section of
`podssh man --json` (or the whole manual), `crates/podssh-cli/src/help/json.rs`; the pair in either order, `-h` too,
and nothing else (`podssh --help --json` was a usage error since T-010, which kept each word answered or refused: it is
answered now, and `tests/tree.rs`'s test of it says so, with `--jsonl` in its place among the refused). `podssh man
--llms index|full` (`crates/podssh-cli/src/man/llms.rs`) writes `llms.txt` (5,884 bytes) and `llms-full.txt` (844 KB),
kept at the repository's root. `cargo test -p podssh-cli --lib` 1213 passed, `man::llms` 3 (the files are the model's;
the index links each document; a wrong word is 64); `--test tree --test man_page --test man_json --test
man_flag_parity --test flag_table` passed; clippy and rustfmt clean. Planted, the entry's own: a flag's text edited by
hand in `llms-full.txt` fails `the_repository_s_files_are_the_manual_s`, which names the line and how to write the
files again.

2026-11-17: the gate's `windows` job at `a4b1436` failed `the_repository_s_files_are_the_manual_s`: the manual names
paths as the platform writes them (`~\.ssh\id_rsa` on Windows), so the files kept are a Unix build's, and the check
runs on Unix alone (macOS passed it there).

# T-731: `podssh mcp` for fleet work: a read-only mode and a command allowlist

**Source:** PodUtils/podcrates#35, cfb's ask A-X-20 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

An agent that watches a fleet must not change it. `podssh mcp` limits hosts (`--allow-host`) and
directories (`--allow-dir`), but `ssh_exec` runs any command on an allowed host, and `job_start`, `cp_put`
and the `session_` tools change state. There is no read-only mode and no list of allowed commands.

## Premise

- `crates/podssh-cli/src/flags/mcp.rs:9`-`15`: the flags are `allow-host`, `allow-dir`, `allow-session` and
  the session settings. No `--read-only`, no `--allow-command`.
- `crates/podssh-cli/src/mcp/tools.rs:98`-`110`: `ssh_exec` takes `command`, "the command line that the
  remote user's shell runs".
- `crates/podssh-cli/src/mcp/verbs.rs:44`-`81`: `readOnlyHint` is set for some job tools; `job_start` and
  `job_stop` change state. `crates/podssh-cli/src/mcp/copy.rs:41`: `cp_put` writes to a host.
- `crates/podssh-cli/src/mcp/allow.rs:1`-`10`: the hosts' patterns are the user's, never the agent's.

## Approach

1. `--read-only`: do not list `job_start`, `job_stop`, `cp_put`, `session_*`; refuse them if called by name
   (`protocol.rs:174` already refuses an unlisted tool). Keep `status`, `doctor`, `man`, `health`,
   `job_list`, `job_log`, `job_wait`, `cp_get`.
2. `--allow-command PATTERN` (repeat): a pattern of words, `*` for one word, exact match of the program. It
   gates `ssh_exec`. Refuse any command with a shell metacharacter (`;`, `|`, `&`, `$`, backtick, `<`, `>`,
   `(`, `)`, newline, `\`), since the remote shell would run more than the pattern says. With
   `--read-only` and no `--allow-command`, `ssh_exec` is not listed.
3. List the patterns in the tool's description, as the hosts are. Write the rules in `man mcp`.

## Decision

2026-11-14: the characters that `--allow-command` refuses in a command go past the entry's list: quotes, `~`,
`#`, `!`, `=`, `%` and the globs (`*`, `?`, `[`, `]`, `{`, `}`) too, as each makes the remote shell read other
words than those that the pattern matched (a quoted blank joins two words, a glob gives many). A pattern holds
none of them but a word `*`. Lost: the entry's list alone (`cat /etc/*` would pass `cat *` and print each
file); a pattern of regular expressions (harder to read in a tool's description, and an agent's text would
meet the user's regex).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib mcp::allow mcp::tools -- read_only allow_command
cargo test -p podssh-cli --test mcp -- read_only
```

Plants: let `uptime; id` pass with the pattern `uptime`; a `cp_put` call by name in read-only mode succeeds.
Each fails its test.

## Done

Done, 2026-11-14: `podssh mcp --read-only` and `--allow-command PATTERN` (repeat), `crates/podssh-cli/src/mcp/`:
`commands.rs` (new: the patterns, the match of words, the refusal of what the shell reads), `tools.rs` (the list
withholds `job_start`, `job_stop`, `cp_put` and the `session_` tools with `--read-only`, and `ssh_exec` with it
and no pattern; `plan` refuses a call of one by name; `ssh_exec` checks the command against the patterns and
names them in its description), `mod.rs` (the lines on stderr, 64 for a pattern that is not one),
`client_config.rs` (the flags in a client's entry), the flag rows (`flags/mcp.rs`, `tree.rs`), the manual
(`notes_mcp.rs`) and `docs/cli.md`.

- `cargo test -p podssh-cli --lib mcp::`: passed, among them `allow_command_matches_whole_words_and_star_is_one_word`,
  `allow_command_refuses_what_the_remote_shell_would_read_as_more`, `allow_command_patterns_name_a_program_in_plain_words`,
  `read_only_lists_and_runs_no_tool_that_changes_a_host` and `allow_command_gates_ssh_exec`; `--lib`: 1,181 passed.
- `cargo test -p podssh-cli --test mcp`: 7 passed, among them `read_only_with_allow_command_runs_only_what_a_pattern_allows`
  (through the binary and the test's SSH server: the list, `exit 3` runs, `exit 3; id` and `true` are refused,
  `cp_put` by name is an unknown tool, `--read-only` alone lists no `ssh_exec`, `* x` is 64). `mcp_tools`,
  `mcp_client_config`, `man_page`, `man_json`, `flag_table`, `man_flag_parity`: passed.
- Plants, each caught: `t731-shell-passes` (`uptime; id` passes `uptime`) and `t731-read-only-call-runs`
  (`cp_put` by name runs with `--read-only`).

# T-751: `podssh mcp --client-config CLIENT`: the client's configuration for the flags typed, and a test that runs it

**Source:** PodUtils/podnet#438 (COORD-020 of podnet, 2026-11-11): the owner's review of donor projects, relayed by the podnet session, block "agentanycast 3" (donor AgentAnycast; behaviour only).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

An agent's client (Claude Desktop, Cursor, VS Code, Gemini) needs a JSON entry that starts `podssh mcp` with
the right flags; a hand-written one can name a flag that does not start the stdio server, and nothing checks it.

## Premise

- The review: `crates/podssh-cli/src/flags/mcp.rs:9-26` (`MCP_FLAGS`) has no option to print it;
  `crates/podssh-cli/src/mcp/mod.rs` reads `std::env::current_exe()` already.
- The review: `crates/podssh-cli/tests/mcp_harness/mod.rs` starts `podssh mcp` as a client does.

## Approach

`--client-config claude-desktop|cursor|vscode|gemini` prints the client's JSON: `command`, the absolute path of
the running binary, and `args` from the flags typed (`--allow-host`, `--allow-dir`, `--allow-session`, `-F`,
`--direct`), checked as `run` checks them (an unknown client or a bad pattern, 64). The test starts the printed
command and reads `tools/list`. The block's Proposal and Acceptance in PodUtils/podnet#438 are the full text.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test mcp_client_config
```

The printed command, started, offers `ssh_exec` with `--allow-host` and not without. Planted: a printer that
emits an unknown flag, and the test fails.

## Done

2026-11-11. `crates/podssh-cli/src/mcp/client_config.rs`: `podssh mcp --client-config CLIENT` prints the entry of
`claude-desktop`, `cursor`, `gemini` (`mcpServers`) or `vscode` (`servers`, `type` `stdio`) and starts no server: the
command is this binary's absolute path (`current_exe`, resolved); the args are `mcp` and the flags typed, in a fixed
order, checked by the run's own checks (`Allow::new` 64, `-F` 78, `Dirs::new` 64 or 78), each directory and `-F` file made
absolute; a line on stderr names where the client's documents say that it reads the entry, and that no file is written;
with no `--allow-host`, a line says that the server reaches no host. The flag row (`flags/mcp.rs`), the manual's note
(`notes_mcp.rs`), `docs/cli.md`; the harness's `Mcp::spawn` starts any command.

Measured: `cargo test -p podssh-cli --test mcp_client_config`, 2 passed, in a namespace with the loopback alone: for each
of the four clients, the entry printed for `--allow-host 'build-*' --allow-dir DIR`, its command absolute, started as a
client starts it, offered `ssh_exec` and `cp_put`; with no flag, neither; `emacs` and `--allow-host 'a b'` were 64 with
nothing printed, a missing `-F` 78. The unit tests of the shapes, 2 passed (`--lib`, 1091). Planted
(`scripts/plants/t751-unknown-flag.patch`), the donor's `--mcp-listen stdio` in the entry: the test of the four clients
FAILED. clippy and rustfmt clean; `--test mcp`, 6 passed. Unverified, as the block says: each client's place of its file,
which the stderr line attributes to the client's documents.

# T-752: The key exchange's guess, and a channel behind the auth: two round trips more off a cold connect

**Source:** T-680's count, 2026-11-11.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

After T-680, a cold connect and its command to a host whose key is kept takes six round trips; two of
them wait for the far end only because the client does not guess: the ECDH_INIT waits for the server's
KEXINIT, and the CHANNEL_OPEN for USERAUTH_SUCCESS.

## Premise

- T-680's `## Done` gives the count, step by step.
- `vendor/russh/src/client/kex.rs` (`ClientKex::kexinit`, `step` in `ClientKexState::Created`) writes
  the ECDH_INIT only once the server's KEXINIT came.

## Approach

1. The guess (RFC 4253, section 7, `first_kex_packet_follows`): keep, for each host, the first key
   exchange and host key names of its last KEXINIT (a file of the cache, as T-664's
   `accepted-keys.txt`); when the client's own first names, with the host key that `known_hosts` holds
   first, are those, send KEXINIT and the guessed ECDH_INIT with the banner. OpenSSH counts a guess
   right when the two first names match (`proposals_match`) and drops a wrong one, so a wrong guess
   costs bytes and no time. A patch of russh; test against OpenSSH and Dropbear, right and wrong.
2. The channel: a CHANNEL_OPEN behind the auth request, only to a server whose banner is OpenSSH's
   (it ignores a channel message while the auth runs, and keeps the next packets for after it);
   Dropbear ends the connection for one, so never to it. On a failure of the auth, the channel is
   opened again after the success. The entry's Decision says whether the round trip is worth the risk.

## Decision

2026-11-12. The guess (the Approach's first point): yes, for a host whose last KEXINIT, kept by a hash of its
known_hosts name, names first a key exchange of podssh's lists, which then goes first (unless KexAlgorithms gave
the order), and the host key algorithm that podssh names first; never with a certificate asked for first. Lost:
a guess with no record, which would send a large ML-KEM packet to each host whose names differ; and putting the
host's first host key algorithm first, which would ask for a key that known_hosts may not hold.

The channel behind the auth request (the second point): no. Dropbear ends the connection for a channel message
before the auth (`Received message before userauth`), so it would go to OpenSSH alone, by its banner; OpenSSH
ignores such a message while the auth runs, so a failed or a partial auth (`AuthenticationMethods`) would leave
a channel that the client must know to open again, a state that no server confirms. A round trip on one kind of
server does not pay for a login that a server's change could break.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh --test cold_connect
```

And T-680's count on the loopback's link of 120 ms: a cold connect to a host whose key and KEXINIT
are kept in fewer than six round trips, against OpenSSH and Dropbear.

## Correction

2026-11-12. The guess pays only where the server's first host key algorithm is the client's first: a stock
OpenSSH loads its host keys RSA first, so it names `rsa-sha2-512` first, which a client that knows the host by
its Ed25519 key never names first; and OpenSSH 9.6's first key exchange, `sntrup761x25519-sha512@openssh.com`,
is none of russh's. So the guess is for the servers whose names agree: Dropbear (curve25519 and Ed25519 first),
OpenSSH 9.9 and later without an RSA key first (ML-KEM first), and russh's own servers. A host whose last
KEXINIT said otherwise is not guessed, and a guess that a host's change made wrong costs bytes and no time.

## Done

2026-11-12. `vendor/patches/russh/0008-kex-guess.patch` (`Config::first_kex_follows`, `Names::peer_first`,
the guessed exchange kept where right; russh's server takes the ignored packet of a wrong guess under strict
kex), `crates/podssh-ssh/src/kex_first.rs` (the record, `kex-first.txt` of the cache, a private file),
`run_config.rs` (the guess), `handler.rs` (`kex_done` keeps the host's names), `podssh-cli/src/pins.rs`.

- `cargo test -p podssh-ssh --test kex_guess`: 1 passed (russh's server, its bytes 400 ms late: the second
  login an answer sooner; a server whose first key exchange changed, its login no later); planted, the guess
  off, it fails, and russh's server's order without the guessed packet, it fails. `cargo test -p podssh-ssh`:
  each passed. clippy clean, also for Windows (`--target x86_64-pc-windows-gnu`).
- On the loopback's link of 120 ms (a cold `podssh ssh --direct ... true`, a kept key, the second login of a
  host): OpenSSH 9.6p1's sshd with `KexAlgorithms curve25519-sha256,...` 662 to 535 ms, 6 to 5 round trips;
  its default (sntrup761 first) 656 to 664 ms, no guess; a guess made wrong by the server's change, 662 ms, as
  without one; Dropbear 2022.83, 596 to 522 to 528 ms (Dropbear sends its KEXINIT with its banner, so half a
  round trip less).
- Later, 2026-11-12, the gate at `2de0f1ad`: the record of each host's first names is written after each key
  exchange, so a test that ran `podssh ssh` with no home (`tests/ssh_host_keys.rs`) left it in the temporary
  directory's place of the cache (`/tmp/podssh-0`), which the gate refuses; the test now runs with
  `PODSSH_CACHE_DIR=none` there (7 passed, nothing left). And the guess saves the round trip that the interop's
  planted control of a delay of 2 s each way counted on: `faults.delay.control` now has a limit of 3 s, less than
  one round trip of 4 s (`scripts/interop-faults.sh`).

# T-786: An outage and its catch-up, measured beside osewa and OpenSSH

**Source:** the re-reading of osewa on 2026-11-15 (`docs/research/osewa.md`; osewa's `bench/outage.py`, `f64f2c9`).
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

osewa publishes a cut of the link of 15 s, then the time to the first output and to the catch-up after a burst
written during the cut. podssh's resumable layer has measured no real roam or cut of a client's link: T-305's
3.0 to 3.2 s is a stand-in's move.

## Premise

- Read at osewa `c196de1`: `bench/outage.py` cuts the egress with `tc netem` at 100% loss for 15 s, two rounds.
- `docs/research/osewa.md`, section 2: "no roam of a real client" in podssh's own record.

## Approach

1. A cell of `scripts/feel-matrix.py` and `feel-netem.yml`: a session that prints, a cut of 15 s by netem at
   100% loss, then the time to the first output and the catch-up of 20 MiB written during the cut, for OpenSSH,
   podssh's resumable layer (`--direct` and a node) and osewa v0.1.5.
2. The result in `docs/research/osewa.md` and `docs/STATUS.md`; a gap that it shows becomes an entry.

## Prove

```sh
python3 scripts/feel-matrix.py target/debug/podssh --roads direct --shapes outage
```

`feel-netem.yml` with the cell, from Actions. Planted: the cut left out, and the cell's check of the cut fails.

## Correction

2026-11-15. Approach 1 names a node for the resumable layer; the cell runs the relay role's road instead. A node's leg
to the role is on the role's port, which the cut must close for the client, so a cut by port would cut both legs; the
role's own leg to the sshd is on the sshd's port, which stays up. The layer is the same (`pod-session`).

## Done

Partial, 2026-11-15 (main session).

- `scripts/feel_outage.py`: the cell. The far end prints READY, sleeps 2 s, writes 20 MiB and END; at READY the far
  ends' ports are cut by netem at 100% loss (`feel_netem.Links.install`, split out of `shape`) for 15 s; then the time
  from the return to the first byte and to END, two rounds, each its own session. A byte that arrives from 1 s into
  the cut to its end means the cut did not hold, and the cell fails. `feel-matrix.py --links netem --shapes outage`
  runs it for OpenSSH, podssh's roads (`--direct`) and osewa's two carriers (`osewa exec feel -- sh -c`), the figures
  in summary.tsv's note and ROAD.outage.json; `--shapes outage` with the proxy's links is refused (exit 2).
  `feel-netem.yml`'s input `shapes` takes `outage`.
- `python3 -I scripts/feel_outage.py --self-test`: 6 checks passed, on a local `sh` with a cut that changes nothing: a
  cut of 1 s before the burst holds, its first byte about a second after the return; one of 4 s that lets the burst
  through is caught ("the cut did not hold"), the planted defect of the cut left out.
- A node is not in the cell: with netem, the matrix runs no role or node (a filter by port would also cut the node's
  own leg to the sshd).
- UNVERIFIED: the run in `feel-netem.yml` with `shapes=outage`; this host's kernel has no netem.

2026-11-15, the first run (`feel-netem.yml`, run 43670350662, `shapes=outage`, podssh of the gate's artifact of `a99de1d`, osewa v0.1.5): each cut held. OpenSSH: first byte 533.8 ms and caught up 612.4 ms after the return in round 1, 11,815.2 and 11,903.1 ms in round 2; podssh `--direct`: 11,884.1 and 11,982.4 ms, then 11,920.3 and 12,011.6 ms (TCP's backed-off retransmission timer). osewa-quic and osewa-ws failed: 6 bytes (READY) and no END within 180 s of the return, both rounds; whether osewa exec stops at the cut or the cell's `osewa exec feel -- sh -c` is wrong is not known yet. Next: read the cells' `.outage.err` in the run's artifact; then compare with podssh's resumable layer, which the netem matrix cannot run (a node).

2026-11-15 (next session), the cells' `.outage.err` of run 43670350662, printed by the owner's agent (#256): OpenSSH's
and podssh `--direct`'s are empty; osewa-quic's and osewa-ws's each hold, once for each round, "osewa exec: osewa:
connection closed: no pong in 10s". So osewa ends its session during a cut longer than 10 s, on both carriers, and
the cell's command is right: of the four, only the two over plain TCP outlived the cut of 15 s, each about 12 s after
the return (TCP's backed-off retransmission). Next: podssh's resumable layer in the same cell, which needs a node
behind the shaped link (the netem matrix runs none): a cell of its own, the cut on the node's leg alone.

2026-11-15 (next session): the cell of podssh's resumable layer is the relay role's road, not a node's: `feel_outage.cell`
cuts the role's port alone for `role` (the client's leg; the role's own leg to the sshd is on the sshd's port, which
stays up), and `feel-matrix.py` runs `role` with `--links netem` for the outage shape alone (`why_not`, the shape
given); a node's road stays out, as its leg to the role is on the cut port too. Its plumbing here, with a stand-in cut
that does nothing (this kernel has no netem): the cut was asked on the role's port alone (not the sshd's), the burst of
20 MiB crossed the role, and the cell failed as it must, "the cut did not hold: 20971525 bytes arrived during it".
`python3 -I scripts/feel_outage.py --self-test`: passed.

2026-11-15, done. `feel-netem.yml` run 43709370293 (`shapes=outage`, `roads=openssh,direct,role,osewa-quic,osewa-ws`,
podssh of the gate's run 43704942887 at `6732178`, osewa v0.1.5; asked by #258), each cut of 15 s held, first byte and
catch-up after the return, two rounds: OpenSSH 773.9 and 919.3 ms, 430.4 and 582.5 ms; podssh `--direct` 507.8 and
787.7 ms, 11,721.8 and 11,968.6 ms (TCP's backed-off retransmission); podssh's resumable layer on the role's road
12,676.9 and 14,106.6 ms, 12,523.2 and 13,506.0 ms; osewa-quic and osewa-ws ended each session at the cut ("no pong in
10s"; 6 bytes, no END within 180 s), so the run's own exit is 1 by design of the cell. The layer outlives a cut that
osewa does not, and is about 12 s late after it: that gap is T-789. The result is in `docs/research/osewa.md` (its
section 2) and `docs/STATUS.md`. The run is the Prove's `feel-netem.yml` with the cell; the planted cut that leaks is
the self-test's (6 checks).

# T-787: A QUIC socket whose reads keep failing must not spin a core

**Source:** the re-reading of osewa on 2026-11-15 (osewa v0.1.5, `24058a3`).
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

osewa found that quinn's runtime spins a core on a UDP socket whose reads keep failing, and ends such an
endpoint after 256 empty reads in a row, then redials. podssh's QUIC (the iroh road, the relay role's QUIC of
T-667) may meet the same.

## Premise

- Read at osewa `c196de1`: its `udp.rs` counts reads that give nothing, and ends the endpoint past 256.

## Approach

1. A test of each of podssh's QUIC endpoints with a socket that fails each read (a stand-in socket): the
   process's CPU over 5 s stays low.
2. If it spins: end the endpoint after N empty reads and redial, as osewa does; or ask podcrates where the
   endpoint is `pod-quic`'s (Rule Q3).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features quic quic_socket_fails
```

Planted: the bound of empty reads left out, and the test of the CPU fails.

## Correction

2026-11-15 (main session). The defect is real. noq 1.4.0's receive loop (`endpoint.rs`, `poll_socket`) answers ECONNRESET and EMSGSIZE with `continue`, before its work limiter. `pod-quic`'s `DatagramSocket::poll_recv` passes each error of the way through. So a way that fails each read so pins a worker for ever, holding the endpoint's lock, and even a drop of the endpoint hangs. `crates/podssh-relay/tests/quic_socket_fails.rs` (`--features quic`): 19,971,985 failed reads and 2.998 s of CPU in 3 s. It is `#[ignore]` with its reason until podssh takes the tag with the fix; then it runs, and its plant is the bound left out. The fix is podcrates': in `pod-quic`, count failed reads in a row in `DatagramSocket` (and a wrapper of the system socket of `on_socket`), and past a bound (osewa: 256) give an error that noq does not skip, so the driver ends and the caller redials. iroh's own socket is iroh's.

## Done

2026-11-15, with the take of podcrates `v0.51.0` (COORD-105, PodUtils/podcrates#172): `pod-quic`'s socket ends a way
after 256 failed reads in a row (`pod_quic::bounded`). `crates/podssh-relay/tests/quic_socket_fails.rs` is no longer
ignored: `cargo test -p podssh-relay --features quic --test quic_socket_fails` 1 passed in 3.20 s, the endpoint over a
way that fails each read with ECONNRESET under its bound of CPU. The planted defect (the bound left out) is the code of
`pod-quic` now, so it is podcrates' to plant (Rule Q3); this test is the check in podssh that fails without the bound,
as it did on `v0.50.0` (the Correction above).

# T-1096: DNS and UDP in a stream while a bulk copy runs on the same road: measured, and a lane of their own if slow

**Source:** the study of evil8io/tailjump (2026-12-02, `docs/research/tailjump-hop.md`): its spike 10 measured DNS at
355 to 795 ms behind a bulk transfer on one SSH connection, asked by the operator
**Category:** measurement
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podssh carries UDP in a stream (`pod_session::udp`, re-exported by `podssh-relay`) beside a node's other channels. A DNS query that
waits behind a bulk copy on the same connection can take hundreds of milliseconds, and no test measures it.

## Premise

- T-660 measures a key's echo while a download runs; no measurement covers a UDP datagram in a stream.

## Approach

Add a row to T-660's lab (`feel-netem.yml`): DNS queries through a node's UDP while a download of 64 MiB runs on the
same road, p50 and p99. When p99 is over 150 ms on the lab's far profile, give the UDP flow a stream or a connection of
its own (a lane), as T-666 gives bulk its own stream on iroh.

## Prove

```sh
gh workflow run feel-netem.yml -R PodUtils/podssh --ref main
```

## Done

DRAFT 2026-12-02 (worker `w-dnslane`; nothing was built or run): the row is in the lab behind the new road word `dns`,
so a run with the default `roads` is unchanged. not run in the draft: every number and each test result below.

- `scripts/feel_dns.py` (the row) and `scripts/feel_dnsq.py` (the query client and a stand-in server, `--self-test`).
  `feel-matrix.py --links netem --roads dns` starts a DNS server on the loopback (dnsmasq when the host has it, else
  the stand-in), a node of the bench's relay role for it (`podssh node NAME udp:127.0.0.1:PORT`, a pair of its own,
  since a node's only TARGET is its udp: one), and the bench's node of the sshd for the bulk copy. A cell: a
  warm-up, `--dns-queries` queries idle (100, 0.1 s apart, each timed from send to its answer; one outstanding; a query
  unanswered after 5 s is lost and counts as 5000 ms in the tail), then the bulk copy
  (`podssh ssh node://USER@PAIR`, the sshd's `head -c 64 MiB /dev/zero` again and again until the queries end) started,
  let to fill the link's queue (5 s, or the queue's time at the link's rate plus 2 s, 20 s at most), and the same
  number of queries beside it. The queries go through `podssh pipe 'exec:python3 ... query' udp:node:NAME`.
- Output: `dns.SHAPE.json`, `dns.SHAPE.err`, one line `VERDICT ID TEXT` each shape in `dns.verdicts.txt` (printed, and in
  the step summary), and a row of `summary.tsv`. `ok` is p99 beside the bulk copy at most 150 ms over the idle p50
  with no loss; `over` is a finding (the lane of this entry's Approach), not a failed check; `FAIL` is a cell that
  could not measure (no answer, no bulk byte, the bulk copy ended).
- Workflow: the new input `queries`; `dnsmasq-base` (the program, no service) is installed when `roads` names dns.

Design calls, to read the numbers by:

1. Netem shapes the role's port, so the client's leg and each node's leg are shaped: a datagram and each byte of the
   bulk copy cross two shaped legs, and the idle p50 on `far` is about 240 ms. The 150 ms of the Approach is read as the
   queue that the bulk copy adds to the idle p50, not an absolute p99. The sshd's and the DNS server's own legs are not
   shaped.
2. The queries and the bulk copy are two sessions (two connections to the role), not one connection. What the row
   measures is the shared shaped link's queue, which a lane of its own would not remove; it does not show a
   head-of-line wait inside one stream. The one stream that carries several sessions is `--carrier` (`podssh pipe`
   notes); a pipe takes one udp: side and one node: side, not both, so that case is not built here. If the numbers
   are low, say so: they bound the problem from below.
3. A fair row would need the lane's own link to be shaped apart; that is the remedy, not built here.

Unconfirmed in the code, to check at the first run: that `podssh node` of a udp: TARGET prints `serving` as the sshd
node does (the row waits for that line); that `podssh pipe 'exec:...' udp:node:NAME` finds the stored pair with
`PODSSH_RELAY` and `PODSSH_RELAY_ADDR` set as `Bench.node` sets them; that dnsmasq as root runs with `--user=root`
and as the runner's user with no `--user`.

Prove, not run in the draft: `python3 -I scripts/feel_dnsq.py --self-test` (5 checks; passed on the drafting host, the one
check that ran); `gh workflow run feel-netem.yml -R PodUtils/podssh --ref main -f roads=dns` for the five shapes;
numbers (idle and beside the bulk copy, p50 and p99, per shape): not run in the draft.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1104, T-1105, T-1102 and T-1096 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`: clean after no change; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,730 passed, the failures `job_far`'s three of the shell's `rm` stand-in and T-1098 alone. `python3 -I scripts/feel_dnsq.py --self-test`: passed; `feel-netem.yml` parses. The lab's row (`roads=dns`) waits for its dispatch on `main`; the entry stays `partial` until its numbers are read.

2026-12-03: the first dispatch (run 46999562090) stopped at the start of the DNS server: the probe of the port
read a refused datagram (ECONNREFUSED on a connected socket, while the server was not up yet) as a fault and ended
the row. `answered` now reads a socket's error as no answer yet. Checked here against the stand-in server; the
row is dispatched again.

Measured 2026-12-03, `feel-netem.yml` with `roads=dns` at `fa03456` (run 47001239842), 100 queries a cell, the stand-in
server (no dnsmasq on the runner), p99 against the idle p50 (the bound: 150 ms more):

| Shape | Idle p50 / p99 | Loaded p50 / p99 | Lost | Bulk | p99 over idle p50 | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| none | 2 / 42 ms | 4 / 51 ms | 0 | 13.33 MiB/s | 49 ms | ok |
| far | 242 / 342 ms | 272 / 388 ms | 0 | 1.35 MiB/s | 146 ms | ok |
| cellular | 153 / 162 ms | 507 / 785 ms | 0 | 0.84 MiB/s | 632 ms | over |
| wifi | 42 / 303 ms | 61 / 382 ms | 0 | 0.86 MiB/s | 340 ms | over |
| slow | 207 / 545 ms | 561 / 1984 ms | 0 | 0.07 MiB/s | 1776 ms | over |

No query was lost. The row runs the queries and the bulk copy as two sessions on one shaped link, so what it measures
is the link's queue, which the bulk fills, not a queue inside one stream: a lane of its own (another stream or
connection) shares that queue and cannot remove it. The remedy is the bulk's pace on a slow link, the work of T-661
and T-670 (the download's rate while a key waits), whose lab this row now joins. Done: the measurement of this entry
is made; the remedy goes on in T-670.
