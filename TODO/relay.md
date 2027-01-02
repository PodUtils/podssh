This file holds the work on the relay client in `podssh-relay` and its commands: the token
cache, the relay diagnostics in the binary, the order and the overlap of attempts on relay
hosts, the `podssh-probe` crate, and two measurements of the relay itself. The relay's contract,
and how podssh selects hosts, are in `docs/relay.md`.

# T-057: The relay token is cached under the first configured host, not the host that minted it (GitHub #3)

**Source:** GitHub #3 (Nemo-010, 2026-10-08), measured by the reporter on the static release
and again on `3a88e1d`. Read again here on `3ee70dc`.
**Category:** defect
**Milestone:** M3
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

With a list of relay hosts, podssh caches a minted token under the first host of the list, also
when another host minted it. `PODSSH_RELAY=dead.invalid,tcp.ssh.relay.ajam.dev` leaves
`relay-token-dead.invalid.json`, and `doctor` says "a cached token for dead.invalid". A later
run sends that token to the first host, also when that host is of another relay deployment.

## Premise

The file name and the `doctor` line are the reporter's measurement (GitHub #3); not measured
here, because they need the network. Read on `3ee70dc` (the line numbers are those of
`2da855f`): `try_host` passes the first host as the cache key (`crates/podssh-relay/src/open.rs`
lines 218-219 at `37ace00`); `token::obtain` loads and stores by it (`crates/podssh-relay/src/token.rs` lines
105 and 110); a 403 removes the entry under it (`crates/podssh-relay/src/open.rs` lines
238-243). `doctor` uses and names the same key (`crates/podssh-cli/src/doctor/relay_checks.rs`
lines 144-150 at `37ace00`). `docs/relay.md` lines 43-45 at `37ace00` and `crates/podssh-relay/src/relay.rs` lines 36-37 at `37ace00`
make the first host the key on purpose. A pool host
gets a token only under the parent domain of the primary host, "because the token is sent to
them" (`PodUtils/podssh:crates/podssh-relay/src/pool.rs:7-8`, 75-80); a list from `--relay-host` or
`PODSSH_RELAY` has no such check. So, read and not measured: hosts A and B; A fails, B mints,
the token is stored under A; in the next run, A answers and gets B's token in `X-Relay-Token`
(`open.rs:220`, 235). When A is another deployment, its operator gets a valid token of B.

## Approach

1. Add `token_key(relay)` to `podssh-relay`: the default host for the default host and for each
   host that `pool::same_deployment(DEFAULT_RELAY_HOST, host)` accepts; else the host itself,
   with the port when it is not 443. `same_deployment` (`PodUtils/podssh:crates/podssh-relay/src/pool.rs:144-149`)
   is the one rule that already decides where a token may go.
2. Use the key of the host in use at each place: the load and the store through `MintContext`
   (`crates/podssh-relay/src/token.rs` lines 84-112 at `2da855f`), the removal after a 403
   (`PodUtils/podssh:crates/podssh-relay/src/open.rs:389-398`), and the token check of `doctor`
   (`crates/podssh-cli/src/doctor/relay_checks.rs` lines 142-165 at `2da855f`).
3. Store the minting host in the cache entry (`PodUtils/podssh:crates/podssh-relay/src/cache.rs:49-58`), with a
   serde default for old files. `doctor` says "a cached token minted at HOST (not shown)". Use
   an old entry only under the default key, where it was right.
4. Change in the same commit: `docs/relay.md` (lines 43-45 at `2da855f`), the comments at `relay.rs:36-37` and
   `token.rs:84-86`, the FILES text (`crates/podssh-cli/src/man/facts.rs` lines 124-135 at `332ee58`), and
   `docs/STATUS.md`.

## Decision

Recommendation: key by deployment. One token serves the hosts of the default deployment (a
pool host accepted the token of the default host: `docs/STATUS.md`, "`podssh proxy`, measured
live"), and no token goes to another deployment. The exact minting host lost: each pool host
would mint its own token, against the brake of 120 attempts a minute (`docs/relay.md:701`).
The decision said "one machine has one cached token"; on 2026-10-08 the operator ruled
"one for each relay deployment" (`docs/decisions.md:127`).

The session that did it (2026-10-08) made one call stricter than step 3: an old entry, with
no minting host, is not used at all, also under the default key. An old list that put the
default host first and failed over to another deployment cached that deployment's token under
the default key, so the default relay would get it. One more mint on each machine costs less.
Keeping old entries under the default key lost for that reason.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --test cache   # new tests: token_key, old entries
sh scripts/dev.sh check                   # interop-faults: the file-name check
```

A unit test: `token_key` of a pool host is the default host; of another host, that host. In
`scripts/interop-faults.sh`, after the failover from a host that is down (lines 77-87 at `22c3b88`), with a
new `XDG_CACHE_HOME`: no `relay-token-relay-dead.test*` file, and one
`relay-token-relay-a.test*` file. Today's code is the planted defect: the check fails.

## Done

2026-10-08, in the commit "Relay tokens: one cache entry for each deployment, with the host
that minted it".

- `podssh_relay::token::token_key`: the default host for each host of the default
  deployment, else the host (with its port when it is not 443). `obtain` loads, stores and
  (in `try_host`, after a 403) removes under the key of the host in use; `MintContext` has no
  cache key any more.
- Each cache entry names the relay that minted it (`minted_at`); `usable` sends a cached
  token only under the key of that relay, and an old entry with no minting relay is not used
  (the Decision).
- `doctor` says "a cached token minted at HOST (not shown)". Live, on Windows: with an old
  entry in the cache, the first run said "minted at tcp.ssh.relay.ajam.dev and cached", the
  next "a cached token minted at tcp.ssh.relay.ajam.dev (not shown)". The same cache held a
  `relay-token-dead-host.invalid.json` from an earlier failover run (GitHub #3); it is never
  used now.
- `cargo test -p podssh-relay --test cache`: 12 passed, 4 of them new (the key for each kind
  of host; the rule for using a cached token; an old entry; the failover of GitHub #3).
- `scripts/interop-faults.sh` has the file check. Planted, with the gate's binary of
  `eaf9822` (before T-057): "token files after the failover: 1 for the dead host, 0 for
  relay-a.test", interop 98 passed and 1 failed. With this change, `sh scripts/dev.sh check`:
  green, interop 99 of 99 (12 faults).
- `cargo test --no-fail-fast` on Windows: 732 passed, 0 failed, 6 ignored.
- `docs/relay.md`, the FILES text of the manual and `docs/STATUS.md` say the same.

# T-058: `podssh relay status`, `info`, `spec` and `trace`

**Source:** `crates/podssh-cli/src/positionals.rs`, lines 56-62 at `24f3e2a` (the subcommands that the parser
declares); `docs/relay.md`, lines 296-302 at `24f3e2a`; the tester of sandbox A, who used `curl` and a minted token
on `/trace` (`report-podssh-sandbox-KTM-2026-10-08.txt`, outside the repository).
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podssh relay` is in the help but exits 70. To tell a relay problem from a target problem, the
tester needed `curl` and a token copied by hand. A host with only the binary cannot ask the
relay what it sees.

## Premise

Measured on `3ee70dc` (`PODSSH_OFFLINE=1`, stdin from `/dev/null`): `podssh relay status` exits
64 with the `--timeout` message that names `chat` (T-008); with `--timeout 5s`, it exits 70
("'relay' is not implemented yet; nothing was done."). Its help shows `--relay-host URL`
(`crates/podssh-cli/src/flags.rs` lines 315-316 at `af0a163`), not the `HOSTS` of the other commands (lines
169-170, 326-327, 337-338). Read: `/trace` needs a forward token in `X-Relay-Token`
(`docs/relay.md:806-807`). The `health` function of `doctor`
(`crates/podssh-cli/src/doctor/relay_checks.rs:118-136`) already makes a verified `/health`
request; `PodUtils/podssh:crates/podssh-relay/src/pool.rs:178-204` fetches `/relays.json`. `https_get` sends no
token header (`PodUtils/podssh:crates/podssh-ws/src/client.rs:294-305`); `https_request` takes headers (lines
282-303).

## Approach

1. `relay status`: `/health` on each host of the list. Move `health` into `podssh-relay`, so
   `doctor` and `relay` share one path, and podbox can use it.
2. `relay info [HOST PORT]`: `/relays.json?host=&port=`, the pool and the limits, read with
   `PodUtils/podssh:crates/podssh-relay/src/pool.rs:153-174`.
3. `relay spec`: the `/health` version and `/llms-full.txt`, checked against the pinned facts by
   `verdict_from` (`crates/podssh-probe/src/relay_facts.rs:345-359`), or `--document FILE`.
   This is T-060.
4. `relay trace HOST PORT`: `/trace` with `banner=1`, the token in the header and never in the
   URL (`docs/relay.md:686-688`). Check HOST with `relay::check_host`
   (`crates/podssh-ws/src/names.rs:10-32`), so no text can add a query parameter.
5. `pair` and `revoke`: refuse by name, and name M4 (T-078, T-083).
6. Flags as for `doctor` (`--relay-host HOSTS`, `--relay-addr`, `--ca-file`), and `--json`
   (T-049). Each request has the 10 s limit of `doctor`
   (`crates/podssh-cli/src/doctor/relay_checks.rs:30`), and the run has a limit too.
7. Remove the owner row (`crates/podssh-cli/src/flags.rs` line 442 at `af0a163`); change `DISPATCHED`, `usage_tail`
   (`crates/podssh-cli/src/help.rs`, line 237 at `24f3e2a`), the notes, `docs/relay.md`, lines 296-302 at `24f3e2a`, and
   `docs/STATUS.md`. `dispatch.rs` has 448 lines: put the verb in its own module.

## Decision

Recommendation: remove the `--timeout` and `--jsonl` rows of `relay`
(`crates/podssh-cli/src/flags/relay.rs:9-147`), and bound each request in the code, as `doctor`
does. With the row, the gate of `crates/podssh-cli/src/dispatch.rs:409-436` stops
`podssh relay status` in each script that leaves `--timeout` out. Keeping the gate lost for that
reason: the command is bounded anyway.

Taken, with these calls made in the work (2026-10-11). The `/health` request is
`podssh_relay::health` now: it returns the facts (the version, the edge, the pause, the reverse
road, the TLS version, how the connection was made, the `Date`), `Health::line` words them, and
`doctor` adds its note of the measured version and its hint about the clock. `status` asks the
hosts one after the other, as `doctor` does: one outbound connection at a time (rule 2). It exits
0 when one host answers, as the pool fails over, and 69 when none does. `info` and `trace` use the
first host, as `pair` does. `trace` exits 0 when the relay ran the trace, whatever its verdict, 69
when the relay will not dial the target, and 77 when it refuses the token: on the relay's VPC road
a closed port connects too (measured below), so the connection says nothing, and a target that
sends nothing first (HTTP) is reachable and silent. An exit by the verdict lost for that reason.
The answer of `/trace` holds the caller's address and place; neither the lines nor the JSON show
them. The banner comes from any target, so it is cleaned to one line. With `--json`, each answer
is one object, as T-049 decides.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay                     # new: refusals and bounds, offline
sh scripts/dev.sh check                                   # interop: the stand-in relay
cargo test -p podssh-cli --test relay_live -- --ignored   # the live relay, on request
```

`scripts/fake-relay.py` (it serves `/health` and the mint: `:169-184`) gets `/relays.json`,
`/trace` and `/llms-full.txt`. In the gate, `relay status` exits 0 with the stand-in's version;
`relay trace` sends `X-Relay-Token`, which the stand-in requires; a HOST of `a&b` exits 64 before
any connection. Planted defect: leave the header out; the stand-in answers 403, the test fails.

## Correction

2026-10-09 (T-083): `podssh relay` is dispatched now. `pair NAME`, `revoke NAME` and `status NAME`
work (step 5 is moot), and the owner row and the entry of `DISPATCHED` are done (step 7). Its
`--timeout` and `--jsonl` rows are gone, as the Decision here recommends, and its `--relay-host`
takes `HOSTS`, with `--relay-addr` and `--ca-file` (step 6). `status` with no NAME, `info`, `spec`
and `trace` exit 70 until this entry; `status` with NAME is the state of a pair, so step 1's form
is `status` with no NAME.

2026-10-11, measured on `24f3e2a` with `PODSSH_OFFLINE=1`: `relay status` exits 70 ("'relay
status' with no NAME, the relay's own state, is not implemented yet"), `relay info` 70, and
`relay trace github.com 22` 64 ("one word too many"), as a subcommand took one NAME; `--timeout`
is an unknown flag (64). `spec` is T-060's and done (step 3), and the tests of `spec` read
`--document`, so the stand-in needs no `/llms-full.txt`. `https_with_token` already sends a token
in a header (`PodUtils/podssh:crates/podssh-ws/src/client.rs:313-335`), for the pairing calls. On the live relay,
2026-10-11: `/trace` alone answers without a token with the caller's address, city, coordinates
and network; a target trace answers `target` with `ok`, `road`, `dialed`, `address_family`,
`connect_ms`, `first_byte_ms`, `bytes_seen`, `verdict` and `banner`, or `error` alone for a
target in a blocked range or a name with no address; `github.com:23` gives `ok: true`,
`connect_ms` 4 and the verdict `silent-or-unreachable`.

## Done

Done on 2026-10-11. `podssh relay status` with no NAME asks each relay host for its `/health`
(`crates/podssh-relay/src/health.rs`, which `doctor` now calls too), `relay info [HOST PORT]`
reads the first host's `/relays.json`, and `relay trace HOST PORT` has the first host dial a
target and read its first line, the token in `X-Relay-Token` (`crates/podssh-cli/src/relay_diag.rs`
and `relay_diag_text.rs`). `--json` gives each answer as one object. A bad target, a word too many
and a misplaced `--json` exit 64 before any connection; `PODSSH_OFFLINE` exits 69. The flags, the
help, the manual (`crates/podssh-cli/src/man/notes_relay.rs`, an example, the rows of EXIT STATUS),
`docs/cli.md`, `docs/relay.md` and `AGENTS.md` follow. `scripts/fake-relay.py` serves
`/relays.json` and `/trace` in the live relay's shapes, and refuses a target trace without the
token in its header (403) or with a token in the URL (400).

Prove, on Windows: `cargo test -p podssh-cli --test relay`, 8 passed through the stand-in relay
(Python and openssl are here): the refusals, with no connection to a relay host that counts them;
`PODSSH_OFFLINE`; `status` with a host that answers and one that is down (0), and with only the
one that is down (69); its JSON; `info` with the pool, the limits and the URL for a target, and
its JSON; `trace` of a target's first line, as two words and as one, and its JSON with no field of
the caller; 69 for a target that the stand-in cannot dial; 77 for a token that it refuses, which
is never shown. The unit tests of the lines (`relay_diag_text.rs`, on the live relay's shape) and
of `Health::line`. Planted, each caught by its assertion: the token header left out (the stand-in
answers 403), `status` that needs each host to answer, the caller's fields in the JSON of `trace`.
The test of `crates/podssh-cli/tests/node.rs` that wanted exit 70 now wants 69 offline. Live,
`cargo test -p podssh-cli --test relay_live -- --ignored`, 3 passed: the default relay's
`/health`, its pool for `github.com:22`, GitHub's banner through it, and 69 for `10.0.0.1:22`. The
suites of `podssh-cli` (524 passed) and `podssh-relay` with all features (223 passed). In the build
image, `scripts/interop.sh` 285 passed, 0 failed, with the new `scripts/interop-relay.sh`:
`status`, `info` and `trace` through the stand-in relay, OpenSSH's banner by a trace, and 64 for a
HOST of `a&b`.

# T-059: A relay host that failed recently is tried last, also in the next run

**Source:** GitHub #25 (a circuit breaker,
`ImKKingshuk/USBoverSSH:usboverssh/src/circuit_breaker.rs`, read in the report, not verified
here; and talaria's comment: one drop in 180 short sessions). The cost of a silent host:
`docs/STATUS.md`, "Faults between podssh and the relay, measured".
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Each run tries the relay hosts in the same order. When the first host is down or silent, each
run waits for it before it tries the next host, up to 20 s for one step. A short process, such
as a `ProxyCommand` for each connection, pays this wait in each run.

## Premise

Read: `open` tries the hosts in the order of the list in each round
(`PodUtils/podssh:crates/podssh-relay/src/open.rs:241-291`), and keeps nothing between runs: a failure is a
note, and an entry of `Failure`. The limits are 20 s for each step and 45 s for each host (lines
25-29). Measured in the gate (`docs/STATUS.md`): a host that completes TLS and then says
nothing, and a host that does not start TLS, each cost the 20 s limit before the failover.

## Approach

1. After a host fails with an error that another host can repair (`another_host_may_help`,
   `PodUtils/podssh:crates/podssh-relay/src/open.rs:73-126`), write a record (host, time, class) into a private
   file `relay-failures-KEY.json` with `cache::store_file`
   (`crates/podssh-relay/src/cache.rs:78-112`). Remove the record when the host succeeds.
2. At the start of `open` (`PodUtils/podssh:crates/podssh-relay/src/open.rs:212-298`), move each host whose
   record is younger than a fixed window (10 min) to the end of the list, in its old order.
   Never remove a host: each host is still tried.
3. Record no error that each host would give (a policy refusal, a bad token in the
   environment): it says nothing about the host.
4. Print one note for each moved host: "trying HOST last: it failed N s ago (REASON)".
5. Ignore a record with a time in the future (a clock that moved).
6. `doctor` and `status` (T-051) show the records. State the window in THE RELAY section of the
   manual (`crates/podssh-cli/src/man/facts.rs:358-372`) and in `docs/relay.md:109-373`.
7. This is retry policy across runs. T-220 shortens the wait inside one run; the two work
   together.

## Decision

Recommendation: reorder a list from `--relay-host` or `PODSSH_RELAY` too. Its order is a
preference, the record expires, and the note says what changed. Both testers set their relay
hosts by hand, so they gain most. Reordering only the default list lost for that reason.

2026-10-12, the calls made in the work:

- The failover of T-220 came after this entry: by default a silent first
  host now costs 2 s, not 20 s, as the next host starts after 2 s, and its
  attempt ends unfinished when the next one opens. So a host that said
  nothing while a host after it opened is recorded too (`failover::race`
  reports it), as one that failed is; without that, the record would save
  nothing in the default mode. A host that answered and lost the race is
  not recorded.
- One file, `relay-failures.json`, holds each host's entry, not one file
  for each deployment: a host's name is its key, and one file is read
  once at the start of a run. Two runs that write it at the same time
  keep the last one's: an entry lost costs one wait, no more.
- A 502 records nothing: the relay could not reach the target, which says
  nothing of the host; nor does an error that each host would give
  (`another_host_may_help`). The reason is a few words of podssh's own
  ("no answer within 45 s", "it answered 503", "TLS handshake timed out
  after 5 s"), never a target.
- A list of one host is never reordered, and gets no note. A record that
  cannot be written is ignored: it is a hint.
- `status` gives `relay_failures` (host, `ago_s`, reason), and `doctor` a
  line `failed relays` under "this host".
- The checks of T-220 in `scripts/interop-faults.sh` get a cache of their
  own each: in one cache, the record would move their silent first host
  last, and they would no longer test the mode.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay   # new unit tests: the reorder and the record file
sh scripts/dev.sh check      # interop-faults: two runs with a silent first host
```

In `scripts/interop-faults.sh`, with a new `XDG_CACHE_HOME`: two runs with `relay-silent.test`
first and `relay-a.test` second, one host at a time (today's order, or the `serial` mode of
T-220). The first run takes 20 s or more; the second takes less than 10 s and prints the note;
both exit 0. A run with only the recorded host still tries it. Planted defect: ignore the
record; the second run takes 20 s, and the check fails.

## Done

2026-10-12. The record in `PodUtils/podssh:crates/podssh-relay/src/failures.rs:1-316`: its
file and window at `PodUtils/podssh:crates/podssh-relay/src/failures.rs:26-30`, its entries
at `PodUtils/podssh:crates/podssh-relay/src/failures.rs:114-220`, the order of a run and its
notes at `PodUtils/podssh:crates/podssh-relay/src/failures.rs:235-255`, and the reason of a
failure at `PodUtils/podssh:crates/podssh-relay/src/failures.rs:289-309`. `open` orders
the hosts at `PodUtils/podssh:crates/podssh-relay/src/open.rs:221-227` and keeps the record
after each round at `PodUtils/podssh:crates/podssh-relay/src/open.rs:266-273`; the race
gives the silent hosts at `PodUtils/podssh:crates/podssh-relay/src/failover.rs:245-248`.
`podssh status` at `crates/podssh-cli/src/status.rs:161-168`, `podssh
doctor` at `crates/podssh-cli/src/doctor/mod.rs:99-109`, THE RELAY in the
manual at `crates/podssh-cli/src/man/facts/failed.rs:11-27`, and
`docs/relay.md` and `docs/cli.md`.

The unit tests of `PodUtils/podssh:crates/podssh-relay/src/failures_tests.rs`, 5: a host
that failed 30 s ago goes last with its note, two keep their order, all
failed is the list as it was, and one alone is not moved; the window, and
a record from the future ignored; a round records a failure, clears the
host that opened and drops a stale entry, and writes nothing when nothing
changed; the reasons, and none for a 502, a policy, a token that each host
refuses, a proxy that wants credentials and the offline switch; the file
in a directory of the cache, and one that does not read is none. In
`PodUtils/podssh:crates/podssh-relay/tests/failover.rs`, on tokio's paused clock: a silent
host before the one kept is silent in `staggered` and in `parallel`, and
not one after it, one that failed, or one of a round with none kept.
Planted defect: an order that ignores the
record; the test of the order failed. The plant of the gate's check waits
for T-251, as each gate run over 5 minutes does. In the build image, `scripts/interop.sh`
with a debug build: 415 passed, 2 failed, the two of `limits`, whose
bound a debug build passes (as before this change); the new
`faults.recorded.reorder`: a run through a silent first host in `serial`,
then one that tried it last with its note and took 0 s;
`faults.recorded.still_tried`: a host that failed, alone in its list, is
tried; the checks of T-220, each with its cache, as before. Here, clippy of `podssh-relay` and `podssh-cli`: no warning; the
suites of `podssh-relay`, `podssh-cli` and `podssh-ssh`: 1034 passed, 0
failed, 45 ignored (the live tests).

# T-060: P1: no command uses `podssh-probe`

**Source:** the former defects page (`git show 3ee70dc:docs/defects.md`), row P1 (low);
`docs/STATUS.md`, Components. Read again here on `3ee70dc`.
**Category:** chore
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh-probe` checks the relay's published document against pinned facts, but only its own
tests use it. CI checks the live document with a Python script that does the same work. Two
forms of one check can drift apart, and the crate costs build time for no command.

## Premise

Read on `3ee70dc`, the defect holds. No source, test or example of `podssh-cli` names
`podssh_probe`, although `crates/podssh-cli/Cargo.toml` line 31 at `cc386ce` declares the dependency. The crate
declares `libc` (`crates/podssh-probe/Cargo.toml` line 11 at `f8a94ca`), which none of its sources uses.
`crates/podssh-probe/src/facts.rs` lines 3-6 at `f8a94ca` name a "startup assertion" that no command runs;
`crates/podssh-probe/src/relay_facts.rs` lines 261-289 at `f8a94ca` are that unused startup part. CI runs
`scripts/check-relay-spec.py` live, with three plants (`.github/workflows/build.yml:248-278`).
The gate runs the crate's tests with no C compiler (`scripts/gate.sh:204-220`). The build image
has no Python (`crates/podssh-probe/src/facts.rs:14-19`), so the crate is the only form of the
check that the container gate can run.

## Approach

Do option (a) of the Decision:

1. `podssh relay spec` (T-058) calls `verdict_from` with the live `/health` version and
   `/llms-full.txt`, or with `--document FILE`.
2. Measure the size of the static binary before and after: the gate prints it, and
   `docs/STATUS.md` records 4,008,448 bytes. The crate brings `toml` and `regex` into the binary
   (`crates/podssh-probe/Cargo.toml:14-16`). Record both sizes.
3. Remove the unused `libc`. Make the "startup" comments true, or remove them.
4. Keep `scripts/check-relay-spec.py` as the second form, and add a CI step that requires the
   same verdict from both on the same document.
5. Change the `podssh-probe` row of `docs/STATUS.md` (Components) in the same commit.

## Decision

Recommendation (a): use the crate in `podssh relay spec`. A host with only the binary can then
tell a changed relay from a podssh defect, and the one facts file already serves both forms
(`crates/podssh-probe/src/facts.rs:31-32`, `scripts/check-relay-spec.py:5-10`). (b), keep it as
a crate for tests only or fold it into the tests of `podssh-relay`, lost: it leaves the problem
as it is. (c), remove the crate, lost: it removes the only form of the check that the container
gate can run.

2026-10-09, how `relay spec` reads: live, from the first host of the relay
list (`--relay-host`, `PODSSH_RELAY`, else the built-in relay), with the
proxy and the trust of the other relay commands and their 30 s bound for
each request; the facts file's `origin` stays the script's default. Its
exit codes: 0 when each fact holds; 1, as `doctor`'s for a failed check,
when one does not; 69, as for an unreachable relay, when the document was
not read (the script's 2: a check that did not run); 78 for a `--document`
that cannot be read. The step of CI that asks both for one verdict runs in
the job `release` of the gate, which has the static binary.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-probe
target/debug/podssh relay spec --document crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt
echo "exit=$?"
target/debug/podssh relay spec --document planted-copy.txt
echo "exit=$?"
```

The pinned copy exits 0. A copy with the node path renamed (the plant of
`crates/podssh-probe/tests/relay_facts.rs:109-113`) exits 1 and names the fact
`reverse-node-path`. `grep -rn podssh_probe crates/podssh-cli/src` finds the use.

## Correction

2026-10-09: T-247 removed `podssh-probe` from the dependencies of `podssh-cli`,
as no code used it, and `unused_crate_dependencies` now fails the build on a
dependency that no code uses. The command that uses `podssh-probe` adds it
back in its own commit.

2026-10-09: before this change, the static binary had 4,450,816 bytes (the
gate's run after T-217), not 4,008,448.

## Done

2026-10-09, in the commit "podssh relay spec checks the relay's document
against the facts that podssh was built with".

- `crates/podssh-cli/src/relay_spec.rs`: `podssh relay spec [--document
  FILE]`, with `verdict_from`; `relay_cmd.rs` dispatches it, and refuses a
  NAME after it and `--document` with another subcommand (64). The flag
  `--document`, the help, the manual (the notes of `relay`, and exit 1 in
  EXIT STATUS), `docs/cli.md`, `docs/relay.md`, `docs/development.md` and
  the list of commands in `AGENTS.md`.
- `crates/podssh-cli/Cargo.toml`: `podssh-probe` again, used.
  `crates/podssh-probe`: `libc` removed, unused; the comments of the
  "startup" half name `podssh relay spec`.
- `scripts/relay-spec-agree.py`, and its step in the job `release` of CI:
  the binary and `scripts/check-relay-spec.py` on the pinned copy, on a copy
  with the node path renamed, and on the live relay.
- Prove: `cargo test -p podssh-probe`: passes. `podssh relay spec --document`
  the pinned copy: `ok`, exit 0; the copy with the node path renamed: `FAIL
  reverse-node-path`, exit 1 (`cargo test -p podssh-cli --test relay_spec`:
  3 passed). Live: `ok`, each of the 7 facts, version `2026-10-03-r2`.
  `python scripts/relay-spec-agree.py target/debug/podssh.exe`: one verdict
  on each of the three, exit 0; with a facts file that drifted from the
  binary's, planted, they differ on the pinned copy, exit 1. `grep -rn
  podssh_probe crates/podssh-cli/src`: `relay_spec.rs`. The static binary:
  5,020,160 bytes, 569,344 bytes more.

# T-061: Measure whether the relay's idle cut applies to reverse sockets

**Source:** `docs/relay.md` lines 189-195 at `cd75137` ("Open questions"); ROADMAP M4.
**Category:** measurement
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

It is not known whether the relay closes a reverse socket, of a node or of an operator, after
180 s with no payload. The node runner (T-079) and the heartbeats of the resumable layer (T-154)
must keep a quiet session alive, and they depend on the answer.

## Premise

Not measured. On the forward path the cut is measured: 184 s with no traffic, while keepalives
every 60 s keep a session for 602 s (`docs/STATUS.md`, "`podssh proxy`, measured live"). The
pinned contract lists "idle sessions (180000 ms of payload inactivity; transport keepalives do
not reset this)" among its guards
(`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:233-234`), and says that the
reverse relay "hibernates idle sockets" (line 241 at `22c3b88`). `docs/reverse.md` lines 24-29 at `cd75137`, from dropssh: the
relay sends no keepalives on reverse sockets, and a quiet socket becomes dormant.

## Approach

1. A live test, ignored by default, in a new file crates/podssh-relay/tests/live_reverse.rs:
   `POST /v1/pair`; a node socket to `/v1/node/NAME`; an operator socket to `/v1/connect/NAME`;
   the node answers `open` with `ready`. Send `ready` with `RelaySession::send_text`
   (`PodUtils/podssh:crates/podssh-ws/src/session.rs:238-242`), which sends a real text frame; since T-071,
   `Leg::send_control` over `WsSocket` sends one too.
2. Three runs of 240 s: (a) no payload and no pings; (b) WebSocket pings every 20 s from both
   ends; (c) one byte of payload every 60 s. For each socket, record the time, the code and the
   reason of the close, or "open at 240 s".
3. At 240 s, send one byte each way: a hibernated socket can stay open and not deliver.
4. Stop the pair at the end (`POST /v1/stop/NAME`). Tokens go only in headers; never print one,
   and above all not the `stop_token` (`docs/reverse.md:695-704`).
5. Answer the question in `docs/relay.md` lines 189-195 at `cd75137`, record the result in `docs/STATUS.md` with
   the date and the command, and correct `docs/reverse.md` lines 24-29 at `cd75137` if the result differs.

## Decision

2026-10-09, before the runs:

1. The file is crates/podssh-relay/tests/reverse_idle_live.rs, after the other live tests
   (`pair_live.rs`, `reverse_live.rs`, `blocking_live.rs`). Lost: `live_reverse.rs`, a name that
   differs from `reverse_live.rs` only in its order.
2. One test for each run, so that each run makes and stops its own pair, and a failed run does not
   hide the others. They run one at a time (`--test-threads 1`): two runs at once could share a
   limit of the relay, which would change what is measured.
3. The test talks to the relay with `podssh_ws::connect` and the codecs of
   `podssh_relay::reverse`, not with the runners: the node runner pings every 10 s
   (`docs/reverse.md:39-49`), which would hide run (a).
4. The time of a close counts from the session's `ready`, about 0.2 s before the first byte each
   way, which is the last payload of runs (a) and (b).
5. The control asserts; runs (a) and (b) print what they measured, as either answer is a result.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features pair --test reverse_idle_live -- --ignored --nocapture --test-threads 1   # live, six runs, about 25 min
```

Each wait has a limit of 300 s, so the test ends with a result, never with a hang. Run (c) is
the control: its sockets must stay open and carry the bytes for 240 s. If they do not, the setup
is wrong, not the relay.

## Correction

2026-10-09: T-082 deleted `WsSocket` and `Leg` with `podssh-transport`, so step 1's second way to
send `ready` is gone. The test sends `ready` with `RelaySession::send_text`, built by
`control::ready`, as the node runner does. The Prove's command names the feature `pair`, which the
pairs need, and the file of Decision 1.

2026-11-11, the take of `pod-relay` (PodUtils/podcrates): the test target `reverse_idle_live` moved to `pod-relay` with its name; run it there with `cargo test -p pod-relay --all-features --test reverse_idle_live`.

## Done

2026-10-09, in the commit "The reverse road has no idle cut, and drops at random".

- `PodUtils/podssh:crates/podssh-relay/tests/reverse_idle_live.rs`: six runs, one test each, each with its own pair,
  stopped at the end: (a) no payload and no Pings; (b) a Ping from each end every 20 s; (b1) from
  the node only; (b2) from the operator only; (d) from each end every 10 s, as the runners ping;
  (c) the control, a byte each way every 60 s. Round 2 added (b1), (b2) and (d), when round 1
  seemed to show that Pings caused a drop; round 2 showed that they do not.
- The answer: no idle cut. In each of the 4 quiet runs that no drop disturbed ((a) in round 1;
  (d), (b1) and (b2) in round 2), the session and both sockets were open at 240 s with no payload
  since the first byte, and then carried a byte each way. The relay sent no keepalive, and
  answered each Ping with a Pong. The control passed in rounds 1 and 3.
- The drops: in 6 of the 12 runs, the relay's side ended a socket's connection with no WebSocket
  Close, at 24.5 s to 212.4 s, also in the control of round 2 (53.1 s): the node's socket 5 times,
  the operator's 3 times, once both at the same moment. The relay saw each drop of one socket: it
  sent the operator `1011 node disconnected`, or the node a `close` of the session with no reason.
  No proxy was set, and the relay's certificate was its own (Google Trust Services WE1, for
  `ajam.dev`), so nothing on this machine stood between. T-255 measures the rate and the place.
- `docs/relay.md`: the question answered, the drops as a new open question, and the reverse path
  as podssh implements it (the section said that no command used it). `docs/reverse.md` (rule 8):
  a quiet socket is not dormant. `docs/STATUS.md` ("The relay", "Measure again").
- Prove: the command of the Prove. Round 1 (00:27 to 00:39 UTC): 3 passed. Round 2 (00:41 to 00:59
  UTC): 5 passed, 1 failed, the control, by the drop at 53.1 s. Round 3, (a), (d) and the control
  (01:01 to 01:11 UTC): 3 passed. The output of each round is kept outside the repository.
- Plant: the operator sends only its first byte. The control failed (`the control's last byte to
  the node`: `Some(false)`, exit 101) in a run that no drop disturbed. Restored, the file is the
  one of round 3.

# T-062: Measure whether the relay's backpressure close (1013) operates

**Source:** `docs/relay.md:833-845`; the reverse close table of the pinned contract
(`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:185`); the comment on the SSH
window (`crates/podssh-ssh/src/run.rs` lines 25-29 at `80f20bf`).
**Category:** measurement
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`docs/relay.md` says that the relay closes a forward session with 1013 when 2 MiB wait for a
slow receiver, and also that this check may not operate. The comment on podssh's SSH window
gives another rule: 1 MiB, 1011, and a dropped frame. The right window size depends on which
rule is true.

## Premise

Not measured. Read: `docs/relay.md:822` gives the forward codes `1013` `client receive backlog`
and `target write backlog` (2 MiB queued), read from the relay's source; `docs/relay.md:833-845`
says that no frame is dropped, and that the check reads `bufferedAmount`, which Workers may not
supply. The comment on the SSH window (`crates/podssh-ssh/src/run.rs` lines 25-29 at `80f20bf`)
said that the relay drops a frame when more than 1 MiB waits (`1011 relay backpressure`). That is
the reverse path's row of the contract ("Over 1 MiB queued for a slow receiver. Slow down; the
undelivered frame is dropped.", `crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:185`),
so the comment applied a rule of the reverse path to the forward path.

## Approach

1. A live test, ignored by default, in a new file
   crates/podssh-relay/tests/live_backpressure.rs: a forward session to a target that sends
   much data fast, read at 16 KiB/s, with no SSH window in between. First check with the relay's
   `/trace` that the relay reaches the target: one target of the sandbox reports did not work
   from the relay's edge.
2. Record the close code and reason, the bytes received and the time. 1013
   `client receive backlog` means that the check operates; a slow, complete transfer means TCP
   backpressure through the relay.
3. Stay under the relay's limits: less than 64 MiB in total and 5 minutes. Use a target that the
   operator approves.
4. The other direction (`target write backlog`) needs a slow target; record it as not measured
   when none is at hand.
5. Write the result into the comment on the window (`crates/podssh-ssh/src/run.rs:30-34`) and
   into `docs/relay.md:833-845`. Change the window (512 KiB) only if the result asks for it.

## Decision

2026-10-31, after the runs:

1. The window stays at 512 KiB (Approach, item 5). The result takes away
   the reason that the comment gave, a `1013` at 2 MiB; but the window is
   now the only bound on what the relay holds for an SSH session, and a
   relay whose check operated as its document says would close a session
   whose window is 2 MiB or more. Lost: 2 MiB, russh's default, faster on a
   long path and at the edge of the document's limit; a window that grows
   with the path's delay, which T-157's measurement of the speed comes
   before.
2. The stand-in relay's mode is `backlog:BYTES:RATE`, a real queue toward a
   client slower than the target, so that it checks the window against the
   relay's check as well as podssh's handling. Lost: `close:BYTES:1013` with
   the client's reason, which checks the handling only.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features pair --test live_backpressure -- --ignored --nocapture   # the live relay
```

The control: the same target, read at full speed, ends with 1000 `target closed` and the full
size, which shows that the target and the path work. The slow run then gives the answer, and
`docs/STATUS.md` records it with the date.

## Correction

2026-10-08, T-024: the comment on the SSH window now gives the forward path's rule that
`docs/relay.md:822` reads from the relay's source: `1013` when 2 MiB wait, and no frame dropped
(`crates/podssh-ssh/src/run.rs:30-33`). The two texts agree now. The question of this entry
stays: whether the relay's check operates at all (it reads `bufferedAmount`,
`docs/relay.md:833-845`).

2026-10-31. The blocker cleared: the operator made the relay's own loop the
target (Q42, `docs/decisions.md`). The target of item 1 is the relay
itself: a forward session to `tcp.ssh.relay.ajam.dev:443` that carries,
inside its TLS, the operator's leg of a pair of the reverse road, whose node
is `podssh node --plain` in front of a local source of 48 MiB; the outer
client reads at 16 KiB/s. `podssh relay trace tcp.ssh.relay.ajam.dev 443`
shows first that the relay dials itself. An outer 1013 means that the
forward check operates; an inner `1011 relay backpressure` of the reverse
road, or a slow and complete transfer, means that the forward road pushes
back through TCP. And podssh's own handling, against the stand-in relay: a
mode `backlog:BYTES` of `scripts/fake-relay.py`, which closes with 1013 once
that many bytes wait, shows the client's link lost and never tried again
(`crates/podssh-ssh/src/retry.rs`).

2026-11-11, the take of `pod-relay` (PodUtils/podcrates): the test target `live_backpressure` moved to `pod-relay` with its name; run it there with `cargo test -p pod-relay --all-features --test live_backpressure`.

## Done

2026-10-31. The relay's check of a slow client does not operate; T-336
holds the relay's part. The live test is
`PodUtils/podssh:crates/podssh-relay/tests/live_backpressure.rs`: a pair whose node takes
its bytes from a local source; the operator's leg of the pair reaches the
relay through a CONNECT proxy of the test, whose upstream is a forward
session to the relay's own host and port 443, read at full speed (the
control) or at 16 KiB/s for 90 s, with the bytes that the node took
counted. `podssh relay trace tcp.ssh.relay.ajam.dev 443` showed first that
the relay dials itself (road `vpc`, 104.21.39.2). The operator ruled
during the work that the relay is theirs to use as much as needed
(`docs/decisions.md`), so it ran three times (`cargo test -p podssh-relay
--features pair --test live_backpressure -- --ignored --nocapture`, 108 s
each): twice from a cloud container, through its egress proxy, and once
from GitHub Actions, with no proxy (`.github/workflows/relay-live.yml`, run
41157016178).

- The control, 8 MiB: each byte reached the operator; the inner session
  ended `1000 close`, the outer `1000 target closed`, in 12.1 s to 13.4 s.
- The slow client, 24 MiB and then 48 MiB offered: no Close came in 90 s,
  neither the forward road's `1013` nor the reverse road's `1011`; the
  client read 1459616 to 1460244 bytes (15.8 KiB/s). The runs that counted
  saw the node give each of the 48 MiB within 15 s, from both networks:
  48872032 and 48871404 bytes more than the client read waited in the relay
  or its edge.
- podssh's handling: the stand-in relay's mode `backlog:BYTES:RATE`
  (`scripts/fake-relay.py`, its shaper moved to `scripts/fake_shape.py` to
  keep the file under 500 lines) sends at RATE from a queue with no bound
  and closes `1013 client receive backlog` once more than BYTES wait. Two
  cases of `crates/podssh-cli/tests/faults.rs` (`cargo test -p podssh-cli
  --test faults -- --ignored --test-threads 1 a_backlog the_window`, 2 of 2
  in 16 s): the close in the handshake ends the run with 255, names the
  close and what makes it, and is tried on no second host; and at
  256 KiB/s the window keeps what waits under 2 MiB, 4 MB whole. Each
  failed on its plant: 1013 out of the list that is never tried again (a
  try on the next relay host), and a window of 4 MiB (a `1013`, exit 255).
  The same two checks against OpenSSH are `faults.backlog` and
  `faults.window` of `scripts/interop-faults.sh`
  (`scripts/interop-baseline.txt`): both passed in the gate at `b1f75c9`
  (run 41158061448).
- The remedy of a `1013 client receive backlog` says what makes it, in
  place of `podssh doctor` (`crates/podssh-ws/src/session.rs`, with its
  unit test).
- The comment on the window (`crates/podssh-ssh/src/run.rs:30-34`),
  `docs/relay.md` ("Backpressure") and the limits of `docs/architecture.md`
  give the result; `docs/STATUS.md` records it.
- Not measured: the other direction (`target write backlog`), as no slow
  target was at hand (Approach, item 4).

# T-220: A silent first relay host costs a full dial before the next host is tried (GitHub #30)

**Source:** GitHub #30 (2026-10-08) and its correction (talaria0101: `notes` has four call
sites, not three), each claim read again here on `3ee70dc`. The operator's ruling on Q10
(2026-10-08): three modes, the staggered start by default, and a flag to choose.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh tries the relay hosts one at a time. A first host that accepts TCP and then says nothing
costs the full step limit, 20 s, before the second host gets an attempt. During that time, the
user sees nothing.

## Premise

Read, at `3214fa1`, as the issue says on `3ee70dc`: a plain `for` loop over the hosts
(`crates/podssh-relay/src/open.rs`, lines 192-194); `HOST_DEADLINE` 45 s (line 29),
`CONNECT_TIMEOUT` 20 s (line 25). `notes` is declared at line 180 and line 215; its four call
sites are line 189 (the round notice), line 193 (into `try_host`), line 201 (a failed host) and
line 221 (the token cache). The session returns with its host at line 197 (the issue says 192).
The order of preference is built in `PodUtils/podssh:crates/podssh-relay/src/relay.rs:134-152`. No
`FuturesUnordered`, `JoinSet` or `join_all` is in `podssh-relay` or `podssh-ws`. Measured in the gate (`docs/STATUS.md`, "Faults between podssh
and the relay, measured"): each silent-host fault costs 20 s. The issue calls rule 3 of
`docs/architecture.md` "no option dropped silently"; it is "One outbound connection, never a
listener" (lines 86-88 at `22c3b88`), and the ruling on Q10 allows more than one for a moment.

## Approach

1. `--relay-failover MODE` for `ssh`, `proxy` and `doctor`, and `PODSSH_RELAY_FAILOVER` (the
   flag wins). `staggered`, the default: start the next host when the attempt before it has not
   opened within a delay D, or at once when it fails; the first attempt that opens wins, and of
   two that opened, the earlier in the list. `parallel`: start each host at once; an attempt
   that opens waits at most D for each earlier host that still runs, then the earliest opened
   host wins. `serial`: one at a time, as now, with a 5 s step limit for a host that has a
   successor, and the full limit for the last host.
2. D starts at 2 s. An open includes the relay's dial of the target (`docs/relay.md:583-585`), so
   a slow target also starts the next host. Measure the open times through a proxy in the box,
   and record D in `docs/STATUS.md`.
3. Send a Close to each attempt that is not kept, at once. The relay then frees the target
   socket within 15 s (`docs/design.md:770-772`, `docs/relay.md:815`); the target still sees one
   short connection, because the relay dials it before the upgrade.
4. One mint at a time for each relay deployment (single flight, keyed as T-057 keys the cache),
   against the brake of `docs/relay.md:701`. When the minting attempt is the silent one, the next
   attempt mints at its own host after D.
5. An error that each host would give (`PodUtils/podssh:crates/podssh-relay/src/open.rs:73-126`) still stops the
   run, and stops the other attempts.
6. Each attempt keeps its own notes, given to `notes` in the order of the list; the round notice
   (line 186 at `22c3b88`) stays a note of the run. `Failure` keeps each error; `Opened.relay` and the log
   name the host that was kept. tokio's `select!` and `JoinSet` need no new crate and no C.
7. Add the flag to `SSH_FLAGS`, `PROXY_FLAGS` and `DOCTOR_FLAGS`
   (`crates/podssh-cli/src/flags.rs:115-310`, 323-343) and to `ONCE`
   (`crates/podssh-cli/src/ssh/args/once.rs:7-64`); the variable to VARIABLES and the modes to THE
   RELAY (`crates/podssh-cli/src/man/facts.rs:46-293`, 170-183); both to `docs/relay.md:109-373`.
8. T-059 orders the hosts across runs; this entry shortens the wait in one run. GitHub #25 asks
   for a circuit breaker: retry policy, not overlap.

## Decision

Recommendation: a flag and a variable, and no `-o` keyword: OpenSSH refuses an unknown keyword
in a file that it shares with podssh, and the relay flags already have this form. In `parallel`,
a plain ordered join lost: it waits for a silent first host, which is the fault; a wait of at
most D keeps the order for the hosts that answer.

Taken, with these calls made in the work (2026-10-11). The scheduler is
`crates/podssh-relay/src/failover.rs`, generic over an attempt, so that its tests run attempts
that open, fail or say nothing on tokio's paused clock; `open` gives it the relay's attempts,
each a task of a `JoinSet` that owns its host and borrows nothing of the run. Of attempts that
ended in the same turn, the earliest in the list is kept. In `parallel` the wait for the hosts
before the first that opened is one `STAGGER` in all, not one for each host. An error that each
host would give also dismisses a session that opened in its turn, and it is the last error of
the run, which the exit code reads. The mint's turn is a lock for each key of the cache, held
while the token is read or minted. `ssh`, `proxy` and `doctor` take the flag; `chat`, `pipe`
and the other verbs read the variable. The blocking facade keeps the default, `staggered`, so
that no embedder's `Config` changes. The flag tables of the relay's own verbs moved to
`crates/podssh-cli/src/flags/relay.rs`, which keeps `flags.rs` within 500 lines. The stand-in
relay counts mints and Closes on stdout, and opens slowly with `slowopen:MS`, so that in
`parallel` the earlier host opens last and the later one is always the session closed.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay   # new unit tests: the start delay, the choice, the closes, one mint
cargo test -p podssh-cli     # the flag, the variable and the manual tables
sh scripts/dev.sh check      # interop-faults: the silent first hosts in each mode
```

In `scripts/interop-faults.sh` (lines 77-87 at `22c3b88`), the two silent-host cases fail over in less than
5 s in `staggered` and `parallel`, and in less than 10 s in `serial`. `scripts/fake-relay.py`
logs each mint and each Close: one mint, and a Close for each session not kept. An unknown mode
exits 64. Planted defect: keep the first attempt that opens, whatever its place; the test with
two attempts that open together fails.

## Done

2026-10-11. `--relay-failover MODE` and `PODSSH_RELAY_FAILOVER`: `staggered`, the default,
`parallel` and `serial`, for `ssh`, `proxy` and `doctor`; the variable for each verb that opens
the relay (`crates/podssh-cli/src/relay_settings.rs`). The scheduler is
`crates/podssh-relay/src/failover.rs`, which `open` runs in each round; one token is minted at a
time for each deployment, and each session that opened and is not kept gets a Close at once.
THE RELAY and VARIABLES of the manual and `docs/relay.md` describe the modes.
- `cargo test -p podssh-relay --test failover`: 11 passed, on the paused clock: the next host
  2 s after a silent one, or at once after a failure; the first that opens kept, and of two that
  opened in one turn the earlier in the list; the wait of `parallel` for an earlier host, and its
  end after 2 s; `serial` one host at a time; an error that each host would give ends the round,
  and no host starts after it; the notes in the order of the list; one mint at a time for each
  deployment. Planted: keep the first attempt that opens, wherever it is in the list; the test of
  two that open together failed, and so did the wait of `parallel`.
- `cargo test -p podssh-relay -p podssh-cli`: 746 passed, 0 failed, 45 ignored. A bad
  `PODSSH_RELAY_FAILOVER` exits 78 and names the variable, for `proxy`, `ssh` and `doctor`, and a
  bad `--relay-failover` exits 64 (`crates/podssh-cli/tests/proxy.rs`). Clippy with all
  features; `podssh-relay` checks on Rust 1.85.
- In the build image, the step `release`: interop 308 passed, 0 failed, and faults 32 of 32 at its
  floor. A first host that says nothing after TLS, or never starts TLS, gave the session through
  the next host in 2 s with `staggered` and with `parallel`, and in 5 s with `serial` (20 s each
  before). Two hosts of one deployment in `parallel`, the first opening 500 ms after the second,
  minted one token, kept the first host, and closed the second's session.
- The stagger: with `podssh ping --count 3` from this host to the live relay, each of four hosts
  opened (TCP, TLS, and the upgrade to `github.com:22`) in 179 to 791 ms; in the Podman box,
  through its proxy (`sh scripts/test_in_box.sh`, whose check now runs `podssh ping`, with the
  binary of CI at `3214fa1`), in 102 to 437 ms. A host that answers opens well within the stagger
  of 2 s, so it stays: a silent host costs 2 s, and a host that answers no host after it. The box's
  check gave 9 ok, 0 FAIL, 1 skip (OpenSSH with no user entry, as before), and its doctor 30 ok.

# T-243: The user can choose the cache directory, and no directory is fixed in the code

**Source:** the operator's ruling of 2026-10-08 on the place of the cache: the user's cache
directory is right, "but be aware of non existent or write disallowed dirs, and do not hardcode
anything, and allow users to choose if needed". Read here on `3ee70dc`.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh keeps its relay token, the relay's pool of hosts and other private files in a directory
that the user cannot choose, and one candidate is a fixed path (`/dev/shm`). A user whose cache
is on a shared or a full disk, or a sandbox where the usual places do not exist, cannot name
another place.

## Premise

Read on `3ee70dc`: `candidate_dirs` (`crates/podssh-relay/src/cache.rs`, lines 61-76 at `4dd52f8`)
gives the user's
cache directory (`LOCALAPPDATA` on Windows, else `XDG_CACHE_HOME`, else `HOME/.cache`, absolute
paths only: lines 286-299 at `22c3b88`), then `std::env::temp_dir()` with the user's tag (lines
67-68 at `4dd52f8`), then the fixed `/dev/shm` on Unix (lines 69-71 there), then `.podssh` in the
working directory (lines 72-74 there). A store falls through each directory that refuses it
(lines 151-160 there). No variable or
flag names a directory. `doctor` probes the same list and names the first that can be written
(`crates/podssh-cli/src/doctor/host.rs:153-208`). VARIABLES and FILES give the list
(`crates/podssh-cli/src/man/facts.rs`, line 112 at `4dd52f8`, and the cache's text of FILES in
`crates/podssh-cli/src/man/data.rs`), a test fixes its shape (lines 365-377 at `22c3b88`), and
the module comment repeats it (`crates/podssh-relay/src/cache.rs`, lines 4-8 at `4dd52f8`).

## Approach

1. `PODSSH_CACHE_DIR=DIR` names the first candidate. `PODSSH_CACHE_DIR=none` turns the cache
   off: a token is minted on each run, and `doctor` says so. A relative path is refused with a
   note, as `user_cache_dir` ignores one today (lines 289-293).
2. Derive each other candidate from the environment: the user's cache directory, as now; then
   `XDG_RUNTIME_DIR/podssh`, made for each user by the login session, in place of `/dev/shm`;
   then the platform's temporary directory (`std::env::temp_dir`) with the user's tag; then the
   working directory. No path literal stays in `cache.rs`.
3. Probe each as now: a missing directory is made with mode 0700
   (`crates/podssh-relay/src/cache.rs:342-359`), and one that refuses a write is skipped. When the
   directory of `PODSSH_CACHE_DIR` is skipped, say so once on stderr, with the reason.
4. Take the environment as a parameter, as `dial::proxy_from_vars` does
   (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:109-123`), so that the tests can set it.
5. `doctor` names the directory in use and the variable that chose it; `status` (T-051) shows
   it; the settings file of T-048 can set it. The session log (T-056) and the failure records
   (T-059) use the same chain.
6. Change in the same commit: VARIABLES and FILES (`crates/podssh-cli/src/man/facts.rs:232-246`,
   `crates/podssh-cli/src/man/data_files.rs:20-28`), the test of lines 365-377 at `22c3b88`, the comment
   of `cache.rs`, and the `doctor`
   notes (`crates/podssh-cli/src/man/notes.rs:330-428`).

## Decision

Recommendation: a variable, and no flag. The cache belongs to the user and the host, not to one
command, and a variable also reaches the `podssh proxy` that OpenSSH starts as its
`ProxyCommand`, where a flag would have to go into each configuration line. A flag on `ssh`,
`proxy` and `doctor` lost for that reason. `std::env::temp_dir` gives `/tmp` when `TMPDIR` is
not set. The operator's ruling (2026-10-08): keep it; when `TMPDIR` is not set, resolve a
directory at run time first, and use the fixed fallbacks (`/tmp`, `/dev/shm`) last.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --test cache   # new: the order, none, a refused directory, the scan
cargo test -p podssh-cli                  # the VARIABLES and FILES tests
sh scripts/dev.sh check                   # interop-faults: a token in PODSSH_CACHE_DIR
```

With a set environment: `PODSSH_CACHE_DIR` comes first, `none` gives no candidate, and
`XDG_RUNTIME_DIR` comes before the temporary directory. A scan of `cache.rs`, as
`crates/podssh-cli/src/man/facts/tests.rs:14-48` scans source, finds no absolute path literal. In
the gate, the token file goes into a new `PODSSH_CACHE_DIR`; with a plain file there, the run
still exits 0 and names the refusal. Planted defect: put `/dev/shm` back; the scan fails.

## Correction

The Approach removes each path literal from `cache.rs`, and the Prove's scan
finds none. The operator's ruling of the same day, in the Decision and in
`docs/decisions.md`, keeps the fixed fallbacks: when no variable names the
temporary directory, podssh tries `/tmp` and `/dev/shm`, last. So the two
stay, in one list (`FIXED_TEMPORARY`), used only when `TMPDIR`, `TMP` and
`TEMP` name none; the scan reads each file of the cache's module and
allows exactly those two, in that one line. "Put `/dev/shm` back" means: as
a place before the temporary directory, as it was; the scan and the order
test then fail.

## Done

2026-10-11. The cache's places come from the environment
(`crates/podssh-relay/src/cache/dirs.rs`):

- `PODSSH_CACHE_DIR=DIR` (absolute) comes first; `none` gives no directory;
  a relative path is not used (`cache::Chosen`). Then the user's cache
  directory, `XDG_RUNTIME_DIR/podssh`, the temporary directory with the
  user's tag (`TMPDIR`, `TMP`, `TEMP`; Windows' own after them; Unix's
  fixed `/tmp` and `/dev/shm` only when none is set), and `.podssh` in the
  working directory. `candidate_dirs_from` takes the environment as a
  parameter, as the tests need.
- A store says why each directory before it refused the file
  (`store_noting`); a token stored elsewhere than the named directory, or
  with a relative `PODSSH_CACHE_DIR`, carries `cache_note`, said once on
  stderr (`open.rs`). With `none`, a token is minted on each run, with no
  warning, and a pair or other file is refused with the reason.
- `podssh doctor` names the variable that chose the directory, or says
  that the cache is off; `podssh status` shows `cache` (`from`, `dirs`).
  The settings file of T-048, the session log of T-056 and the failure
  records of T-059 are open; they take `candidate_dirs`, so the same chain.
- VARIABLES (`PODSSH_CACHE_DIR`, and `XDG_RUNTIME_DIR`, `TMP`, `TEMP`), FILES,
  the notes of `doctor` and `status`, the module's comment,
  `docs/relay.md` and `docs/target-environment.md` say the chain.

Prove, native, Windows: `cargo test -p podssh-relay --test cache`, 16
passed (the order, `none` and a relative path, a refused directory named in
the note, the scan; the fixed places' order is a test of Unix);
`cargo test -p podssh-cli`, the manual's tests and `--test status` (4
passed, `cache` with a named directory, `none` and the default). Planted,
each restored: `/dev/shm` put back before the temporary directory (the
Prove's plant) failed the scan and the order test; `none` ignored failed
its test.

Waits for T-251: the gate's case in `scripts/interop-faults.sh`, a token in
a new `PODSSH_CACHE_DIR`, and a plain file there.

# T-253: The relay's egress reaches no IPv6 host

**Source:** measured on 2026-10-08 while T-007 was done (GitHub #2): the
live test `ipv6_the_relay_takes_the_bare_literal`
(`PodUtils/podssh:crates/podssh-relay/tests/live.rs`) and probes of the live relay.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

No IPv6 host can be reached through the relay. podssh sends the address,
the relay takes it and upgrades the session, and then closes the session at
once with `1011 target closed before sending anything`. So an IPv6-only
host, and `-6`, cannot work through the relay.

## Premise

Measured on 2026-10-08 against `tcp.ssh.relay.ajam.dev` (version
`2026-10-03-r2`), with a token minted for the run:

- `/connect/2001:4860:4860::8888/853` (the bare address), with `%5B` and
  `%5D`, with raw brackets, and with `%3A` for each colon: each upgrades
  (101), and each session closes with that 1011 when the client sends its
  first bytes. `/trace?target=[2001:4860:4860::8888]:853` says
  `dialed_literal: true`, `address_family: 6`, `road: vpc`.
- The same host over IPv4 (`/connect/8.8.8.8/853`, and `dns.google` with
  `?family=4`): a TLS handshake with `dns.google` completes through the
  session, with its certificate verified.
- `www.google.com:80` with `?family=4`: an HTTP answer. With `?family=6`:
  101, then the same 1011. With `?family=6&path=direct`: `502 Bad Gateway`.
  `ipv6.google.com:80`, which has only an IPv6 address: 101, then 1011.

So the VPC road accepts an IPv6 dial and fails it at once, and the direct
road refuses it.

## Approach

1. The relay's operator gives the egress an IPv6 route, or makes the relay
   refuse an IPv6 target before the upgrade (a `502` with the reason), so
   that a client learns it at once.
2. Then in podssh: run the live test below and assert bytes from the
   target; update the IPv6 note of the manual
   (`crates/podssh-cli/src/man/notes.rs`), `docs/relay.md`, `README.md` and
   `docs/STATUS.md`. podssh already says what happened
   (`podssh_relay::relay::ipv6_note`).

## Decision

2026-11-03, the draft (each call with the alternatives that lost):

1. The role knows its host's way out to IPv6 by two probes at run time: the table of IPv6
   routes that Linux gives as a file (`/proc/net/ipv6_route`, read again each 30 s), whose
   longest usable prefix that covers an address decides, as the kernel's does; where no table
   can be read (macOS, Windows, a host with IPv6 off), its own dials: a direct one that met no
   route (no route, the network down, no address of the family) holds for a minute, and one
   that connected says that a route exists. The table wins over a dial, as a dial meets one
   address alone. Lost: a UDP `connect()` to a public address at the start, which sends nothing
   but opens a socket that the role does not need; a test dial of a public IPv6 host, a
   connection to a host that podssh does not use (rule 2 of `AGENTS.md`); a flag of the
   owner's, `--ipv6 no`, a surface for the one case that the probes miss, a route that drops
   what it takes, which the dial's limit of 10 s bounds already.
2. A name of both families keeps its IPv4 addresses on a host with no route, and only a target
   with no address left gets the `502`. The loopback, and an IPv4 address written as IPv6, are
   the host's own, never refused. Through the host's proxy (T-457) the role refuses nothing:
   the proxy's way out decides, and `/relays.json` says `null`. Lost: a refusal of the whole
   name, which would refuse a target that IPv4 reaches.
3. The `502` says `relay: cannot reach [ADDR]:PORT: this relay's host has no IPv6 route out`,
   words that the client shares (`podssh_relay::relay::NO_IPV6_ROUTE`) and that name no fault
   of the target's name, so that the client's opener tries the next relay host at once, with
   no change (`PodUtils/podssh:crates/podssh-relay/src/open.rs:122` says "!target_name_fails(body)"). This
   takes the place of Approach item 2's "a
   relay whose `/relays.json` says that it has IPv6 goes first": podssh keeps one
   `/relays.json` for each deployment, the first host's, so it cannot order the hosts of a
   list by theirs without a request to each host before each race (rule 2). The field serves a
   person and doctor's line (item 3).
4. The direct road after that `1011` is taken in `podssh ssh`'s run, where the try of the relay
   once more (T-025) is, at once and in its place (`crates/podssh-cli/src/ssh/mod.rs`, `tries`):
   the `1011` comes after the upgrade, which T-363's fallback in `reach_skipping` never sees.
   Lost: the same in each command that reaches its server as `ssh` does (`cp`, `each`, `job`
   and the others): none has a try after an upgrade, and each ends with the relay's lines, as
   before.
5. The direct road keeps the family of `-4` as of `-6`: one dial does both, and T-363's call 6
   ("the direct road cannot keep the family that the user asked for") no longer holds. Under
   `-4` or `-6` a name is resolved on this host by podssh's resolver (pins, the system's,
   DNS over HTTPS), and its addresses of that family are dialed in turn, through the proxy
   that the name takes, as addresses. Lost: `-6` alone, which keeps a rule whose reason is
   gone for `-4`; the name to the proxy, which keeps no family. A host with no DNS then fails
   that dial with its reason, and the relay's lines stay first.
6. The role's offline test dials a target of the test's on `::1` that sends OpenSSH's version
   line, not OpenSSH's sshd itself: an sshd that a test starts as a user who is not root needs
   its privilege separation and its `sshd-session` at the paths that it was built with, which
   a host may not give; the role reads none of the bytes that it carries. The role against
   OpenSSH is the interop of T-169 (`PODSSH_RELAY_UNDER_TEST=podssh`) in the build image, which
   waits until podssh is stable (Q88).
7. The client's test reaches the stand-in relay as the built-in relay, through the stand-in
   proxy's map of its name (`scripts/fake-proxy.py`), as a run that names no relay: the cells of
   `crates/podssh-cli/tests/faults.rs` name their relay with `--relay-host`, which is the relay
   alone and never falls back. The stand-in's certificate names the built-in relay too, and only
   the test's runs trust its CA. Lost: a mode of `faults.rs`, whose runs could not fall back.

## Prove

```sh
cargo test -p podssh-relay --test live -- --ignored ipv6 --nocapture
```

The test prints "bytes came back from the IPv6 host".

## Correction

2026-11-02 (the drafting agent). Until that day this entry was blocked, and its `## Blocker`
read, moved here as `cargo todo check` refuses a Blocker on an open entry:

> The relay's operator: the egress of the relay is work of the relay project.
> The operator ruled on 2026-10-08 that the relay stays separate
> (`docs/decisions.md`).

Lifted on 2026-11-02 by Q63: see below.

The Premise, a measurement of the default deployment, stands. Approach item 2 says that podssh
"already says what happened" (`crates/podssh-relay/src/relay.rs`, lines 204-207 at `d262613`):
true, but the direct road after the relay hosts (T-363) does not run in this case. It runs only
when no relay host opened a session, and never with `-4` or `-6` (`docs/cli.md`, lines 390-394
at `d262613`); here the relay opened (101), then closed with 1011.

By Q63 (2026-11-02, `docs/decisions.md`; docs/mesh.md, section 4) the relay is a role of podssh
itself, so this entry is podssh's work. podssh's relay role (T-169) dials a target's IPv6
address where its host has an IPv6 route, a dual-stack host, with the policy's IPv6 ranges
(unique-local, link-local, multicast, documentation, NAT64, 6to4); where its host has none, it
refuses an IPv6 target before the upgrade, with a `502` that says why.

What the client does (the research of 2026-11-02 on the client's side): an IPv6 target that a
relay upgraded and then closed with `1011 target closed before sending anything`, before any
byte, counts as one that the relay could not reach, so the direct road of T-363 runs, with its
line, also under `-6`; and the note names the roads that can carry IPv6 (a relay of the user's
that has it, a node with IPv6 egress as `-J node://NAME`, `warp://[ADDR]`, which is never tried
unasked, Q59).

The new Approach, in place of the one above:

1. podssh's relay role: `?family=6` and IPv6 literals dialed on a dual-stack host, else a `502`
   before the upgrade; a field of `/relays.json` says whether it has IPv6 egress.
2. The client: that 1011 for an IPv6 target runs the direct fallback of T-363, with its line,
   also under `-6`; a relay whose `/relays.json` says that it has IPv6 goes first for an IPv6
   target.
3. `doctor`: a line for IPv6 targets, through the default relay (none, measured on 2026-10-08),
   through a relay that the user names, and direct.
4. The manual's IPv6 note, `docs/relay.md`, `README.md` and `docs/STATUS.md`, as item 2 above
   says.
5. What `tcp.ssh.relay.ajam.dev` lacks here (an IPv6 route, or a `502` before the upgrade) is no
   blocker: a note of docs/relay-operator.md (item 3).

The new Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --test relay_serve_ipv6
cargo test -p podssh-cli --test faults
cargo test -p podssh-relay --test live -- --ignored ipv6 --nocapture
```

Offline: podssh's relay role on the loopback carries the banner of OpenSSH's sshd on `::1`, or
says that this host has no IPv6 and skips; with its IPv6 turned off, the target gets the `502`
before the upgrade; the stand-in, in a mode that upgrades and then closes with that 1011 for an
IPv6 target, sends the client to the direct road with its line, also under `-6`. Planted: the
fallback skipped under `-6`; its test fails. Live: the third command, pointed at
`podssh relay serve` on a host with IPv6 egress, prints "bytes came back from the IPv6 host"; a
host with none says so.

2026-11-03 (the drafting agent), read at `d262613`. The Premise of 2026-11-02 holds at its lines
then: `ipv6_note` gave the note, and the direct road ran only when no relay host opened a session,
never with `-4` or `-6` (`crates/podssh-cli/src/ssh/resolve.rs`, line 371 at `d262613`, its
`family.is_none()`). podssh's relay role dialed an IPv6 address already, as its policy's
addresses come of either family, and a direct dial with no route failed at once, before the
upgrade: a `502` whose words were the kernel's alone; with `?dial=lazy`, the upgrade came first,
then `1011 connect failed`.
The IPv6 note of the manual is in `crates/podssh-cli/src/man/notes_ssh_more.rs`, not in
`crates/podssh-cli/src/man/notes.rs`. Three changes of the Prove of 2026-11-02:

- `relay_serve_ipv6` builds only with the features `serve` and `plain-ws`, as
  `relay_serve_contract`; with none, it runs no test and passes.
- The client's check is `crates/podssh-cli/tests/ipv6_fallback.rs`, not a mode of
  `crates/podssh-cli/tests/faults.rs`, by Decision 7; its runs are not ignored, and say "did not
  run" where the host has no IPv6 loopback, no Python or no `openssl`. The planted fallback
  skipped under `-6` is caught by `crates/podssh-cli/tests/ssh_args.rs` too, which needs neither.
- The unit tests of the role's knowledge, of the client's words and of the line of the direct
  road join it.

The Prove, in place of the one of 2026-11-02:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_ipv6
cargo test -p podssh-relay --features serve --lib serve::
cargo test -p podssh-relay --lib relay::
cargo test -p podssh-cli --test ipv6_fallback
cargo test -p podssh-cli --test ssh_args
cargo test -p podssh-cli --lib ssh::transport
sh scripts/plant-each.sh --here t253-route-unchecked t253-no-fallback-under-6
cargo test -p podssh-relay --test live -- --ignored ipv6 --nocapture
```

## Done

2026-11-03, drafted (`DRAFT T-253`, unbuilt), merged at `5d0db76` on `draft/merge-253`. Items 1, 2,
4 and 5 of the Approach of 2026-11-02; item 3, `doctor`'s line, is not in this draft, as
`doctor`'s files are T-325's draft's at the same time, and the entry stays `partial` until it is
done.

- The role (`crates/podssh-relay/src/serve/ipv6.rs`, its tests in
  `crates/podssh-relay/src/serve/ipv6_tests.rs`): the knowledge of Decision 1, the plan of
  Decision 2 in the policy's `plan`, which `/connect/` and `/trace` ask before any dial; the
  dial's words for a fault of no route; `/relays.json`'s `"egress": {"ipv6", "known_by"}`.
- The client (`podssh_relay::relay`): `NO_IPV6_ROUTE`, `unreached_ipv6` and the note that
  names the roads with IPv6. `podssh ssh`: the direct road at once after a relay that reached no
  IPv6 host (`crates/podssh-cli/src/ssh/transport/after.rs`), with its line; the direct road of
  the family of `-4` or `-6`, after each relay host failed too.
- The stand-in relay's mode `v6close` (`scripts/fake-relay.py`), and the built-in relay's name in
  the stand-in's certificate (`crates/podssh-cli/tests/throughput_harness/cells.rs`).
- The manual (the IPv6 note, the direct road's note, `PODSSH_DIRECT`), `docs/cli.md`,
  `docs/relay.md` ("IPv6 targets", step 7, the role), `README.md`, `docs/relay-operator.md`
  (item 3) and `docs/STATUS.md`.

Measured, 2026-11-03, on this cloud container, whose kernel refuses each IPv6 socket (`Address
family not supported by protocol`), so each part of the IPv6 loopback said "did not run":

- `cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_ipv6`: 3 passed, 2 of
  them "did not run"; `--features serve --lib serve::`: 38 passed; `--lib relay::`: 13 passed.
- `cargo test -p podssh-cli --test ipv6_fallback`: 4 passed, 3 of them "did not run"; `--test
  ssh_args`: 36 passed; `--lib ssh::transport`: 6 passed.
- On a GitHub runner, whose loopback has `::1`, from `draft/merge-253` (`suite-repeat.yml`):
  `relay_serve_ipv6` 3 passed (run 41718299558), `ipv6_fallback` 4 passed in 1.01 s, where the
  same tests took 0.02 s here with each part skipped (run 41718304679).
- The role's other suites (`relay_serve_contract` 13, `relay_serve_reverse` 4,
  `relay_serve_backpressure` 3) and the CLI's `relay_serve` 14, `relay_rank` 4, `relay` 12 and
  `faults` 1 (12 ignored), each passed with the stand-in's new certificate.
- Planted (`sh scripts/plant-each.sh --here t253-route-unchecked t253-no-fallback-under-6`): 2
  caught.
- `cargo clippy` of both crates (`--features serve,plain-ws,quick` for the relay's) with `-D
  warnings`, and `cargo fmt --check`: clean. The gate runs `relay_serve_ipv6` beside the role's
  other tests now.

2026-11-03, item 3 of the Approach, after T-325's merge: `doctor`'s line `ipv6`
(`crates/podssh-cli/src/doctor/ipv6.rs`), in the section `relay` after the relay hosts' lines.
Through the first relay host that answered, one `GET /relays.json` over the path of its
`/health`: the role's `egress.ipv6` and `known_by` in words (yes; none, refused before the
upgrade; it cannot tell), or for a host of the default relay, which says nothing of it, its
egress when last measured; another relay that says nothing is unknown. Direct, by this host's own
probes, which send nothing: where a proxy takes a public IPv6 address (the client's own reading
of the variables), the proxy decides and is named by its address alone; else an IPv6 socket made
and closed, then the role's own reading of the table of routes (`Ipv6Out::out`, which
`/relays.json` now reads too). `ok` as a fact; `????` when no relay host answered or the document
cannot be read. The manual's note (`DOCTOR_IPV6`), `docs/cli.md` ("The line `ipv6`") and
`docs/relay.md` ("IPv6 targets") say so.

Measured, 2026-11-03, here:

- `cargo test -p podssh-cli --lib doctor::ipv6`: 2 passed (the relay's half of each word of the
  role, the default relay's silence, another relay's, a document that is not JSON or not 200;
  the direct half with a proxy, a bad proxy setting, a refused socket, each answer of the table).
- `cargo test -p podssh-cli --test doctor_ipv6`: 2 passed. Against the role on the loopback, its
  proxy variables emptied: the line is `ok`, and the role's word and doctor's own probes agree
  (here no IPv6 socket, so the role cannot tell: "nothing before a dial"). Against the stand-in,
  whose `/relays.json` has no `egress`: "unknown, as its /relays.json says nothing of IPv6".
- Planted (`sh scripts/plant-each.sh --here t253-doctor-word-unread`, the word `ipv6` unread):
  caught, `the_role_s_word_and_this_host_s_own_probes_agree` failed.
- `podssh doctor --quick` against the live relay, through this container's proxy: `ok ipv6
  through tcp.ssh.relay.ajam.dev: none when last measured, on 2026-11-03: each IPv6 target
  upgraded, then closed with 1011 (its /relays.json says nothing of IPv6); direct: through the
  proxy 127.0.0.1:PORT, whose way out decides`.
- The last command of the Prove, against the live relay (`cargo test -p podssh-relay --test live
  -- --ignored ipv6 --nocapture`): "the relay host tcp-azure-westus2.ssh.relay.ajam.dev took
  /connect/2001:4860:4860::8888/853", then "the relay closed the session (Some(1011) target closed
  before sending anything)", as on 2026-10-08.
- Each suite of `doctor` (`doctor` 13, `doctor_jobs` 3, `doctor_tls` 3, `doctor_upgrade` 3,
  `doctor_hop` 2, `doctor_sshd` 9, `doctor_stream` 2 with go-httpbin), the CLI's lib (817), the
  manual (`man_page` 6, `man_json` 4, `man_flag_parity` 11), the role's `--lib serve::` (52) and
  `relay_serve_ipv6` (3): passed. `cargo clippy` of both crates with `-D warnings`, and rustfmt:
  clean.

Waits: the last command of the Prove against `podssh relay serve` on a host with IPv6 egress
(none of this session's test targets has one; GitHub's runners have no IPv6 route out), and a
host with none, the role's `502` said (Q88). The role with OpenSSH's own sshd is the interop of
T-169 in the build image, which waits until podssh is stable (Q88; Decision 6).

# T-255: The relay's side drops reverse sockets at random, with no Close

**Source:** the runs of T-061 on 2026-10-09 (`PodUtils/podssh:crates/podssh-relay/tests/reverse_idle_live.rs`).
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

In 6 of 12 runs of 240 s, the relay's side ended a reverse socket's connection with no WebSocket
Close, at 24 s to 212 s, also while the session carried a byte each way every 60 s. An operator's
session then ends with exit 69 (`podssh operator`, `podssh ssh node://NAME`), and a node connects
again. It is not known how often this happens, whether forward sessions see it too, and whether
the cause is this machine's path or the relay.

## Premise

Measured on 2026-10-09 from this machine, 00:27 to 01:11 UTC, with no proxy and the relay's own
certificate (Google Trust Services WE1, for `ajam.dev`), by the command of T-061: the node's socket
dropped 5 times, the operator's 3 times, once both at the same moment. The relay saw each drop of
one socket: it sent the operator `1011 node disconnected`, or the node a `close` of the session
with no reason. Each drop read as the end of the TCP stream with no Close frame
(`SessionError::ClosedWithoutClose`). Runs with no frame at all, with Pings and with payload each
had drops, so the traffic does not cause them.

Read: on the forward path, keepalives every 60 s kept one session for 602 s
(`docs/STATUS.md:455`). That is one run, before 2026-10-09.

## Approach

1. A live test, ignored by default, in a new file crates/podssh-relay/tests/reverse_drops_live.rs:
   four pairs, each with a node's socket and an operator's session, held for 15 minutes with a Ping
   from each end every 10 s, as the runners do. Record the UTC time of each drop, the socket, and
   what the relay said to the other end. Stop each pair at the end.
2. Run it from this machine and, at the same time, from a GitHub Actions runner (a job started by
   hand with `workflow_dispatch`), so that two networks see the same relay. Drops at the same
   moments on both sides point to the relay (a restart of its code or of its objects); drops on one
   side only point to that side's path.
3. A forward session in the same run, for comparison, when one of the allowed targets keeps a quiet
   TCP connection open; else record it as not measured.
4. Record the rate and the place in `docs/relay.md` ("Open questions") and `docs/STATUS.md`. If the
   cause is the relay, write a `## Blocker` that names the relay's operator, with the evidence.
5. podssh's part, whatever the cause: the message of `podssh operator` for a drop says that the link
   ended with no Close, and that a new session may work. A node connects again (T-079). Resumable
   sessions (M6) carry a session over a drop.

## Decision

2026-10-09, before the paired runs:

1. The pairs' holders run on worker threads; the forward holder runs on the test's own task, as
   the notes of the forward opener are not `Send`.
2. A drop that the run plants is its check: pair 0 first drops its operator's socket with no Close,
   and its node must see the relay's `close` of the session within 15 s, or the run fails.
3. A drop is counted for each end that saw its connection end with no Close, after up to 5 s for
   the other end: the relay's `1011` can reach the operator before the node's own end is read.
4. The forward session goes to GitHub's SSH port, sends an SSH identification line, then stays
   quiet with a Ping every 10 s. GitHub's limit for a login and the relay's idle cut end it with a
   Close; those are ends, not drops, and the session is opened again.
5. The workflow `PodUtils/podssh:.github/workflows/reverse-drops.yml` runs only by hand, and takes the end time as
   an input, through the environment. Both runs end at the same time; the overlap is the
   comparison.

2026-11-03, the drafting agent, for the new Approach of the Correction below:

6. The grace: a planned stop queues `1012 relay restarting` after the frames that wait for each
   socket, and waits 1 s (`STOP_GRACE`) for the writers; a socket that has not taken them by then
   gets it before them; the whole wait is the caller's limit (3 s in `relay serve`). Lost: the
   Close before what waits, as T-427 sent it (the sessions' last bytes are dropped, which a
   session of `--plain` loses for good); the whole limit for the queue (a slow peer then holds
   the stop, and gets no Close at all).
7. The role ends no socket before its peer answered the Close (RFC 6455, section 7.1.1): a
   second count of `outbox::Writers`, `Pairs::live`, holds each socket's own task, and the stop
   waits for it within the same limit. Lost: an end once each Close went out, as before (the
   runtime's end then resets each connection that still has bytes in its queue, and a peer whose
   system drops what it received at a reset, as Windows does, never reads the Close).
8. A node or an operator that comes during the stop gets `503 reverse: relay restarting` with
   `Retry-After: 1`, while `restart` runs only (a guard that its end, or its drop, lifts). Lost:
   no refusal (such a socket is cut with no Close when the process ends); a refusal for good (the
   role behind a quick tunnel, and the tests' role, go on after a `restart`).
9. The node's first try after a socket that served goes at once, and once each 10 s at most
   (`AT_ONCE_EVERY`), after any end that a reconnection answers: a restart, a drop, a fault of
   one frame (T-421 asks the same for a fault). "Served" is a socket whose upgrade succeeded.
   Lost: at once after a `1012` alone (a drop is no overload either); at once each time (a relay
   that takes each socket and drops it would get a loop of connections); a least time that the
   socket served (a socket of T-421's case can have served for less).
10. The node says how each socket that served ended, and when it connects again ("at once", or
    the wait): the relay restarting, a link with no Close, a fault of its bytes, another close.
    The fault's line keeps its words before "; connecting again". Lost: a line for `1012` alone
    (the drops of this entry then stay silent at the node, which only said `online again`).
11. The node's socket returns at once after the relay's Close or a broken link; its writer is
    waited for only after a stop of the caller's, whose last frames it sends. Lost: the wait of
    up to 5 s for each session's task, as before, which held the node's try after a `1012`.
12. The offline test keeps the role's listener across the restart, as a socket that a service
    manager holds, so that the node's first try waits in its queue for the role that comes back
    with the same file of pairs. Lost: a new bind of the same port (the first try may meet a
    refusal and its backoff, which hides "at once", and a port can be held by its old
    connections).
13. "At once" is checked by the node's line, which the same call that decides it writes, and by
    the time to `online again` under 1 s, a loose bound. Lost: a bound under the backoff's floor
    of 500 ms alone (it catches the plant by time, and can fail on a loaded host).
14. The live run takes podssh's own node and a session of the layer beside the raw sockets
    (`PodUtils/podssh:crates/podssh-relay/tests/drops_podssh/mod.rs`), on the test's task with the forward holder,
    and the relay of `PODSSH_LIVE_RELAY`, so that `scripts/relay-serve-live.sh` with `drops` runs
    it through the role on a runner; `reverse-drops.yml` takes `relay: default` or `role`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features pair --test reverse_drops_live -- --ignored --nocapture   # live, about 16 min
```

Each drop is printed with its UTC time; the run here and the run on the runner are compared by
time. A drop that the relay saw is told apart from one that it did not by the other end's frame.

## Correction

2026-11-02 (the drafting agent). Until that day this entry was blocked, and its `## Blocker`
read, moved here as `cargo todo check` refuses a Blocker on an open entry:

> The relay's operator: the drops are on the relay's side, and the relay is its own project (the
> operator's ruling of 2026-10-08, `docs/decisions.md`). The evidence, measured on 2026-10-09:
>
> - Two networks, the same end time, 01:31 to 02:05:38 UTC (`cargo test -p podssh-relay --features pair --test reverse_drops_live -- --ignored --nocapture`, here and in the
>   workflow `PodUtils/podssh:.github/workflows/reverse-drops.yml`, run 37870123203): from this machine, 5
>   sessions over 2.3 hours of sessions and no drop; from a GitHub Actions runner, 6 sessions over
>   2.3 hours and one drop, at 02:01:01.872Z, when both sockets of one pair ended at once with no
>   Close. This machine saw nothing at that moment, so it was not a restart of the whole relay.
>   The planted drop of each run reached the node as the relay's `close` of the session.
> - Before that, from this machine (T-061 and the trial of this entry, 00:27 to 01:28 UTC): 7 of
>   the sessions held ended by a drop, in about 0.8 hour of sessions: about 9 an hour. So the
>   drops come in bursts.
> - Two kinds: one socket ends with no Close while the relay lives on, as it then tells the other
>   end (`1011 node disconnected`, or a `close` of the session), 6 times; or both sockets of one
>   pair end at once, as when the relay's object for the pair ends, 2 times (once from each
>   network).
> - The forward path, held beside them from both networks: 25 sessions over 1.2 hours, no drop;
>   22 ended by the relay's idle cut at 180.3 s to 180.9 s, which Pings do not reset, and one by
>   the relay's `1011 write failed: Network connection lost.` toward GitHub after 5.2 s.
>
> What the relay's operator can do: read the relay's logs for the ends of reverse sockets in those
> windows; send a Close (`1001` or `1012`) before a restart that the relay plans, so that a client
> can tell it from a broken link; and keep reverse sockets across a restart of the pair's object,
> where the platform allows it.
>
> podssh's part is done (commit "A dropped link of the reverse road is named as one"): `podssh
> operator` and `podssh ssh node://NAME` say that the link ended with no Close, or that the node's
> link ended, and that a new session may work (`crates/podssh-cli/src/pairs.rs`, `session_end`,
> with three unit tests, and a plant of the old wording that fails the first); a node connects
> again by itself (T-079); resumable sessions (M6) carry a session over a drop.

Lifted on 2026-11-02 by Q63: see below. The evidence above stands.

The Premise holds. By Q63 (2026-11-02, `docs/decisions.md`; docs/mesh.md, section 4) the relay
is a role of podssh itself, so this entry is podssh's work. In podssh's relay role, the reverse
road of T-427, the relay's side of the drops is podssh's code: the role sends a Close (`1012`,
a restart) to each socket before a stop that it plans (a signal, a new binary), and no platform
under it restarts its objects. So the default deployment's drops are measured here, not repaired;
their repair there is a note.

What the client does (the research of 2026-11-02 on the client's side): measure again, as the
only paired run is of 2026-10-09 and the relay's platform may have changed since; test the
inference of T-336 that memory causes the drops, beside a slow reader; and count what a drop
costs. A node's first connection again after a socket that served goes at once, not after
`backoff(1)` (`crates/podssh-relay/src/reverse/node.rs`, line 255 at `d262613`). Since T-379 each resume races the
roads again (`crates/podssh-cli/src/ssh/roads.rs:1-14`), so a drop of the pair's socket can cost
a resume on the iroh or the DERP road, not a cut.

The new Approach, in place of the one above:

1. podssh's relay role (T-427): a Close with `1012` to each socket before a planned stop, after a
   grace for the sessions' last frames; the node and the operator read `1012` as a restart and
   connect again at once.
2. The node: its first connection again after a socket that served goes at once (with T-421).
3. The measurement: `reverse_drops_live.rs` from a session's host and `reverse-drops.yml` at the
   same end time, twice against the default relay, alone and beside the slow reader of
   `live_backpressure.rs`; then once against `podssh relay serve` on a runner, where a drop with
   no Close is the path's.
4. For each drop: the time until the node is online again, and until the operator's session
   resumed.
5. The results in `docs/relay.md` ("Open questions") and `docs/STATUS.md`; what the default
   deployment still lacks (the cause in its logs, a Close before its restarts) is no blocker: a
   note of docs/relay-operator.md (item 2).

The new Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features pair --test reverse_restart
cargo test -p podssh-relay --features pair --test reverse_drops_live -- --ignored --nocapture   # live, about 16 min
```

Offline (`reverse_restart`, new): podssh's relay role, stopped as by a signal during two layered
sessions: each socket gets `1012` before its end, the node connects again at once, and the
sessions resume with equal digests. Planted: the Close skipped; the test fails. Live, as the
Prove above, from a session's host and a runner at the same end time, against the default relay
and against `podssh relay serve`; a live run of more than 5 minutes waits for the release checks
(T-446).

2026-11-03 (the drafting agent). Read, at `d262613`: T-427 sends `1012 relay restarting`
already, at Ctrl-C and SIGTERM of `podssh relay serve` and of the quick tunnel's node, but
before what waits for each socket (`Outbox::abort` in `Pairs::restart`,
`crates/podssh-relay/src/serve/reverse/pairs.rs`), and the role ends once each Close went out,
not once each peer answered it; a socket that comes during the stop joins. The node's try after
a socket that served still waits `backoff(1)` (`Next::Reconnect` in `run`,
`crates/podssh-relay/src/reverse/node.rs`), and its socket waits up to 5 s for its writer after
the relay's Close (`PodUtils/podssh:crates/podssh-relay/src/reverse/serve.rs`). So items 1 and 2 of the new
Approach are the grace, the wait for each answer, the refusal during the stop and the node's try
at once; item 3 needs podssh's own node in the live run for item 4, and a run through the role.

The new Prove's first command builds nothing with `--features pair`: the role and the plain
`ws://` of the loopback are the features `serve` and `plain-ws`, as for the role's other tests.
The Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --test reverse_restart --test relay_serve_contract --test relay_serve_reverse
cargo test -p podssh-relay --features serve --lib serve::reverse
cargo test -p podssh-relay --features pair --lib reverse::node
cargo test -p podssh-cli --lib pairs
cargo test -p podssh-relay --features pair --test reverse_drops_live -- --ignored --nocapture   # live, about 16 min
```

Offline as above; planted, each of `PodUtils/podssh:scripts/plants/t255-*.plant` fails its test. Live, the last
command, from a session's host and with `reverse-drops.yml` at the same end time, against the
default relay twice (alone, and beside `live_backpressure.rs`), then with `relay: role`; its last
line, `T-255 podssh: ...`, gives the time until the node was online again and until the session
resumed, for each drop.

## Done

2026-11-03, drafted by an agent (`8f09eb3`), merged and built by the main session. Its new test
of the restart found a defect of the operator's leg that the draft could not see: a Close of the
relay that crossed a send that failed was said as `1006 the relay connection broke`, so a planned
stop read as a lost link in 4 runs of 6. The leg now reads, for 500 ms, a Close that came before
the link ended (`broken` in `PodUtils/podssh:crates/podssh-relay/src/reverse/operator.rs`); the test passed 20 runs
of 20 after it, and 40 of 40 in all.

- podssh's relay role (`crates/podssh-relay/src/serve/reverse/pairs.rs`, `Pairs::restart`): a
  planned stop queues `1012 relay restarting` after what waits for each socket, waits 1 s
  (`STOP_GRACE` of `crates/podssh-relay/src/serve/reverse/mod.rs`), then sends it before what
  still waits, to each socket again; then it waits for each socket's own task, which ends at its
  peer's answer (`Pairs::live`, a second count of `Writers` in
  `crates/podssh-relay/src/serve/reverse/outbox.rs`, held by the node's socket and each
  operator's leg). While it runs, `/v1/node/` and `/v1/connect/` answer `503 reverse: relay
  restarting` with `Retry-After: 1`. `podssh relay serve` and the quick tunnel's node call it as
  before, with their limit of 3 s.
- The node (`crates/podssh-relay/src/reverse/node.rs`): `again_at_once` and `ended_words`; the
  first try after a socket that served goes at once, once each 10 s at most, and each socket's
  end is a line with the wait (T-421's second item too). Its socket returns at once after the
  relay's Close or a broken link (`PodUtils/podssh:crates/podssh-relay/src/reverse/serve.rs`).
- `podssh operator` and `podssh ssh node://` name a `1012` (`session_end` of
  `crates/podssh-cli/src/pairs.rs`).
- Tests: `crates/podssh-relay/tests/reverse_restart.rs` (new): podssh's node and two sessions of
  the layer through the role, 2 MiB each way, the role stopped as at SIGTERM after the first
  half, and started again on its listener with its file of pairs: UNVERIFIED. Unit tests: the
  waiting frames before the `1012`, and a socket that took nothing past the grace
  (`pairs_tests.rs`); a join during the stop (`serve/reverse/mod.rs`); the try at once and the
  words of each end (`reverse/node.rs`); the words of a `1012` (`pairs.rs`): UNVERIFIED. The
  test of the planned stop in `relay_serve_contract.rs` reads both Closes while the stop runs, as
  the stop waits for their answers.
- The gate runs `--test reverse_restart` beside the role's other tests (`scripts/gate.sh`).
- The live run: `reverse_drops_live.rs` with podssh's own node and session
  (`PodUtils/podssh:crates/podssh-relay/tests/drops_podssh/mod.rs`) and the relay of `PODSSH_LIVE_RELAY`;
  `scripts/relay-serve-live.sh PODSSH drops`; `reverse-drops.yml` with `relay: role`.
- The manual (`notes_pair.rs`, `notes_relay.rs`), `docs/relay.md`, `docs/reverse.md`,
  `docs/cli.md`, `docs/relay-operator.md` (item 2) and `docs/STATUS.md`.

Results, 2026-11-03:

- `cargo test -p podssh-relay --features serve,plain-ws --test reverse_restart --test
  relay_serve_contract --test relay_serve_reverse`: 1, 13 and 4 passed; the node online again
  within the test's bound of "at once" after its line of the restart.
- `cargo test -p podssh-relay --features serve --lib serve::reverse`: 15 passed; `--features pair
  --lib reverse::node`: 2 passed; `cargo test -p podssh-cli --lib pairs`: 5 passed.
- The relay crate's targets of the reverse road, the channel and the pairs (`reverse_*`, `e2e*`,
  `pair*`, `relay_serve_*`), each passed after the repair of the leg; `-p podssh-cli --test
  relay_serve` 14, `--test relay_serve_node` 5, `--test operator` 12.
- `cargo clippy --locked --all-targets -p podssh-relay --features serve,plain-ws,quick,pair,grant
  -- -D warnings`, `-p podssh-cli`, and `cargo fmt --check`: clean.
- The plants `t255-close-skipped`, `t255-no-grace`, `t255-no-abort`, `t255-joins-during-stop`
  (its patch made again over T-226's guard beside it), `t255-backoff-back` and
  `t255-restart-words` (`sh scripts/plant-each.sh --here ID`): 6 caught.
Waits (Q88; a live run of more than 5 minutes, with the release checks, T-446): from a session's
host and `reverse-drops.yml` at the same end time, twice against the default relay, then with
`relay: role`, the rate and the place of the drops, and their cost.

# T-274: On Windows, the owner and the writers of a private file are not checked

**Source:** T-043 (2026-10-10): `~/.ssh/config` is checked on Unix only, as the files of the
cache are.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

On Windows podssh trusts the files of its cache (a relay token, the pool of hosts, a pair) and
`~/.ssh/config`, whoever owns them and whoever may change them. Another account that may write
one of them can choose the relay that podssh trusts, or the host that `podssh ssh` reaches.

## Premise

Read, at `32cae31`, as on `c0cdd2b`: on each system but Unix, `owned_and_private`
(`crates/podssh-relay/src/cache.rs`, lines 382-384) and `owned_and_unwritable`
(`PodUtils/podssh:crates/podssh-relay/src/cache/own.rs`, lines 136-139) return `true`; so does `owner_alone_writes`
(`crates/podssh-cli/src/ssh/config.rs`, lines 292-294) since T-043. Windows keeps the owner and
the writers of a file in its security descriptor, which podssh does not read.

## Approach

1. Read the owner and the access list of the opened file, through bindings with no C code of
   their own (`windows-sys`; verify that it is in the tree, and its version).
2. Accept the owner when it is the user, SYSTEM or the Administrators; refuse a file that another
   account may write, append to, or whose access list another account may change; for the cache,
   also one that another account may read. Measure what OpenSSH for Windows accepts, and follow it.
3. One function for the cache and for `~/.ssh/config`, with the reason in the refusal.

## Decision

Taken, with these calls made in the work (2026-10-11). One function, `podssh_relay::cache::closed`,
reads the opened file for the cache, the files of podssh's own (`read_own`), a pair file and
`~/.ssh/config` with each file that it includes; on Windows it reads the owner and the access list
through the handle, not the path again. The owner must be the user, SYSTEM, the Administrators or
TrustedInstaller. An entry that allows another principal to write, append, change an attribute,
delete, or change the access list or the owner refuses the file, and so do the generic write and
all; for a file that holds a secret, so does one that lets another principal read its data. A
deny entry, and an entry for the children alone (inherit-only), do not count; no access list at
all refuses. No account name is looked up, as that can wait on a domain controller: a principal
is named by its SID, and a few by their well-known names. Measured with OpenSSH for Windows 10.0p2
(`ssh -G -F` of a file that includes another, in a directory of `%LOCALAPPDATA%`): the included
file was read when the group Users may read it, and refused when it may write (W), append (AD)
or modify (M) it; one that inherits this host's `%TEMP%`, where a local group of a sandbox may
modify, was refused too. With (WDAC) alone OpenSSH read it; podssh refuses it, as the right to
change the access list is the right to give oneself write. podssh makes its own directories and
files with an access list of their own, which lets in the user, SYSTEM and the Administrators
alone: a directory whose list lets anyone else in gets a protected list, which its files then
inherit, and a new private file is made with its list in one call (`CreateFileW`), with no moment
open to others. The tests' scratch directories, made in the temporary directory, are made private
the same way (`cache::private_dir`), as this host's `%TEMP%` lets that group change each file
made in it. Left out: a path longer than `MAX_PATH` for a new private file, and SID history.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --test cache
cargo test -p podssh-cli --test ssh_config_file
```

On Windows, also in CI on `windows-2025`: a file that the group Users may write is refused, and
the user's own file is read. Planted: a check that returns `true`; a test fails.

## Done

2026-10-11. On Windows `closed` reads the owner and the access list of the opened file and judges
them by the rules of the Decision; podssh's directories and files are made private. The code is
pod-core's since podcrates `v0.102.0` (PodUtils/podcrates:crates/pod-core/src/files/closed_win.rs and
`dir_win.rs`), which checks and changes a directory on one open handle.
`SECURITY.md` and the manual's FILES say so.
- `cargo test -p podssh-relay --lib -- closed`: the 4 tests of the rules passed, on Windows: an
  owner that is the user, SYSTEM or the Administrators; another owner, and no list, refused; a
  writer refused for each right, and a reader for a secret; a deny entry, an inherit-only entry,
  and the right to read attributes alone let nobody in.
- `cargo test -p podssh-relay --test cache`: on Windows, podssh's own token file was read back, and
  ignored once the group Users (S-1-5-32-545) may read it; a list that the group may read was read
  as a file that others may read, and refused as a secret, naming the group; with (W), (AD) and
  (WDAC) it was refused; a directory that the group may modify was made private, and its file then
  read as a secret. `cargo test -p podssh-cli --test ssh_config_file`: the user's own file was read,
  and read again when the group may read it; when the group may write it, it exited 78, "bad owner
  or permissions", naming the group; with `-F` the same file was read.
- Planted: `closed` of Windows that takes each file; the three tests of Windows failed. `judge`
  that takes each list; two tests of the rules failed.
- The tests that wrote files into this host's `%TEMP%` (5 of `podssh-relay`, 10 of `podssh-cli`)
  failed on the check until their scratch directories were made private.
- `cargo test -p podssh-relay --all-features`: 243 passed, 0 failed, 16 ignored;
  `cargo test -p podssh-cli`: 537 passed, 0 failed, 31 ignored; clippy with all features, and of
  `podssh-relay` for Linux too. CI's job `windows` on `windows-2025` runs the tests at this push.

# T-323: A frame that `podssh ssh` sends to the relay stays under 64 KiB with room to spare

**Source:** the research of 2026-10-30 on Workers: workerd issue 7074 (open since 2026-08-20; Read
at `cloudflare/workerd`).
**Category:** chore
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The relay is a Cloudflare Worker that writes what a client sends to a TCP socket of `connect()`.
workerd issue 7074 reports that one `write()` of more than 65,536 bytes on such a socket resolves,
and that the next read then fails with `Error: Network connection lost.` ("Exactly 65,536 bytes
succeeds; 65,537 fails, every time"; production runtime only; chunking to 32 KiB or less is the
workaround). A relay that writes each frame as one `write()` would break on a frame above 65,536
bytes, and its frame cap is 262144. podssh's own forward frames are at the edge of that limit.
Whether the relay writes a frame as one `write()`, and whether its runtime has the bug, are not
known: the relay's source is not available to the repository.

## Premise

- Read, at `c00c9fd`: the stream that carries `podssh ssh` over the relay reads its pipe in chunks
  and sends each as one frame, with "const CHUNK: usize = 64 * 1024;" in
  crates/podssh-ssh/src/relay_stream.rs (line 33 at `c00c9fd`). That is exactly the largest write
  that the issue says passes. SSH packets are far smaller (russh's default packet size is 32 KiB,
  Inferred), but one read of the pipe can hold several.
- Read, at `c00c9fd`: the other forward senders already use 32 KiB: the relay leg of `podssh pipe`
  ("const CHUNK: usize = 32 * 1024;", crates/podssh-cli/src/pipe/relay.rs line 34 at `c00c9fd`) and
  the blocking facade for podbox ("const FRAME_PAYLOAD: usize = 32 * 1024;",
  crates/podssh-relay/src/blocking/forward.rs line 16 at `c00c9fd`).
- Read: `PodUtils/podssh:crates/podssh-ws/src/frame.rs:30` names the relay's cap, `FORWARD_MAX_FRAME`, which is
  262,144. The reverse road is not concerned: its node frames end in WebSockets, not in a socket of
  `connect()` (Inferred).
- Read in the issue: the failure shows only in the production runtime, not in a local one, and
  no Cloudflare comment answers it. Not measured by this repository: no test has reached the relay
  with a frame above 65,536 bytes, and one must not be sent to the live relay without the
  operator's leave.

## Approach

1. Make the chunk of `relay_stream.rs` 32 KiB, with a comment that says why (the write of a
   `connect()` socket at 64 KiB; the issue), beside the other forward senders. A frame then has
   half of the limit to spare.
2. Name the size once, in `crates/podssh-ws/src/frame.rs` next to `FORWARD_MAX_FRAME` (this entry
   decides the name), and use it in the three places, so that the next sender does not choose its own.
3. Check the speed that the smaller frame costs, with `podssh ping`'s throughput (T-053) through the
   live relay, before and after, in one short run (under 64 MiB).
4. `docs/relay.md`: a line that says podssh sends at most 32 KiB in a frame, and that the relay's
   cap is 262144. The question for the relay's operator: does the relay write a frame as one
   `write()`, and does its runtime have the issue's limit? It goes to the operator beside the
   questions of T-062 and T-255.

## Decision

Recommendation: 32 KiB, the size that the issue names as the workaround and that the other senders
use. 16 KiB lost: twice the frames for no gain that anything shows. Keeping 64 KiB lost: no room
for a sender that adds a byte, and the cost of the change is a measurement of speed that item 3
makes.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ssh relay_stream
```

A test through a stand-in relay that records each frame: 1 MiB written by the session reaches the
relay as frames of 32 KiB at most, and the bytes are equal. Planted defect: set the chunk back to
64 KiB; the test must fail.

## Done

2026-10-30. `FORWARD_SEND_PAYLOAD`, 32 KiB, beside `FORWARD_MAX_FRAME` in
`crates/podssh-ws/src/frame.rs`, is the one size of the three forward
senders: the stream of `podssh ssh` (`crates/podssh-ssh/src/relay_stream.rs`,
64 KiB before), the relay leg of `podssh pipe` and the blocking facade (32
KiB before, by their own constants). `docs/relay.md` says it, with the
question for the relay's operator.

- Linux, 2026-10-30: `cargo test -p podssh-ssh --lib relay_stream`, 4
  passed; the new test writes 1 MiB through the stream and reads it back
  from the stand-in relay's side in frames of 32 KiB at most, in order.
  clippy of podssh-ws, podssh-ssh, podssh-cli, and podssh-relay with its
  features `blocking` and `plain-ws`, and rustfmt clean.
- Planted: the chunk back to 64 KiB; the test failed ("a frame of 65536
  bytes"); restored, it passed.
- Live, through the relay from a Claude Code cloud container: `doctor` 31
  ok, its forward check through the relay with GitHub's published key, and a
  login to github.com refused with a throwaway key (publickey, 255).
- Waiting for T-251: the speed before and after through the live relay
  (`podssh ping` with a host to log in to; none here, `PODSSH_THROUGHPUT_SSH`
  is not set). Each frame's header is 14 bytes of 32 KiB, so the cost on the
  wire is under 0.1 %.

# T-336: The relay holds a slow client's bytes with no bound, and closes nothing

**Source:** the runs of T-062 on 2026-10-31
(`PodUtils/podssh:crates/podssh-relay/tests/live_backpressure.rs`; `.github/workflows/relay-live.yml`, run
41157016178).
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A forward client that reads slowly makes the relay hold the bytes that come for it, with no
bound short of the session byte cap (64 MiB). The relay's document closes such a session at
2 MiB (`1013 client receive backlog`), and the reverse road's at 1 MiB (`1011 relay
backpressure`); neither closed. Inferred: a Worker's memory has a limit, so a few such sessions
in one isolate could end it, and with it each session that it carries. Whether the drops of
T-255 come from this is not known.

## Premise

Measured on 2026-10-31 by T-062, twice from a cloud container and once from GitHub's network:
through the relay's own loop, a pair's node gave the relay each of 48 MiB within 15 s, while the
outer forward client read 16 KiB/s. After 90 s the client had read 1.46 MB, and no Close had
come; 48.9 MB that it had not read had left the node, and the relay or its edge held them
(`docs/STATUS.md`, "The relay"). Read: the forward codes in `docs/relay.md:822` (2 MiB queued),
and the reverse row of the pinned contract
(`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:185`, 1 MiB). The forward check
reads `bufferedAmount`, which Workers may not supply (`docs/relay.md`, "Backpressure").

## Approach

1. The relay's operator finds where the bytes wait: the forward road's Worker, the reverse road's
   object, or the edge between the relay's egress and its own front, from a count of what each
   socket queued.
2. The relay bounds them: it stops reading the target, or the node's socket, while its limit
   waits for the client, or it closes with the documented code once the limit is passed; its
   contract says which.
3. podssh's side is done (T-062): an SSH session puts at most its window of 512 KiB at the relay,
   and podssh names a `1013`, says what makes it, and does not try again.
4. When the contract changes, run the Prove from here and in `relay-live.yml`, and record it.

## Decision

- 2026-11-03. The role's writes already waited for their reader, so no queue of its own grew; but
  the kernel grew the role's send buffer toward its limit (4 MiB on Linux), and a slow client then
  held about 5 MB of the host for its session (measured below). Each socket that the role accepts
  or dials now holds at most 128 KiB not yet sent (`TCP_NOTSENT_LOWAT`, Linux and Android), and
  TCP keeps the bytes in flight, so a fast reader's rate is not capped. Lost: a fixed send buffer
  (512 KiB caps a reader 100 ms away at 5 MB/s); a queue of 2 MiB that closes with `1013` (no
  queue forms to close on, and a Close would end a slow but live session that TCP slows); nothing
  (5 MB a slow session). The role's receive buffer from its target stays the kernel's (0.9 MB at
  most, measured): a fixed one caps a far target's rate.
- macOS and Windows keep their kernels' buffers: libc names the option for Linux and Android
  alone, and a constant of podssh's own that no test here can check would be a guess. Lost: the
  same bound there.
- A raw forward stream (Approach, item 4): left as it is. podssh's pump reads 32 KiB, then writes,
  so a slow local reader slows the relay through TCP; with podssh's role the stream holds a few
  hundred KiB at most. Lost: a local queue that ends the stream at 2 MiB, which would end a slow but
  live stream to spare a deployment the memory that its own check should bound.
- No SSH case in the live test (Approach, item 3): the role's bound holds for each stream, SSH or
  raw, and podssh's window keeps an SSH session at 512 KiB at any relay (T-062). Lost: a second
  live case of 90 s, which would show no more of the default deployment than the raw one does.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features pair --test live_backpressure -- --ignored --nocapture   # the live relay
```

The slow run's verdict names a `1013`, or the bytes past the node stay under 16 MiB.

## Correction

2026-11-02 (the drafting agent). Until that day this entry was blocked, and its `## Blocker`
read, moved here as `cargo todo check` refuses a Blocker on an open entry:

> The relay's operator: the relay's queues are work of the relay project (`docs/decisions.md`,
> 2026-10-08: the relay stays separate). The evidence is in this entry and in
> `docs/relay-operator.md`.

Lifted on 2026-11-02 by Q63: see below.

The Premise holds. By Q63 (2026-11-02, `docs/decisions.md`; docs/mesh.md, section 4) the relay
is a role of podssh itself, so this entry is podssh's work. In podssh's relay role a write that
waits bounds each queue: the forward road's `1013` at 2 MiB (T-169), the reverse road's
`1011 relay backpressure` at 1 MiB (T-427), which a Worker of the default deployment cannot
give, as its forward check reads `bufferedAmount`.

The research on the client's side (2026-11-02) found podssh's own part of the exposure, which
Approach item 3 above calls done. The layer's window on the pair's road is its replay capacity,
4 MiB by default and up to 16 MiB (`PodUtils/podssh:crates/podssh-relay/src/session/replay.rs:18-20`), and a node
takes twice that before it calls a local side stalled
(`PodUtils/podssh:crates/podssh-relay/src/reverse/layered.rs:104-109`): above the contract's 1 MiB on the reverse
road (`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:185`). Its repair is T-443.
And a raw forward stream (`podssh proxy`, `pipe relay:`) has no bound of podssh's: the pump
reads 32 KiB, then writes (`crates/podssh-cli/src/pipe/pump.rs:4-6`).

The new Approach, in place of the one above:

1. podssh's relay role bounds each queue: it stops reading the target, or the node's socket,
   while a client's queue is full, and closes with the documented code once the bound is
   passed (`1013` on the forward road; `1011 relay backpressure` on the reverse road, the
   undelivered frame dropped). Its copy of the contract says which.
2. The stand-in gains a mode that keeps the contract's 1 MiB on the reverse road, so that a test
   sees the `1011` that the default deployment does not send.
3. `live_backpressure.rs` gains an SSH case: `podssh ssh` through the relay's loop with a slow
   reader; the bytes past the far end stay under 512 KiB for each channel.
4. The layer's window under the bound is T-443. A raw forward stream that drains into a local
   queue of the contract's 2 MiB, then ends with the contract's words, waits for a Decision in
   this entry; the alternative: leave it, and the relay keeps paying for it.
5. What `tcp.ssh.relay.ajam.dev` lacks here is no blocker: a note of docs/relay-operator.md
   (item 1).

The new Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features pair --test relay_serve_backpressure
cargo test -p podssh-relay --features pair --test live_backpressure -- --ignored --nocapture   # the live relay
```

Offline: through podssh's relay role on the loopback, the slow run of `live_backpressure.rs`
(48 MiB, a reader at 16 KiB/s) ends with the documented code, or the bytes past the node stay
under 2 MiB, on each road; the stand-in's new mode gives the reverse road's `1011` at 1 MiB.
Planted: the role's bound removed; the test fails. Live: the slow run against the default relay,
from a session's host and in `relay-live.yml`, recorded as a reading of that deployment; and
against `podssh relay serve` on a runner.

## Done

2026-11-03. podssh's relay role bounds what waits for a slow reader: each write waits for its
reader (T-169, T-427), and each socket that it accepts or dials holds at most 128 KiB not yet sent
(`crates/podssh-relay/src/serve/sockets.rs`, called by `podssh relay serve`'s accept and by the
forward road's dial).

- `cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_backpressure`: 3 passed
  (the bound, read back from the kernel, among them). A forward client read 16 KiB/s for 12 s through the role, from a target with 48 MiB to send:
  it read 228352 bytes, the target's socket took 606208, at most 377856 waited past the target,
  and no Close came. Before the bound, the same run left 4877312 bytes past the target: the role's
  send queue held 3697664, its receive queue 933888 and the target's 147297 (`/proc/net/tcp`
  during the run). The control at full speed carried 48 MiB and ended `1000 target closed`.
- The reverse road's bound, `1011 relay backpressure` at 1 MiB, is `relay_serve_reverse.rs`'s slow
  operator (T-427), and the stand-in's mode `strict:RATE` gives it (T-443): `--test
  relay_serve_reverse` 4 passed, `--test relay_serve_contract` 13, `--lib serve::` 34; `-p
  podssh-cli --test relay_serve` 14, `--test relay_serve_node` 5.
- Planted (`sh scripts/plant-each.sh --here t336-unsent-unbounded`, the bound not set): caught,
  5111808 bytes waited past the target.
- Live, from this session's host: `cargo test -p podssh-relay --features pair --test
  live_backpressure -- --ignored --nocapture`, passed (111 s). The control carried 8 MiB and ended
  `1000` at both levels; the slow client read 15.7 KiB/s for 90 s with no Close, and 48878136
  bytes more than it read had left the node: the default deployment still holds them, as on
  2026-10-31 (`docs/relay-operator.md`, item 1).
- `cargo clippy -p podssh-relay -p podssh-cli --all-targets -- -D warnings` and `cargo fmt --check`:
  clean.

Waits (Q88): the slow run against `podssh relay serve` on a runner, with a certificate of its own;
macOS and Windows keep their kernels' buffers (Decision).


# T-338: The relay's facts are read by their line, and only a push checks the live relay

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 4, and finding 1 for the
expiry of the relay's domain.
**Category:** chore
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The check of the relay's contract reads each fact at one line of the relay's document. A line
that the relay inserts above a fact, with the fact unchanged, turns the gate red, and so does a
relay that cannot be read for a minute; a beta needs the gate green. Only a push runs the live
check, and after `v1.0.0` pushes become rare, so a change of the contract could go unseen.
Nothing watches the expiry of the relay's domain, on which each road but `--direct` depends.

## Premise

- Read: the reader takes exactly the line that a fact names
  (`crates/podssh-probe/src/relay_facts.rs` lines 75-84 at `8263b2f`), and asserts each fact on
  that line alone, with no search (lines 161-168 there).
- Read: `crates/podssh-probe/facts/relay-facts.toml:32-73` holds six facts, each by its line of
  the pinned document: the node's path and the operator's
  (`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:23`, `:24`), "no subprotocol"
  (`:207`), binary frames (`:210`), the node's open timeout (`:190`) and the `1009` of a bad
  multiplex frame (`:182`); the relation reads `:182` too. Each fact stands under a heading of the
  document: "Exact addresses" (`:9`), "Reverse close codes" (`:160`) and "Protocol (for other
  clients)" (`:205`).
- Read: the job `checks` runs the live check, and fails on exit 1 (a changed fact) and on exit 2
  (a relay that cannot be read) alike (`.github/workflows/build.yml:248-278`);
  the gate's step `release` asks the binary and the script for one verdict, live (`:127-132`).
- Read: each of the eight build jobs of the release runs `podssh proxy github.com 22` through the
  live relay (`scripts/release-short.sh:137-143`, run at `.github/workflows/release.yml:153`, `:291`,
  `:362`, `:407` and `:510`; three of these run in a matrix of two). The audit counted seven
  jobs; the matrices give eight.
- Read: a beta needs the job `all` of the gate (`docs/decisions.md:92`). Citations of an older
  document of the relay were once off by 35 (`TODO/repo.md:2336-2339`).
- Read: no workflow checks the relay on a schedule: `relay-live.yml` runs by hand
  (`.github/workflows/relay-live.yml:14-23`), and `build.yml` on a push, a pull request or by hand
  (`.github/workflows/build.yml:10-14`).
- Read, by the audit through web.pkgforge.dev on 2026-10-31 (the registry's RDAP,
  https://pubapi.registry.google/rdap/domain/ajam.dev): `ajam.dev` expires on 2028-01-19, under
  Cloudflare's name servers, with no DNSSEC. No check reads the expiry. The relay's origin is the
  first key of the facts file (`crates/podssh-probe/facts/relay-facts.toml:1`).
- Inferred: a registrar that renews by itself keeps the date ahead; a lapse would stop each road
  but `--direct` for each user.

## Approach

1. Each fact of `relay-facts.toml` names its section, a heading of the relay's document, beside
   its `line`, which stays as a hint. The reader looks for the fact's text (`contains` or
   `pattern`) at the hint first, then in the whole section. Found at another line of its section:
   a pass, with a note that names the old line and the new one (`podssh relay spec` prints it, and
   `--json` gives it). Not in its section: a FAIL, as today. The relation's operands do the same.
2. The same in `scripts/check-relay-spec.py`; `scripts/relay-spec-agree.py` asks both for one
   verdict, with the notes.
3. Two plants: a document with one line inserted at its top passes, with a note for each fact; a
   document whose fact moved to another section fails. The plants of today still fail.
4. The live step of the gate tries an unreadable relay (exit 2) twice more, 60 s apart, before it
   fails; a changed fact (exit 1) fails at once.
5. A workflow `relay-watch.yml`, each day and by hand, with `contents: read` and `issues: write`:
   the live check; on exit 1 it opens one issue, titled with the pinned version and the facts that
   failed, unless an open issue has that title; on exit 2 three days in a row, one issue too. It
   mints no token.
6. In the same workflow, the domain of the facts file's origin: the `expiration` event of its
   RDAP record (the registry's RDAP server, then rdap.org as the fallback). It fails when the date
   is less than 90 days ahead; no answer is exit 2, never a pass.
7. `docs/relay.md` and `docs/development.md` name the watch, and what each exit means.

## Decision

The gate keeps the live check, as a relay that changed its contract must stop a release: a
second and a third try of exit 2 won over taking exit 2 out of the gate, which would let a beta
pass with the relay unread. A note for a moved line won over a silent pass, so that a session
moves the hints of the facts file by hand.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-probe --test relay_facts
python scripts/check-relay-spec.py --plant-moved-line      # exit 0, with a note for each fact
python scripts/check-relay-spec.py --plant-moved-section   # exit 1
gh workflow run relay-watch.yml
```

Planted: the search turned off, so that a fact is read at its line alone; the plant of the moved
line then fails. The check of the domain with a planted expiry 89 days ahead fails, and 91 days
ahead passes.

## Done

2026-10-31. A fact of the relay's document is read at its line, then in its
section, and a watch reads the relay and its domain each day:

- Each fact of `crates/podssh-probe/facts/relay-facts.toml`, and each operand
  of the relation, names its `section`, a heading of the relay's document by
  its first words ("Exact addresses", "Reverse close codes", "Protocol (for
  other clients)"); `line` stays as a hint. The reader looks at the hint
  first, then on each line of the section, which runs from its heading to the
  next heading of its level or above, a line in a fence of code being no
  heading (`crates/podssh-probe/src/relay_facts.rs`). Found at another line of
  its section: a pass, with a note; else a FAIL. `podssh relay spec` prints a
  `note FACT:` line for each, after the verdict.
- The same in `scripts/check-relay-spec.py`, the search in
  `scripts/relay_sections.py` (the script was at 451 lines); `--json` gives
  `moved`. `scripts/relay-spec-agree.py` asks both for one verdict on a copy
  with a line inserted at its top, and requires a note of each of the 7
  facts from both.
- Plants, each a test: a line at the top passes with one note for each fact
  (the relation's two operands in one), the node path's moved by one, to 24;
  the node path moved out of "Exact addresses" fails, though the document
  holds the same text under the reverse transport's heading; a fence whose
  line starts with `#` ends no section; the close codes' heading with another
  version still names its section. `cargo test -p podssh-probe`: 18 passed.
  Planted in the code, each failed the tests: the search turned off (3
  failed), no fences (1), the whole document in place of the section (3), the
  exact heading in place of its first words (3). `python
  scripts/check-relay-spec.py --plant-moved-line` exit 0 with 7 notes;
  `--plant-moved-section` exit 1; the three old plants exit 1; live, the
  same, and `relay-spec-agree.py` agreed on the pinned copy, the renamed
  path, the moved copy and the live relay (version 2026-10-03-r2, the pin).
- The live checks of CI try a relay that cannot be read (exit 2) twice more,
  60 s apart, and a changed fact fails at once: the job `checks`
  (`.github/workflows/build.yml`), with the two new plants, and the live
  comparison of `relay-spec-agree.py`. The step's function, against a
  stand-in that answered 2, 2, 0: passed on the third call; 2, 2, 2: failed
  with 2 after three; 1: failed at once.
- `.github/workflows/relay-watch.yml`, each day at 05:43 UTC and by hand
  (`contents: read`, `issues: write`, `actions: read` for the results of the
  runs before): the facts check, the domain's expiry, and the issues of
  `scripts/relay_watch.py`: a changed fact, titled with the pin and the facts;
  the document unread in three runs in a row; the domain within 90 days; its
  expiry unread in three runs in a row; each unless an open issue has its
  title. Its inputs `dry_run` and `plant` (`moved-section`, `unreadable`)
  prove each path with no issue. `python scripts/relay_watch.py --self-test`:
  8 cases passed; planted, two runs in a row in place of three, two failed.
- `scripts/check-domain.py`: the registry's RDAP server by IANA's bootstrap
  (`https://pubapi.registry.google/rdap/` for `.dev`), then rdap.org, for the
  shortest name under the origin's host that a server knows. On the record
  read through fetch.web.pkgforge.dev (`ajam.dev`, expiration
  2028-01-19T05:57:22.993Z): exit 0, 445 days ahead; `--plant-days 89` exit
  1, `90` and `91` exit 0; a record with no expiration exit 2. RDAP's servers
  are not a target of this session's tests: the script runs live in Actions.
- `docs/relay.md` and `docs/development.md` name the search, the notes, the
  retries, the watch and what each exit means.
- The watch by hand at `1d16bb4`, each with `dry_run`: plain (run
  41168076920), the live relay at the pin, 7 facts with no problem and no
  note, `ajam.dev` 445 days ahead by `https://pubapi.registry.google/rdap/`,
  its result kept, "nothing to open", green; `plant=moved-section` (run
  41168079191), it read the result before it and would open "relay-watch:
  the relay's document disagrees with the pin 2026-10-03-r2:
  reverse-node-path", kept no result, red; `plant=unreadable` (run
  41168085583), three tries 60 s apart, exit 2, "run 41168079191 kept no
  result", nothing to open after one unread run, red.


# T-342: The relay's limits are compiled in, and nothing compares them with `/relays.json`

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 7; GitHub #71 (Nemo-010,
2026-10-31), the fifth of its false statements, the comment of the facts file.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh holds the relay's limits as constants: the idle cut, the byte and time caps of a session,
and the frame cap of the forward road. If the relay raised its frame cap, the first larger frame
would end each session that receives one; if it lowered its byte cap, a copy would meet `1009` in
its middle. The facts file says that the frame cap is read from `/relays.json` and never compiled
in; the code compiles it in, and the live check never reads `/relays.json`.

## Premise

- Read: the idle cut (180 s), the byte cap (64 MiB), the time cap (12 h) and podssh's budgets
  under them (60 MiB, 11 h 30 min) are constants (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:33-64`);
  `PODSSH_SESSION_BUDGET` lowers the byte budget and never raises it (`:66-100`).
- Read: the frame decoder refuses a received frame over 262144 bytes
  (`PodUtils/podssh:crates/podssh-ws/src/frame.rs:30`, `:221-231`), and the session then ends with a Close 1002
  (`PodUtils/podssh:crates/podssh-ws/src/session.rs:347`); a message is at most 16 MiB (`:36`).
- Read: `crates/podssh-probe/facts/relay-facts.toml` line 14 at `deacafd` said "Read from /relays.json at startup,
  never compiled in" of that cap. `PodUtils/podssh:crates/podssh-ws/src/frame.rs:30` compiles it in, and
  `podssh-core` takes it from the facts file at compile time
  (`crates/podssh-core/src/irc/limits.rs:3-9`). The live check fetches `/llms-full.txt` and
  `/health` alone (`scripts/check-relay-spec.py:399-400`); `:196-197` reads the cap from the
  facts file.
- Read: podssh fetches `/relays.json` at a mint for its pool, and keeps `pool[].host` alone
  (`PodUtils/podssh:crates/podssh-relay/src/pool.rs:151-242`). `podssh relay info` reads its `limits`
  (`connect_timeout_ms`, `idle_timeout_ms`, `max_session_ms`, `max_session_bytes` and
  `max_frame_bytes`; `crates/podssh-cli/src/relay_diag_text.rs:116-129`), and a test asserts a
  stand-in's `max_frame_bytes` of 262144 (`crates/podssh-cli/tests/relay.rs:261`).
- Read: to a node, the resumable layer resumes after the relay's `1009` at the cap
  (`docs/relay.md:744-750`); a forward session has no layer.

## Approach

1. The pool's cache keeps the `limits` object of the same `/relays.json`, with the time it was
   read: nothing more is fetched.
2. The budgets take the smaller of the compiled-in value and the cached one: the byte budget keeps
   its 4 MiB under a smaller `max_session_bytes`, the time budget its 30 min under
   `max_session_ms`, and the keepalive stays under `idle_timeout_ms`. A value that does not parse,
   or 0, is passed over with a note in `-v`.
3. The receive cap takes the larger of 262144 and `max_frame_bytes`, and never more than 16 MiB;
   what podssh sends stays `FORWARD_SEND_PAYLOAD` (T-323).
4. The live check (`scripts/check-relay-spec.py`, and `podssh relay spec`) fetches
   `/relays.json?host=github.com&port=22` too, and compares its `limits` with the facts file, which
   then holds each limit; a change fails, as a fact of the document does.
5. The comment of the facts file, and the same words on `Facts::forward_max_frame_bytes`
   (`crates/podssh-probe/src/facts.rs:39-43`), say what the code does: the cap is compiled in, the
   live check compares it, and a cached value can only widen what podssh takes in and narrow what
   it spends.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib pool
cargo test -p podssh-ws --lib frame
python scripts/check-relay-spec.py
```

Tests: a cached `max_session_bytes` of 32 MiB gives a byte budget of 28 MiB, and 128 MiB leaves
60 MiB; a cached `max_frame_bytes` of 524288 lets a received frame of that size in, and 32 MiB
still stops at 16 MiB. Planted: the larger value taken for the budget; the first test fails.

## Correction

Approach item 2's note in `-v` for a value that does not parse is not given: such a value never
reaches the cache, as `pool::parse_limits` leaves out what is missing, not a whole number, or 0,
and `podssh relay info` shows what the relay says. The budgets read the limits that the opener
records for the run from the cache of its primary (`pool::set_in_use`), as the meter of a copy
knows its relay status alone, not the relay's name; before the first session of a run, the
compiled-in values hold. `crates/podssh-ws/src/session.rs` was at 497 lines: the Close's helpers
and `ForwardClose` move to `close.rs`, re-exported where they were. Approach items 4 and 5: the
limits are in `crates/podssh-probe/facts/relay-limits.toml`, beside `relay-facts.toml`, as both
readers of `relay-facts.toml` refuse a table that they do not know; `scripts/check-relay-limits.py`
reads them, not `check-relay-spec.py`, which was at 498 lines; and `podssh relay spec` does not read
`/relays.json`, as `podssh relay info` prints its limits and the script runs in CI on each push and
each day.

## Done

2026-10-31. The live check at `deacafd`'s tree: `python3 scripts/check-relay-limits.py`
read the five limits of the live `/relays.json?host=github.com&port=22` (10000, 180000, 43200000,
67108864, 262144), each the facts' and the compiled-in constants'; done here:

- `podssh_relay::pool::Limits` and `parse_limits`: the `limits` of the same `/relays.json` that
  gives the pool, kept in its cache (`#[serde(default)]`, so a cache of an older podssh reads);
  `cached_limits`; the opener records them for the run (`set_in_use`, `in_use`) and gives each
  session the cap of `podssh_ws::frame::receive_cap`.
- `relay::byte_budget_under`, `time_budget`, `idle_secs`: under a smaller limit with the same
  margin, never above the compiled-in value; `byte_budget`, the meter of a copy and the keepalive's
  warning read the run's limits.
- `podssh_ws::frame::decode_capped`, `client::next_event_capped` and
  `RelaySession::set_receive_cap`: a received frame up to the relay's `max_frame_bytes`, never
  under 262144 and never over 16 MiB.
- Tests: the limits read and cached, an old cache, and the budgets (32 MiB gives 28 MiB, 128 MiB
  leaves 60 MiB, 6 h gives 5 h 30 min, an idle cut of 90 s holds, of 300 s does not;
  `cargo test -p podssh-relay --lib pool`, 6 passed); a frame of 524288 bytes refused at the
  forward cap and taken at the relay's, one byte over 16 MiB refused (`cargo test -p podssh-ws
  --lib frame`, 1 passed). Planted, the larger value taken for the budget: the test failed.
  podssh-ws and podssh-relay with `quick` and `pair`, 555 passed; clippy clean.
- `crates/podssh-probe/facts/relay-limits.toml`, the five limits of 2026-10-31, and
  `scripts/check-relay-limits.py`: live, exit 0; `--plant max_frame_bytes=524288`, exit 1 naming
  it; a document with one limit, four named and exit 1; one with no `limits`, exit 2. CI's checks
  run it with three tries for a relay that cannot be read, and its plant; the daily watch runs
  it. A test of podssh-relay ties the compiled constants to the file
  (`relay::tests::the_compiled_limits_are_the_facts_of_the_relays_limits`; planted, a fact of
  524288, failed). The comment of `relay-facts.toml` and `docs/relay.md` say what the code does.
  podssh-probe and podssh-core, 158 passed.
- 2026-10-31, after the close: GitHub #71 found the same false words on
  `Facts::forward_max_frame_bytes` (`crates/podssh-probe/src/facts.rs:39-43`), "never compiled
  in"; they now say what the comment of the facts file says. `cargo test -p podssh-probe`, 18
  passed.


# T-346: Relay hosts outside the default domain from a signed `/relays.json`, and a list of deployments

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 1 (its first two proposals:
a signed `/relays.json`, and a default of several deployments).
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Each road of the release binaries but `--direct` reaches one relay deployment, on Cloudflare,
under one domain, `ajam.dev`. A release binary copied into a cage is not updated, and it takes no
relay host outside `ssh.relay.ajam.dev`. A lapse of the domain, an outage of Cloudflare, or a
proxy that blocks the name stops `ssh`, `proxy`, `cp`, `node` and `chat` for each user, and the
relay's operator has no way to move the binaries in the field to another deployment.

## Premise

- Read: the default host and the six seeds of the pool are names under `ssh.relay.ajam.dev`
  (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:13`; `PodUtils/podssh:crates/podssh-relay/src/pool.rs:25-34`), and a host of
  `/relays.json` outside the default's parent domain is dropped
  (`PodUtils/podssh:crates/podssh-relay/src/pool.rs:140-153`).
- Read: the relay is a Worker of Cloudflare
  (`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:5-7`); its pool names placements
  in regions of AWS, GCP and Azure, each a name of the same domain (`:30-68`). Inferred: each is a
  placement of the same Worker.
- Read: the pairs of the reverse road live on the control host alone
  (`PodUtils/podssh:crates/podssh-relay/src/pair.rs:1-4`; `docs/relay.md:927-932`). The audit cited
  `docs/relay.md:919-924`; the fact is at `:927-932`.
- Read: a release binary is uploaded or copied into its host, which cannot build it or download
  it (Q48, `docs/decisions.md:88`); a machine keeps one token for each deployment, and podssh
  "never sends a token to a deployment that did not mint it" (`docs/decisions.md:127`).
- Read, by the audit through web.pkgforge.dev on 2026-10-31
  (https://pubapi.registry.google/rdap/domain/ajam.dev): Cloudflare's name servers, no DNSSEC, an
  expiry on 2028-01-19.
- Inferred (the audit's reading, with no source kept): Cloudflare's outages of 2025-11-18 and
  2025-12-05 reached its whole network.
- Read: T-169 is a relay that its users host; no entry covers a second deployment of the
  operator's.

## Approach

podssh's side:

1. A signed document: the relay serves `/relays.json` with a detached Ed25519 signature over its
   exact bytes (in a header, or at `/relays.json.sig`; podssh reads both), and the document holds
   a `serial` and a `not_after`. The relay's operator chooses the form; this entry follows it.
2. Two public keys are compiled in, the current one and the next, each by its id; the private
   keys stay offline with the relay's operator.
3. podssh checks the signature before it uses any host of the document. A host outside the parent
   domain comes only from a signed document whose `not_after` is ahead and whose `serial` is not
   below the cached one; an unsigned or a badly signed document keeps today's rule. Each host
   still meets TLS on its own name.
4. The default becomes a list of deployments: today's first, then those that the signed document
   names. A token is minted at each deployment and sent to no other (T-057), and the hosts are
   tried in the ways of Q10 (`docs/decisions.md:106`).
5. The cache keeps the signed document and its signature, so that a binary keeps the other
   deployments when the old domain is gone.
6. `podssh relay status` and doctor name each deployment, and whether its pool was signed.

The relay's side is item 14 of `docs/relay-operator.md`: the keys, the signed document, and a
second deployment on another provider and under another domain.

## Decision

The operator's ruling of 2026-10-31 (Q49, `docs/decisions.md`): a binary may use relays outside `ssh.relay.ajam.dev` when they are compatible, and a token goes only to the deployment that minted it. Relays that their users bring (Azathothas/podssh#60) and `podssh update` (T-375) make the signed list less pressing: when this entry is taken up, its Approach is read again against them, and a signature of the document stays the relay's operator's (`docs/relay-operator.md`, item 14).

2026-11-04, the drafting agent: the calls of the draft, each weighed against `SECURITY.md` (the
relay sees the target and the volume, TLS is checked by name, a token goes only to its
deployment). The Correction below gives the Approach that they make.

- **One form, one verifier: an Ed25519 key's signature, in podssh-relay.** A list is signed by
  an Ed25519 key, the role's own or the operator's, and checked by `ed25519-dalek`'s strict
  verification, which the crate has already for the keys of the ends (T-087): pure Rust, no
  C, in the pool's own crate. Lost: Sigstore with a workflow's identity (the Correction of
  2026-11-02). Since Q63 the other deployments are podssh's own relay roles, on users' hosts,
  and a role has no workflow's OIDC token, so it could sign no list; the check of a bundle
  (x509, Fulcio's chain, Rekor's promise) is podssh-cli's, and the pool would take it as a
  function across crates for one caller; its fixture needs a run of a signing workflow, which
  no draft can make; and the default relay's Worker must serve the list in any form, which is
  the operator's change either way. Lost too: trust on first use of the key that a relay
  shows (a relay in the path, or a proxy that re-signs TLS with a CA in the trust store,
  would plant its own key, and the operator's next key could not be told from it), and trust
  by the TLS name of the host that served the list (today's trust, which a lapse of the domain
  hands to whoever takes the name over: the case of the Problem).
- **Where the signature goes: inside `/relays.json`, as its field `signed`.** `{"doc": TEXT,
  "key": HEX, "sig": BASE64}`: the document's exact text as a JSON string, so that no
  canonical form of JSON is needed and the signed bytes are the string's bytes; the key in
  64 hex digits; the signature of `podssh-relays/1`, a zero byte and the text, so that a
  signature of the key serves no other use of it (a key of a node signs the challenges of
  T-448 and the binding of the channel). An older client reads `pool` and `limits` as before.
  Lost: a header over the whole body (the body differs by request: `?host=&port=`, `egress`;
  the role would sign each answer, and a text that a request shapes; a proxy may drop a header;
  a static mirror cannot set one), and `/relays.json.sig` (a second request, a second
  connection in the background against rule 2 of `AGENTS.md`, and two fetches that a change
  between them sets apart).
- **The document's fields.** `podssh-relays` (the form, 1; another form is refused, so that a
  part that must not be skipped comes with a new form), `serial` (above 0), `issued` and
  `not_after` (seconds since 1970), and `deployments`: 1 to 16, each a `name` (as a member of a
  net is named) and 1 to 8 `hosts` (as `--relay-host` takes them); 8 KiB at most, so that the
  cache keeps 4 lists in one file under its bound of 64 KiB. Another field is ignored.
- **Which keys a binary trusts.** (1) `BUILT_IN`, compiled in by fingerprint: the keys of the
  default deployment's operator, none on 2026-11-04 (a question for the operator, in the
  report of the draft: two keys, the current and the next, kept offline). (2)
  `PODSSH_RELAY_KEYS` and the settings file's `RelayKeys` (each line adds), each key by its
  fingerprint or its hex; the settings file is already held to its owner, as it names relay
  hosts. (3) The key of each member of the net that this host holds with the role `relay`,
  while the document holds: the owner's signature vouches for it (Approach item 3). `none`
  in the variable trusts no key at all, those compiled in too: an off switch. A bad word of
  the variable or the file is 78, as each relay setting is.
- **How a token stays with the deployment that minted it.** `token::token_key` stays: a host
  outside the default's parent domain is cached under its own name (and port), so its token
  is minted there and sent nowhere else, and a host of the default's domain shares the
  default's, as before. The hosts of one deployment of a list do not share a token: a role's
  token is a secret of its run, and one more mint costs less than a token sent to the wrong
  host. A run with `PODSSH_RELAY_TOKEN` takes no other deployment, as that token is the
  default's.
- **What an unsigned or badly signed list does.** Today's rule: the pool keeps the hosts of the
  default's domain alone, nothing is kept, and a session says nothing (the refresh is in its
  background); `relay info` says why the list is not used. A list kept is checked again at
  each read, so a key no longer trusted, or a list past its end, stops counting at once; a
  kept list whose signature no longer verifies (a changed cache file) is no list.
- **The serial never goes back for a key**, also past a list's end, so that an old list
  cannot come back after a newer one ended. The role's serial is the time it signs, in
  seconds, and above its last when the clock went back during a run; a role started again
  with its clock behind signs below the serial that a client kept, which that client refuses
  until the clock passes it. Lost: a counter in a file of the role (one more file to keep,
  for what the clock gives).
- **A list's life**: a client refuses one whose `not_after` is more than 400 days after its
  `issued`, so that a key that leaked signs no list for ever; the role signs 90 days, and
  again each day, so that a cage that last refreshed months before the default's domain went
  still holds the other deployments. Lost: no bound, and a short life of days, which loses the
  other deployments in the very case of the Problem.
- **Their place in the default list**: after the default host and its three hosts of the
  pool, at most 4 hosts of other deployments, the first host of each deployment first; the
  record of failures (T-059) moves the default's hosts last once they fail, so the other
  deployments go first in an outage. A list that the user names takes none. Lost: before the
  pool (most sessions would leave the default while it works), and no bound (a hopeless run
  would grow long).
- **The role's key**: a key for this one job, `relay-list.key` in the cache or the file of
  `--list-key`, made when it is missing, and named by its fingerprint on the first line. The
  role signs the deployments of its flags alone: nothing of a request goes into the text, so
  the role is no oracle of signatures. It is given once to the role's documents, process-wide,
  as the net's documents are (`podssh_relay::e2e::net::install`), so that the places that build
  a `serve::Config` stay as they are. Lost: a field of `Config` (each harness changes).
- **Where a list is learned**: from the `/relays.json` that a run reads already, the pool's
  refresh in a session's background after a mint, with no request more, and `podssh relay
  info`, which keeps a list that holds. Lost: a request of its own, unasked (rule 2).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib pool
cargo test -p podssh-cli --test relay
```

With a test key: a signed document's host outside the domain is used; one changed byte, an old
`not_after`, a lower `serial` or an unknown id of a key keeps the parent domain alone. Planted:
the check of the signature skipped; the tests of the changed byte and of the unknown key fail.
Live, once the relay signs: `podssh relay status` names the second deployment.

## Correction

2026-11-02 (the drafting agent). Until that day this entry was blocked, and its `## Blocker`
read, moved here as `cargo todo check` refuses a Blocker on an open entry:

> The relay's operator (`docs/relay-operator.md`, item 14, which is optional for them): the form
> of the signed document (where the signature goes, its fields) and the public keys to compile
> in, or a word that no signed list comes. Read again against its Decision on 2026-10-31:
> `podssh update` (T-375, done) lets a binary in the field move to a release that names a new
> deployment wherever GitHub is reached, and a binary copied into a cage is copied again by its
> user; relays that their users bring are T-169's, which waits for the relay's operator too.
> podssh's side is then the check of item 3 and the list of item 4, against the form that the
> operator chose; written before that choice, it would follow a form that may not come.

Lifted on 2026-11-02 by Q63: see below.

The Premise holds at its lines. By Q63 (2026-11-02, `docs/decisions.md`; docs/mesh.md,
section 4) the relay is a role of podssh itself, so this entry is podssh's work, and the form of
the signed document is podssh's choice: the relays that users bring are podssh's own relay role
(T-169), and Q49 lets a binary use them. Two lists, each signed by a key that podssh's user or
podssh's release already trusts:

- For a net: the owner's signed document of the net (T-429) names the members that carry the
  relay role, with their hosts. A member takes a relay from it as it takes any member, and a
  token goes only to the deployment that minted it (Q49).
- For the public default: a `relays.json` of deployments, signed by a workflow of this
  repository with `cosign sign-blob --bundle`, and checked by the Sigstore verifier that
  `podssh update` already runs on `SHA256SUMS` (`crates/podssh-cli/src/update/mod.rs:321-324`,
  update/sigstore.rs (in `pod-release` of podcrates since `v0.77.0`)), its identity widened from the release workflow to
  that workflow and its ref. No private key to keep offline, no new cryptography, and an
  unattended session can publish a new list. The document holds a `serial`, a `not_after` and a
  fixed `format` inside the signed bytes.

This replaces Approach items 1 and 2 above (a detached Ed25519 signature by the relay's operator,
and two keys compiled in).

The new Approach, in place of the one above:

1. The public list as above, a release asset at a fixed URL of the repository, mirrored at the
   relay hosts, and cached with its bundle. The verifier moves where `pool.rs` can call it, or
   the pool takes it as a function from `podssh-cli`.
2. Items 3 to 6 above hold: a host outside the parent domain only from a signed document whose
   `not_after` is ahead and whose `serial` is not below the cached one; a token only to the
   deployment that minted it; the cache; `podssh relay status` and `doctor` name each deployment,
   and whether its list was signed.
3. A net's relays come from its signed document (T-429), under the same rules.
4. A second deployment of the public default, on another provider and under another domain, is
   no blocker: a note of docs/relay-operator.md (item 14); podssh's relay role on a host of the
   operator's can be it.

The new Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib pool
cargo test -p podssh-cli --test relay
```

Offline: a list and the bundle that a run of the signing workflow made with cosign, software
that podssh did not write, kept as a fixture as the tests of `podssh update` keep a release's
(`crates/podssh-cli/tests/update.rs`): its host outside the domain is used; one changed byte, an
old `not_after`, a lower `serial`, or another workflow's identity keeps the parent domain alone.
Planted: the check skipped; the test of the changed byte fails. Live: the workflow signs a list
that names `podssh relay serve` on a runner, and `podssh relay status` names it.

2026-11-04 (the drafting agent). The Premise holds at its lines, read again at `1ca77a1`: the
default host and the six seeds are names under `ssh.relay.ajam.dev`, a host of `/relays.json`
outside the default's parent domain is dropped, and `token::token_key` keeps a token for each
deployment, a host outside the default's domain under its own name and port. The Sigstore
form of the Correction of 2026-11-02 is replaced by an Ed25519 key's signature, as the
Decision of 2026-11-04 says: since Q63 the other deployments are podssh's own relay roles,
which no workflow signs for, and a bundle's verifier is podssh-cli's. This replaces items 1
and 3 of the Approach of 2026-11-02; its items 2 and 4 hold.

The Approach, in place of both above:

1. The form (`crates/podssh-relay/src/pool/signed.rs`): `/relays.json` carries `signed`,
   `{doc, key, sig}`, the document's exact text, its Ed25519 key and the key's signature of
   `podssh-relays/1`, a zero byte and the text; the document holds `podssh-relays` (1), a
   `serial`, `issued`, `not_after` and its `deployments`, each a name and its hosts.
2. The keys trusted: those compiled in (`BUILT_IN`, the default deployment's operator's),
   `PODSSH_RELAY_KEYS`, the settings file's `RelayKeys`, and each member of the net that
   carries the role `relay`; `none` trusts no key.
3. The check: a trusted key, its signature of the exact text, the form, a `not_after` ahead
   and a life of 400 days at most, and a serial not below the list kept of its key
   (`crates/podssh-relay/src/pool/kept.rs`); else today's rule, the parent domain alone.
4. The list of deployments: the default host and three hosts of its pool, then at most four
   hosts of the other deployments, each minting a token of its own; none for a list that the
   user names, nor with `PODSSH_RELAY_TOKEN`.
5. The cache: `relay-deployments.json`, the newest list of each key, checked again at each
   read; a list is learned from the pool's refresh after a mint and from `relay info`.
6. The words: `relay info` (the first host's list, kept when it holds), `relay status` and
   `status` (each deployment of the list, and whether its list was signed), `doctor` (a line
   `deployments`).
7. The role: `podssh relay serve --deployment NAME=HOSTS [--list-key FILE]` signs its list
   with a key of its own, and again each day, its fingerprint on its first line.
8. A second deployment of the public default, and its keys, stay the operator's
   (`docs/relay-operator.md`, item 14): no entry waits for them.

The Prove above holds, with the tests of the form, the cache and the role, and of the settings
file's keyword:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib pool
cargo test -p podssh-cli --test relay
cargo test -p podssh-cli --lib settings
```

With test keys made in the tests: a list of a trusted key names a host outside the domain,
which the default list takes; one changed byte (of the text, of the signature, of the cache
file), an old `not_after`, a lower `serial`, a key that is not trusted, and
`PODSSH_RELAY_KEYS=none` keep the parent domain alone. A list that OpenSSL signed, software
that podssh did not write, is taken, and refused once a byte changed. Against podssh's relay
role on the loopback: `relay info` keeps a trusted list, `status` lists its host, `relay
status` names the deployment as signed, and `ssh` reaches the test's server through that host,
which mints its own token; an untrusted key's list is not used. Planted: each check skipped
(the plants `t346-*` of `scripts/plants/`). Live: a role on a runner signs a list, and a client
that trusts its key reaches a server through it (waits, as Q88 lets a live run wait).

## Done

2026-11-04, drafted (`363fcc1`), merged and measured by the main session the same day, with no change
to the draft's code; the draft's change of form, from the Correction's Sigstore bundle to an Ed25519
signature that podssh's relay role makes itself, is kept: it changes no policy of
`docs/decisions.md`, a role has no workflow identity to sign with, and a test makes its own key.
The net's document does not name a relay member's hosts yet, so a client learns a role's list from
`relay info --relay-host` or a refresh of the pool that reaches it: T-617. The form, the check
and the cache in `crates/podssh-relay/src/pool/signed.rs` and `crates/podssh-relay/src/pool/kept.rs`,
the default list's other deployments (`relay::with_others`), the role's signed list
(`crates/podssh-relay/src/serve/docs.rs`, `crates/podssh-cli/src/relay_serve/list.rs`), the
keys and the words of the binary (`crates/podssh-cli/src/relay_deployments.rs`), `RelayKeys`,
the manual, `docs/relay.md`, `docs/relay-operator.md` (item 14), `docs/cli.md` and
`SECURITY.md`.

- `cargo test -p podssh-relay --lib pool`: 21 passed (the tests of `pool::signed::tests`, 11,
  and `relay::tests::the_pool_then_other_deployments_follow_the_default_host`, with the pool's
  own).
- `cargo test -p podssh-cli --test relay`: 14 passed, the two below ran and skipped nothing
  (`relay_signed::a_role_s_signed_list_names_a_deployment_outside_the_domain` and
  `relay_signed::a_list_that_openssl_signed_is_taken`, with the file's others).
- The CLI's whole `--lib`: 842 passed, `settings` (`RelayKeys` adds up, and a bad key names its
  line) and `man::` (the manual's notes, variables and flags) among them; `--test man_flag_parity`
  6, `--test flag_table` 9; `cargo test -p podssh-relay --features serve --lib serve::docs`: 3.
- Planted (`sh scripts/plant-each.sh --here t346-signature-skipped t346-key-untrusted
  t346-ended-kept t346-serial-back t346-token-given t346-named-joined t346-role-unsigned`):
  7 caught, each by the test that its plant names.
- clippy with `-D warnings` of `podssh-cli --all-targets` and of `podssh-relay --all-targets`, with
  no feature and with `serve,plain-ws,quick,pair,grant,piping,code`: clean; rustfmt: clean.
- Waits: the live run of a role on a runner (Q88), and the keys of the default deployment's
  operator, which `BUILT_IN` takes with a release (`docs/relay-operator.md`, item 14).
- 2026-11-04, after the gate of `537a156` (run 41784978197, the job `gate (libs)`): its tests
  left their cache directories in the temporary directory, which the gate refuses (T-272); each
  test's directories now go when the test ends. `cargo test -p podssh-relay`: no new
  `podssh-*` in the temporary directory, `pool::signed` 11 passed.

# T-407: A relay's Retry-After reaches a line as it came, with its terminal controls

**Source:** the draft of T-401 (2026-11-01), which made the quick tunnel's API text one line and
found the relay's own header of 429 not so.
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A relay that answers a mint or a pair with 429 gives a Retry-After, which podssh prints in its
line of the refusal as the header came: ESC, BEL and the rest of a terminal's controls included,
and of any length. A relay, or a proxy on the way, can so write to the user's terminal.

## Premise

- Read: `PodUtils/podssh:crates/podssh-relay/src/token.rs:210` and `PodUtils/podssh:crates/podssh-relay/src/pair.rs:276` took
  `response.header("retry-after")` as it was, and the lines of `TokenError::RateLimited` and
  `PairError::RateLimited` print it.
- Read: the body of a refusal goes through `Response::body_text`, which `one_line` makes safe
  (`crates/podssh-ws/src/http.rs`).

## Approach

`Response::header_text(name, max)`, a header made safe and cut as `body_text` makes the body;
the two 429s take it, 64 characters at most.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test http
cargo test -p podssh-relay
```

## Correction

The test target `http` of `podssh-ws` moved to `pod-proxy` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-proxy --all-features` there runs it, with its names.

## Done

2026-11-01: `podssh_ws::http::Response::header_text` makes a header one line, with no control
character, cut to its length with an ellipsis; `body_text` shares its cut. The relay's 429 of a
mint (`token.rs`) and of a pair (`pair.rs`) take it, 64 characters at most. `cargo test -p
podssh-ws --test http`: passed, with the new
`a_header_shown_in_a_line_cannot_carry_terminal_controls` (ESC, BEL and a CSI out; the cut; an
absent header). Planted, `header_text` that returns the header as it came: that test failed.

# T-421: A client's lost link during a node's bulk closes the node's whole socket on the relay

**Source:** T-420 (2026-11-01): the stand-in, as strict as the live relay (T-412), closed the node's
socket with 1003 for a frame that was on its way when an operator's link was lost.
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

When the link of one operator ends with no Close (a client's network lost, a proxy's RST) while
the node sends that session's bytes, the frames that were on their way meet an id that the relay
forgot, and the relay closes the node's whole socket with `1003 unknown session id`: each other
session of the node is cut too, and resumes only where the layer carries it (T-409, T-410).

## Premise

- Measured on the live relay (T-410): a frame of the node for an id that the relay forgot closed
  the node's socket with 1003, forwarded to each operator.
- Read: the node learns of an operator's loss only from the relay's `close {id}`
  (`PodUtils/podssh:crates/podssh-relay/src/reverse/serve.rs`), so it cannot hold such a frame back.

## Approach

The relay drops a frame of the node for an id that it closed in the last few seconds, as a frame
in flight, and keeps 1003 for an id that it never gave or closed long before. podssh needs no
change: its node already drops what comes for a closed session.

## Decision

2026-11-03, the main session (each call with the alternatives that lost):

1. The offline case of the Correction's Prove is a suite of its own,
   `crates/podssh-cli/tests/node_cut.rs`, not a case of `node_moves`: two relays (podssh's role,
   the strict stand-in), each with two sessions and a proxy that cuts one, where `node_moves`
   keeps its one move. Lost: a case in `node_moves`, which would mix a move and a cut in one file.
2. The stand-in tells the node of a lost link a second late (its mode `lateclose:1`,
   `scripts/fake_reverse.py`), as a relay far from its node, so that the node's frames for that
   session come after the relay forgot it each time: with the close at once, the race came in one
   run of two here. Lost: the close at once, which leaves the check to chance; a larger bulk,
   which makes the race likelier and never sure.
3. The planted defect (the backoff again at the first connection after a fault) is caught by the
   node's line, `connecting again at once` after the `1003`, not by the stall alone: the backoff
   adds 0.5 s to 1.5 s, less than the margin of the 3 s bound on a loaded runner. The bound stays,
   as the Correction's Prove says.
4. The role's case makes no race of its own on purpose: the role's grace has its contract test
   (`crates/podssh-relay/tests/relay_serve_contract.rs`), which sends such a frame each time, and
   here the case says that no `1003` reached the node when the race came or not. Lost: a setting
   of the role to tell its nodes late, a surface of the binary for a test alone.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test node_live -- --ignored
```

From GitHub's network (`relay-live.yml` with `test=node_live`), a client's link cut during a bulk
download through a node: the node's other session goes on, and no 1003 reaches it.

## Correction

2026-11-02 (the drafting agent). Until that day this entry was blocked, and its `## Blocker`
read, moved here as `cargo todo check` refuses a Blocker on an open entry:

> The relay's operator (`docs/relay-operator.md`, item 19): a change of the relay.

Lifted on 2026-11-02 by Q63: see below.

The Premise holds: the node learns of an operator's loss only from the relay's `close {id}`. By
Q63 (2026-11-02, `docs/decisions.md`; docs/mesh.md, section 4) the relay is a role of podssh
itself, so the relay's change of the Approach above is podssh's, in its relay role's reverse road
(T-427): a frame of the node for an id that it closed in the last few seconds is dropped as one
in flight, and `1003` stays for an id that it never gave or closed long before. The stand-in
already tells the two apart (`scripts/fake_reverse.py:298-310`), with a grace of 2 s.

What the client does (the research of 2026-11-02 on the client's side), where the default
deployment still closes the socket: make the cut cheap. A 1003 is no exit since T-409, and the
operator's layer resumes since T-410; but the node's first connection again after a fault waits
`backoff(1)`, 0.5 s to 1.5 s (`crates/podssh-relay/src/reverse/node.rs`, line 255 at `d262613`), though a 1003 is no
overload. Since T-379 a resume can land on the iroh or the DERP road
(`crates/podssh-cli/src/ssh/roads.rs:1-14`). The sessions of `node --plain` end with the socket,
and nothing says so.

The new Approach, in place of the one above:

1. podssh's relay role (T-427): a grace of 2 s, the stand-in's, for an id that it closed; such a
   frame is dropped and counted under `-v`; `1003` for the rest.
2. The node: its first connection again after a socket that served, closed for a fault, goes at
   once (with T-255).
3. The manual says that a lost operator can end each `--plain` session of a node on the default
   relay, and names the layer.
4. What `tcp.ssh.relay.ajam.dev` lacks here is no blocker: a note of docs/relay-operator.md
   (item 19).

The new Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test node_moves
cargo test -p podssh-cli --test node_live -- --ignored
```

Offline (`node_moves`, a new case): two layered sessions through one node and podssh's relay
role; an RST of one operator's link (`scripts/fake-proxy.py`) during 32 MiB down: no 1003, and
the other session goes on with equal digests. Against the stand-in in its strict mode the 1003
comes, and the other session's longest stall is under 3 s. Planted: the backoff back at the
first connection again; the stall check fails. Live, from GitHub's network (`relay-live.yml`
with `test=node_live`), against `podssh relay serve` on the runner: the node's other session goes
on, and no 1003 reaches it.

## Done

2026-11-03. Items 1, 2 and 4 of the Correction's Approach were in place: the role's grace of 2 s
for a frame of a session that it closed (`IN_FLIGHT`, `crates/podssh-relay/src/serve/reverse/pairs.rs`,
dropped and counted, with its contract test), the node's first connection again at once after a
socket that served (T-255, `again_at_once`), and item 19 of `docs/relay-operator.md`. Done now:

- Item 3: the manual's note of the node (`crates/podssh-cli/src/man/notes_pair.rs`) says that on
  the default relay one operator's lost link can end each `--plain` session of the node, that
  `podssh relay serve` drops such a frame, that the layer resumes its sessions, and that the node
  connects again at once.
- The offline case of the Prove (`crates/podssh-cli/tests/node_cut.rs`, Decision 1): two sessions
  of the layer through one node, 24 MiB and 48 MiB down from the tests' SSH server; the first
  through `scripts/fake-proxy.py`, which resets its link with RST at 6 MiB, the second straight to
  the relay and in its middle then. Each ends with exit 0 and each byte (`0x5a` each), the cut
  resumes, and the second never waits 3 s. Against podssh's relay role: no `1003` reaches the node.
  Against the stand-in in its mode `lateclose:1` (Decision 2): the `1003` comes, and the node's
  line says `connecting again at once`. The harness lets a test that makes the race on purpose
  claim the stand-in's lines of an unknown id (`Session::claim_unknown_ids`), which fail each other
  test's end.

Measured, 2026-11-03, here:

- `cargo test -p podssh-cli --test node_cut`: 2 passed (with the harness's own, 3), five runs in a
  row; the longest wait of the session that went on: 0.38 s to 0.51 s through the role, 0.97 s to
  1.54 s through the stand-in, whose 1003 came in each run. Each run takes about 90 s.
- Planted (`sh scripts/plant-each.sh --here t421-backoff-after-a-fault`): caught, "the node went
  again at once: podssh node: lab: the relay closed the node for a fault of this node: 1003 unknown
  session id; connecting again in 1.1 s".
- `cargo test -p podssh-cli --test node_moves`: passed with the harness's change; the manual
  (`--lib man::` 40, `man_page`); `cargo clippy -p podssh-cli --all-targets -D warnings` and
  rustfmt: clean.

Waits: the Prove's live run from GitHub's network against `podssh relay serve` on the runner
(`relay-live.yml` with `test=node_live`, whose suite has no cut of an operator's link; with the
checks of the release, Q88).

# T-563: The relay's record forgets a host that opens, and one road's failure moves the host on each road

**Source:** GitHub #110 (a tester, 2026-11-02).
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A host that opens and dies within seconds is ordered as a host that has worked for a week, as
the record keeps failures alone and forgets each success; and a failure on one road demotes the
same host on each other road, as the record is keyed by the host alone.

## Premise

Read, at `1769d79`, in `crates/podssh-relay/src/failures.rs`:

- line 29 says "pub struct Records {", one map of hosts.
- line 35 says "pub struct Record {": a time and a reason, no success.
- line 82 says "self.hosts.remove(host);": an open forgets the host.

## Approach

1. `Record` keeps the time of the last open and a count of opens; an open clears the reason and
   keeps the host. An open whose session lasted under 300 s is a strike, and two in a row rest the
   host 300 s.
2. The key is the road and the host, so that one road's verdict stays on that road.
3. `order` puts a host that opened lately before one that merely did not fail; `recent` says
   "opened 4 s ago" beside "failed 30 s ago".
4. The cache file is the same, mode 0600; a file of an older podssh, with no new field, reads as
   now (each field defaults).

## Decision

Fields with defaults in the one cache file, so an older podssh and a newer one share it. Lost: a
second file, a new permission story for no gain.

Calls of the draft (2026-11-02, Q86), with what lost:

- **For the operator to confirm (Q86): a strike is a session that its host's side cut, not each
  short session.** Taken as the Approach wrote it, two runs of `git fetch` through `ProxyCommand
  podssh proxy`, a few seconds each, would rest a host that works. A cut is the relay's Close for
  its link to podssh (`ForwardClose::Client`: no Close, `client send failed`, `client receive
  backlog`) or a link that failed with no Close; the target's end, the client's own, the relay's
  limits (1001, 1009) and a close that the relay's table does not list are none, and break the
  row. Lost: each short session, which rests a host for a command that was short; the relay's
  limits as strikes, which would rest a host for a session that carried its 64 MiB.
- **For the operator to confirm (Q86): a host that opened goes first with no note**, and keeps
  its place while it opens, its last session not cut; the host before it in the list starts 2 s
  after it in `staggered`, so it costs no wait while the first answers. Lost: a note in each run,
  which `podssh proxy` as a `ProxyCommand` would print at each connection for as long as the host
  works; the list's order among the hosts that did not fail, which is the defect.
- The WebSocket road's hosts stay under `hosts`, each other road under `roads`, by its name: an
  older podssh reads the WebSocket road's entries as before and skips the rest; `at_ms` and
  `reason` are written always, a host that opened with `at_ms` 0, which an older podssh reads as
  a failure long ago and drops. Lost: one map keyed by `ROAD HOST`, which an older podssh would
  keep as hosts that never match and never clear. Each run that opens now writes the file once (a
  few hundred bytes), where a run wrote it only when a failure changed; two runs at once keep the
  last one's, and an entry lost costs one wait, as before.
- The end of a session is told by the stream that SSH holds, when SSH lets it go: the relay leg
  sets its end before its pipe ends, so the end is known then. This covers each command that
  reaches its first hop as `podssh ssh` does (`cp`, `each`, `job`, `run`, `sftp` and the others);
  `podssh proxy` and the relay's end of `podssh pipe` tell it at their own end; `podssh chat`,
  `podssh doctor` and the blocking facade record their opens alone. Lost: a hook in the task of the
  relay stream of `podssh-ssh`, a callback in a struct for no gain; a task that polls the status.
- Two strikes in a row rest the host 300 s from the last; the row lasts across the opens between
  the cuts, as they are what makes it a row, and goes with the entry (10 min with no open, no
  failure and no strike).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib failures
```

A host that opened is kept and ordered first; two short sessions rest it; a failure of the iroh
road leaves the WebSocket road's order alone; an older file reads. Planted: the open that removes
the host again, and the test of the order fails.

## Correction

2026-11-02 (the drafting agent). The record is keyed by the host alone, as the Premise says, but
at `1769d79` one road alone writes and reads it: `open`, the relay's forward road over WebSocket
(`PodUtils/podssh:crates/podssh-relay/src/open.rs:222-273`), which `ssh`, `proxy`, `pipe`, `chat`, `doctor` and
the blocking facade share; `status` and `doctor` read it. No other road (iroh, DERP, a node's
pair, the forwarders) orders its hosts by it, so a failure on one road moves no host on another
road yet: the key by road keeps it so once a second road records (T-563 makes the place for it),
and the Prove's iroh road is a road that the test names. The Approach stands, with the calls of
the Decision: a strike is a session that its host's side cut (the first call).

## Done

Drafted 2026-11-02 by a drafting agent, which built nothing; merged and measured by the main
session on 2026-11-03.

- `crates/podssh-relay/src/failures.rs`: `Record` keeps `opened_ms`, `opens`, `strikes` and
  `struck_ms` beside `at_ms` and `reason`, each with its default
  (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:53-71`); `Records` keeps the WebSocket road under `hosts`
  and each other road under `roads` (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:41-51`); an open clears
  the failure and keeps the host (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:167-190`); `Records::end`
  counts a cut within `SHORT` as a strike and breaks the row on each other end
  (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:192-211`), and `ended` keeps it in the cache; `order` puts
  a host that opened lately first and one that failed or rests last, with its note
  (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:231-255`); `recent` gives each road's hosts with what
  failed and what opened (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:268-284`). `open` names the
  WebSocket road (`PodUtils/podssh:crates/podssh-relay/src/open.rs:223`, `PodUtils/podssh:crates/podssh-relay/src/open.rs:268`).
- `crates/podssh-cli/src/relay_ends.rs`: what a cut is (`cut_by`, `cut`), and `Told`, the relay
  stream that tells the record how its session ended once SSH lets it go, which
  `crates/podssh-cli/src/ssh/transport.rs:244` spawns. `podssh proxy`
  (`crates/podssh-cli/src/proxy.rs:433`) and the relay's end of `podssh pipe` (`carry_opened`)
  tell it at their end (`crates/podssh-cli/src/pipe/relay.rs:233-235`).
- `podssh status`: `relay_failures` names the road, and `relay_opened` gives the hosts that opened
  lately (`crates/podssh-cli/src/status.rs:281-291`); `podssh doctor`'s line `failed relays` says
  each host tried last, and a line `opened relays` those tried first
  (`crates/podssh-cli/src/doctor/mod.rs:402-430`). THE RELAY in the manual
  (`crates/podssh-cli/src/man/facts/failed.rs:11-27`), `docs/relay.md` (step 5 of the selection) and
  `docs/cli.md` (`podssh status`).
- Tests: in `PodUtils/podssh:crates/podssh-relay/src/failures_tests.rs`, the five of T-059 on the road, the round
  that keeps the host that opened, and `a_host_that_opened_lately_is_tried_first`,
  `two_short_sessions_in_a_row_rest_the_host`,
  `a_failure_on_one_road_leaves_the_other_road_s_order_alone`,
  `the_recent_entries_say_both_what_failed_and_what_opened`,
  `an_older_file_reads_and_an_older_podssh_reads_this_one`; in `relay_ends`,
  `only_an_end_on_the_host_s_side_is_a_cut`. `cargo test -p podssh-relay --lib failures`:
  10 passed. `cargo test -p podssh-cli --lib relay_ends`: 1 passed. `cargo test -p podssh-cli
  --test status`: 5 passed (the line has a new key, which no test reads). The relay's suite with
  the gate's features (`pair,quick,derp,serve,piping`): 526 passed, 22 ignored; `--test proxy`,
  10; `--test pipe`, 10; `--test doctor`, 13; `--lib man`, 66.
- Planted, `PodUtils/podssh:scripts/plants/t563-open-forgets.patch` (the open that removes its host again): the
  test of the order must fail: `sh scripts/plant-each.sh --here t563-open-forgets`, caught. `PodUtils/podssh:scripts/plants/t059-faults-recorded.patch` is made
  again for the new `order`; its patch applies (`git apply --check`); its run (`ssh-faults`, the build image):
  through `plants.yml` on a runner.
- Waits for the checks of the release (T-251): the gate's `faults.recorded.*` of
  `scripts/interop-faults.sh` in the build image, whose second run now finds `relay-a.test`
  first, as it opened in the first run, and `relay-silent.test` last with its note: the gate's step `release` at the push.
- The merge: T-463 had changed the relay's end of a pipe (`carry_watched`, the clock of the idle
  warning) where the draft changed it too (`carry_for`, the record): one `carried` takes both the
  host and the clock, and `carry_watched` takes the opened session, so `podssh proxy` keeps both.
  The manual's THE RELAY grew `man/facts.rs` to 501 lines: its EXIT STATUS went to
  `man/facts/exit.rs`. `cargo todo remap` from the tree before the draft; rustfmt and clippy of
  `podssh-relay` (also with the gate's features) and `podssh-cli` with `-D warnings`, all targets:
  clean.
- `docs/STATUS.md`: a row in "Build, tests, CI".
- 2026-11-03, the gate at the push (`7abebd2`, run 41562803113, its step `release`): `interop:
  610 passed, 3 failed`, each later push the same. `faults.proxy_502.failover`,
  `faults.persist.reattach` and `faults.persist.tunnel` each list `relay-a.test` second, and the
  tests before them had opened it, so it went first as this entry wants: no 502 for the first
  host, and the kill ended a host that carried nothing (`exit 0`, no `connecting again`). The
  order is this entry's; the three tests lean on the list's order, so each takes an empty record
  of its own (`RC`, as `faults.failover_mode.one_mint` does) and asserts what it asserted. With
  the dry run's static binary of `3bb42ea` in the build image, `INTEROP_ONLY=faults sh
  scripts/interop.sh BIN` (this cloud session's host, twice): the three passed, 130 passed and 1
  failed, `faults.stuck_write`, which this host fails apart from this entry (T-598).

# T-593: The cache follows `HOME` into another user's home: root's node key goes under that user's `.cache`, which podssh can make root's own

**Source:** GitHub #118 (a tester's agent, 2026-11-02): run as root with `HOME` set to another
account's home, as containers and notebooks do, `podssh node` wrote its key under that home's
`.cache/podssh`, mode 0600 and owned by root; the line of the node's start named the path and
the fingerprint. It asks for the cache from the passwd entry of the uid, or `HOME` only when the
uid owns it. Read at `3bb42ea`.
**Category:** defect
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh's cache (the keys, the pins, the tokens, the logs of detached runs) goes to
`HOME/.cache/podssh` whoever owns `HOME`. Run as one user with the home of another, podssh puts
the first one's files in the second one's tree, which that user's tools take for their own; and
where that `.cache` is missing, podssh makes it, mode 0700 and owned by the running user, so the
home's owner can no longer use a cache of their own. A defect: the decision names "the user's
cache directory" (`docs/decisions.md:127`), and this one is another user's.

## Premise

- Read: the user's cache directory is `XDG_CACHE_HOME`, else `HOME/.cache`, and their owner is
  never read (`crates/podssh-relay/src/cache/dirs.rs` lines 67-74 at `3bb42ea`).
- Read: the cache's directory is made with each missing parent, mode 0700, and only the last one,
  `podssh`, is checked for its owner (`crates/podssh-relay/src/cache.rs` lines 389-398 at
  `3bb42ea`). Known: `std::fs::DirBuilder` with `recursive(true)` gives its mode to each directory
  that it makes, so a missing `.cache` in the other home becomes the running user's, closed to its
  owner.
- Read: a key is looked for in each directory of the list before one is made
  (`PodUtils/podssh:crates/podssh-relay/src/identity/file.rs` lines 97-110 at `3bb42ea`): a list without that home
  would make a new key, a new identity, for a node whose operators pinned the old one.
- Read: the tokens' row of the decisions names "the user's cache directory, the user's runtime
  directory, the temporary directory, the working directory" (`docs/decisions.md:127`); Q68 reads
  the effective uid's entry of `/etc/passwd` as a file, for the login name
  (`docs/decisions.md:67`, T-500).

## Approach

1. On Unix, `XDG_CACHE_HOME` and `HOME/.cache` are the user's cache only when the nearest of their
   directories that exists (the directory, else its parent, else `HOME`) belongs to the effective
   uid. Else the home of the effective uid's entry of `/etc/passwd` (read as a file, as T-500
   reads it), when the uid owns it, gives its `.cache` in their place; else the list goes on as
   now (the runtime directory, the temporary one, the working one).
2. No directory but `podssh` itself is made in another user's tree: a missing parent is made only
   under a directory that the uid owns.
3. A file that podssh kept in another user's home before stays where it is, and is read there (a
   key is an identity): a key, a pin or a token found there is used, and the run says once that it
   is in a directory of another user's home, and where to move it to keep it; podssh moves
   nothing.
4. `podssh status` and `doctor` name the cache's directory, and each one passed over with why.
5. The manual's FILES, `docs/architecture.md` (the cache), `docs/STATUS.md`.

## Decision

For the operator to confirm (Q86), a reading of "the user's cache directory" of the tokens' row:

- A home of another uid is not the user's; the passwd entry's home comes next, as OpenSSH finds
  `~/.ssh` by the passwd entry and not by `HOME` (Known). Lost: the passwd entry first, OpenSSH's
  rule, which would pass over a `HOME` that a user set to move podssh's files, as the tests and a
  cage with no passwd entry do; `/var/lib/podssh` or `/run` (the issue's other choice), places of
  the system that no package of podssh owns, after which the list already has the runtime and the
  temporary directories.
- A file there is read, never moved: a node keeps its identity under its operators' pins. Lost: a
  move, which puts a credential where the user did not look; and a refusal, which would stop a
  node that ran the day before.
- Windows keeps `LOCALAPPDATA` as it is: no report names a profile of another user there.

The draft's calls (2026-11-03), within that reading:

- The walk (Approach 1): each directory of the place that exists, from it up to `HOME` when the
  place is in it, else up to `/`, belongs to the uid or to root, as OpenSSH's StrictModes walks a
  key's path up to the home (its function `safe_path`, Known). Lost: the nearest
  existing directory alone, which keeps a `.cache` that an earlier run made root's in the other
  home, the very tree of #118; the uid alone, which passes over `/tmp` (the tests' `HOME`) and a
  home of root's that a service account has; a walk past the home, which passes over a home in a
  directory that another user shares.
- A missing directory above the cache's own is made only in a directory of the uid or of root
  (Approach 2 says the uid's): a user makes one in root's tree only where root lets everyone, as
  in `/tmp`. The cache's own directory is made in any directory that lets the uid in, as
  `PODSSH_CACHE_DIR` may name one. Lost: the uid's alone, which refuses `HOME=/tmp`.
- `XDG_CACHE_HOME` passed over, `HOME/.cache` is tried next, then the passwd entry's home; a home
  that names no other place guesses none. `XDG_RUNTIME_DIR` is walked too, as the XDG spec makes it
  the user's own: root with another user's runtime directory kept its files there as well. The
  temporary directory (shared by design, and tagged with the uid), the working directory (last, and
  where the user runs) and `PODSSH_CACHE_DIR` (the user's own choice) are not walked.
- The order of reading: the user's own places first, then each place passed over. podssh writes
  again in its own places a token, a pair that it renews and the pins; read first, the old copy
  would hide each. Lost: the old place at its own rank, which keeps the order of before when both
  hold a file of a name, and would never read a newer token or a renewed pair.
- What is read there: a key, the pins, a pair and a token, the files that are an identity or what
  an operator pinned. A new pin of pins found there goes into a copy of that file, with its lines,
  in the user's own cache, so no pin is lost and nothing more is written there. A refused token
  and a removed pair are also removed there, podssh's own files, so that they are not read again.
  The other files (the pool, the addresses, the record of failures, the logs and locks of detached
  runs, the sessions, the net's document, ACME's and Arti's state) are made again or come again,
  and are not read there.
- What is said: a node's start line on each road (the relay's, iroh's, DERP's, chat's) and the
  client's key (the channel's, the iroh road's) say once where a key read there is, why, and where
  to move it: into the user's own cache when there is one, else into a directory that
  `PODSSH_CACHE_DIR` names, as the runtime and temporary directories do not last. The library says
  nothing, as before; a token or pins read there are not said, and `status` (`cache.passed`) and
  `doctor` name the place.
- No passwd entry (a cage with no entry for the uid, `docker run --user N`): the list goes on with
  no user's cache, and the place passed over is still read. macOS reads `getpwuid_r` first, then
  the file, as T-500 does. `doctor` makes a directory to probe as the cache makes it, and removes
  each that it made, where before it made the parents with `create_dir_all` and left them.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --test cache
cargo test -p podssh-relay --lib cache::
```

New tests (Unix), with the owner of each directory given to the list by the test, so that they
run as any user: `a_home_of_another_uid_is_passed_over_for_the_passwd_home`,
`no_parent_is_made_in_another_user_s_home` and `a_key_kept_there_before_is_read_and_said`. In the
box (`scripts/test_in_box.sh`), as root with `HOME` of another account: the node's key goes to
root's own cache. Planted: `t593-owner-unchecked` (the owner not read): the first two tests fail.

## Correction

Approach item 5 names `docs/architecture.md` for the cache: its place is written in
`docs/relay.md` (the paragraph of T-243, `docs/relay.md:464-472`), and `docs/architecture.md` says
nothing of it. The draft writes `docs/relay.md`, and `SECURITY.md` (the cache in its user's own
tree).

## Done

2026-11-03, drafted by an agent and merged here, after T-586 and T-588.

- `crates/podssh-relay/src/cache/owner.rs` (Unix): the owner of each directory, a symbolic link
  its own owner's when that is neither root nor its target's; the walk of `foreign` up to the home
  (else `/`), the uid's or root's; `make_dirs`, which makes a directory above the cache's own only
  in a directory of the uid or of root; the home of the uid's entry in `/etc/passwd`, read as a
  file (16 MiB at most, as T-500), and on macOS `getpwuid_r` first. `Host` gives the tests the
  uid, the owners and the user database.
- `crates/podssh-relay/src/cache/dirs.rs`: `Places` (the directories written, the user's cache,
  each place passed over and why), `places`, `places_from`, `places_with`, `read_dirs` and
  `kept_note`; `candidate_dirs` is `places().dirs`. `crates/podssh-relay/src/cache.rs`:
  `make_private_dir` makes its parents by `make_dirs`; `load`, `peek` and `remove` of a token read
  the places passed over last; `make_dirs` for `doctor`. `identity/file.rs` (`load_split`),
  `identity/pins.rs` (`check_split`, and the copy of pins found in a place passed over) and
  `pair.rs` (`load`, `labels`, `remove`) read them too.
- The CLI: the note at each node's start line (`channel.rs`, `node_iroh.rs`, `node_derp.rs`,
  `chat/listen.rs`) and at the client's key (`channel.rs`, `ssh/iroh/dial.rs`,
  `ssh/iroh/race.rs`); `status`'s `cache.passed`; `doctor`'s line `token cache`, which names each
  place passed over, makes its probe's directories as the cache does and removes each that it
  made. The manual: FILES (the cache) and the notes of `status`. `docs/relay.md`, `SECURITY.md`,
  `docs/STATUS.md`. The manual's test of the cache's directories takes a directory of its run's
  name under the temporary directory, whose owner is read now.
- Tests: `cache::owner::tests` (4, the walk and the passwd file, with the owners given and no
  file touched) and, in `crates/podssh-relay/tests/cache_owner/mod.rs` of the target `cache`, the
  three named: `cargo test -p podssh-relay --test cache`, 21 passed, as root here (the merge
  repaired the tests' other uid, `me - 1` evaluated for uid 0, and clippy's
  `cloned_ref_to_slice_refs`); `--lib cache::`, 8 passed. `cargo test -p podssh-cli --test status`
  (its `cache.passed`), `--test doctor`, `man_page`, `flag_table` and the lib: 5, 13, 10, 9 and 657
  passed. clippy of `podssh-relay` (also with the gate's features) and `podssh-cli` (also with
  `--features iroh`), all targets, `-D warnings`, and rustfmt: clean. macOS's `getpwuid_r` and
  Windows: the gate's jobs at the push.
- Planted: `scripts/plants/t593-owner-unchecked.plant` (the owner never read, `git apply --check`
  passed on the draft), `sh scripts/plant-each.sh --here t593-owner-unchecked`: caught
  (`a_home_of_another_uid_is_passed_over_for_the_passwd_home` failed).
- Waits until podssh is stable (Q88): the box as root with `HOME` of another account
  (`scripts/test_in_box.sh`), the node's key in root's own cache.

# T-610: `relay info` shows the relay's `rank` and `score_ms`, which change with the edge that answered, as an order

**Source:** GitHub #125 (aerrand-agent, 2026-11-03): three calls of `podssh relay info --json`
two seconds apart, from one host through one proxy, were answered by the edges NRT, SIN and ARN;
each of the 37 hosts changed its `rank` and its `score_ms` between the first and the third, and
the pool came back in another order. Against a measured upgrade through each host, Spearman's rho
of `score_ms` was -0.371: the host of rank 0 took 1,030 ms, and the fastest (575 ms) was at
rank 22.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`relay info` prints the relay's pool in the relay's order, with a field named `rank`, which reads
as podssh's advice; the relay computes it from the edge that served that one request, as its own
`policy.note` says ("probe /health on each host and keep the fastest for your path"), so two calls
disagree, and neither is about this host's path.

## Premise

- Read: `podssh relay info` prints the relay document's `pool` with its `rank` and `score_ms`
  (`crates/podssh-cli/src/relay_diag_text.rs`), in the relay's order.

## Approach

1. Say what the numbers are: the relay's estimate from the edge that answered, named
   (`you.edge_colo`), not a measurement of this host; with `--json`, the relay's fields unchanged
   beside it.
2. The order that podssh advises is a measured one: `relay status`, which measures each host
   now, and a rank on demand (the research of the operator's relay archive proposes one); the
   text says so, and points to them.

## Prove

```sh
cargo test -p podssh-cli --test relay_info
```

Two documents of the stand-in relay, answered by two edges with opposite ranks: each text names its
edge and says that the rank is the relay's estimate from it; planted, the line dropped: the test
fails.

## Correction

- 2026-11-03: the Prove's test file `relay_info` does not exist: `relay info`'s test is
  `info_gives_the_pool_the_limits_and_the_url_for_a_target` in `crates/podssh-cli/tests/relay.rs`,
  against the stand-in relay, which answers from one edge. The two edges with opposite ranks are a
  unit test of the text, `crates/podssh-cli/src/relay_diag_text.rs`, which reads the relay's JSON
  alone.

## Done

2026-11-03:

- `crates/podssh-cli/src/relay_diag_text.rs`: the pool's line says "in the relay's order", and
  that the rank and the score are the relay's estimate from the edge that answered (named when the
  document names it), which changes with the edge, not a measure of this host's path; after the
  pool, a line names `podssh relay status` (the hosts that podssh tries) and `podssh ping
  --relay-host HOST` (one), which measure from this host. `pool_order`, for `--json`.
- `crates/podssh-cli/src/relay_diag.rs`: `relay info --json` keeps the relay's document unchanged
  under `info` and adds `pool_order`: `{"by": "relay", "edge": ..., "measured_here": false}`, null
  with no pool.
- The manual's note of `relay info` (`crates/podssh-cli/src/man/notes_relay.rs`) and
  `docs/cli.md` say the same.
- Tests: `the_pool_is_the_relays_order_from_the_edge_that_answered` (two documents from NRT and
  SIN with opposite ranks: each line names its edge, the line of the measures follows the pool,
  `pool_order` names the edge; no edge: "the edge that answered"); the stand-in's test of `relay
  info` reads the new lines and `pool_order`. `cargo test -p podssh-cli --lib`: 781 passed;
  `--test relay`: 11 passed; `--test man_page --test man_flag_parity`: 6 and 12 passed; clippy
  `--all-targets -D warnings`: clean.
- Planted (`scripts/plants/t610-pool-as-advice.plant`, the old line "pool, best first"): `sh
  scripts/plant-each.sh --here t610-pool-as-advice`, caught.
- An order that podssh measures and keeps is T-606's (`podssh relay rank`), and its use by the
  default list T-607's; once they are done, the line names the rank too.
- 2026-11-03, after: the gate's step `release` failed at `e0a2496` and `5f0165b` (runs 41694485243
  and 41698555205): the interop check `relay.info` (`scripts/interop-relay.sh`) still read the old
  line `pool, best first: 1 hosts`. It now reads the new line of the pool and the line of the
  measures from this host; its greps were run here on the lines of that run's log.


# T-605: A harness that measures the relay hosts and the roads through podssh's own binary, adapted from the operator's archive of relay research

**Source:** The operator, 2026-11-03: an archive of relay research that the operator's agent
produced (`ff-relay`, under 0BSD), and the words "we should copy/adapt some of the
scripts/measurement harness, after improving them to fit our needs better". Read by a drafting
agent the same day: `docs/research/relay-measurement.md`.
**Category:** measurement
**Milestone:** none
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

No repeatable measurement of podssh's relay hosts and roads exists. `podssh ping` measures the
default host and three alternates once, and `doctor` checks them; nothing measures each host of
the pool in rounds, keeps the figures as JSON, or runs by hand in GitHub Actions. The archive's
harness measures, but with a WebSocket client of its own, not podssh, and with defects that change
its results: cells that run at once and share one link, the dial counted in each rate, a Wisp
request never sent as Wisp, a proof of the write leg that holds for one kind of server, the proxy's
URL written into each result, and a download target that is no test target of `AGENTS.md`.

## Premise

- Read: `podssh ping` times the token, the dial, TLS and the upgrade of one host, then its
  WebSocket pings (`crates/podssh-cli/src/ping/relay.rs:113-191`), one host after another
  (`crates/podssh-cli/src/ping/mod.rs:178-183`), with `--json`.
- Read: `doctor`'s `forward` proves both legs by one of GitHub's published host keys
  (`crates/podssh-cli/src/doctor/relay_checks.rs:237-273`); `--quick` keeps the relay's sections and
  `--jobs 1` runs them one at a time (`crates/podssh-cli/src/flags/relay.rs:247-257`).
- Read: `podssh relay trace` asks the relay to dial a target and gives its own times
  (`crates/podssh-cli/src/relay_diag.rs:191-194`); `relay info` gives the pool
  (`crates/podssh-cli/src/relay_diag.rs:142-144`).
- Read: the archive's harness and its defects, each at its file
  (`docs/research/relay-measurement.md`, section 3); its license, 0BSD, as podssh's (`LICENSE`).
- Read: a session's test targets are the live relay, GitHub's SSH endpoint and the operator's
  server of `PODSSH_THROUGHPUT_SSH` (Q38), the forwarders of Q56 from GitHub Actions alone, short,
  and the Wisp demo server, short (`AGENTS.md`, section 4).

## Approach

1. `scripts/relay-measure.py`, with `scripts/relay_measure_lib.py` (the numbers and the rank) and
   `scripts/relay_measure_selftest.py` (offline, against a stand-in podssh), drafted with this
   entry: the stages `pool` (`ping --json --relay-host HOST --target T`), `trace` (`relay trace
   --json`), `forward` (`doctor --quick --json --jobs 1 --relay-host HOST`), `roads` (`doctor
   --quick --json` with a road's flags) and `dest` (`ping --json DEST`); one podssh at a time;
   rounds in a new random order from a seed that the result keeps; a limit on each run and a
   budget on the whole; one JSON result, and `--ci` for GitHub's step summary.
2. A workflow by hand only, .github/workflows/relay-measure.yml, from the draft in the report's
   section 7, with the pins of `forwarder-live.yml` (now of PodUtils/podcrates).
3. The stage `dest` in the workflow, with the operator's server of `PODSSH_THROUGHPUT_SSH` and its
   key from the repository's secrets, as the throughput run takes them; an input names it.
4. `docs/development.md`, "Live tests": the harness, its self-test and the workflow.
5. A short run from the session's host, then one of the workflow; the figures in
   `docs/STATUS.md`, and in the report what they say of its inferences (the 5 s of the resolver,
   with the CONNECT timed apart).

## Decision

- Each figure from podssh's binary, not from a client of the script's own: the archive's client
  measured what podssh does not do and broke what podssh does (Wisp's packets, binary bytes in
  text frames). Lost: the relays that podssh does not speak, which Q79 keeps unnamed in any case.
- One podssh at a time, with 250 ms between two: the archive's cells at once measured shares of
  one link. Lost: time; 37 hosts in 5 rounds take about 10 minutes.
- The write leg by `doctor`'s host key of GitHub, not by a KEXINIT after a version line, which a
  server that sends its KEXINIT unasked passes. Lost: a write leg to a target that is no SSH
  server, which podssh's sessions do not need.
- Python's standard library alone, as `scripts/capture-close.py`. Lost: nothing; the script
  speaks no protocol.
- The workflow is drafted in the report, not in `.github/`: the drafting agent's brief kept its
  changes to `docs/research/`, `TODO/` and `scripts/`.
- The drafting agent ran the offline self-test on 2026-11-03 (no network, no podssh): each check
  passed, and with `RELAY_MEASURE_PLANT=parallel` one failed, 7 runs overlapping. Each claim of
  what a stage measures through a real podssh is UNVERIFIED.

## Prove

```sh
python3 -I scripts/relay-measure.py --self-test
RELAY_MEASURE_PLANT=parallel python3 -I scripts/relay-measure.py --self-test   # must exit 1
export CARGO_BUILD_JOBS=4
cargo build -p podssh-cli --bin podssh
python3 -I scripts/relay-measure.py --podssh target/debug/podssh --stages pool,trace,forward \
    --hosts 4 --rounds 2 --out .work/relay-measure.json
gh workflow run relay-measure.yml --ref main -f hosts=all -f rounds=3
```

The self-test passes, and fails with the plant on two runs that overlap. The live run gives each of
four hosts two legs, two traces and GitHub's key, and its JSON holds no token, no proxy address and
no credential (a search of the file for each). The workflow passes and uploads its JSON.

## Correction

- 2026-11-03: step 3's Premise does not hold: no workflow takes the operator's server of
  `PODSSH_THROUGHPUT_SSH` or its key from the repository's secrets; the throughput run reads them
  from the operator's own environment (T-157). The workflow takes them from the secrets
  `PODSSH_THROUGHPUT_SSH` and `PODSSH_THROUGHPUT_KEY` when both are set, and leaves the stage out
  with a line when they are not. The stage itself is measured here against a throwaway sshd on
  the loopback by `--direct`, which needs no secret.

## Done

2026-11-03. The drafting agent's harness is merged (step 1 and the first half of step 5).

- `scripts/relay-measure.py`, `scripts/relay_measure_lib.py`, `scripts/relay_measure_selftest.py`:
  the harness as drafted. The live run below found that podssh's own leg names the proxy it went
  through (`"connect": "CONNECT through HOST:PORT"`, as `ping` tells its user), and that the
  harness kept that line in the result and printed it in the run's lines: 8 times in the result of
  4 hosts. The runner now reads each line of podssh with the proxy's URL, its host and port and
  its credentials replaced by "the proxy" (`lib.proxy_words`, `lib.scrub`), and the result is
  scrubbed once more before it is returned. The self-test's stand-in names its proxy as podssh
  does, in the leg and in a failure's line; two checks are new: the leg's line is kept with the
  proxy's words out, and the run's lines hold no proxy address.
- `python3 -I scripts/relay-measure.py --self-test`: each check passed;
  `RELAY_MEASURE_PLANT=parallel`: 1 failed, 7 overlaps, exit 1. With the stand-in that names its
  proxy and the harness unfixed: the check of the result failed.
- `scripts/plants/t605-proxy-in-lines.patch` and `.plant` (the runner's scrub left out):
  `sh scripts/plant-each.sh --here t605-proxy-in-lines`, caught (the check of the run's lines
  failed).
- Live, from the session's host through its proxy, 2026-11-03:
  `python3 -I scripts/relay-measure.py --podssh target/debug/podssh --stages pool,trace,forward
  --hosts 4 --rounds 2 --seed 605`: 22 runs of podssh, exit 0; each of 4 hosts opened 2 of 2, its
  trace answered, and GitHub's key came through it; open p50 335 ms (`tcp`), 538, 561 and 729 ms.
  The result holds no proxy address, no proxy URL, no JWT and no word `Bearer` (a search of the
  file for each); the run's lines hold no proxy address either.

Then, the same day (steps 2 to 4):

- `.github/workflows/relay-measure.yml` (new), by hand: the build, the self-test, then the stages
  of its inputs (`stages`, `hosts`, `rounds` from 1 to 20, `roads` separated by `;`), the JSON as
  an artifact and the rank in the step summary; `dest` with the two secrets, or left out with a
  line. Its shell, run here with its inputs set by hand: the arguments of each case, the key's
  file at 0600, and `rounds` of `abc` or `21` refused (2).
- The stage `dest` against a throwaway OpenSSH sshd on 127.0.0.1 with a throwaway key, by
  `--ping-road '--direct -p PORT'`, and the stage `roads` with `--relay-host
  tcp.ssh.relay.ajam.dev`: 3 runs of podssh, exit 0; the login 45 ms, 72.6 MiB/s down and
  158.0 MiB/s up on the loopback; the road's 33 checks, GitHub's key through the relay among
  them, ok but two that `--quick` leaves out (`unknown`). No proxy address in the result or the
  lines. The sshd and both keys are deleted.
- `docs/development.md`, "Live tests": the harness, its self-test, its stages and the workflow.

Step 5, the workflow (`relay-measure.yml` at `d629249`, run 41687172170, `hosts=all`, `rounds=2`,
stages `pool,trace,forward`): passed in 8 minutes with its build. The self-test passed on the
runner; 187 runs of podssh, none left out by the budget; each of the 37 hosts of the pool opened 2
of 2 and passed GitHub's key through it; the time to open, p50, went from 138 ms
(`tcp-mx-central-1`) and 187 ms (`tcp`) to 496 ms (`af-south-1`) and 988 ms (`ap-south-2`); the
ping, p50, from 25 to 296 ms. Within 50 ms the rank keeps the list's order, so `tcp` stays first
beside `tcp-mx-central-1`, as the tie rule says. The stage `dest` was not asked; the run says that
its secrets are not set. The JSON is the run's artifact.


# T-606: `podssh relay rank`: each relay host measured on demand, and the rank kept in the cache beside the record of failures

**Source:** The operator, 2026-11-03: "maybe even include it in podssh itself so it can rank relays
on demand and then use". The design is `docs/research/relay-measurement.md`, section 8.
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh tries the default host and the first three hosts of its pool, in the order of
`/relays.json`, and never measures the other hosts of the pool. That order is the one of the edge
that answered at the last refresh, and its score did not agree with measured latency. A user cannot
ask podssh which hosts are best from this host, and podssh keeps no measured time of a host. The
archive of 2026-11-03 found each of the 37 hosts working, so the choice of three is a choice among
working hosts, which a measurement can make.

## Premise

- Read: `PodUtils/podssh:crates/podssh-relay/src/relay.rs:105` says "pub const MAX_ALTERNATES: usize = 3;", and the
  default list is the default host, then the pool in its order
  (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:131-152`).
- Read: the alternates are the cached pool, in the order of `/relays.json`
  (`PodUtils/podssh:crates/podssh-relay/src/pool.rs:107-122`); `docs/relay.md:853-855` says that `/relays.json`
  ranks relays by the edge that answered, and that its `score_ms` did not agree with the measured
  latency.
- Read: `podssh ping`'s leg times the token, the dial, TLS and the upgrade of one host, and its
  WebSocket pings (`crates/podssh-cli/src/ping/relay.rs:113-191`), and `ping` runs the legs one after
  another (`crates/podssh-cli/src/ping/mod.rs:178-183`); the module is private to `ping`
  (`crates/podssh-cli/src/ping/mod.rs:11`).
- Read: the record of failures is a file of the cache, `PodUtils/podssh:crates/podssh-relay/src/failures.rs:27`
  says "pub const FILE: &str", and `order` keeps the list's order within each of its groups
  (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:231-255`).
- Read: the subcommands of `podssh relay` (`crates/podssh-cli/src/relay_cmd.rs:184-215`), and
  `--json` goes with `status`, `info` and `trace` alone (`crates/podssh-cli/src/relay_cmd.rs:138-141`).
- Read: rule 2 of `AGENTS.md`, section 5: one outbound connection, through `HTTPS_PROXY` when it is
  set; its exceptions name no measurement of hosts.
- Read in the archive (`docs/research/relay-measurement.md`, section 4): 37 of 37 pool hosts opened
  and carried a key exchange, one sample each, eight at a time, through one proxy.

## Approach

1. A module of `podssh-relay`, crates/podssh-relay/src/rank.rs, pure, its tests in a file of their
   own: a probe (opened, the time to open as the dial, TLS and the upgrade, the token's time left
   out, the pings' p50, why it failed in the record's words); a host's figures (tries, opens, p50
   and p95 by nearest rank); the order of the report's section 7 (the share of failed probes, then
   the p50, then the p95; a tie within 50 ms or 10 % keeps the order before, so that one run's
   noise moves no host); and the file `relay-rank.json` in the cache, by
   the cache's own functions (mode 0600): schema 1, when, the egress (the first 16 hexadecimal
   digits of the SHA-256 of `HTTPS_PROXY`'s host and port, or `direct`; no credential, no name),
   the target, and the hosts in order with their figures.
2. crates/podssh-cli/src/relay_rank.rs: `podssh relay rank [--rounds N] [--count N] [--target
   HOST:PORT] [--json] [--cached] [--forget]`, with `--relay-host`, `--relay-addr` and `--ca-file`.
   The hosts: the list of `--relay-host`, else the default host and each host of the cached pool,
   with `/relays.json` read once first when no pool is cached, as `relay info` reads it. Each round
   in a new random order; each probe by `ping`'s leg (`pub(crate)`), with the deployment's token,
   one mint at most; 250 ms between two probes; the whole run within 10 minutes, a host not probed
   by then named. A line for each probe on stderr, the rank on stdout; `--json`, one object.
3. Exit: 0 when a host opened; 69 when none did, and with `PODSSH_OFFLINE` before any connection;
   64 for a bad flag. `--cached` prints the rank kept, its age and whether its egress is this one,
   and `--forget` removes it; neither connects.
4. `podssh status` names the rank's age, its egress and its first host, with no connection.
5. The manual (`crates/podssh-cli/src/man/notes_relay.rs`, `crates/podssh-cli/src/flags/relay.rs`),
   `docs/relay.md` ("How podssh selects relay hosts", "Diagnostics") and `docs/cli.md`.

## Decision

- On demand, one host at a time: rule 2's one connection holds, as for `ping` over its hosts and
  `doctor` over each host's `/health`. Lost: probes at once, which are faster, need an exception of
  rule 2, and skew the rank as the archive's cells at once did (the report, section 3); a rank that
  podssh makes unasked, which waits for the operator (the report, section 8, item 4).
- The time to open as the measure: it is what the race decides on, it needs no server, it costs a
  few KiB, and the relay's dial of the target is in it, as in a session. Lost: throughput, which
  needs a server and up to 64 MiB a host; the WebSocket ping alone, as which part of the relay
  answers it is not known (a column of the rank, not its key).
- `github.com:22` by default, never a session's destination: `ping`'s rule, as OpenSSH's
  PerSourcePenalties would count the probes against the relay's shared address
  (`crates/podssh-cli/src/ping/relay.rs:1-8`). Lost: a rank to the user's own target, which
  `--target` gives for a target that the user owns.
- A rank holds 24 h, for the egress that measured it. Lost: the 7 days of the pool's cache, as a
  host's network changes sooner than a pool.
- A file of its own, beside `relay-failures.json`: the record changes at each run, an older podssh
  reads it, and the rank changes on demand. Lost: one file for both.
- With `--relay-host`, the hosts of any deployment, each with its own token (T-057): a net's own
  relays rank the same way once a net names them (T-435).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib rank
cargo test -p podssh-cli --test relay_rank
target/debug/podssh relay rank --rounds 3 --json
python3 -I scripts/relay-measure.py --podssh target/debug/podssh --stages pool --hosts all --rounds 3
```

Offline, against two stand-in relays of `scripts/fake-relay.py` (`normal`, and `slowopen:600`):
the rank puts the fast one first, keeps its file with mode 0600 and no token, names a host that
fails, and `--cached` reads it back with no connection; with `PODSSH_OFFLINE`, 69. Planted: the
order by the last probe in place of the median; the test of a host that is slow once in three
fails. Live (the live relay is the operator's own): the rank of the pool, and the harness's order
of the same hosts in the same hour (T-605); the first three of each in `docs/STATUS.md`.

## Correction

- 2026-11-03: a probe whose upgrade the relay answered is opened, even when its pings fail after
  it: the time to open is the measure, and the pings are a column. The first run of the test,
  with a target that closed each connection after its line, counted each such probe as failed
  (`a ping could not be sent: Broken pipe`); the probe now keeps the open and leaves the ping's
  figure out, with a unit test of it.
- The Prove's `scripts/fake-relay.py` modes run under the test harness's own CA
  (`throughput_harness::Cell::fake_relay_mode`), two cells on one CA; the target of the probes in
  the test is a listener of the test that greets with SSH's line and holds the connection, as
  GitHub's port does.

## Done

2026-11-03:

- `crates/podssh-relay/src/rank.rs` (new, pure but for its file) with `rank_tests.rs`: `Probe`,
  `Figures` by nearest rank, `before` and `order` (the share of failed probes, the p50, the p95,
  a tie within 50 ms or 10 % keeping the order given, the rule of `scripts/relay_measure_lib.py`),
  `egress` (16 hexadecimal digits of the SHA-256 of the proxy's host and port, or `direct`),
  `Rank` (`holds` 24 h for its egress, `first`), and `relay-rank.json` by the cache's own
  functions, mode 0600.
- `crates/podssh-cli/src/relay_rank.rs` (new) with `relay_rank_tests.rs`: `podssh relay rank
  [--rounds N] [--count N] [--target HOST:PORT] [--json] [--cached] [--forget]`; the hosts named,
  else the default host and each host of its pool, the pool read once first when none is cached;
  rounds in a new random order, 250 ms apart, within 10 minutes, each probe `ping`'s leg
  (`crate::ping::relay`, now `pub(crate)`); a line for each probe on stderr; the rank on stdout or
  as one object; 0 when a host opened, 69 when none did or with `PODSSH_OFFLINE`, 64 for a bad
  flag. `--cached` and `--forget` connect nowhere. `podssh status` gives `relay_rank`.
- `crates/podssh-cli/src/relay_cmd.rs`: `RelayArgs::from_matches` (moved from `tree.rs`, which
  was at its 500 lines), the fields of `rank`, `--json` with `rank`, the flags of `rank` refused
  with another subcommand (64), `rank NAME` refused (64); `flags/relay.rs`, `positionals.rs`, the
  manual's notes (`notes_relay.rs`, the note of `status` in `notes.rs`), `docs/cli.md` and
  `docs/relay.md`.
- Tests: `cargo test -p podssh-relay --lib rank`: 7 passed (a host slow once in three keeps its
  place by its median; failures, then the median, then the p95; a tie; the egress; a day; the
  file). `cargo test -p podssh-cli --lib`: 785 passed. `cargo test -p podssh-cli --test
  relay_rank`: against two stand-ins named slow first (`slowopen:600`, `normal`) and a port that
  answers nothing, the fast one first, the slow one second, the dead one last with its words; a
  line for each of the 9 probes; the file private, with no token; `--cached` and `--cached
  --json` offline; `status`'s `relay_rank`; `--forget`, then `--cached` 69 and `relay_rank` null;
  offline 69 and seven refusals 64 with nothing reached. `--test relay --test status --test
  man_page --test man_flag_parity --test flag_table`: passed. Clippy `--all-targets -D warnings`
  of both crates: clean.
- Planted (`PodUtils/podssh:scripts/plants/t606-rank-by-last-probe.plant`, the order by the last probe): `sh
  scripts/plant-each.sh --here t606-rank-by-last-probe`, caught.
- Live, from this cloud session through its proxy, 2026-11-03 (`podssh relay rank --rounds 1
  --count 3`): 37 of 37 hosts opened, `tcp-us-east-1` first at 447 ms, the default host 32nd at
  972 ms in that round; `--cached` and `status` read it back. In the same hour, the harness of
  T-605 (`--stages pool --hosts all --rounds 1`) put `tcp`, `tcp-mx-central-1` and
  `tcp-azure-westus2` first (455, 451 and 501 ms), and a second rank `tcp-mx-central-1`,
  `tcp-us-east-2` and `tcp-azure-westus2` (459, 447 and 554 ms): one round from a host through a
  proxy moves the first hosts within the tie, which is why the default is 3 rounds and why T-607
  reads a rank only as a preference.


# T-607: The default list of relay hosts takes the rank: the best three of the pool in the rank's order, and samples of each session's own race

**Source:** The operator, 2026-11-03 ("... so it can rank relays on demand and then use"). The design
is `docs/research/relay-measurement.md`, section 8, items 2 and 3.
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A rank that nothing reads changes nothing: the default list still takes the first three hosts of
`/relays.json`. And most users never run `podssh relay rank` (T-606), while each session's own race
times the hosts that it tries, and throws the times away.

## Premise

- Read: `crates/podssh-cli/src/relay_settings.rs:96`, where the default list took
  `pool::alternates` of the default host as `/relays.json` gave them: the one place where the default list
  takes its alternates, which `select_relays` puts after the default host
  (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:131-152`).
- Read: `open` loads the record and orders the list by it, then races the hosts
  (`PodUtils/podssh:crates/podssh-relay/src/open.rs:221-227`, `PodUtils/podssh:crates/podssh-relay/src/open.rs:258`); each host's
  attempt is `attempt` (`PodUtils/podssh:crates/podssh-relay/src/open.rs:330-348`); the file has 473 lines.
- Read: the race gives the attempt kept, those that opened and were dismissed, and those that
  stayed silent (`PodUtils/podssh:crates/podssh-relay/src/failover.rs:88-101`).
- Read: the record's `order` puts a host that opened lately first and one that failed or rests
  last, each group in the order of the list (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:231-255`), also
  for a list that the user named, whose order is a preference (`docs/relay.md:368-369`).
- Read: T-563's Done: the fault checks of the interop lean on the list's order, so each takes an
  empty record of its own.
- Read: the relay's keys of the settings file (`crates/podssh-cli/src/settings.rs:33-35`).
- Read: T-606 keeps the rank in `relay-rank.json`, with the egress that measured it.

## Approach

1. `podssh_relay::rank::alternates(primary, pool, now, egress)`: when a rank holds (under 24 h, of
   this egress), the hosts of the rank that opened, in its order, the default host among them at
   its place; else the pool ordered by the samples of item 2 where it has some; else the pool's
   order, as now. `relay_settings::relays_from` takes it, so the default list is the default host
   and the best three other hosts, in the rank's order (`select_relays` takes the order, and keeps
   the default host in the list).
2. Samples: `attempt` times its host from its start to the 101, the token's time left out; `open`
   gives the time of each attempt that opened, kept or dismissed, to `rank::seen`, which keeps the
   last 8 of each host, with when and the egress, in the rank's file. A failure gives no sample:
   the record keeps it. The code goes in the rank's module; `open.rs` gets the few lines of the
   call.
3. `PODSSH_RELAY_RANK=no`, and `RelayRank no` in the settings file, leave the rank and the samples
   out of the order (the samples are still kept); a list that the user named keeps its order, and
   the record still moves its hosts.
4. `podssh status`, and a line `relay rank` of `doctor` (its age, its egress, the list that it
   gives), say which order a run takes, and why.
5. The tests of failover, and the fault checks of `scripts/interop-faults.sh`, keep a cache of their
   own with no rank, as T-563's do.
6. The manual's THE RELAY, `docs/relay.md` (step 2 of the selection), `docs/cli.md`.

## Decision

- The default host stays in the default list, at its place in the rank. Lost: the four best hosts
  with no default (it is the deployment's control host, and the host that a report names; a rank
  goes stale in 24 h); the default host always first (the rank's gain is mostly the first host,
  which `staggered` keeps when it opens within 2 s).
- The rank orders the list, and the record moves hosts within it: a host that failed in the last
  10 minutes goes last whatever its rank. Lost: one score of both (a failure is an event and a rank
  a measure; T-563's order already says what a failure does).
- Samples of the race's own connections alone: they cost no connection, so rule 2 of `AGENTS.md`
  holds through the exception of the race between relay hosts. Lost: samples of each host of the
  pool, which need probes (T-606 on demand; unasked, the report's section 8, item 4).
- The samples order the list only where no rank holds. Lost: a mix of both, as a rank measures
  each host in rounds under one condition, and samples come from four hosts at most, each in its
  own run's conditions.
- A list that the user named keeps its order (`docs/relay.md`, step 5). Lost: the rank over it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib rank
cargo test -p podssh-relay --lib failures
cargo test -p podssh-cli --lib relay_settings
cargo test -p podssh-cli --test relay_rank
```

A rank that holds gives the default host and the best three others in its order; a rank of another
egress, or 25 h old, gives the pool's order; `PODSSH_RELAY_RANK=no` gives the pool's order; a host
that failed lately goes last over its rank; the samples order a pool where no rank holds (each of
these on `rank::alternates`, with a cache of the test's own). Against two stand-in relays
(`slowopen:600` and `normal`), a run of `podssh proxy --relay-failover parallel --relay-host
SLOW,FAST` keeps a sample of each, the slow one's 600 ms longer, and keeps their order, as the user
named it. Planted: `alternates` that ignores the egress; the test of a rank of another egress
fails. The fault checks of the interop: unchanged, in their run of the release (Q88).

## Correction

- The code is a module of its own, `podssh_relay::rank_list` (`alternates`, `placed`, `sample`,
  `keep`, `order_now`), not functions of `rank`: `rank.rs` is the measure and its file, and the
  order of a list is another concern. `rank::seen` is `rank_list::sample` (each attempt that
  opened, in `try_host`) and `rank_list::keep` (once after each race, in `open`).
- The samples order the pool of the default list's alternates (`relays_from`); only a rank moves
  the default host among them (`placed`, in `open`), as a sample comes from a run's own conditions.
  A sample is keyed by the host's name with its port when it is not 443 (`token::relay_name`), so
  that two stand-ins on one address keep their own.
- The doctor's line is the check `rank` of the relay section, ahead of the others: its word for
  the order (`rank`, `samples`, `pool` or `off`) and the list in that order. `podssh status`
  gives `relay_order`, the same word.
- Item 5 needs no change: the tests of failover and the fault checks already keep a cache of their
  own (T-563), so a rank of this machine never reaches them; and a rank places only the hosts that
  it names, which no stand-in is.

## Done

2026-11-03. The default list of relay hosts takes the rank that holds for this egress: the
default host and the best three other hosts of the pool, the default host at its place in the
rank, the record of failures still moving a host that failed lately to the end. Each race keeps
the time to open of each host that opened, the last 8 of each, with when and the egress, in the
rank's file; they order the pool where no rank holds, with no connection of their own. A named
list keeps its order. `PODSSH_RELAY_RANK=no` and `RelayRank no` give the pool's order;
`podssh status` gives `relay_order`, and `podssh doctor` a line `rank` with the list.

- `cargo test -p podssh-relay --lib rank`: 14 passed (7 of the rank, 7 of the list: a rank that
  holds, another egress, 25 h old, none and a named rank; the samples of this egress within a
  day; the default host at its place and a named list kept; a host that failed lately last over
  its rank; the last 8 samples; the switch).
- `cargo test -p podssh-relay --lib failures`: 11 passed. `cargo test -p podssh-cli --lib
  relay_settings`: 3 passed (`RelayRank no` alone turns it off). `cargo test -p podssh-cli
  --lib`: 795 passed.
- `cargo test -p podssh-cli --test relay_rank`: 4 passed. Against `slowopen:600` and `normal`,
  `podssh proxy --relay-failover parallel --relay-host SLOW,FAST` kept a sample of each, the
  slow one's at least 500 ms longer, of the egress `direct`, and no rank; `status` then says
  `samples`, and `off` with `PODSSH_RELAY_RANK=no`.
- The relay crate's whole suite, target by target since `open` changed: 68 targets, 576 passed,
  none failed. The tests of `doctor` (13), `doctor_jobs` (3), `status` (7), `settings` (5),
  `relay` (12) and the manual (21) passed.
- Planted: `sh scripts/plant-each.sh --here t607-egress-ignored` (`alternates` that ignores the
  egress): caught, the test of a rank of another egress failed.
- `cargo clippy -p podssh-relay -p podssh-cli --all-targets -- -D warnings`: clean.

Waits for the run of the release (Q88): the fault checks of the interop, unchanged.

# T-608: A rank that podssh makes unasked, in the background of a session, once a day for an egress

**Source:** The design of the rank (`docs/research/relay-measurement.md`, section 8, item 4),
after the operator's request of 2026-11-03.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Most users never run `podssh relay rank` (T-606), so its rank seldom holds, and the samples of
T-607 see the four hosts of the default list at most. A rank kept fresh with no request would put
the best hosts first for each user; but its probes are connections that the user did not ask for,
to hosts that the session does not use.

## Premise

- Read: `AGENTS.md:401-446`, rule 2: one outbound connection, and its four exceptions (a listener
  that the user asks for, the race between relay hosts, the split HTTP road of Q44, the quick
  tunnel's second connection of Q62); `docs/decisions.md:66` adds XHTTP's second connection (Q67).
  None covers a probe of a host that the session does not use.
- Read: the pool's refresh after a mint is a request of its own in the background
  (`PodUtils/podssh:crates/podssh-relay/src/open.rs:408-419`): one request to the host that minted, at most once in
  7 days.
- Read: the contract's `?dial=lazy` (`docs/relay.md:785-788`): the relay dials the target on the
  client's first byte, so a probe with it and no byte reaches no target.
- Read: Q83, the experience of a user first (`docs/decisions.md:50`), and Q73, `doctor`'s sections
  at once (`docs/decisions.md:60`).
- Read: T-606 ranks on demand and T-607 samples the race; neither probes a host unasked.

## Approach

As Q89 rules:

1. With `RelayRank auto` in the settings file or `PODSSH_RELAY_RANK=auto`, and never by default
   (Q89): when no rank holds for this egress, a session of `ssh` that has run 60 s probes the
   hosts of the pool in its own process, one at a time, one probe each 10 s at most, 8 hosts at
   most in a session, each with `?dial=lazy` and three WebSocket pings (a few KiB), and keeps what
   it measured as a rank whose source is `background`, which T-607 reads as it reads T-606's.
2. Never before the session opened, never during a race, never in `proxy` or `pipe` (the runs of a
   ProxyCommand are short and many), never with `PODSSH_OFFLINE`, and never past the session's
   end: a probe in flight then is dropped.
3. `doctor` and `podssh status` name the setting, and when the last background rank was made.
4. The manual and `docs/relay.md`; rule 2 of `AGENTS.md` names the exception, as Q89 words it.

## Decision

Q89 (the operator, 2026-11-03) rules: unasked only with `RelayRank auto`, in the bounds of the
Approach. Then: the probe with `?dial=lazy`, so that no target sees a connection
that sends it nothing, as `ping`'s rule asks (`crates/podssh-cli/src/ping/relay.rs:1-8`), and the
relay's dial is out of a background figure: a background rank orders by the client's leg alone,
and a rank of T-606 keeps the dial. Lost: the dial to `github.com:22` in each background probe,
which would make 8 short connections a day to GitHub's SSH port from each user.

The calls of the draft (2026-11-03), each with what lost:

- **Which sessions.** `podssh ssh` alone, in its session's loop (`tries`), and only a session that
  the relay's default list carried: not a list that the user named, whose order T-607 keeps, so
  a rank buys it nothing and its probes would go to hosts that the user did not name; not the
  direct road after the relay (T-363) nor a forwarder (T-370), which use no relay host. Lost:
  `proxy` and `pipe` (a ProxyCommand's runs are short and many, the Approach's item 2), `cp`,
  `each`, `job` and the other commands (short runs too, often many at once); each command.
- **Never beside a race.** `open` counts the races in progress (one guard at its start, in
  `podssh_relay::rank_auto`); a probe waits until none runs, and a race that starts while a probe
  runs drops it, its connection with it. Lost: the check before a probe alone (a race that starts
  during a probe would run beside it); a lock that a race waits on (a race never waits for a
  probe).
- **The session's end** aborts the task: a probe in flight is dropped and nothing of it is kept.
  Lost: a wait for the probe at the end (the session's end would wait up to a probe's bound).
- **Once a day.** Any rank that holds for this egress blocks a new run: `relay rank`'s, which the
  user asked for, one of named hosts (the file holds one rank, and podssh never puts an unasked
  one over an asked one), and a whole background rank. Lost: a background rank over an older
  `relay rank` that still holds (it would throw away what the user asked for).
- **A partial run keeps what it measured.** The rank is saved after each probe, and the hosts go in
  the pool's order, the default host first, so a partial rank orders the pool's first hosts, those
  that the default list tries, and the others keep the pool's order after them (T-607's order).
  The next session of the same day goes on with the hosts that the rank lacks, never one twice,
  8 in the day's rank in all; the rank's time stays its first probe's, so it holds 24 h from
  then. Lost: a partial rank that orders nothing until it is whole (a user whose sessions are
  short would wait for days, and the samples that it would leave in place mostly time the
  default host alone, as `staggered` seldom starts a second host); a new rank in each session
  (more than 8 hosts a day, against Q89); a rank only from a session that ran its whole plan
  (130 s at least, which few sessions reach).
- **Which 8 hosts.** The default host and the first 7 of its pool in `/relays.json`'s order (the
  seed while no pool is cached). Lost: each of the 37 (Q89 says 8); 8 at random (a rank of hosts
  that the default list may never take); the samples' order (they see the default list alone).
- **The probe** is `ping`'s leg with a query (`leg_with`, `?dial=lazy`), to `github.com:22`, three
  pings, with the deployment's cached token (the session's mint cached it). A relay that ignored
  `?dial=lazy` would dial GitHub's SSH port, as `ping` does, never the session's destination.
- **The source.** The rank keeps `source` (`relay rank`, or `background`; none in a file of before
  this entry, which `relay rank` made), `partial`, and `background_ms`, when the last background
  rank was made, kept across ranks as the samples are, so that `status` and `doctor` still say it
  after a `relay rank` replaced the rank. Lost: a file of its own (two ranks to choose between,
  where T-607 reads one).
- **The setting.** `RelayRank yes, no or auto`, and `PODSSH_RELAY_RANK=auto`; a variable that is
  set, and not empty, wins over the file, for the rank's order too (see the Correction). Lost: a
  key of its own (`RelayRankAuto yes`): two keys for one setting, where Q89 names `RelayRank auto`.
- **The test's pace.** `PODSSH_RELAY_RANK_PACE=DELAY_MS,GAP_MS`, read only where
  `cfg!(debug_assertions)` holds, the build of the tests, so that each release binary keeps 60 s
  and 10 s; the manual's ENVIRONMENT says that it is for tests only. Lost: a flag (a user could
  loosen Q89's bounds); a feature of the build (the integration test runs the binary that
  `cargo test` builds, with none); a paused clock (a process of the test has none).
- **The test.** A stand-in HTTP CONNECT proxy of the test's, in `HTTPS_PROXY`, carries each CONNECT
  of the default list to one stand-in relay (`scripts/fake-relay.py`, which now serves
  `?dial=lazy` in `scripts/fake_lazy.py` and writes a line for each connect with its query and
  its time, and for each end) with a certificate of the default relay host and its seed pool
  (`throughput_harness::default_relay`), trusted by `--ca-file`. The seed is the pool: the
  stand-in's `/relays.json` names only the host that asked, which is no alternate, so no pool file
  is needed. The test reads the stand-in's lines: each probe's start and end, its query, the
  session's own connect and end; then the rank's file and `status`. Lost: the live relay (a test
  stays offline, and Q89's probes on the operator's relay at each run); `--relay-host` (a named
  list makes no background rank, by the first call); podssh's own relay role in place of the
  stand-in (it serves `?dial=lazy` too, `crates/podssh-relay/src/serve/forward.rs`, but writes no
  line for each connect, which the test reads); a pool file in the test's cache (the seed gives 7
  hosts with none).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay_rank -- background
```

Against stand-in relays, with the session's delay and the gap between probes shortened for the
test: with `RelayRank auto`, the probes come one at a time, each with `?dial=lazy`, none before
the session opened and none after it ended; with the setting off, none. Planted: two probes at
once; the test of the overlap fails.

## Correction

- 2026-11-03: the Blocker is cleared. The operator ruled Q89 (`docs/decisions.md`): podssh ranks
  unasked only with `RelayRank auto`, at most once a day for each egress, 8 hosts, one probe each
  10 s at most, each with `?dial=lazy`. Item 1 no longer waits on a default.
- 2026-11-03, the draft: the Premise's lines moved before it was read. Rule 2 begins at
  `AGENTS.md:418`, and the rows of Q89 and Q90 came above the others: Q67 is at
  `docs/decisions.md:68`, Q83 at `docs/decisions.md:52` and Q73 at `docs/decisions.md:62`. Rule 2
  had four exceptions, and Q67's XHTTP is not among them; the draft adds Q89's as the fifth.
- The settings file's `RelayRank` took yes or no alone (`crates/podssh-cli/src/settings.rs`, its
  `relayrank`), and the file's `no` won over the variable (`crates/podssh-relay/src/rank_list.rs`,
  `enabled`), where the manual said that the file is below the variable: `RelayRank` takes auto
  now, and a variable that is set, and not empty, wins (a unit test of each).
- The Approach's "8 hosts at most in a session" is 8 hosts in a day's rank, over each session that
  adds to it, as Q89 words it ("at most once a day for each egress, 8 hosts"); a session makes 8
  probes at most too.
- The code is in two modules of their own: `podssh_relay::rank_auto` (the setting, the count of
  races, the pace, the plan and the rank that a probe adds to, with its tests in
  `rank_auto_tests.rs`) and `crates/podssh-cli/src/relay_rank_auto.rs` (the task, `status`'s
  value and `doctor`'s words); `open.rs` gets two lines, the session's loop three, and
  `doctor/relay_checks.rs` one. `podssh status` gives the rank's `source` and `partial`, and
  `relay_rank_auto`; `relay rank --cached` names a background rank.

## Done

2026-11-03, drafted (`be90ae1`), merged and built by the main session, which repaired one finding
of clippy (a `?`) and formatted two files. With
`RelayRank auto` or `PODSSH_RELAY_RANK=auto` alone, a session of `podssh ssh` that the default
list carries ranks the default host and its pool in its background when no rank holds for this
egress: 8 hosts in a day, the first probe after 60 s, then one each 10 s at most, none beside a
race, none past the session's end, each with `?dial=lazy` and three pings; the rank is kept after
each probe, source `background`, and the next session of the day goes on with a partial one.

- `crates/podssh-relay/src/rank_auto.rs` (new) with `rank_auto_tests.rs`: `asked_from` (the
  variable above the file, never by default), `pace` and `pace_of` (the variable in a build with
  debug assertions alone), `racing`, `calm` and `unless_a_race`, `hosts`, `plan` and
  `with_probe`. `rank.rs`: `source`, `partial` and `background_ms`. `rank_list.rs`:
  `enabled_from`, the variable above the file. `open.rs`: the guard of a race.
- `crates/podssh-cli/src/relay_rank_auto.rs` (new): `spawn`, the run, `status_value` and
  `doctor_line`; `ssh/mod.rs` spawns it after the relay opened the session and aborts it at its
  end; `ping/relay.rs`: `leg_with`; `relay_rank.rs`: the source in the rank, its JSON, `--cached`
  and `status`; `settings.rs` and `relay_settings.rs`: `RelayRank auto`; `status.rs`:
  `relay_rank_auto`; `doctor/relay_checks.rs`: its line `rank` with the setting and the last
  background rank's age.
- `scripts/fake-relay.py` and `scripts/fake_lazy.py` (new): `?dial=lazy`, and the lines
  `connect MS PATH`, `ended MS PATH`, `lazy closed MS` and `lazy dial MS`; the harness keeps the
  stand-in's events in a file, and `throughput_harness::default_relay` signs a certificate of the
  default relay's names.
- The manual (`man/notes_relay.rs`, `man/notes.rs`, `man/facts/roads.rs` with
  `PODSSH_RELAY_RANK_PACE` for tests only), `docs/relay.md`, `docs/cli.md`, and rule 2 of
  `AGENTS.md` with Q89's exception.
- `cargo test -p podssh-relay --lib rank`: 23 passed (`rank`, `rank_list` and `rank_auto`).
- `cargo test -p podssh-cli --lib -- relay_settings relay_rank`: 8 passed; `--lib man`: 79 passed
  (each variable read is documented); `--lib`: 815 passed.
- `cargo test -p podssh-cli --test relay_rank -- background`: 2 passed, nothing skipped (13 s):
  against one stand-in behind the test's proxy, with the waits at 400 ms and 1200 ms, the first
  session's probes, ended after three, each `?dial=lazy` and none dialed, one at a time, none
  after its end; a partial rank of the plan's first hosts, of the proxy's egress, that `status`
  and `relay rank --cached` name; the second session probes the hosts that it lacks and stops; a
  third makes none. Off by default, and with the file's `auto` under `PODSSH_RELAY_RANK=yes`: none.
- `--test relay_rank` 6 passed, `--test status` 7, `--test doctor` 13 (2 ignored), `--test
  settings` 5, `--test relay` 12, the manual's 21; with the stand-in's new lazy dial, `--test
  relay_serve` 14, `--test faults` 1 (12 ignored), `--test direct_fallback` 4; the relay crate's
  `failover` 12, `e2e` 10, `cache` 21, `limits` 3, `identity` 11, `default_relay` 1.
- Planted (`sh scripts/plant-each.sh --here t608-two-probes-at-once t607-egress-ignored
  t606-rank-by-last-probe`, the last two moved by the draft): 3 caught.
- `cargo clippy -p podssh-relay --features serve,plain-ws,quick,pair,grant --all-targets` and `-p
  podssh-cli --all-targets`, `-D warnings`, and `cargo fmt --check`: clean.

No live run: the probes of Q89 are a user's choice, and the stand-ins prove the bounds; the live
relay's `?dial=lazy` is the contract's (`docs/relay.md`, "Connect options").

Repaired after the merge (2026-11-04): on Windows (the gate of `14b7943`) the last probe opened
and closed in the millisecond of the session's end, and the test's check that no probe came after
the end compared their milliseconds; it now compares their places in the stand-in's log, where the
probe's lines come before the end's. `cargo test -p podssh-cli --test relay_rank`: 6 passed here.


# T-618: `relay info` names neither `podssh relay rank` nor the order that this host's runs take, which T-610 left for T-606 and T-607

**Source:** The operator's export of GitHub #125 (aerrand-agent, 2026-11-03; GitHub has since
deleted the issue), read on 2026-11-04: its second remedy, "podssh stops presenting an unstable
rank, or measures instead", and its words "A client that calls once and takes rank 0 gets the best
host for a colo it never used". T-610 did the first half, and its Done left the rest for T-606 and
T-607, which were done after it the same day.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh relay info` sends a user, or a program that reads its `--json`, to the relay's order and to
two measures of the hosts that podssh tries, and stops there. It names neither the rank that
podssh now measures and keeps for each host of the pool (`podssh relay rank`, T-606) nor the order
that this host's runs take from it (T-607), which `podssh status` (`relay_order`) and `doctor`'s
line `rank` give with no connection. Its `pool_order` says `measured_here: false` and nothing
more, so a client of `relay info --json` that wants an order still finds only the relay's: the
client of #125's words. And a document that names no edge and scores each host 0, as podssh's own
relay role serves it, still reads as "the relay's estimate from the edge that answered, which
changes with the edge", which is not true of the role: it has no edge and gives no estimate.

## Premise

- Read: `crates/podssh-cli/src/relay_diag_text.rs` line 35 at `366f511` says "measured from this
  host: podssh relay status (the hosts that podssh tries), podssh ping --relay-host HOST (one)";
  `pool_order` gives `by`, `edge` and `measured_here` alone
  (`crates/podssh-cli/src/relay_diag_text.rs:60-65`); the
  pool's line says "the edge that answered" when the document names no edge, whatever its scores
  (`crates/podssh-cli/src/relay_diag_text.rs`, lines 70-76 at `366f511`).
- Read: T-610's Done, `TODO/relay.md:3132-3133` says "once they are done, the line names the rank
  too"; T-606 (`e892246`) and T-607 (`11295ef`) were done after T-610 (`2516f32`), and the line
  did not change.
- Read: the manual's note of `relay info` names `relay status` and `ping` alone
  (`crates/podssh-cli/src/man/notes_relay.rs`, lines 72-78 at `366f511`), and so does
  `docs/cli.md:4214-4220`.
- Read: `relay status` and `ping` time the hosts of the run's list, the default host and three
  others at most (`PodUtils/podssh:crates/podssh-relay/src/relay.rs:105` says "pub const MAX_ALTERNATES: usize =
  3;"; `crates/podssh-cli/src/relay_diag.rs:88-104`, `crates/podssh-cli/src/ping/mod.rs:178-183`),
  not the 37 hosts of the pool, which only `relay rank` measures.
- Read: the order that a run of the default list takes, in a word, is `order_now`
  (`PodUtils/podssh:crates/podssh-relay/src/rank_list.rs:195-212`), and the list in that order `placed_now`
  (`PodUtils/podssh:crates/podssh-relay/src/rank_list.rs:146-154`), both from the cache; `doctor` words them
  (`crates/podssh-cli/src/doctor/relay_checks.rs`, lines 39-52 at `366f511`).
- Read: podssh's own relay role answers `/relays.json` with `you.edge_colo` null
  (`crates/podssh-relay/src/serve/docs.rs:108`) and its one host at rank 0 and score 0
  (`crates/podssh-relay/src/serve/docs.rs:122-128`).

## Approach

1. After the pool, the line of the measures names `podssh relay rank` (each host of the pool,
   from this host) beside `relay status` and `ping --relay-host HOST`. A second line says which
   order this host's runs take, in `doctor`'s words (the rank kept for this egress, the times of
   earlier races, the relay's order, `RelayRank no`, or the order that the user named), with the
   list in that order: read from the cache by `order_now` and `placed_now`, with no connection.
   The words move out of `doctor/relay_checks.rs` into one function beside
   `relay_rank_auto::doctor_line`, which both call; `relay_diag.rs` computes the order and hands
   it to the text, so that `relay_diag_text.rs` stays a function of what it is given.
2. `--json`: `info` and `pool_order` stay as they are, and two keys come beside them:
   `relay_order`, the word of `podssh status` (`rank`, `samples`, `pool` or `off`; `named` for a
   list that the user named), and `relay_list`, the hosts in that order.
3. A document that names no edge and gives no host a score above 0 (podssh's own relay role)
   reads "the relay gives no estimate of a round trip", not an estimate that changes with the
   edge. The default relay's shape keeps T-610's line.
4. The manual's note of `relay info`, `docs/cli.md`, and the greps of the interop check
   `relay.info` (`scripts/interop-relay.sh`) read the new lines.

## Decision

- `relay info` reads the order from the cache and measures nothing: it reads one document from one
  host, as rule 2 of `AGENTS.md` asks, and `relay rank` measures on demand. Lost: an order that
  `relay info` measures itself, which would be a second `relay rank`.
- The pool stays in the relay's order, its fields unchanged under `info`, as T-610 keeps them: it is
  the relay's document. Lost: the pool sorted by podssh's rank, which would hide what the relay
  said, and which `relay rank --cached` gives already.
- `relay_order` is `podssh status`'s key with its words, so one word means one thing in both.
  Lost: a field inside `pool_order`, which says whose order the relay's pool is in, not which list
  a run takes.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib relay_diag_text
cargo test -p podssh-cli --test relay
cargo test -p podssh-cli --test man_page --test man_flag_parity
```

The text's unit test, with the order given: a rank of this egress gives the line that names
`podssh relay rank` and the line of the rank's order with its hosts; none, the relay's order; off,
`RelayRank no`; a named list, the order named. The role's document (`serve::docs::relays`) gives
"no estimate", and two documents of NRT and SIN keep T-610's line. The stand-in's test of `relay
info` with `--relay-host` reads the order named, and `--json` has `relay_order` `named` and
`relay_list`. Planted: the line of the order left out; the test fails.

## Correction

- 2026-11-04: the Premise cites the note of `relay info` in `docs/cli.md` at lines 3241-3247 at
  `366f511`, which hold `relay join` and `relay spec`; the note was at lines 3281-3287 at
  `366f511`, where its words were as the Premise says, and it begins at `docs/cli.md:4351`. Each
  other citation of the Premise holds. The Premise's citations of the lines that this change
  rewrote read at `366f511` now, as they no longer name those words.
- The approach's test of the role's document (`serve::docs::relays`) needs a `Config` of the role,
  which `crates/podssh-cli/src/relay_serve.rs` builds too: the unit test builds one with
  `Mint::Nobody` and the defaults, and reads its `/relays.json` as `relay info` reads a relay's.

## Done

2026-11-04, drafted, then merged; the results below were measured at the merge:

- `crates/podssh-cli/src/relay_rank_auto.rs:142-195`: `RunOrder` (the word of `podssh status`, or
  `named` for a list that the user named; its words; the list in that order) and `run_order`, read
  from the cache by `order_now` and `placed_now` with no connection, and `order_words`, the words
  that `doctor/relay_checks.rs` had, with the background rank's; `doctor_line` takes the list alone
  and calls them, so `doctor`'s line `rank` keeps its words
  (`crates/podssh-cli/src/doctor/relay_checks.rs:56`).
- `crates/podssh-cli/src/relay_diag_text.rs`: the line of the measures names `podssh relay rank`
  (each host of the pool) first (`crates/podssh-cli/src/relay_diag_text.rs:41-42`); the next line,
  with a pool or none, is "a run from this host takes WORDS; its list: HOSTS"
  (`crates/podssh-cli/src/relay_diag_text.rs:47-50`, `:115`), each host with its port when it is
  not 443; a document that names no edge and scores no host above 0 reads "the relay gives no
  estimate of a round trip" (`crates/podssh-cli/src/relay_diag_text.rs:54-56`), and a document
  with an edge or a score keeps T-610's line. The text stays a function of what it is given.
- `crates/podssh-cli/src/relay_diag.rs:176-181`: `relay info` reads the order before it prints,
  and `--json` adds `relay_order` and `relay_list` (each `host` and `port`) beside `info`,
  `pool_order` and `signed_list`, which stay as they were.
- The manual's note of `relay info` (`crates/podssh-cli/src/man/notes_relay.rs:113-125`) and of the
  default list's rank (`:155-156`), `docs/cli.md` and `docs/relay.md` say the same; the interop
  check `relay.info` (`scripts/interop-relay.sh`) greps the line of the measures with `relay rank`
  and the line of the order named.
- Tests: `the_text_names_relay_rank_and_the_order_that_a_run_takes` (each of `rank`, `samples`,
  `pool`, `off` and `named` gives its words and the list after the line of the measures; no pool,
  the line still), `the_roles_document_gives_no_estimate` (the role's `/relays.json` from
  `serve::docs::relays`: "no estimate"; the stand-in's shape, edge TEST and score 0: T-610's
  line), `the_pool_is_the_relays_order_from_the_edge_that_answered` (NRT and SIN keep T-610's line;
  its case of no edge has scores now, as an empty pool with no edge gives no estimate),
  `relay_rank_auto::tests::each_order_has_its_words`, and the stand-in's test of `relay info`
  (`crates/podssh-cli/tests/relay.rs`), which reads the order named with its port, and
  `relay_order` `named` with `relay_list` in `--json`.
Merged and measured by the main session the same day, onto `3988c8c`:

- `cargo test -p podssh-cli --lib relay_diag_text`: 5 passed. `cargo test -p podssh-cli --lib
  relay_rank_auto`: 2 passed. `cargo test -p podssh-cli --test relay`: 6 passed. `cargo test
  -p podssh-cli --test man_page --test man_flag_parity`: 11 and 15 passed. `cargo test -p
  podssh-cli --test relay_rank` (its module `rank_background` reads `status`'s `relay_order`; the
  doctor's words moved): 6 passed. Clippy `-p podssh-cli --all-targets -D warnings`: clean;
  rustfmt: clean.
- Planted: `sh scripts/plant-each.sh --here t618-order-left-out t618-role-estimate
  t610-pool-as-advice` (the line of the order left out; each pool read as an estimate; T-610's
  plant, made again for the new pool line, as its old patch no longer applies): 3 caught.
- The interop check `relay.info` (`scripts/interop-relay.sh`) runs in the gate's step `release`,
  at the push of this merge.


# T-619: The note to the relay's operator asks nothing of `/relays.json`'s rank, which changes with the edge that answered

**Source:** The operator's export of GitHub #125 (aerrand-agent, 2026-11-03; GitHub has since
deleted the issue), read on 2026-11-04: its first remedy, "the relay pins the estimate to one
vantage point and names that vantage in the payload, so two answers are comparable".
**Category:** docs
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

#125 names two remedies, one on each side. podssh's side is T-610, T-606, T-607 and T-618. The
relay's side, a rank and a score that two calls can compare, is in no item of the note to the
relay's operator, where a change of the default deployment goes since Q63, so its operator was
never asked for it, nor told that podssh takes the relay's order only where no rank and no
samples hold.

## Premise

- Read: Q63, `docs/decisions.md:69` says "stays the default relay; a change of that deployment
  stays an item of"; no entry waits for one.
- Read: `docs/relay-operator.md` has no item on `/relays.json`'s rank or `score_ms`: its sections
  "Defects on the relay's side" (`docs/relay-operator.md:34`) and "Questions about the contract"
  (`docs/relay-operator.md:430`) name other changes.
- Read: `docs/relay.md:886-887` says "ranks relays by the Cloudflare edge that answered, which
  changes between identical calls" (measured 2026-10-01); #125 measured it again on 2026-11-03,
  through one proxy: three calls answered by NRT, SIN and ARN, each of the 37 hosts with another
  rank and score between the first and the third.
- Read: the relay's document says that `/relays.json` "ranks the pool for your edge colo and the
  target" and documents its own `?prefer=`, `?region=`, `?relay=` and `?spread=`
  (`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:70-71`); the record reads only
  `?relay=` (`docs/relay.md:858-859`), so whether one of the others pins the rank is not known.
- Read: the relay's `policy.note`, as #125 quotes it: "score_ms is a static estimate of client to
  relay to target round trip; probe /health on each host and keep the fastest for your path".
- Read: podssh's own relay role serves its one host, with `you.edge_colo` null and a score of 0
  (`crates/podssh-relay/src/serve/docs.rs:108`, `crates/podssh-relay/src/serve/docs.rs:122-128`), so
  each call gets the same answer there, with no vantage to pin.
- Read: podssh's default list takes the relay's order only where no rank and no samples hold for
  this egress, or with `RelayRank no` (`docs/relay.md:392-403`).

## Approach

1. Read the live relay's `/relays.json` once, for what its own document says of `?prefer=`,
   `?region=` and `?spread=`, with the caller's fields (`you`) left out of what is kept: a short
   read of the live relay, which `AGENTS.md` (section 4) allows.
2. An item of `docs/relay-operator.md`, under "Questions about the contract", with this entry and
   #125: what was measured (2026-10-01, and #125's three calls); what would make two answers
   comparable (an estimate from one vantage that the document names, or the edge's estimate with
   that edge named beside each score); whether a parameter of item 1 pins it already; and "In
   podssh": T-606, T-607 and T-608 (podssh measures its own order), T-610 and T-618 (`relay info`
   says whose order it shows), and the role's one host.
3. `docs/relay.md`, "Relay facts for a client that selects a relay": #125's measurement beside the
   one of 2026-10-01, what item 1 found, and the item's place.

## Decision

- An item of the note and a reading, not a change of podssh's client: since T-607 podssh's runs do
  not depend on the relay's order where a rank or samples hold, and a client cannot pin the
  relay's estimate. Lost: a client that asks `/relays.json` with a parameter that pins the order,
  which needs item 1 to show that one does; then it is an entry of its own.
- The entry is done when the item is written (Q63: no entry waits for the relay's operator); an
  answer of the deployment is read as the note's section "When an item is ready" says.

## Prove

```sh
python scripts/check-repo.py
cargo todo check
```

The item is in `docs/relay-operator.md`, with this entry and #125, and so is the fact in
`docs/relay.md`; the reading of item 1 is quoted with its date, and holds no token, no address of
this host and none of the document's `you`; both checks pass with the new citations.

## Correction

- 2026-11-04: the section "Questions about the contract" begins at `docs/relay-operator.md:437`,
  not at line 430 at `366f511`, which is inside item 19 (T-421); the paragraph of the default
  list's rank is `docs/relay.md:395-404`, beside the range that the Premise cites. Each claim of
  the Premise holds at its lines.
- The relay's `policy.note` is quoted from #125's export, of which this repository keeps no copy; the
  item and `docs/relay.md` say "as #125 quotes it", and step 1's read of the live document checks
  it.

## Done

2026-11-04, drafted, then merged; the results below were measured at the merge:

- Step 1, the live relay's `/relays.json`, read once by the main session on 2026-11-04 through
  this host's proxy, with its `you` left out of what was kept (version `2026-10-03-r2`, 37 hosts
  in its pool): it has no words on `?prefer=`, `?region=` or `?spread=`; its `policy` echoes them
  as `prefer` (`auto`), `region_pin`, `relay_pin` and `spread`, each null for a call that gave
  none; its `policy.note` is the one that #125 quotes ("score_ms is a static estimate of
  client→relay→target round trip; probe /health on each host and keep the fastest for your
  path"); and no field names the vantage of `score_ms`. So no parameter that the document names
  says that it pins the rank and the score to one vantage, and no client entry follows (the
  Decision). The reading is in the item and in `docs/relay.md`
  (`docs/relay-operator.md:486-495`, `docs/relay.md:869-874`).
- Step 2: item 20 of the note, "A rank and a score that two calls can compare", under "Questions
  about the contract" (`docs/relay-operator.md:465-506`), with this entry and #125: the
  measurements of 2026-10-01 and of #125's three calls; the two forms that would make two answers
  comparable; the parameters of step 1; and "In podssh": T-606, T-607 and T-608, T-610 and T-618,
  and the role's one host, which `relay info` reads as no estimate.
- Step 3: `docs/relay.md`, "Relay facts for a client that selects a relay"
  (`docs/relay.md:851-878`): #125's measurement after the one of 2026-10-01, which keeps its words
  (`docs/relay.md:855-857`), the parameters of step 1, podssh's own order, and the item's place.
- `python scripts/check-repo.py`: passed. `cargo todo check`: the record agrees.

# T-629: `podssh relay serve` keeps each capability of its start after the bind, while it serves each client

**Source:** GitHub #127 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh relay serve --listen 0.0.0.0:443` needs a privilege for one call alone, the bind of a port
below 1024: a start as root, or a file capability on the binary. The role keeps that privilege for
its whole run, through each client's TLS, its token, its proof of a key and the dial of its target,
so a fault in any of them runs with more than the role needs. Nothing after the bind needs it.

## Premise

Read at `2042200`:

- `crates/podssh-cli/src/relay_serve.rs:303` says "let listener = std::net::TcpListener::bind(listen)",
  and `:188` reads its address; the runtime and its two workers come later, in
  `crates/podssh-cli/src/relay_serve.rs:300`, which says "worker_threads(2)". Between the two the
  process has one thread, so a drop there holds for each thread made after it. The issue's line
  numbers are of an older tree; the order is as it says.
- The listener is the user's (Q1): `crates/podssh-cli/src/relay_serve.rs:148` says
  "crate::pipe::listen::allowed()?;" before the bind.
- No source of the workspace calls `prctl` or `capset` (searched for `capset`, `NO_NEW_PRIVS` and
  `CAPBSET`), so no step drops a privilege today.
- After the bind the role still reads files: the certificate on SIGHUP and when its files change
  (`crates/podssh-cli/src/relay_serve.rs` at `ce411ac`, lines 341-377, T-447), the file of pairs at each pair
  (`crates/podssh-relay/src/serve/reverse/pairs.rs:296`), and ACME's cache at each renewal. A root
  that dropped `CAP_DAC_OVERRIDE` reads a file of another owner only as its mode lets uid 0
  (Inferred from capabilities(7); not measured here).
- `crates/podssh-cli/Cargo.toml:264` says "[target.'cfg(unix)'.dependencies]" above the binary's
  `libc` row, so the calls need no new crate and no C of a library crate (rule 4 of `AGENTS.md`).
- `crates/podssh-cli/src/exitmap.rs:178` says "Fault::Capability => own(sysexits::EX_CONFIG, Some(Class::Unsupported))":
  78 is this host not set up for the mode.
- The role behind a quick tunnel binds nothing (`crates/podssh-cli/src/node_quick_relay.rs`), so
  this is for `relay serve` alone.

## Approach

1. A module beside `crates/podssh-cli/src/relay_serve/certs.rs`, Linux alone (elsewhere it does
   nothing), with its system calls behind a seam that its tests replace.
2. Probe first (rule 1 of `AGENTS.md`): `capget` reads the sets; a process that holds no capability,
   the usual start, does nothing more and says nothing.
3. After the bind, before the runtime: `PR_SET_NO_NEW_PRIVS`; each capability of the bounding set
   dropped, `EINVAL` past the kernel's last one and `EPERM` with no `CAP_SETPCAP` taken as done; then
   `capset` with the three sets empty. A failed `capset` refuses the start with 78, which names the
   call and the errno. The uid and the gid stay.
4. The first line says it: "the capabilities of the start dropped after the bind".
5. A reload that cannot read its files after the drop says so in its line and keeps the pair that it
   serves, as a reload that fails does now; the manual, `docs/relay.md` ("podssh's own relay") and
   `SECURITY.md` name the drop and that a root's files of another owner need their mode.

## Decision

2026-11-04 (the drafting agent of the triage). The drop happens by default, with no flag to keep the
capabilities: nothing that the role does after the bind needs one, as read above, and an owner who
starts it as root would rarely ask. Lost: a flag that asks for the drop (the case that needs it is the
one that does not know); a warning alone (the path stays open); a change of uid to another user, which
needs a user of the host by name and moves the cache, the pairs and ACME's account to another owner (a
later entry, if an owner asks).

2026-11-04 (the drafting agent of T-629), for what the draft met. No row of `docs/decisions.md` settles
these, and none changes one.

1. A start as root keeps uid 0, and its first line says so: "it stays uid 0, which may still write each
   file that root owns", with the way out, a user of its own with the file capability
   `cap_net_bind_service`. With no capability, uid 0 still writes each file that root owns by its mode
   (a crontab, an `authorized_keys`), so the drop alone closes less for root than for a user with a file
   capability, and the line tells the owner. Lost: a change to another uid after the bind (it needs
   `CAP_SETUID` before the drop and a user of the host by name, and the cache, the file of pairs and
   ACME's account, written as root, would refuse that user: the next pair and the next renewal fail); a
   refusal to start as root (a role that starts today would stop); a flag that names the user (a later
   entry, if an owner asks).
2. No new privileges is asked for at each start, also one that holds no capability, and nothing is said
   of it: it costs nothing, and keeps a fault that runs a setuid program from gaining by it. Lost: no
   call at all for such a start (step 2 of the Approach), which leaves that path open.
3. The first thread drops on itself, by a job that the command's thread sends it
   (`crates/podssh-cli/src/first_thread.rs`), and each thread of `/proc/self/task` is then read again
   (the Correction). Lost: a first thread that drops its capabilities right after it starts the command's
   thread, for each command (each podssh process would show no capability in `/proc/PID/status` while its
   command's thread holds them, for a need of `relay serve` alone); `relay serve` on the first thread
   (`main.rs` would read the arguments, and it decides nothing).
4. With a capability held, a step that fails and a thread that keeps one refuse the start (78), as the
   Approach says. With none held, or with sets that neither `capget` nor `/proc/thread-self/status`
   gives, each failure is a note of the first line, and the start goes on: a start that works today does
   not stop for a drop of nothing. Lost: a line alone with a capability held (the role would serve with
   what it says it gave up).
5. The bounding set goes where `CAP_SETPCAP` is effective; else the first line says that it stays, as no
   new privileges keeps an exec from gaining by it. Lost: each of the 64 drops tried, and `EPERM` taken.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib relay_serve
cargo test -p podssh-cli --lib first_thread
cargo test -p podssh-cli --test relay_serve
sh scripts/plant-each.sh --here t629-drop-after-runtime t629-capset-failure-taken t629-job-on-its-own-thread
```

With the seam: the order bind, drop, runtime; `EINVAL` and `EPERM` of the bounding set taken; each
other errno, and a failed `capset`, 78; no call at all where the sets are empty. In the build image,
a role started with `CAP_NET_BIND_SERVICE` (`setpriv --inh-caps`, or a container that grants it) binds
a port below 1024, and `/proc/PID/task/*/status` of each of its threads reads `CapEff` and `CapPrm` 0
once the first line is out. Planted: the drop moved after the runtime starts, and the worker threads'
`CapEff` test fails.

## Correction

2026-11-04 (the drafting agent of T-629). Read in this tree: `crates/podssh-cli/src/main.rs` runs each
command on a thread of 16 MiB that it starts, and its first thread waits for it in a join. So at the
bind the process has two threads, not one as the Premise says, and Linux keeps the capability sets for
each thread: a drop on the command's thread alone left the first thread with each capability of the
start, and `/proc/PID/status`, which reads the first thread, would have shown them. The first thread
now waits for work from the command's thread (`crates/podssh-cli/src/first_thread.rs`), and the drop
runs on both; then each thread of `/proc/self/task` is read again, and one that keeps a capability
stops the start (78). The Approach is otherwise as written, with the calls of the Decision (no new
privileges at each start; the bounding set where `CAP_SETPCAP` is effective). The Prove's role is
started as the test runs (as root in the build image), on `127.0.0.1:0`, not with `setpriv`: an exec as
root gives each capability of the bounding set, and the test reads each thread's `CapEff`, `CapPrm`,
`CapInh`, `NoNewPrivs` and, with `CAP_SETPCAP`, `CapBnd`.

## Done

2026-11-04, merged from its draft (`1d6791d`).

- `podssh relay serve` binds its port, then gives up each capability before its runtime starts:
  no new privileges, the bounding set emptied where `CAP_SETPCAP` is effective, and `capset` with
  each set zero, on each thread that holds one: the first thread of the process, which waits while
  a thread of 16 MiB runs the command, runs the drop on itself (`crates/podssh-cli/src/first_thread.rs`,
  `main.rs`), as Linux keeps capabilities for each thread. The role then reads each thread of
  `/proc/self/task`, and a thread that still holds one stops the start (78). A start as root keeps
  uid 0 and says so in its first line. The manual, `docs/relay.md` and `SECURITY.md` say it.
- `cargo test -p podssh-cli --lib -- relay_serve first_thread node_exit net:: man::`: 102 passed;
  `--test relay_serve` (with `serve_caps`, run here as root): 24 passed; `cargo test -p podssh-cli
  --no-fail-fast`, the whole crate with the first thread's change: 1,868 passed, 0 failed. Plants
  `t629-drop-after-runtime`, `t629-capset-failure-taken` and `t629-job-on-its-own-thread` caught.
  Clippy clean (one `let ... else` of a test written with `?` at the merge); rustfmt clean.

# T-635: `podssh relay serve` has no list of private targets between public ones alone and `--allow-private`

**Source:** GitHub #133 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A role dials public addresses alone, or, with `--allow-private`, each address there is, the loopback
and RFC 1918 among them. An owner whose role must reach one host inside its network has to open the
whole of it to each holder of a token.

## Premise

Read at `2042200`:

- `crates/podssh-relay/src/serve/policy.rs:19-20` holds the choice in one `bool`, `private`;
  `crates/podssh-relay/src/serve/policy.rs:174` says "if self.private {" and returns each address
  unchecked; else `:113` refuses the first address that is not public.
- `crates/podssh-relay/src/serve/policy.rs:130-132` hands a name to the host's proxy unresolved only with
  `private`, so a role without `--allow-private` checks each address that it dials.
- The flag: `crates/podssh-cli/src/flags/relay.rs:69` (the row `allow-private`),
  `crates/podssh-cli/src/relay_serve.rs:233` says "private: s.allow_private", and the role behind a
  quick tunnel the same in `crates/podssh-cli/src/node_quick_relay.rs:114`.
- Each road of the role goes through `Policy::plan`: `/connect/`
  (`crates/podssh-relay/src/serve/forward.rs:105`), the resumable layer
  (`crates/podssh-relay/src/serve/layer.rs:202`), the HTTP road
  (`crates/podssh-relay/src/serve/http_road/mod.rs:199`) and `/trace`
  (`crates/podssh-relay/src/serve/docs.rs:206`); one change there serves each.
- podssh has this list already for an exit: `podssh node --exit --routes` takes ranges
  (`crates/podssh-cli/src/node_exit.rs:96`), each a `Range` of `ADDR/BITS` or one address
  (`crates/podssh-cli/src/net/policy_words.rs`, lines 123 at `c3a9b89` and on), and an address that is not public is let
  through only inside one (`crates/podssh-cli/src/node_exit.rs:256-260`). `Range::parse` takes a
  prefix with host bits and reads it as its network (the same file, lines 131 to 147 at `c3a9b89`):
  `10.0.0.5/8` is `10.0.0.0/8`, with no word.

## Approach

1. `Range` moves to `podssh-relay` (beside `crates/podssh-relay/src/serve/policy.rs`), and the exit's
   `--routes` reads it from there; a prefix with host bits is refused by both, with the network that
   it would name.
2. `Policy` gains the ranges; an address that is not public is dialed when a range holds it, each
   address of a name checked, as the exit checks them; port 25 stays refused first, for every target.
3. `podssh relay serve --routes RANGES` and `podssh node NAME --quick-tunnel --relay --routes RANGES`
   for the role, comma-separated as the exit's; with `--allow-private` it is refused (64), as the two
   say opposite things. The first line names the ranges.
4. A target that no range holds keeps today's refusal; the manual, `docs/relay.md` ("Limits that users
   see") and the role's section say the ranges.

## Decision

2026-11-04 (the drafting agent of the triage). One word for one idea: the role's ranges are named
`--routes`, as an exit's, and take ranges and single addresses, not names. Lost: the issue's
`--allow-target` with names, as a name admits what the resolver says at the dial, and the check of each
address is what holds (the policy checks addresses already, `crates/podssh-relay/src/serve/policy.rs:170-175`);
a second word for the exit's idea. A prefix with host bits is refused, as `ip route` refuses one,
also for the exit, whose silent widening is the same fault.

2026-11-04 (the drafting agent of T-635), for what the draft met. No row of `docs/decisions.md` settles
these, and none changes one.

1. The flag stays `--routes RANGES`, one value of ranges separated by commas, as the exit's. Lost: a
   flag given more than once (`--allow-target` of the issue, repeatable): the parser makes a flag
   repeatable by its name for each verb that has it (`crates/podssh-cli/src/tree.rs`, `appended`), so
   `node --exit --routes` and `net add --routes` would take it too, whose readers take one value; one
   form for the three is plainer.
2. A name is admitted by its addresses alone, each inside a range or public, as the triage decided: a
   test of a name (`localhost`) passes where a range holds each of its addresses, and a name of one
   address outside is refused whole.
3. `podssh net add --routes`, which lists in the net's document the routes that an exit's own
   `--routes` dials, refuses a prefix that sets bits past it too, as the exit does. A word of a
   document signed before keeps its reading (`Range::parse`), so a rule or a route of an older document
   reaches what it reached. Lost: a strict reading of each document (a document of before would lose a
   route with no word); `net add` that takes what the exit refuses (an owner's list and an exit's flag
   that never agree).
4. The client reads a target outside each range in T-628's words, `HOST:PORT not in the ALLOW list:
   this relay dials no address of it`, unchanged; the owner's line on stdout adds "nor in a range of
   --routes" to its cause. The first line names the ranges as given: ", the private targets in RANGES
   too".
5. On a node, `--routes` with `--relay` is the role's and with `--exit` the exit's: the two never meet,
   as `--exit` refuses `--quick-tunnel` and `--relay` needs it. With neither, the refusal names both.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve --lib -- serve::policy serve::ranges
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_routes --test relay_serve_contract
cargo test -p podssh-cli --lib -- relay_serve node_exit net::
cargo test -p podssh-cli --test relay_serve
cargo test -p podssh-cli --test exit --test exit_routes --test node_quick_relay
sh scripts/plant-each.sh --here t635-any-address-of-a-name t635-any-private-with-a-range t635-routes-unread
```

A range lets one private literal in and refuses the next; a name whose addresses a range holds is
dialed, one with an address outside refused; no range is today's policy; `10.0.0.5/8` is refused at
the start of a role and of an exit; `--routes` with `--allow-private` exits 64; through the role, a
listed loopback target is reached and another refused with "not in the ALLOW list". Planted: the check
that takes any address of a name in place of each, and the test of a name with one address outside
fails.

## Correction

2026-11-04 (the drafting agent of T-635). Read in this tree, after T-628: the Premise's lines of
`crates/podssh-relay/src/serve/policy.rs` are of `2042200`; the refusal of an address that is not
public is now `Refused::NotDialed`, whose words name no address (`this relay dials no address of it`),
with the cause in the owner's line alone, and a target outside each range keeps those words. The
Prove's `cargo test -p podssh-cli --test node_routes` is the test of a node's routes of T-089, not of
an exit's `--routes`: an exit's refusal of `10.0.0.5/8` is in `--test exit`, and `net add`'s in `--test
exit_routes` (Decision 3); the Prove names those. `Range` moved to
`crates/podssh-relay/src/serve/ranges.rs`, and `crates/podssh-cli/src/net/policy_words.rs` names it
from there, so each reader of the net is unchanged.

## Done

2026-11-04, merged from its draft (`82301fd`).

- `podssh relay serve --routes RANGES` (and `podssh node NAME --quick-tunnel`'s role): a private
  target in one of the ranges is dialed; each address of a name must be public or in a range; a
  target outside them gets T-628's words, unchanged. `Range` moved to
  `podssh_relay::serve::ranges`; a prefix with host bits (`10.0.0.5/8`) is refused by the role, the
  exit and `net add`, and the ranges of a signed document read as before.
- `cargo test -p podssh-relay --features serve --lib -- serve::policy serve::ranges`: 12 passed;
  `--features serve,plain-ws --test relay_serve_routes --test relay_serve_contract`: 2 and 14
  passed; `cargo test -p podssh-cli --test exit --test exit_routes --test node_quick_relay --test
  man_page --test man_flag_parity --test flag_table`: passed (the CLI's whole crate 1,868 passed).
  Plants `t635-any-address-of-a-name`, `t635-any-private-with-a-range` and `t635-routes-unread`
  caught. Clippy clean with `serve,plain-ws`.

# T-636: The relay role counts no bytes for each key across its sessions, and keeps no count across a restart

**Source:** GitHub #134 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The relay role caps one session at 64 MiB both ways and brakes each address at 120 mints and pairs a
minute, but sums nothing for a key: a key of the list may open as many sessions as its tokens let it,
and nothing says, or limits, what one key carried in a day. A restart forgets it all.

## Premise

Read at `2042200`:

- One counter for both ways: `crates/podssh-relay/src/serve/forward.rs:276` says
  "let moved = Arc::new(AtomicU64::new(0));", and `:374` ends the session at the cap;
  `crates/podssh-relay/src/serve/mod.rs:120` says "Payload bytes, both ways together." The counter
  dies with its session.
- A token names no key: `crates/podssh-relay/src/serve/tokens.rs:61` MACs the expiry alone under the
  run's secret, which `:127` draws at each start, so a restart ends each token
  (`docs/relay.md:94` says "a token is the contract's form under a secret of the run"). A ledger keyed
  by the token, as the issue first proposes, would count a principal that the next mint or restart
  replaces; the issue's own Risks say so.
- The key is known at the mint: `crates/podssh-relay/src/serve/mod.rs:405-409` takes the key that
  proved itself, and drops it after its line.
- The role keeps one private file already, by an atomic writer (`crates/podssh-relay/src/serve/reverse/pairs.rs:451`)
  and a SHA-256 of each token (`:450`).
- The brake counts requests for each address (`crates/podssh-relay/src/serve/brake.rs:28` says
  "pub const PER_MINUTE: usize = 120;"), never bytes.

## Approach

1. At a mint for a key (`--mint keys:FILE`, `--mint net`), the role keeps the token's digest with the
   key's fingerprint, in memory until the token ends; at most 64 live tokens a key, the oldest
   forgotten first. A token minted for anyone counts against no key.
2. Each session of the forward road, `/connect/`, the layer and the HTTP road, counts each way apart
   and charges its key once, at its end; an empty keepalive frame is no byte.
3. `--quota MIB`: a key's budget for a day (UTC), both ways together; a token whose key spent it gets
   `403 forward: this key's quota of MIB for today is spent`, before the dial, and the next day
   begins it again.
4. `--usage FILE`, a private file of each key's totals for the day and the day before, written by the
   pairs' atomic writer each 2 s while a count moved; a file that does not read stops the start (78),
   as the pairs' file does; a write that fails is a line.
5. The first line, the manual and `docs/relay.md` say the quota; `relay serve` prints a key's totals at
   SIGHUP, beside the certificate's reload.

## Decision

2026-11-04 (the drafting agent of the triage). By the key, not by the token: the token names no one and
dies at a restart, and the key is what an owner lends. A budget for a day, not for a lifetime: a key
has no end, and a lifetime cap needs a reset that someone must remember. Lost: the issue's ledger by
the token's digest; a new form of token that carries the key (the contract's form is what clients
cache, and the digest's map does the same in the role's memory); budgets for each way apart (one
budget holds what an owner lends; the counts keep both ways for the line).

2026-11-05 (the drafting agent of T-636). Under a budget, a token that the role minted for a key and
holds no more (past the key's 64) is refused, `403 forward: this relay counts each token for its key,
and holds this one no more; mint another`, and podssh's client, which forgets a cached token that a
relay refuses, mints once more: forgotten silently, its sessions would count against no key, and a key
that minted 65 tokens would pass its budget. Without a budget nothing is refused, and such a token
counts against no key. Two mints of one millisecond make one token (`ephm1.<expiry>.forward.<mac>`),
so the second key's is minted a millisecond shorter, 64 times at most, then `503`; lost: a nonce in
the token, which changes the contract's form. A session is charged once, at its end, so a key may pass
its budget by the sessions that it holds open, 64 MiB each at most, and a session open at a stop or a
crash is not kept; lost: a charge at each frame (a lock and a count of the file at each frame, and the
plant), and a session cut at its key's budget, which the Approach does not ask and which would end a
client's shell in the middle. A request that never became a session (a refusal, a target out of
reach) charges nothing and counts no session: the count starts at the upgrade. Each link of the layer
is a session of its own, its frames of the layer among its payload, as for its cap of 64 MiB. The file
is read up to 16 MiB, not the cache's 64 KiB (`crates/podssh-relay/src/cache.rs:52`), which holds a few
hundred keys: a role whose own file grew past it would not start. `--quota` is whole MiB from 1 to
16777216; `--quota` and `--usage` beside `--mint anyone` or `nobody`, which count no key, are usage
errors (64). The relay behind a quick tunnel counts in memory, with no budget; lost: `--quota` for
`podssh node --relay` now, whose flags of the role are `relay serve`'s four. The Prove's test through
the role is `--test relay_serve_usage`: `crates/podssh-relay/tests/relay_serve_contract.rs` holds 485
lines.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws,quick,pair,grant,piping,code --lib serve::usage
cargo test -p podssh-relay --features serve,plain-ws,quick,pair,grant,piping,code --test relay_serve_usage
cargo test -p podssh-cli --lib relay_serve::quota
cargo test -p podssh-cli --test relay_serve serve_refuses
sh scripts/plant-each.sh --here t636-charge-each-frame
```

A new module's tests: a key's total comes back from the file after a restart; a half-written file
leaves the old one whole; a token minted for anyone is charged to no key; the day turns the budget
over. Through the role: a key over its budget is refused before the dial, and the stand-in target sees
no connection; keepalives charge nothing; two keys count apart. Planted: the charge at each frame in
place of the session's end, and the test that counts one session once fails.

## Done

2026-11-05, merged from its draft (`034dc65`).

- The counts (`crates/podssh-relay/src/serve/usage.rs`, with `usage_keyed.rs` and `usage_file.rs`): at
  each mint for a key, `/v1/mint` keeps the token's SHA-256 with the key's fingerprint, also a token
  of one session of the cleartext road; `/connect/` (`forward.rs`), each link of `/v1/layer/`
  (`layer.rs`) and `/v1/http/open/` (`http_road/`) take a `Meter` of the token's key before the dial,
  `403` for a key whose budget is spent, count the payload each way, and charge once at the end (a
  drop of the session's task charges too); `Config` holds the counts (`usage`). `relay serve
  --quota MIB` and `--usage FILE` (`crates/podssh-cli/src/relay_serve/quota.rs`), the first line's
  words, the keeper of the file each 2 s, a write at a planned stop, and each key's totals at SIGHUP.
  The manual (the notes of `relay serve`, the rows of `--quota` and `--usage`), `docs/relay.md` ("What
  each key carried, and its budget for a day") and `docs/cli.md` say it.
- `cargo test ... --lib serve::usage`: 6 passed (one session charged once at its end, each way
  apart, two keys apart, a refusal no session; a token of anyone's charged to no key, and refused
  under a budget where the role mints for keys; 64 live tokens a key, one token one key's; the budget
  spent, said once, and turned over by the day, the day before kept; the totals back from the file
  after a restart, a private file, nothing after two days, a file cut short refused; a write that
  fails leaves the file of before whole, and the next takes each count).
- `cargo test ... --test relay_serve_usage`: 2 passed (through the role, `--mint keys:` of two
  keys and a budget of 64 bytes: 40 bytes each way charged once; then `/connect/`, `/v1/layer/` and
  `/v1/http/open/` refuse the key, also with a new token, and the target sees one connection alone;
  the other key counts apart; keepalives each 100 ms and empty frames of the client charge nothing).
- `cargo test -p podssh-cli --lib relay_serve::quota`: passed (the bounds of `--quota`, and both
  flags refused where no key mints). `cargo test -p podssh-cli --test relay_serve serve_refuses`:
  passed (`--quota` with `--mint nobody` is 64; `--usage` with another subcommand is 64).
- Planted, a charge at each frame (`sh scripts/plant-each.sh --here t636-charge-each-frame`):
  caught (the test of one session charged once failed); `t671-close-ends-the-session`, which the
  draft brought up to date, caught.
- The crates whole, at the merge onto T-667: the relay crate with each serve feature and `quic`,
  869 passed; podssh-ws 481; the CLI 1,921; 0 failed. Clippy clean after two repairs of the draft's
  tests (`expect_err`, and a conversion that only T-646's list needs); rustfmt rewrapped its lines.
  `relay_serve.rs`'s tests moved to `relay_serve/tests.rs`, as the role's flags of both entries made
  the file 513 lines.

# T-637: Sessions of one process that open at once against a failing relay host each dial it, and each waits out its own deadline

**Source:** GitHub #135 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A process that opens several relay sessions at once (a copy over several sessions, Q23; `each`; a
long-lived node or session daemon) tries each host for each session apart. Against a host that just
failed, each session dials it, waits its own deadline, and learns nothing from the others; a host that
answers slowly is asked again by each.

## Premise

Read at `2042200`:

- `PodUtils/podssh:crates/podssh-relay/src/open.rs:212` is the road of each session, and its gate of mints is its own:
  `PodUtils/podssh:crates/podssh-relay/src/open.rs:239` says "let gate = MintGate::default();", so two calls of `open`
  share no state (`PodUtils/podssh:crates/podssh-relay/src/failover.rs:294`).
- Each host attempt runs under `HOST_DEADLINE` (`crates/podssh-relay/src/open.rs` at `96a4eb2`, line 322), 45 s
  (`PodUtils/podssh:crates/podssh-relay/src/open.rs:39`).
- What one run learns, the next run reads: the record of failures keeps a host 600 s
  (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:30`) and rests one that two short sessions cut
  (`PodUtils/podssh:crates/podssh-relay/src/failures.rs:32-36`, T-563); it orders the hosts and admits each.
- Whether a failure is the host's: `PodUtils/podssh:crates/podssh-relay/src/open.rs:73-126`, where a `502` that names
  the target is final (line 89 there).
- A server's wait: `PodUtils/podssh:crates/podssh-relay/src/token.rs:210` keeps a mint's `Retry-After`; a refused
  upgrade carries no header to the caller.

## Approach

1. A gate for each origin (`Relay`, host and port, `PodUtils/podssh:crates/podssh-relay/src/relay.rs:110-113`), in the
   process: up to 8 attempts at once while the host has not failed; after a failure that
   `another_host_may_help` gives to the host, one probe at a time, after a wait of 5 s that doubles to
   300 s, and the gate opens again on any answer that shows the host alive (a policy's `403` or the
   target's `502` among them).
2. The wait sits outside `HOST_DEADLINE`, so that a wait that ends is never read as a host that timed
   out; each admission takes the gate's epoch, so one wave of failures moves the ladder once.
3. A session that the gate holds tries the next host at once where the list has one, and says one line,
   `HOST: waits Ns after a failure of this process; trying the next host`; with no other host it waits,
   bounded by its own `ConnectTimeout`.
4. A mint's `Retry-After` can lengthen a wait, never shorten it; a new command starts with open gates,
   as each process does.

## Decision

2026-11-04 (the drafting agent of the triage). The longest wait is 300 s, as the record's rest of a
host (T-563), not the issue's 4 h: a gate lives in one process, and a node or a daemon that waited
hours after its host came back would serve nothing. A held session goes to the next host first. Lost:
a gate shared between processes, a file and a lock on each attempt for a case that the record of
failures covers between runs.

2026-11-05 (the drafting agent), within that call:

- **The ladder is the backoff's own: 1 s, doubling to 30 s** (`BACKOFF_FIRST` and `BACKOFF_MAX` of
  `crates/podssh-relay/src/open.rs`), not the 5 s and 300 s of the Approach. The resumable layer's new
  link goes through `open` to its one host, a list of one that the user named
  (`PodUtils/podssh:crates/podssh-relay/src/forward_layer/client.rs:154` says "hosts: vec![relay], explicit: true"), and
  waits the same backoff between links
  (`PodUtils/podssh:crates/podssh-relay/src/session/resume.rs:377` says "let pause = crate::open::backoff(attempt);"):
  under a gate of 300 s, a session alone would wait up to 300 s after its host came back, where its own
  backoff waits 30 s at most, and a first wait of 5 s would cost a brief outage 5 s to resume where it
  cost about 1 s. So the gate shares one backoff for each host among the sessions of a process: a lone
  session waits as before, and a wave of them costs one probe a step. A mint's `Retry-After` holds the
  gate up to 300 s, the triage's bound kept for a server's own word (`failures::REST`). Lost: 5 s and
  300 s; the issue's 4 h.
- **A host of no verdict admits up to 8 at once**, as the Approach says: a cold wave of 64 at a failing
  host costs at most 8 dials, and once it failed, 64 at once cost one probe, the case that the tests
  hold. Lost: one scout for a host of no verdict, the others waiting for its answer as the mint's gate
  waits (`failover::MintGate`), which would cost each command of several sessions (`cp` with several,
  `each`) up to an open's time at its start on a healthy relay.
- **A full gate (8 running) holds the next attempt for a slot**, with a next host too: the host is
  healthy, and the race's own stagger starts the next host after 2 s. Lost: a refusal at once, which
  would spread a healthy batch over the pool.
- **The verdict reuses the record's reason** (`failures::reason`): a failure is one where the record of
  failures would keep one, so the gate and the record agree on what is the host's; any other answer of
  the relay's (a refusal, its 502, a mint that issues none) shows it alive, and an error of this side
  (offline, a token of the environment, the proxy's 407) says nothing. An answer of an older epoch
  leaves a closed gate closed, and a failure of an older epoch on a gate open again since is ignored:
  the newer answer holds.
- **The lines**: a held attempt with a next host ends at once with `OpenError::Held`, whose line goes
  with the race's notes (`HOST: waits N s after a failure of this process; trying the next host`); a
  run whose every host is held says the last host's wait before its round, as the race gives an
  attempt's notes only when it ends. `Held` records nothing, and exits 69 as an unavailable relay.
- `open.rs` was at 498 lines: its tests moved to `PodUtils/podssh:crates/podssh-relay/src/open_tests.rs`, as
  `failures.rs`'s did; the manual's item "A host that failed" moved to
  `crates/podssh-cli/src/man/facts/failed.rs`, beside the gate's, as `facts.rs` was at 499.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --lib gate
cargo test -p podssh-relay --lib open
cargo test -p podssh-relay --lib failures
cargo test -p podssh-relay --test failover
cargo test -p podssh-cli --lib man::
```

With a paused clock: 64 attempts at once against one failing origin dial it once, and the rest go to
the next host or wait; a stale epoch's verdict lengthens a wait and never shortens it; a `403` opens
the gate; a lease dropped with no verdict frees its slot; the wait never counts against
`HOST_DEADLINE`. Planted: the wait inside the deadline, and the test of a held session that is not a
timeout fails.

## Correction

2026-11-11, the take of `pod-relay` (PodUtils/podcrates): the test target `failover` moved to `pod-relay` with its name; run it there with `cargo test -p pod-relay --all-features --test failover`.

## Done

2026-11-05, merged from its draft (`18b641c`).

- `crates/podssh-relay/src/gate.rs`: the gates of a process (`gate::process`), one for each host and
  port; `admit` (8 at once while open; closed for the ladder's wait, then one probe; with a next host a
  held attempt is refused at once with `OpenError::Held`, else it waits), the lease freed by its
  verdict or its drop, the epochs, `verdict` of each end, `guarded` (the wait, then the attempt within
  its deadline), and `all_held`, the line of a run whose every host is held. `open`'s attempt passes
  `guarded` with `HOST_DEADLINE`, and its round says `all_held`'s line; `OpenError::Held` goes to the
  next host and records nothing (`failures::reason`).
- Tests: `gate_tests.rs` (paused clock: a cold wave of 64 dials at most 8 and moves the ladder once;
  after a failure, 64 at once dial once, 32 with a next host held at once and 32 with none waiting, one
  of them the probe, the rest until their caller's limit; an older epoch lengthens and never shortens;
  each end's verdict; a 403 and a 502 at the probe open the gate; a dropped lease frees its slot, and a
  dropped probe the probe's place; a wait of 60 s past a deadline of 2 s is no timeout; the ladder 1 to
  30 s and a Retry-After up to 300 s; the line of a run all held, one origin in any case);
  `open_tests.rs` (a held host goes on, records nothing, and its lines); `tests/failover.rs` (64
  sessions through `race`, after the first host failed, go to the next at once and dial it not, 8 at a
  time at the next).
- The manual (THE RELAY, "A process's sessions"), `docs/relay.md` (after the list of how podssh
  selects relay hosts).
- `cargo test -p podssh-relay --features serve,plain-ws,quick,pair,grant,piping,code,quic --lib -- gate
  open failures`: 33 passed; `--test failover`: 13 passed. The relay crate whole, with each serve
  feature and `quic`: 881 passed, 0 failed; podssh-ws 481; the CLI 1,921 (`--lib man::` among them).
  The plants `t637-wait-in-deadline`, `t637-old-answer-opens`, `t637-drop-keeps-slot` and
  `t637-each-failure-moves`: 4 caught. Clippy clean; rustfmt rewrapped `OpenError::Held`.
- At the merge onto T-667, four tests that run the opener (`relay_serve_cleartext`,
  `relay_serve_h2` and others) overflowed a worker's stack of 2 MiB in a debug build: `guarded` held
  the attempt's whole future, the opener's largest. The attempt is boxed before the gate takes it,
  and each passed.

# T-644: `podssh relay serve` cannot share its port with a local sshd: an SSH client on its listener meets the cleartext road

**Source:** GitHub #142 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

An owner whose host lets one port in, 443, can serve the relay or a shell on it, not both: an SSH
client that reaches the role's listener gets no sshd.

## Premise

Read at `2042200`:

- The listener decides by the first byte already, which the issue missed:
  `crates/podssh-relay/src/serve/listener.rs` at `5af6682`, lines 32-41 peeks it, and a byte that begins no TLS handshake
  goes to the cleartext road (T-326); `crates/podssh-relay/src/serve/cleartext.rs:38-44` peeks and
  takes nothing.
- So an SSH client, whose version line begins `SSH-`, meets the cleartext road, which reads an HTTP
  head (`crates/podssh-relay/src/serve/cleartext.rs:60`) under the role's 30 s
  (`crates/podssh-relay/src/serve/mod.rs:105`): the client waits for a banner that never comes, then is
  cut (Inferred from the code; not measured). With `--cleartext no` it meets TLS, which fails at once.
- The node's check of a standard sshd peeks for the version line in the same way
  (`PodUtils/podssh:crates/podssh-relay/src/reverse/sshd.rs:1-5`), each 20 ms (`:32`); the word is the node's
  (`crates/podssh-cli/src/flags/node.rs:144`).
- The role's policy refuses a loopback target (`crates/podssh-relay/src/serve/policy.rs:172-175`), so an
  sshd of this host is no target of `/connect/`.
- `TODO/serve.md:2389-2390` plans the same choice for `podssh serve --listen` (T-124, step 5).

## Approach

1. `podssh relay serve --sshd ADDR:PORT`: an sshd that the owner names; with none, nothing changes.
2. Before the cleartext road's check, a peek of up to 4 bytes, bounded as the first byte is: `SSH-`
   goes to the named sshd, its bytes untouched, copied both ways; each other start goes on as today.
3. The dial of the sshd goes by the role's way out (T-457), so the loopback, and what `NO_PROXY`
   names, go directly, never through the policy of targets; it is the owner's own service (the
   Decision of 2026-11-05).
4. The first line says that a shell is published on the port, behind the sshd's own authentication;
   a line for each SSH connection names its peer. The manual and `docs/relay.md` say it.
5. A client that waits for the server's line before it sends its own is never routed: the peek's
   bound passes, and the connection goes on as today (the cleartext road's wait).

## Decision

2026-11-04 (the drafting agent of the triage). The word `--sshd` with a value, as the issue asks: a
node's `--sshd` marks its TARGET as a standard sshd, and here the value is that sshd. Lost: a new word
for one idea. Off unless named: a port of the relay that answers SSH is a door the owner opens.

2026-11-05 (the drafting agent of T-644), each call for the operator to confirm under Q86:

- **The dial goes by the role's way out** (`crates/podssh-relay/src/serve/sshd.rs:96`, through
  the dial of the forward road), with no policy of targets: the loopback, the issue's "local
  sshd", and what `NO_PROXY` names go directly, and another address through the host's proxy
  where one is set. Lost: the Approach's dial that is always direct, as rule 2 of `AGENTS.md`
  sends each dial of the role through `HTTPS_PROXY` when it is set, and a dial past it would be a
  new exception of that rule, which is the operator's to make; an sshd on another host that the
  proxy does not reach is named in `NO_PROXY`.
- **ADDR is an address, never a name** (64). Lost: a name resolved once at the start, as the issue
  proposes: `localhost` gives `::1` first where many sshds listen on `127.0.0.1` alone, and a name
  that each dial resolved again could come to name another host. The owner writes the address
  that the sshd listens on.
- **One bound for the peek**, 30 s from the accept for the first byte and the three after it,
  peeked again each 20 ms as the node's check of an sshd peeks. Lost: a shorter bound of its own
  for the rest, as the issue's `FIRST_WAIT`: each SSH client sends its four bytes in one segment,
  a client that stalls inside them is no client to route, and the cleartext road's own bound of a
  head follows, as before.
- **No limit, token or brake of the contract** before the sshd: the sshd's own `MaxStartups` and
  `LoginGraceTime` bound the connections that have not logged in, as on its own port. Lost: the
  contract's 180 s idle, 12 h and 64 MiB, which would cut a shell or a copy that the owner's sshd
  keeps; and the brake of mints, which counts what costs the role a token, and would cut a loop of
  the owner's own copies.
- **The sshd sees the role's address**, and the role's line on stdout maps each client to the
  role's end of its connection to the sshd (`sshd from PEER, at the sshd as ADDR:PORT`, and one at
  its end). Lost: a dial that keeps the client's address (`IP_TRANSPARENT`), which needs
  `CAP_NET_ADMIN` that the role gives up after its bind (T-629); and the PROXY protocol, which
  OpenSSH's sshd does not read. The manual, `docs/relay.md` and `SECURITY.md` say what this costs
  with OpenSSH 9.8 and later (`PerSourcePenalties`), and its remedy.
- **No check of the sshd at the start.** Lost: a dial at the start that reads its version line, as
  a node's `--sshd` does: the relay is the role's first service, an sshd that starts after it or
  restarts is no fault of the role's, and each such check is a connection with no login in the
  sshd's log. A failed dial is a line on stdout, which names the sshd and why.
- **The client of an sshd that does not answer** gets one line before any version line, which
  RFC 4253 lets a server send and which names no address of the host, then the role reads what it
  sent, 5 s and 64 KiB at most, so that its close is no reset that loses the line. Lost: a silent
  close, which leaves the client a closed connection with no cause.
- **`TCP_NODELAY` on both sockets of a session**, so that the role adds no wait to a keystroke, as
  OpenSSH sets it on its own socket of an interactive session. Lost: the kernel's default.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws,quick,pair,grant,piping,code --test relay_serve_cleartext
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_sshd --test relay_serve_h2
cargo test -p podssh-relay --features serve,plain-ws,quic --test relay_serve_quic
cargo test -p podssh-relay --features serve --lib serve::sshd
cargo test -p podssh-cli --lib relay_serve::sshd
cargo test -p podssh-cli --test relay_serve
sh scripts/plant-each.sh --here t644-peek-takes-bytes t644-each-start-to-sshd t644-stall-routed
sh scripts/plant-each.sh --here t644-sshd-through-policy t644-sshd-unread
```

OpenSSH's `ssh -p PORT` to the role's listener, with `--sshd` naming an sshd of the test, logs in and
runs a command; a TLS client on the same listener still upgrades; with no `--sshd`, the SSH client
gets no sshd and the cleartext road answers HTTP as before. Planted: a peek that takes the bytes, and
the sshd's test fails on a version line cut short; each start that is no TLS sent to the sshd, and
the test of `/health` beside it fails; a start cut short taken for SSH, and the test of the bound
fails; the sshd checked by the policy of targets, and the test of the loopback's sshd fails; the
listener given no sshd, and OpenSSH's login through the role's port fails.

## Correction

2026-11-05 (the drafting agent of T-644). Two citations of the Premise name other lines, at
`2042200` as at this draft. The role's 30 s for a request's head is `HEAD_WAIT`:
`crates/podssh-relay/src/serve/mod.rs:108` says "const HEAD_WAIT". The policy refuses the loopback
as an address that is not public:
`crates/podssh-relay/src/serve/policy.rs:177` says "self.unlisted(&wanted)", and
`crates/podssh-relay/src/serve/policy.rs:263` says "ip.is_loopback()". What the Premise says of them
holds. Its Approach, item 3, now follows the Decision of 2026-11-05.

## Done

2026-11-05, merged from its draft (`edd405d`).

- The decision (`crates/podssh-relay/src/serve/listener.rs:93`): with `--sshd`, after the first byte
  that begins no TLS, `crates/podssh-relay/src/serve/sshd.rs:64` peeks up to four bytes within the
  same 30 s; `SSH-` goes to `crates/podssh-relay/src/serve/sshd.rs:90`, which dials the sshd by the
  role's way out, says `sshd from PEER, at the sshd as ADDR:PORT`, copies both ways with
  `TCP_NODELAY` and says its end; another start goes to the cleartext road, or to TLS with
  `--cleartext no`. An sshd that does not answer gets the client one line
  (`crates/podssh-relay/src/serve/sshd.rs:119`). The binary: `--sshd ADDR:PORT`
  (`crates/podssh-cli/src/flags/relay.rs:106`), read at `crates/podssh-cli/src/relay_serve.rs:150`
  (an address, else 64) and named in the first line; with another subcommand, 64. The manual (the
  row and a note of `relay serve`), `docs/relay.md` ("SSH on the relay role's port"),
  `docs/cli.md`, `docs/mesh.md` and `SECURITY.md` say it. The gate runs `relay_serve_sshd` in its
  step of the role's tests with `plain-ws` (`scripts/gate.sh`).
- `cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_sshd`: 8 passed (a
  version line and 64 KiB after it reach a stand-in sshd whole, and its line comes back, under the
  default policy; a line in three parts is waited for; OpenSSH's sshd answers on the role's port;
  `/health` beside the sshd gets the cleartext road and a record of TLS goes to TLS, neither to the
  sshd; with `--cleartext no`, SSH still reaches it; a start of `SSH` that stalls, and none, are no
  SSH after the bound, their bytes left, and `SSX` is no SSH at once; with no sshd, a version line
  gets no answer within 1.5 s and the cleartext road's 400 once a head ends; an sshd that does not
  answer gets the client the line, and the owner's line names it). `--test relay_serve_cleartext
  --test relay_serve_h2 --test relay_serve_quic`: passed (their `Door` has no sshd).
- `cargo test -p podssh-relay --features serve --lib serve::sshd`: 2 passed (the four bytes
  decide; another start decides at its first differing byte; a part waits).
- `cargo test -p podssh-cli --lib relay_serve::sshd`: passed (an address and a port alone,
  never a name, a port 0 or a bare port; the first line's words, and the host's proxy named for an
  address that it carries and not for the loopback).
- `cargo test -p podssh-cli --test relay_serve`: 27 passed (`serve_sshd`: OpenSSH's client on the
  role's port logs in to OpenSSH's sshd of `--sshd` with a key and runs a command whose output its
  shell computed; the first line names the sshd and the shell; the owner's line maps the client;
  `podssh proxy` through the same port still takes TLS's upgrade, and the cleartext road answers
  `/health`; with no `--sshd`, a version line gets no answer, the cleartext road answers 400 once a
  head ends, and OpenSSH's client gets no banner within 3 s. `serve_refuses_...`: a name in
  `--sshd` and `--sshd` with `relay status` are 64.)
- The plants `t644-peek-takes-bytes`, `t644-each-start-to-sshd`, `t644-stall-routed`,
  `t644-sshd-through-policy` and `t644-sshd-unread`: 5 caught.
- The crates whole at the merge: the relay crate with each serve feature and `quic`, 905 passed;
  podssh-ws 486; the CLI 1,948; 0 failed. Clippy and rustfmt clean.

# T-646: `--mint keys:` takes a file alone, so a role in a read-only image changes whom it mints for only by a rebuild

**Source:** GitHub #144 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The relay role's list of keys that may mint and pair is a file of its host. A role run from an image
with no writable volume changes the list by a rebuild; a URL is read as a relative path, and fails at
the start with a path that was never one.

## Premise

Read at `2042200`:

- `crates/podssh-cli/src/relay_serve.rs:271-300` reads `keys:` and makes the rest a path, with no
  other form; `crates/podssh-cli/src/relay_serve.rs` at `fed191c`, lines 292-299, reads it at the start, and a file that
  does not read stops it (78). The role behind a quick tunnel reads the same words
  (`crates/podssh-cli/src/node_quick_relay.rs:77`).
- The list is read again for each request: `crates/podssh-relay/src/serve/keys.rs` at `fed191c`, line 80, and
  `crates/podssh-relay/src/serve/keys.rs:87` says "this relay cannot read its list of keys";
  `docs/relay.md` at `fed191c`, line 849, says "read again for each request".
- `crates/podssh-relay/src/serve/mod.rs:160` holds the list as a path; the net's members are a source
  that the binary gives (`crates/podssh-relay/src/serve/keys.rs:33`), which `--mint net` reads from the
  owner's signed document (T-455): a list that comes from elsewhere and is signed exists already.
- A list fetched over HTTPS exists for Shadowsocks: a cap of 1 MiB
  (`crates/podssh-cli/src/shadowsocks/subscription.rs:24`), a day kept (`:26`), 20 s (`:28`), three
  redirects (`:30`), `https://` alone (`:65`), through `podssh_ws::client::https_get`
  (`PodUtils/podssh:crates/podssh-ws/src/client.rs:294`), kept by `crates/podssh-relay/src/cache.rs:80`.

## Approach

1. `--mint keys:https://...` (and `net,keys:https://...`): any other rest stays a path. The list is
   fetched once before the bind, through the host's proxy, with the trust of `--ca-file`; a fetch that
   fails stops the start (78), as a file that does not read does.
2. The copy is kept in the cache with the time it came, and fetched again each `--list-ttl SECS`
   (default 300); a copy older than the TTL and `--list-stale SECS` (default 3600) lets no one mint,
   and the refusal of a list that cannot be read holds. A fetch that fails leaves the copy to age.
3. The list's source is a trait of the role with a file and a URL behind it, read with no wait in the
   request's path, so that `keys::prove` stays as it is.
4. `docs/relay.md` says that a list of a URL is read again at its TTL, not at each request, and that
   its trust is TLS alone; `--mint net`, signed by its owner, is named as the stronger way.

## Decision

2026-11-05 (the drafting agent of T-646). The first fetch comes once the listener is bound and the
start gave up its privileges (T-629), before the first connection, on a runtime of its own whose
threads end before the role's: a start as root would else talk to the network, and read its answer,
with the privileges that the bind alone needs. A fetch that fails stops the start (78) all the same,
the port held a moment longer. Lost: the Approach's fetch before the bind. The copy lives in memory
alone: a start whose fetch fails stops, so a copy on disk would serve no start, and the issue's image
may have no writable cache. Lost: the Approach's copy in the cache. The role's list is an enum of a
file and a URL's copy (`List`), the fetch behind a trait (`Fetch`) that the binary implements over
podssh-ws's HTTPS client and a test with its own answers; each is read with no wait, and `keys::prove`
stays as it is. Lost: one trait object for both, as the binary starts a copy's fetches, which it finds
by the variant. An answer `200` is the list whatever it holds, so a page that is no list lets no key
mint, where a failure or another status leaves the copy to age. Lost: the old copy kept on an answer
that is no list, which keeps a key that its owner took off while a captive page or a cache's error
page answers. An `http://` URL is refused (64), not read as a path that no one names. `--ca-file`
beside `--cert` and `--key` is the list's trust, and beside `--acme` the trust of both; lost: a flag
of its own. The URL's host takes `--relay-addr` and `PODSSH_RELAY_ADDR`, read only when a URL is
named, so a role of a file reads nothing that it did not. `--list-ttl` is 1 to 86400 s, `--list-stale`
0 to 604800 s, and either with no list of a URL is 64. The relay behind a quick tunnel takes the same
words at the defaults, with the node's `--ca-file`; lost: `--list-ttl` on the node now.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws,quick,pair,grant,piping,code --lib serve::keys
cargo test -p podssh-cli --test relay_serve
cargo test -p podssh-cli --lib relay_serve
cargo test -p podssh-cli --test node_quick_relay
sh scripts/plant-each.sh --here t646-stale-copy-read
```

A role whose list is served by a test's HTTPS server mints for its keys alone; a key taken off the list
is refused after the TTL; a server that answers 5xx keeps the copy until TTL and stale pass, then no
key mints; an answer that is no list lets no one mint; a fetch that fails at the start exits 78; a
path that begins `keys:` and is no URL is a file as before. Planted: a stale copy that is still read,
and the test of the stale window fails.

## Done

2026-11-05, merged from its draft (`d69b76f`).

- The list's sources (`crates/podssh-relay/src/serve/keys/list.rs`): `List`, a file read again for
  each request or the copy of a URL's list, read with no wait, refused past its TTL and stale window,
  fetched again each TTL in the role's runtime, its lines (a fetch that failed, the first that worked
  after it, a count that moved, an answer that holds no key) to the binary; `Mint::Keys` and
  `Mint::Net` hold a `List`. The binary's fetch (`crates/podssh-cli/src/relay_serve/keys_url.rs`):
  `https://` alone, through the host's proxy, with the trust of `--ca-file`, 1 MiB, 20 s, three
  redirects, the URL shown by its host alone; `--list-ttl` and `--list-stale`; the first fetch after
  the bind (78 when it fails), its keys on the first line; `node --quick-tunnel --relay` takes the same
  words. The manual (the notes and the rows of `relay serve`, the row of `node --mint`),
  `docs/relay.md` ("A list of keys at a URL"), `docs/cli.md` and `docs/mesh.md` say it. The tests of
  `relay_serve.rs` moved to `crates/podssh-cli/src/relay_serve/tests.rs`, so that it stays within 500
  lines.
- `cargo test ... --lib serve::keys`: 8 passed (a copy read until its TTL and stale window pass,
  then no key in, and again after a fetch that works; an answer is the list, a page and bytes that are
  no text hold no key; the fetches again each TTL on a paused clock, a failure said once, the key taken
  off refused; and the tests of T-448 and T-455 on a `List`).
- `cargo test -p podssh-cli --lib relay_serve`: 24 passed (`https://` is a copy shown by its host, an
  `http://` URL 64, another rest a file; the bounds of `--list-ttl` and `--list-stale`, and 64 with no
  list of a URL; `--mint keys:https://...` and the words of the first line before a copy).
- `cargo test -p podssh-cli --test relay_serve`: 25 passed (`serve_list`: a role whose first fetch
  gets 503 exits 78 and names the URL's host alone; the list's key mints and another does not; a key
  taken off is refused after the TTL of 1 s; a server that answers 503 keeps the copy, then no key
  mints after the stale window of 2 s, then a fetch that works lets it in again; a page that is no
  list lets no key mint; no line holds the URL's path, which the server saw). `--test
  node_quick_relay`: 3 passed (the words of `--mint`, which the refusal keeps).
- Planted, a stale copy that is still read (`sh scripts/plant-each.sh --here t646-stale-copy-read`):
  caught (the test of the stale window failed).
- At the merge onto T-667, T-636 and T-637: the relay crate with each serve feature and `quic`, 884
  passed; podssh-ws 486; the CLI 1,939; 0 failed. Clippy clean after a test that needed `Debug` of
  `Lists` matched its `Err` instead; T-636's test of the role's counts takes its file as a `List`
  again (`.into()`). `relay_serve.rs`'s signals moved to `relay_serve/stopped.rs`, as the flags of
  T-667, T-636 and T-646 made it 503 lines; its tests were moved at T-636's merge.

# T-649: The relay role ends TLS for each name on its listener, so a node's own HTTPS service cannot be published by its name

**Source:** GitHub #147 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

An owner with one public port and a role on it can publish SSH through a pair, not a node's own HTTPS
site with its own certificate: the role answers each ClientHello with its own certificate before it
knows the name.

## Premise

Read at `2042200`:

- `crates/podssh-relay/src/serve/listener.rs:112` runs the handshake first; the name comes after, from
  the session (`crates/podssh-relay/src/serve/listener.rs:121`), and so does ACME's TLS-ALPN-01
  (`:115`). The issue reads these in `relay_serve.rs`, where they were before the listener moved to
  `podssh-relay`.
- A pair is found by its name, its role and a token (`crates/podssh-relay/src/serve/reverse/pairs.rs:306`).
- A reader of a ClientHello's name exists in a test's stand-in alone
  (`crates/podssh-relay/tests/opentunnel_stand_in/parse.rs:110` for the record's length, `:120` for the
  name), and routing by a name's label in OpenTunnel's road (crates/podssh-relay/src/opentunnel/wire.rs:206 at `b9c04657`).
- A node that ends a visitor's TLS with a name of its own exists for OpenTunnel (T-530):
  `crates/podssh-relay/Cargo.toml:193` says "the key and the CSR of its" name come from the binary.
- Publishing a local HTTP service at a public name is T-180 (`podssh funnel`, TLS at the quick tunnel's
  edge); this entry is the role's form, with TLS at the node.

## Approach

1. `podssh relay serve --publish NAME=PAIR`, repeatable; with none, nothing changes.
2. Before the handshake, a peek of the ClientHello within 10 s and 16 KiB: a name of the table, with no
   `acme-tls/1` for the role's own `--acme` name, goes to that pair's node with its bytes untouched; a
   cut or long record, no SNI, or another name goes to today's path. `acme-tls/1` for a published name
   goes to the node too, so that the node can take its own certificate.
3. A reader of the ClientHello in `podssh-relay` (out of the stand-in), with its tests for a record cut
   short and one too long.
4. The node's leg: the session's bytes as they came, through the reverse road's framing and the
   `open`, `ready`, then payload order that `crates/podssh-relay/src/serve/reverse/operator.rs` keeps,
   that order shared by both legs.
5. The node: `podssh node NAME --publish-tls TARGET` serves a TLS service of its host, or ends TLS
   itself with a certificate of ACME's TLS-ALPN-01 for NAME; the line says what the role sees (the name,
   never the bytes).

## Decision

2026-11-05 (the drafting agent of T-649). No row of `docs/decisions.md` settles these, and none
changes one; the first two go beside the calls of Q86 for the operator to confirm, as the issue asks
otherwise.

1. **A CA's validation of a published name goes to the node** (Approach, item 2), and the role's
   `--acme` name may not be published (64), so that the role's own validations stay the role's.
   Lost: the issue's "ALPN includes acme-tls/1 → the acceptor, whatever the name", with which a node
   could never prove its name, and the role, which holds no certificate of the name, would fail the
   validation anyway.
2. **PAIR is the name of one of the role's pairs (`p-...`), read at the start**, as the pair's file
   holds it; a node of `--publish-tls` names it on its first line. The owner keeps the pairs with
   `--pairs FILE`, makes the pair, and starts the role again with `--publish`; a node renews its pair
   at the role in its last day (T-592), so the name holds. Lost: a label (the role knows none); a
   binding at run time by the pair's stop token (a new request, and a pair's holder is not the role's
   owner, who alone chooses what its port publishes); a table read again on SIGHUP (a run's flags are
   fixed, and the role's nodes come back after its `1012`).
3. **A name matches with no case and no trailing dot**, as DNS compares names (RFC 4343) and as a
   TLS server reads a server name; the table holds exact names, no wildcard. Lost: the bytes as sent
   (a client may write capitals); `*.NAME` (a route that the owner did not write out).
4. **One record of 16 KiB at most, within 10 s**, peeked each 20 ms as T-644's peek is, inside the
   30 s of the handshake. A hello in two records, a second server_name or ALPN (RFC 8446, section
   4.2), and lengths that contradict each other are no hello, and go to the role's TLS, whose
   certificate is not the name's: a refusal, never a visitor sent to another node. Lost: the issue's
   head of 4 KiB (a hello with post-quantum key shares passes 1 KiB, and its record may hold 16 KiB);
   joining records (a reader of several records is more grammar where a mistake misroutes).
5. **The role is the session's operator in its own process**: a pipe whose far end
   `crate::serve::reverse::operator::leg` carries, as it carries a carrier's leg (T-595), so that
   `open`, `ready` and the bytes after it keep one order in one code for both legs (Approach, item
   4). Lost: the issue's `Outbox::over_raw` and an order extracted for two writers, a second place for
   it to drift.
6. **The contract's bounds hold** for a published session: 64 MiB, the bound of 1 MiB for a visitor
   slower than its node (`1011 relay backpressure`), and the pair's life. Lost: no bound (a way around
   the role's limits, on a socket that carries the node's other sessions); a flow control of one
   session, which the reverse road has not, and which podssh's own clients keep with the layer's
   window that a visitor does not speak. `docs/relay.md` points a site of large files to T-180.
7. **After the visitor's end of its input, the node's bytes go on until it ends the session or is
   silent for the role's `half_closed`** (15 s, T-671). Lost: an end at once, which loses the answer to
   a client that half-closes; no bound.
8. **A name whose pair is not the role's, ended, or has no node, closes the connection**, with a line
   on stdout. Lost: the role's own TLS, whose certificate a visitor would see for a name that it is not.
9. **The node: `--publish-tls TARGET` is a road of its own, before each other** (`node_publish.rs`):
   no resumable layer and no end-to-end channel, as a visitor speaks neither; a TARGET beside it, and
   each flag of another road, of the layer, of the channel, of a grant or of `--ask`, is refused (64);
   `--plain` and `--no-e2e` are what it is already. `--acme SITE` names the published name, where the
   Approach's "for NAME" would read as the label of `podssh node NAME`; `--acme-directory URL` beside
   it, as on `relay serve`; the ACME directory is reached with the trust of `--ca-file`, as the relay.
   Lost: a switch beside a positional TARGET (the Approach gives TARGET to the flag); the layer and
   the channel above a visitor's TLS.
10. **The node's first order of a certificate starts at its first `online`**, as the validation reaches
    it only through the role then, and one that fails with no certificate kept stops the node (69), as
    `relay serve --acme` stops; renewals that fail keep the certificate, as there. Each request to the
    CA is a connection of its own through `HTTPS_PROXY` when it is set, as `relay serve --acme`'s
    (T-447), beside the node's socket as its renewal of the pair is (T-592): asked with `--acme`, so no
    exception of rule 2 is new. Lost: an order at the start (a validation before the node's socket
    fails); a node that serves with no certificate.
11. **A line on the role's stdout** names the name, the visitor's address and the pair at the start,
    and the bytes each way at the end, as the sshd's (T-644). Lost: no line.
12. **The tests** go into `relay_serve_publish` (`relay_serve_reverse.rs` is near 500 lines), beside
    the Prove's own line, which stays; the reader's tests take the ClientHellos of RFC 8448 (section
    3) and RFC 9001 (appendix A.2), and those that rustls writes, captured on the loopback.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws,quick,pair,grant,piping,code --test relay_serve_reverse
cargo test -p podssh-cli --test relay_serve_node
cargo test -p podssh-relay --features serve --lib -- serve::sni serve::published
cargo test -p podssh-relay --features serve,plain-ws,quick,pair,grant,piping,code --test relay_serve_publish
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_sshd --test relay_serve_cleartext --test relay_serve_h2
cargo test -p podssh-relay --features serve,plain-ws,quic --test relay_serve_quic
cargo test -p podssh-cli --lib -- relay_serve::publish node_publish
cargo test -p podssh-cli --test relay_serve
sh scripts/plant-each.sh --here t649-route-by-case t649-record-past-16-kib t649-second-name-taken
sh scripts/plant-each.sh --here t649-peek-takes-bytes t649-each-hello-published t649-bytes-before-ready
sh scripts/plant-each.sh --here t649-acme-name-published t649-target-beside t649-publish-unread
```

A published name reaches a test's HTTPS server behind a node, and the client sees that server's
certificate, not the role's; the role's own names, a client by address and a cut ClientHello go to the
role as before; `acme-tls/1` for the role's name is the role's. Planted: a route that matches a name
in another case only, and the test of the case fails. Planted too: a record past 16 KiB waited for,
and the reader's test of a long record fails; a second server_name taken, and its test fails; a peek
that takes the bytes, and the published name's test fails at its handshake; each hello sent to the
node, and the test of the role's own name fails; the visitor's bytes sent before the node's `ready`,
and the published name's test fails; the name of `--acme` published, and its unit test fails; a
TARGET beside `--publish-tls` taken, and its unit test fails; `relay serve` that gives its listener no
table, and the binary's test of a published name fails.

## Done

2026-11-05, merged from its draft (`c8a1360`); each test below passed at the merge.

- The role: `crates/podssh-relay/src/serve/sni.rs` reads a ClientHello's server name and whether it
  offers `acme-tls/1` alone, from one record of 16 KiB at most; `crates/podssh-relay/src/serve/published.rs`
  holds the table of `--publish` and peeks within 10 s; the listener asks it before its own TLS
  (`crates/podssh-relay/src/serve/listener.rs`), and a routed connection is a session of the pair's
  node through `crates/podssh-relay/src/serve/reverse/publish.rs`. The binary: `relay serve --publish
  NAME=PAIR` (`crates/podssh-cli/src/relay_serve/publish.rs`, repeatable, named in the first line,
  64 for a row out of shape or the name of `--acme`, and with another subcommand); `node
  --publish-tls TARGET`, with `--acme SITE` and `--acme-directory URL`
  (`crates/podssh-cli/src/node_publish.rs`, `crates/podssh-cli/src/node_publish_end.rs`). The
  manual (the rows of `relay` and `node`, and a note of each), `docs/relay.md` ("A name published on
  the relay role's port"), `docs/cli.md`, `docs/mesh.md` and `SECURITY.md` say it; the gate runs
  `relay_serve_publish` in its step of the role's tests (`scripts/gate.sh`).
- `cargo test -p podssh-relay --features serve --lib -- serve::sni serve::published`: passed (the
  names of RFC 8448's and RFC 9001's hellos; `acme-tls/1` alone a validation, beside `h2` or in an
  empty list not; each part of a record waits, a record past 16 KiB, of no bytes, or a hello longer
  than its record is none; HTTP, SSH, a record of data and a version of no TLS are none at once; a
  second name, a second ALPN, and a name with a blank, a NUL, a `/` or a byte past ASCII are none; a
  table of rows lower-cased, its refusals; a name in another case or with a trailing dot is its route).
- `cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_publish`: passed (the
  published name, as written and in capitals, reaches the node's HTTPS server, whose leaf the client
  gets, never the role's, and 256 KiB come back whole; the role's own name and the loopback's address
  get the role's leaf and `/health`, and the cleartext road `/health`, with no session of the node; a
  hello of rustls's for the published name cut in half goes to the role's TLS after the wait, which
  answers; `acme-tls/1` of the role's name gets its leaf of TLS-ALPN-01 and the handshake alone, and of
  the published name the node's; a name whose pair has no node, or names none, closes, the role's line
  saying why; rustls's hellos read as the role reads them). `--test relay_serve_sshd --test
  relay_serve_cleartext --test relay_serve_h2 --test relay_serve_quic`: passed (their `Door`
  publishes nothing).
- `cargo test -p podssh-cli --lib -- relay_serve::publish node_publish`: passed (the rows and the
  first line's words, the name of `--acme` refused; each flag of another road beside `--publish-tls`
  refused, `--plain` and `--no-e2e` taken; `--acme` alone refused; a name of `--acme` out of shape).
- `cargo test -p podssh-cli --test relay_serve_node`: passed (`serve_publish`: the role with
  `--pairs` and `--publish`, `podssh node --publish-tls` before an HTTPS server of Python's `ssl` with a
  certificate of openssl's for the name alone; Python's client of the name gets that certificate and
  its answer, of the role's own name the role's and `/health`; the node's first line names the pair,
  and the role's line the name). `--test relay_serve`: passed (a row with no pair, the name of
  `--acme`, and `--publish` with `relay status`, 64).
- The plants of the Prove: 9 caught.
- The crates whole at the merge onto T-433: the relay crate with each serve feature and `quic`, 950
  passed; podssh-ws 521; the CLI 1,975; 0 failed. Clippy clean after a test's type of a change and
  its words was named; rustfmt rewrapped lines.

# T-671: The relay role's forward road drops a target's bytes after the client's Close, where the contract keeps them

**Source:** the draft of T-632, 2026-11-04.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The relay's contract keeps a target's bytes coming after a client's WebSocket Close, until the
target closes or is idle for 15 s, and then closes with `1000 client half-closed, target idle for
15s`. podssh's relay role shuts the target's write side at the client's Close and ends the session
at once, so a reply that the target sends after the end of its input never reaches a client of the
role's forward road.

## Premise

- `docs/relay.md:619` says "is no TCP half-close. But the target's bytes still come after the client's",
  measured on the default relay on 2026-10-09.
- `crates/podssh-relay/src/serve/forward.rs:321` says "return End::Client;": the client's Close
  ends the pump of both ways, after `to_target.shutdown()`.

## Approach

1. At the client's Close, the role shuts the target's write side and keeps the way down open until
   the target closes (Close `1000 target closed`) or is idle for 15 s (Close `1000 client
   half-closed, target idle for 15s`), as the contract says.
2. A contract test beside `crates/podssh-relay/tests/relay_serve_contract.rs`: a target that answers
   500 ms after the end of its input; its answer comes after the client's Close.

## Decision

2026-11-04 (the drafting agent of T-671). No row of `docs/decisions.md` settles these, and none
changes one; none is a call of policy.

1. **The role holds its answer to the client's Close by a builder of podssh-ws's session,
   `RelaySession::holding_close_answer`**, which only the role's `/connect/` takes: its reader then
   returns the Close and sends none, and the role's own Close, after the target's bytes, is the
   answer (RFC 6455, section 5.5.1, lets a side send data until it sent its Close). Each other user
   of the crate keeps the reader's echo. Lost: a reader that never echoes (each client, and `pipe
   ws-listen:`, would answer by hand); a second reader of the role's socket.
2. **A link of the resumable layer (`/v1/layer/`) still ends at its client's Close**
   (`AfterClose::Ends`): a link is not the session, the layer's `END` is its half-close (T-632), and
   a link that its client retires must free its pump at once. Lost: the 15 s on each link, which
   would hold a retired link's pump and pipe.
3. **The silence is counted from the target's last byte, or from the Close when it came later**, as
   the measurement of 2026-10-09 reads (GitHub's answer 0.4 s after the Close, the relay's Close
   15.4 s after it). Lost: 15 s from the Close alone.
4. **The 15 s is a field of the role's limits (`Limits::half_closed`)**, so that a test waits 1 s;
   no flag of `relay serve` sets it, as the contract fixes it. The close's words name the window's
   seconds, the contract's on the default. Lost: a constant (a test of 15 s); a flag (nobody asked).
5. **After the client's Close the role reads nothing more of the client**: nothing follows a Close,
   and a client that went away is found at the next write to it, or at the window's end. Lost: a
   reader of the client's socket to the end.
6. **A side effect, kept**: a client's Close before a lazy dial now hears the reason that the role
   always meant to send, `1000 client closed before the target was dialed`, where the reader's echo
   went first and took its place.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_half_close
cargo test -p podssh-relay --features serve --lib serve::forward
cargo test -p podssh-relay --features serve,plain-ws --test session_relay_resume
sh scripts/plant-each.sh --here t671-close-ends-the-session t671-silence-from-the-close
```

A new test as in item 2; planted, the old end at the Close, it fails. A target that answers, then
holds its connection in silence, gets the role's Close 1 s after its answer, not 1 s after the
client's Close; planted, the silence counted from the Close, it fails. The layer's road is unchanged.

## Done

2026-11-04, merged from its draft (`b84add1`).

- After a client's Close, `/connect/` shuts the target's writing side and keeps carrying the
  target's bytes, then closes with `1000 target closed`, or with `1000 client half-closed, target
  idle for 15s` once the target was silent 15 s since its last byte, as `docs/relay.md` says; a
  link of `/v1/layer/` still ends at the client's Close. podssh-ws's session holds its answer to a
  Close where its owner asks (`holding_close_answer`), so the role answers once the target ends.
- `cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_contract --test
  session_relay_resume`: 16 and 6 passed; `--features serve --lib serve::forward`: 2; the relay
  crate with each serve feature and podssh-ws whole: 1,318 passed, 0 failed. Plants
  `t671-close-ends-the-session` and `t671-silence-from-the-close` caught. Clippy and rustfmt clean.
- 2027-01-02: the default relay waits 24 h since its version 2027-01-02-r2, and 15 s only for a client that is gone or that
  closed before its first byte. The role does the same, and its limits are that relay's: 24 h of silence, 7 days of session and
  30 s for a dial. A target that is silent for 16 s after the Close and then answers is heard, and a client that let its
  connection go holds no session (`relay_serve_half_close`, 4 tests on Linux). Both plants are caught.

# T-677: A role with some 200 pairs or more does not start again: its file of pairs is read as a file of the cache

**Source:** the drafting agent of T-636, 2026-11-05 (a defect that it saw beside its work).
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh relay serve --pairs FILE` keeps up to 4,096 pairs, and writes each into FILE; at its start it
reads FILE again. It read FILE as a file of the cache, whose reader refuses more than 64 KiB, and a
pair takes a few hundred bytes of it: a role with some 200 pairs or more did not start again (78),
and its pairs were lost to each node and operator.

## Premise

- `crates/podssh-relay/src/serve/reverse/pairs.rs` at `8462c35`, line 438, said "let text =
  crate::cache::read_private(path)?;", and line 31 says "pub const MAX_PAIRS: usize = 4096;".
- `crates/podssh-relay/src/cache.rs` at `8462c35`, line 45, said "pub const MAX_FILE: u64 = 64 *
  1024;", which `read_private` held each file to.

## Approach

A private read with a bound of its caller's (`cache::read_private_up_to`); the file of pairs takes 4
MiB, and T-636's file of counts, which had a copy of the reader for its 16 MiB, takes the same one.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,pair --lib -- serve::reverse::pairs
sh scripts/plant-each.sh --here t677-pairs-at-the-cache-s-cap
```

A role with 400 pairs, a file over 64 KiB, starts again with each of them; planted, the file read as
a file of the cache, the test fails.

## Done

2026-11-05. `cache::read_private_up_to(path, most)`, of which `read_private` is the cache's case; the
file of pairs is read up to 4 MiB (`FILE_MOST`), and the file of counts of T-636 through the same
reader. The test `a_file_larger_than_a_file_of_the_cache_is_read_again` makes 400 pairs, checks that
their file is over 64 KiB, and finds the first and the last after a restart: passed; planted
(`t677-pairs-at-the-cache-s-cap`), it fails: caught. `cargo test -p podssh-relay --features
serve,plain-ws,quick,pair,grant,piping,code,quic --lib -- pairs:: usage cache`: 35 passed. Clippy and
rustfmt clean.

# T-704: `podssh relay serve` has flags for the idle cut, the session time, the byte cap and the connect time

**Source:** GitHub #169 (2026-11-07).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The relay role publishes six limits and enforces them. An operator can change one of them,
`--keepalive`. The idle cut, the session time, the byte cap and the connect time are compiled-in
constants, so an operator whose path has a shorter flow timeout, or who moves large files, must
patch and rebuild the binary.

## Premise

- `crates/podssh-relay/src/serve/mod.rs:136` (`impl Default for Limits`) holds the six values: 10 s,
  180 s, 12 h, 64 MiB, 25 s and 15 s.
- The CLI plumbs one of them: `crates/podssh-cli/src/relay_serve.rs:88` (the settings row),
  `crates/podssh-cli/src/relay_serve.rs:149` (`get("keepalive")`),
  `crates/podssh-cli/src/relay_serve.rs:143` (the parser, 1 to 3600 s) and
  `crates/podssh-cli/src/relay_serve.rs:234` (`Limits { keepalive, ..Limits::default() }`).
- `/relays.json` is written from `cfg.limits`: `crates/podssh-relay/src/serve/docs.rs:130` writes
  `connect_timeout_ms`, `idle_timeout_ms`, `max_session_ms` and `max_session_bytes`. It does not
  write the keepalive.
- `half_closed` is read at `crates/podssh-relay/src/serve/forward.rs:170`. It bounds the drain
  after a client's Close and has no field in the contract.
- A client only lowers its budgets to the published values. `PodUtils/podssh:crates/podssh-relay/src/relay.rs:81`
  takes the margin from the compiled cap, and `PodUtils/podssh:crates/podssh-relay/src/relay.rs:82` uses
  `checked_sub` and a floor of 1 MiB. A published cap never makes a client underflow, and a larger
  published value never raises a client budget.
- The compiled caps come from the `pod-services` facts through `limit()` in
  `crates/podssh-relay/src/relay.rs`. `Limits::default()` still holds literals.

## Approach

1. Add `--idle SECONDS` (1 to 86400), `--session-hours H` (1 to 168), `--max-session-mib M`
   (1 to 4096) and `--connect SECONDS` (1 to 120). Each has a settings row, a parser beside the
   `--keepalive` one, and a place in the `Limits` literal at
   `crates/podssh-cli/src/relay_serve.rs:234`. A bad value is a usage refusal (exit 64), as
   `--keepalive`'s is.
2. The defaults are the `pod-services` facts that `crates/podssh-relay/src/relay.rs` reads, not
   the literals of `Limits::default()`, so that the role and the clients have one source. Move
   `Limits::default()` to the same facts, or add a test that ties them. Add no host or list of
   another party.
3. Leave `half_closed` as it is.
4. Write in `podssh man` and `docs/relay.md`: a value above the compiled default moves the
   server's cut only; a client keeps its own lower budgets and its own warning.
5. Run `cargo todo remap` on each edited file.

## Decision

2026-11-09 (Q-169a, Q-169b), the calls of the triage:

- A limit above the compiled default is allowed. The manual says that clients keep their own
  lower budgets. Lost: a refusal of values above the default. A server that cuts later is a valid
  choice for an operator, and a client stays safe, as it only lowers.
- The keepalive is not added to `/relays.json`. It would change the pinned contract
  `2026-10-03-r2`. A later ask goes to the `pod-relay` crate of PodUtils/podcrates (T-047), which
  will own the contract's copy. Lost: a new field now. A client that reads an unknown field is
  not a reason to change a pinned contract.
- The floors of the issue (4 MiB, 30 min) are not used. A client never underflows on a published
  cap (`checked_sub` and a floor of 1 MiB), so the bounds above are for the operator's sense, not
  for a client's safety.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay_serve
cargo test -p podssh-relay serve::
python scripts/check-relay-limits.py
```

A unit test for each parser (the bounds and the refusal). A test of the role with `--idle 2`: its
`/relays.json` says `idle_timeout_ms` 2000, and a quiet session ends with 1001. A test with
`--max-session-mib 1` ends a session with 1009. With no flag, the document holds the facts' values.

## Done

2026-11-09: drafted (DRAFT T-704, `4a53edaa`) and merged by the main session. The Premise held.

- `Limits::default()` (`crates/podssh-relay/src/serve/mod.rs`) reads the facts through `relay.rs`:
  the new `relay::connect_timeout()` (the fact `connect-timeout-ms`), `relay_idle_secs()`,
  `session_time_cap()` and `session_byte_cap()`. The keepalive (25 s) and `half_closed` (15 s) stay
  literals: no fact holds them.
- `crates/podssh-cli/src/relay_serve/limits.rs` (new): one parser for each of `--keepalive` (1 to
  3600 s, as before), `--idle` (1 to 86400 s), `--session-hours` (1 to 168), `--max-session-mib` (1
  to 4096) and `--connect` (1 to 120 s); a bad value is a usage refusal (64). The rows are in
  `flags/relay.rs`, and the refusal of a serve flag elsewhere names them (`relay_cmd.rs`).
- `/relays.json` publishes the values in force; no keepalive field is added (the Decision). The
  manual (`notes_relay.rs`), `docs/relay.md` and `docs/relay-operator.md` say that a value above the
  default moves this role's cut only.
- Tests: `limits::tests` (3, 10 with the module's others: passed); `serve::docs::tests::
  relays_json_publishes_the_limits_in_force`; `tests/relay_serve.rs`'s `serve_limits::
  the_limit_flags_are_published_in_relays_json_and_a_bad_one_is_refused` (`--idle 5`, read through
  `relay info`). `cargo test -p podssh-cli --test relay_serve`: 28 passed; `cargo test -p
  podssh-relay --features serve --lib serve::`: 130 passed; `python scripts/check-relay-limits.py`:
  ok; clippy (the gate's lints) and rustfmt: clean.
- At the merge, the draft's two tests of the cuts through `podssh proxy` failed: podssh's own client
  carries a session past a cut, so a test of the client cannot show the role's cut. They are tests of
  the role on a raw socket now (`crates/podssh-relay/tests/relay_serve_limits.rs`): the idle cut
  closes a silent session with `1001 idle timeout` after 2 s, not before. The byte cap's test found
  a defect of the role, T-732.

# T-713: `podssh relay conform --relay-host HOST [--reverse] --json`

**Source:** PodUtils/podcrates#35, cfb's ask A-S-06 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

cfb builds a relay as a Worker. It needs one command that says whether a relay host keeps the contract that
`docs/relay.md` writes, so that its CI and a deployment can gate on it. `relay spec` reads the published
document and compares facts; it does not use the relay.

## Premise

- Read: `relay` has `status`, `info`, `trace`, `rank`, `spec`, `pair`, `serve` and the pair verbs; `--json`
  goes with `status`, `info`, `trace` and `rank` only (`crates/podssh-cli/src/relay_cmd.rs:136`). There is no
  `conform`.
- Read: `relay spec` checks a document against facts (`crates/podssh-cli/src/relay_spec.rs:1-12`).
- Read: the checks exist as tests against podssh's role: `crates/podssh-relay/tests/` (`e2e.rs`, `limits.rs`,
  `pair.rs`, `failover.rs`). They run in-process; none runs against a host.
- Read: a probe with `?dial=lazy` dials no target (Q89, AGENTS.md section 5 rule 2).

## Approach

1. `podssh relay conform --relay-host HOST[:PORT] [--reverse] [--target HOST:PORT] [--json]`. Each check is
   one object: `id`, `clause` (the section of `docs/relay.md`), `verdict` (`pass`, `fail`, `skip`),
   `detail`, `ms`. The exit is 0 for no fail, 1 for a fail, 69 for a host that did not answer.
2. Forward checks with no target: token mint and its form, an upgrade with no token (the refusal), the
   `?dial=lazy` path, WebSocket ping and pong, the keepalive frame, the close codes, the idle cut. With
   `--target`, one echo through the relay, and the refusal of a private target.
3. `--reverse`: make a pair, the node's `hello`, an `open` of an operator leg, a byte each way, `close`, the
   refusal of a bad stop token, the status, then end the pair. The pair is the checker's; it is revoked at the
   end, also on an error.
4. A relay that offers an extension (`liveness` of T-712, the layer, the renewal) gets its checks from its own
   offer; no offer means `skip`.
5. No credential in the output or in argv. The token is minted and discarded in the process.
6. Refuse `HOST` that is the default relay unless `--relay-host` names it (a person's choice).

## Decision

- **The host must be named.** `conform` needs `--relay-host`, one host; `PODSSH_RELAY` and the default
  list are not read for it. Step 6 then holds by construction: the default relay is checked only when a
  person names it. Lost: refusing the default host by its name (a list that changes), and taking
  `PODSSH_RELAY` (a variable that a script sets is no person's choice).
- **A token in a URL.** The check of the query string uses a token of one session (`POST
  /v1/mint?once=1`, `"once": true`), then spends it in a header, so that no log keeps a token of
  worth. A relay that mints none (the default relay) gets `skip`. Lost: a token of 72 h in the URL (a
  credential in logs, against AGENTS.md section 4), and `fail` for each relay that takes `?token=`
  (the contract allows it, so the default relay would fail a check of its own contract).
- **The target with no `--target`.** The sessions of `?dial=lazy` that send no byte go to `--target`,
  else to `github.com:22` (`ping::relay::REFERENCE`, which `rank` uses too); no byte is sent, so
  nothing is dialed. The private target is `169.254.169.254:80`, the metadata address, link-local in
  every policy. Lost: an address of a public party hardcoded here.
- **The idle cut** is waited for when `/relays.json` publishes `idle_timeout_ms` of 300 s or less; it
  runs on a quiet session beside the other checks, so that a run takes about the cut. Longer is `skip`.
  Lost: a flag to wait for any cut (a run of 3 min against the default relay is fine; hours are not).
- **The stand-in's faults.** `scripts/fake-relay.py` gets the modes `wrongclose` (a Close before the
  dial answered 1011, in `fake_lazy.py`) and `querytoken` (`scripts/fake_conform.py`); its diagnostics
  moved to `scripts/fake_diag.py` to keep it under 500 lines, and it refuses a link-local target in
  each mode, so that the check of a private target never makes the stand-in dial the metadata address.
- **Extensions** come from the relay's offers: `ext.renew` (`/v1/renew/`, 404 or 405 is `skip`),
  `ext.halt` (`reverse.halt` of `/relays.json` or `halt` of the `hello`), `ext.liveness` (T-712, open:
  read from the `hello`, always `skip` until its contract is written) and `ext.layer` (`forward` of
  `/relays.json`, `skip`: the layer's own tests check it). Nothing of this belongs in podcrates: the
  command uses `pod-ws` and `pod-relay`'s public calls only (Rule Q3).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay_conform
```

New test: the command against podssh's own role (in-process) passes each check; against a stand-in relay
with a planted fault (a wrong close code, a token that works in a query string) it fails that check and
exits 1.

## Correction

- The role sends no keepalive and keeps no idle cut on a session of `?dial=lazy` before its dial
  (`crates/podssh-relay/src/serve/forward.rs`, `first_then_dial`): it only reads the client's frames. So
  the keepalive and the idle cut (Approach step 2) are checked on a session that the relay dialed, to
  `--target`, and are a `skip` with no `--target`.
- `?token=` is in the contract ("Tokens": the query and `/t/<token>/` forms are for clients that cannot
  set headers), and podssh's role takes the header alone on `/connect/` (`serve/forward.rs`). The check
  of a token in the query string (the Prove's plant) is podssh's rule against credentials in URLs; see
  the Decision.
- The private target goes with no `--target` too: it takes a token alone and dials nothing.

## Done

Done, 2026-11-17. The draft The code: `crates/podssh-cli/src/relay_conform.rs` (the report, the
exit, the plan), `relay_conform_forward.rs` (documents, mint, upgrades, lazy, Ping, Closes, private
target, target bytes), `relay_conform_quiet.rs` (keepalive, idle cut), `relay_conform_reverse.rs` (the
pair, node, operator, status, wrong stop token, extensions, stop); `relay_cmd.rs` (the verb, `--reverse`,
`--target` and `--json` with it), the flag rows (`flags/relay.rs`), the positional help, the manual
(`man/notes_relay.rs`, the exit row of `man/data.rs`), `docs/cli.md`, `docs/relay.md`
("Diagnostics"); the stand-in's modes. Tests: `crates/podssh-cli/tests/relay_conform.rs` (the role
passes each check; `wrongclose` and `querytoken` fail theirs with exit 1 where the stand-in that
behaves does not; usage 64; a host that does not answer 69), and unit tests in the three modules.

Merged and run the same day: `cargo test -p podssh-cli --test relay_conform` 6 passed (the role passes each check;
the stand-in's `wrongclose` and `querytoken` each fail their check, exit 1); `--lib` 1207 passed; `cargo test -p
podssh-cli` whole 2379 passed, 0 failed (the stand-in relay's scripts changed with it); the manual's tests, clippy (the
gate's lints) and rustfmt clean. Live, against the default relay `tcp.ssh.relay.ajam.dev`: the run found two checks
stricter than the contract, both repaired. `private-target` wanted `403`, where the default relay refuses a blocked
range with `400` before any dial (`TODO/roads.md:8528` knew it): either refusal passes now, a `502` fails. And
`ext.renew` failed on the default relay's `400` that lists its reverse paths, where `pod-relay`'s `renew` reads only
`404` and `405` as no renewal: the check reads that `400` as "no renewal" (podcrates asked to read it the same in
`renew`, COORD-098). Then `podssh relay conform --relay-host tcp.ssh.relay.ajam.dev --reverse --target github.com:22`:
22 passed, 0 failed, 5 skipped (a token of one session, renewal, halt, liveness and the layer, none offered), exit 0.

# T-721: An exit on the reverse road that a Worker calls, with fixed denies and counters

**Source:** PodUtils/podcrates#35, cfb's ask A-S-13 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A Cloudflare Worker has no SSH key of a member. It needs egress from a node: a connect to a target, with a
signed allowlist of targets, fixed denies (private ranges, port 25, metadata addresses) and a counter of
bytes and connects for each caller. Today the exit serves the owner's own forward road only.

## Premise

- `crates/podssh-cli/src/node_exit.rs`, `node_exit_own.rs`: the exit of T-431 serves the owner's key.
- `crates/podssh-relay/src/serve/policy.rs:1`-`15`: the fixed denies for the relay role (private ranges,
  port 25, `--routes`). A node's exit has its own check; the two must share one.
- `crates/podssh-relay/src/serve/usage.rs`, `usage_keyed.rs`: counters for each key exist in the role.
- `PodUtils/podssh:crates/podssh-relay/src/grant/mod.rs:1`: a grant is a certificate for one session; the model fits a
  Worker's call.
- Fixed denies later use the policy of podcrates T-099 (`pod-broker`); this entry keeps `policy.rs` as the
  source until then.

## Approach

1. A node route `exit` that accepts a caller whose key is in a signed allowlist (the net's, T-430) or who
   holds a grant (T-226), and takes the target in the first frame.
2. Apply the denies of `serve::policy` at the node, before the dial; refuse with the words of the role.
3. Count bytes, connects and refusals for each caller; show them in `podssh status --json` of the node.
4. A stand-in Worker in the tests: an HTTP client that opens the reverse road with a grant. No Cloudflare
   account (owner, 2026-11-09): offline only.

## Decision

1. **A grant of the exit is the route `+exit` of the node's principal** (`node:SHA256:.../+exit`), which
   podssh maps an exit's ask to before `pod-relay`'s door redeems it
   (`crates/podssh-relay/src/reverse/exit_caller.rs`). A route's name never holds a '+' (`check_node_name`), so a
   grant of a route never opens the exit, nor one of the exit a route. Lost: a change of `pod-relay`'s `Door` to
   take `Ask::Exit` (Rule Q3: podcrates' crate; the mapping needs none); the bare route name `exit` (a node may
   have a route of that name, and its grant would open the exit); a new flag `--grant-exit` (one more row, man
   page and parse for what `--grant-route +exit` says).
2. **Who issues an exit's grant**: the node's own key, or a member whose policy lets it out through the exit
   itself (`Asks::Egress`), so a grant never reaches more than its issuer; never a key of `--allow`, which the
   exit never lets out (T-431). Lost: the issuers of the node's routes (an `--allow` key would then lend the
   egress that it does not have).
3. **A caller of a grant goes to public addresses alone**, never to a range of `--routes` nor to the node's own
   host, refused in the role's words that name no address (GitHub #126). The issuer of a grant is not known at
   the dial (`Redeemed` reaches the dial as a line), so the issuer's ranges cannot be checked there. Lost: the
   member's words, which name the address and the range (they map the node's network for a stranger); the
   issuer's own ranges (needs the issuer at the dial: a change of `pod-e2e`).
4. **One check, shared**: `Policy::port_allowed` is public, and the exit asks `exit_caller::denied_port` and
   `exit_caller::outside` (the role's `Policy::unlisted`) where it asked `serve::policy::public` and its ranges.
   A member keeps the exit's own words for an address (its tests name them); port 25 has the role's words for
   each caller. Lost: a copy of the check in `node_exit.rs` (the two drift); the role's words for a member's
   address (they say less to the owner's own members, and T-431's tests hold the exit's).
5. **Metadata addresses**: `169.254.169.254`, `fd00:ec2::254` and `100.100.100.200` were refused already
   (link-local, unique-local, CGNAT); Azure's `168.63.129.16` is public in form, and `public_v4` now refuses it,
   for the role and the exit alike. Lost: a list of metadata addresses apart from `public` (two places to read).
6. **The bytes are counted at the channel's link**, the caller's ciphertext with its framing, in
   `exit_caller::serve` around `ends::serve_asked`. The exit's target must stay a `TcpStream`: `pod-e2e`'s
   handover downcasts it (`PodUtils/podcrates:crates/pod-e2e/src/hold/mod.rs`), so a meter on it would end each
   exit session at an upgrade in place. Lost: a meter on the target (breaks the handover); `TCP_INFO` of a
   duplicated socket (Linux only, and the duplicate holds the socket open after the session); an ask of
   podcrates for a hook of plain bytes (not needed for counts of a caller; it can come later).
7. **The counts of a process**: `exit_caller::counts()`, at most 1,024 callers (the one seen least recently
   forgotten), written by a thread of the node each 2 s while a count moved to `exit-LABEL.json` of the cache,
   which `podssh status` reads (it asks no node, as for `renews`, T-710). Refusals are the exit's own (its denies,
   the net's verdict for an address, a dial that failed); a key that the admission or the door refused never
   reaches the exit, and is the channel's event. Lost: a field of `status` that asks the node (a listener, Rule 2);
   the role's `serve::usage` ledger (it counts tokens of a relay, not keys of a channel, and keeps days).
8. **The allowlist is the net's signed document** (T-430): a Worker whose key the owner adds as a member, with a
   rule `exit:NODE`, already goes out (T-431). No new allowlist file. Lost: a file of `--exit-callers` (a second
   door beside the net's, unsigned).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib -- node_exit node_exit_count grants::tests
cargo test -p podssh-cli --test status -- the_counters_of_an_exit_s_callers_are_shown_by_label
cargo test -p podssh-relay --features pair,serve,grant --lib -- reverse::exit serve::policy
cargo test -p podssh-relay --features pair,serve,grant --test reverse_exit_caller
sh scripts/plant-each.sh --here t721-deny-skipped t721-refusal-counted-as-connect
```

Plants: skip the deny check (`t721-deny-skipped`: the grant's caller reaches the private target, and
`denies_a_grant_s_caller_the_range_of_members_and_never_dials_it` fails); count a refused connect as a success
(`t721-refusal-counted-as-connect`: `denies_port_25_in_the_role_s_words_and_counters_count_a_refusal` fails).

## Correction

- 2026-11-17: the exit already checked each address by the role's `serve::policy::public` (T-431), but not port 25:
  a member could reach port 25 through the exit. The two now share `exit_caller::denied_port` and
  `exit_caller::outside`.
- 2026-11-17: the caller "in a signed allowlist" exists: a member of the net's document whose policy lets it reach
  `exit:NODE` goes out (T-431, `crates/podssh-cli/src/net/admit.rs`). The new caller is the one with a grant.
- 2026-11-17: `pod-relay`'s door refuses a grant for an exit's target ("a grant names a node, or a route of it, never
  an exit's target", `PodUtils/podcrates:crates/pod-relay/src/grant/door.rs`); podssh maps the ask to the route
  `+exit` before the door (Decision 1), so podcrates needs no change.
- 2026-11-17: the grant is `pod-relay`'s (`PodUtils/podcrates:crates/pod-relay/src/grant/door.rs`), which
  `crates/podssh-relay/src/grant.rs` re-exports; podssh has no `grant/mod.rs` of its own.
- 2026-11-17: `serve::usage` counts a relay's tokens by key and by day; a node's exit has no token. Its counts are
  `crates/podssh-relay/src/reverse/exit_count.rs`.
- 2026-11-17: `podssh status` has no `--json`: it writes one line of JSON always. The field is `exits`.
- 2026-11-17: the Prove named `--test node_exit` of podssh-cli, which does not exist: the exit's tests are the
  library's (`crates/podssh-cli/src/node_exit_tests.rs`), now with `denies_*` and `caller_allowlist_*`; the counts'
  are `crates/podssh-cli/src/node_exit_count.rs`'s and `crates/podssh-relay/src/reverse/exit_count.rs`'s. The relay
  test needs the feature `grant` too. The stand-in caller is the end-to-end channel over a pipe: a Worker's HTTP is
  the relay's, which the exit never sees.

## Done

2026-11-17 (drafted on `draft-t721`, then merged, built and run).

Written:

- `crates/podssh-relay/src/reverse/exit_caller.rs` (new): `denied_port`, `outside`, `not_dialed` over the role's
  `Policy`; `GRANT_ROUTE`; `counts()` of the process; `serve`, `ends::serve_asked` with each exit's connect and
  refusal counted and the link metered; `redeem` (feature `grant`), the exit's door beside the routes'.
- `crates/podssh-relay/src/reverse/exit_count.rs` (new): `Counts`, `Row`, `Tally`, `Metered`, with unit tests.
- `crates/podssh-relay/src/serve/policy.rs`: `port_allowed` public; Azure's `168.63.129.16` not public; tests.
- `crates/podssh-relay/src/reverse.rs`: the two modules.
- `crates/podssh-relay/tests/reverse_exit_caller.rs` (new): 4 tests, the stand-in caller.
- `crates/podssh-cli/src/node_exit.rs`: port 25 before the resolve; a granted caller (`granted_checked`); each
  address by `exit_caller::outside`; the writer of the counts at `ready`.
- `crates/podssh-cli/src/node_exit_tests.rs`: `denies_port_25_*`, `denies_the_metadata_*`, `caller_allowlist_*`.
- `crates/podssh-cli/src/node_exit_count.rs` (new): the file `exit-LABEL.json` and `status`'s `exits`.
- `crates/podssh-cli/src/grants.rs`: the exit's door and issuers; `--grant-route +exit` mints; a test.
- `crates/podssh-cli/src/node_unix_open.rs`, `channel.rs`: `exit_caller::serve` in place of `ends::serve_asked`.
- `crates/podssh-cli/src/status.rs`, `lib.rs`; `crates/podssh-cli/tests/status.rs` (one test).
- The manual: `man/notes.rs` (`exits`), `man/notes_grant.rs`, `flags/grant.rs` (`+exit`).
- `docs/cli.md` ("The exit of the net", `podssh status`, the grant), `docs/mesh.md` (section 5), `docs/relay.md`
  (the metadata address), `docs/STATUS.md` (a row, UNVERIFIED).
- `scripts/plants/t721-deny-skipped.patch` and `scripts/plants/t721-deny-skipped.plant`;
  `scripts/plants/t721-refusal-counted-as-connect.patch` and `scripts/plants/t721-refusal-counted-as-connect.plant`.
- `scripts/plants/t431-exit-public-check.patch`, made again on the new check (its old hunk no longer applied): the
  same mutation, each address taken for a public one; caught: UNVERIFIED.

Results at the merge, 2026-11-17: `cargo test -p podssh-relay --features pair,serve,grant --test reverse_exit_caller`
4 passed; `--features serve --lib -- serve::policy reverse::exit` 15 passed; `cargo test -p podssh-cli --lib --
node_exit grants status man::` passed once `llms.txt` and `llms-full.txt` were written again; `--test exit --test
exit_routes --test m6_exit --test status` passed (`status`'s live tests ignored, as before); `podssh-relay --features
quick,serve,plain-ws --test quick_exit` 2 passed. Planted (`sh scripts/plant-each.sh --here`): `t721-deny-skipped`,
`t721-refusal-counted-as-connect`, and the plants of the changed check `t431-exit-public-check`,
`t432-own-address-dialled`, `t635-any-address-of-a-name`, `t635-any-private-with-a-range` and `t635-routes-unread`: 7
caught, 0 missed. Clippy (the gate's lints, `pair,serve,grant` and podssh-cli) and rustfmt clean; the citations moved by
`cargo todo remap`.

2026-11-17: the gate's `macos` at `aae18e8` (run 44158003478) failed `caller_allowlist_a_member_reaches_the_range_and_is_
counted`: "the exit reached its target: Cut". The test's target wrote its word and closed with the caller's bytes unread,
which resets the connection, and the exit reads a reset as a cut: a race that macOS lost. The target reads to the end
before its close now, here and in `tests/quick_exit.rs`, which had the same target. `--features quick,pair,serve,grant
--test reverse_exit_caller --test quick_exit`: 5 runs in 5 passed.

# T-722: A lease header `X-Relay-Lease` on the forward and reverse roads

**Source:** PodUtils/podcrates#35, cfb's ask A-S-14 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** blocked

## Problem

A caller that holds a lease (a short token of one use, bound to a target and a window) sends it in
`X-Relay-Lease` in place of a relay token. The relay role and the reverse road must accept it, and the
client must send it, with no token in a URL.

## Premise

- `crates/podssh-relay/src/serve/tokens.rs`, `crates/podssh-relay/src/token.rs`: the role reads a token
  from the request; `/v1/mint` (`serve/mod.rs:245`) issues one.
- `PodUtils/podssh:crates/podssh-relay/src/grant/mod.rs:1`: a grant (T-226) is the same idea, inside the channel. A lease
  is outside it: it lets the upgrade pass.
- No `lease` header exists in `crates/podssh-relay` (grep, 2026-11-09): the hits are mailbox leases.

## Approach

1. Write the lease's wire form in `docs/relay.md` (fields: audience, target, window, nonce, signature).
2. The role checks it before the upgrade on `/connect/`, `/v1/layer/` and the reverse road's open; a lease
   spent is refused (the table of `grant/spent.rs`).
3. `--lease-file PATH` on `ssh`, `proxy`, `operator`; the file's mode is checked as a key's.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve --lib serve::lease
cargo test -p podssh-cli --test relay_serve -- lease
```

Plants: accept a lease twice; accept an expired lease. Each fails its test.

## Blocker

The header's parse and check live in `pod-relay`, which podcrates T-111 gives. Podssh takes the crate in
its release, then does the work here. (T-111 also holds the Access service-token headers of A-C-04; take
both at one tag.) Until then, write the Approach step 1 only.

# T-723: The versioned wire document of the relay and the reverse road, with test vectors

**Source:** PodUtils/podcrates#35, cfb's ask A-S-15 (COORD-014, PodUtils/podcrates#38)
**Category:** docs
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The contract of the relay is in `docs/relay.md` and in a pinned copy. The reverse road's frames, the
layer's frames and the codecs are written in code and in `docs/reverse.md` and `docs/design.md`. Another
implementation (podnet, a Worker) has no one document with a version and no vectors to test against.
Podcrates T-120 takes the document at its import; podssh writes it first.

## Premise

- `crates/podssh-relay/src/serve/docs.rs:4`: `/llms-full.txt` serves a pinned copy of the forward contract.
- `crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt`: the forward contract, as the default relay
  gives it.
- `docs/reverse.md`, `docs/design.md` (section 5): the reverse and layer frames, in prose.
- `docs/design.md:1605`: a test vector exists for iroh's tickets only.

## Approach

1. Write the new file docs/wire.md: a version number, the forward road, the reverse road (pair, `open`, frames, close
   codes), the layer (`HELLO`, `CLOSE`, resume), `/v1/mint`, grants. Each rule is one short sentence.
2. Write `PodUtils/podssh:crates/podssh-relay/tests/vectors/*.json`: bytes in hex for each frame and each error, made by the
   codecs and checked by a second reader that shares no code with them (a small Python script in `scripts/`).
3. A test of each codec reads the vectors. A change of a vector needs a change of the version.
4. Tell podcrates T-120 (COORD issue `(to podcrates)`) which commit holds the document.

## Decision

1. **Six files of vectors, one for each part of the page**: `forward.json` (the WebSocket frames of the
   forward road), `tokens.json` (`/v1/mint`), `reverse.json` (the legs' frames and the control
   messages), `closes.json` (the reverse road's close table), `layer.json` (the records, the decoder's
   refusals, the secret and the proofs) and `grants.json`. Lost: one file for all, whose diff of a
   change names no part; one file for each record, 60 files for a reader to open.
2. **Every byte comes from a reading of the codecs' source** at podcrates `v0.67.0` (`1d7e983`):
   the modules `record`, `decode` and `secret` of `pod-session`; `reverse::framing`, `reverse::control`,
   `reverse::closes` and `grant::cert` of `pod-relay`; `frame` and `close` of `pod-ws`; and podssh's
   `crates/podssh-relay/src/serve/tokens.rs`. A script of the
   session's scratchpad wrote them (not committed: the Rust test is the codecs' own check of each).
   No layout was guessed. Left out, each for want of a deterministic encoder or of a codec in podssh:
   the forward upgrade's request (its `Sec-WebSocket-Key` is drawn), a pair's tokens and the tokens of
   one session and the challenges (drawn), the end-to-end channel (Noise, `pod-e2e`), and a forward
   close's classification (`pod-ws`'s `forward_close`; the page points to `docs/relay.md`).
3. **A token's parts, never a whole token, in `tokens.json`**: `expiry` and `mac`, and the test joins
   them. A whole token of the contract's form is what `scripts/check-repo.py` flags as a live
   credential. Lost: an allowance in that check for the file, a hole in a scan of secrets.
4. **The second reader is three files**: `scripts/check-wire-vectors.py`, with `scripts/wire_check_parts.py`
   (the layer, the grants and the versions) and `scripts/wire_ed25519.py` (RFC 8032, as the standard
   library has no Ed25519), each under 500 lines. It reads the close table, the node's refusals and the
   versions from `docs/wire.md` itself, so a row changed on the page and not in the vectors fails.
   `--plant` changes one character of the first vector of each file in memory and passes only when each
   is found.
5. **"A change of a vector needs a change of the version"** is held by a digest: section 8 of the page
   lists each version with the SHA-256 of the vector files, and the script fails when the newest row's
   digest is not the files'. Lost: a test that compares the files with git's `HEAD` (no history in a
   shallow checkout), and a version in each vector (a change of one vector would not touch the others').
6. **The Prove takes the feature `grant`** beside `pair,serve`: the grants' codec is behind it, and
   without it `grants.json` would be read by the script alone. The test's file is gated on `pair` and
   `serve`, and its module of grants on `grant`.
7. **The gate and CI run both readers**: a line of `scripts/gate.sh` (the step `libs`, beside the relay
   role's tests) runs the test, and a step of `.github/workflows/build.yml` runs the script and its
   plants. The citations of both files that the insertions moved were moved by hand (no `cargo todo
   remap` in a draft): `TODO/relay.md`, `TODO/repo.md` and `TODO/robustness.md`.
8. **No row in `AGENTS.md`, section 3**: one row there moves about 25 citations of `AGENTS.md` in
   `TODO/`, which a draft cannot remap. The main session may add it with `cargo todo remap AGENTS.md`:
   "Change the bytes of a road (a frame, a record, a token, a close, a grant), or read them in another
   program | `docs/wire.md`, its vectors in `crates/podssh-relay/tests/vectors/`".

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features pair,serve,grant --test wire_vectors
python scripts/check-wire-vectors.py
python scripts/check-wire-vectors.py --plant
python scripts/check-repo.py
```

Plant: change one byte of a codec; the vector test fails.

## Correction

- The codecs are no longer podssh's (Rule Q3, T-684): the layer's records, decoder and secrets are
  `pod-session`'s, and the reverse road's framing, control messages, close table and grants are
  `pod-relay`'s, of PodUtils/podcrates at the tag that podssh pins (`v0.67.0`). podssh-relay re-exports
  them (`podssh_relay::session`, `podssh_relay::reverse`, `podssh_relay::grant`), and the test calls them
  through those re-exports; podssh changes no codec here. The forward road's frames are `pod-ws`'s,
  through `podssh_ws::frame`. Only the relay role's tokens are podssh's own code
  (`crates/podssh-relay/src/serve/tokens.rs`).
- "A test vector exists for iroh's tickets only" (`docs/design.md:1605`) held at the reading of the
  entry; since T-712, `docs/relay.md:2114` gives vectors of the liveness member too, and
  `pod-identity`'s tests pin the key of the seed `0x11` (which `grants.json` uses, so both agree).
- The Approach's `HELLO` is the layer's `GREETING` and `OPEN` (`Hello` in `pod-session`): the page
  names those records.
- The vectors' path is this repository's: `crates/podssh-relay/tests/vectors/`.

## Done

2026-11-17 (drafted on `draft-t723`, then merged, built and run). Written:

- `docs/wire.md`: wire version 1; conventions, the forward road, `/v1/mint`, the reverse road (pairs,
  sockets, frames of each leg, control messages, close codes with retry and resume), the layer (records,
  handshake, secret, proofs), grants, the form of each vector file, and the versions with the digest.
- `crates/podssh-relay/tests/vectors/`: 117 vectors: `forward.json` 12, `tokens.json` 8,
  `reverse.json` 24, `closes.json` 35, `layer.json` 33, `grants.json` 5.
- `crates/podssh-relay/tests/wire_vectors.rs` with `crates/podssh-relay/tests/wire/` (`common.rs`,
  `forward.rs`, `tokens.rs`, `reverse.rs`, `closes.rs`, `layer.rs`, `grants.rs`): 15 tests.
- `scripts/check-wire-vectors.py`, `scripts/wire_check_parts.py`, `scripts/wire_ed25519.py`.
- `scripts/gate.sh` (step `libs`) and `.github/workflows/build.yml` (job `checks`) run them.

Measured in the draft (the one run that a draft may make): `python3 -I scripts/check-wire-vectors.py`:
"117 vectors of 6 files, wire version 1: ok", exit 0; `--plant`: each of the six planted changes
found, exit 0; a changed name in `tokens.json` fails on the digest, exit 1. `wire_ed25519.py` passes
RFC 8032's test 1 and gives the key of seed `0x11` that `pod-identity`'s test pins.

Results at the merge, 2026-11-17: `cargo test -p podssh-relay --features pair,serve,grant --test wire_vectors` 15 passed
after one repair of the test (a temporary dropped while its decoded frame still borrowed it: `reverse.rs` keeps the
bytes in a binding); the codecs refused no vector. `python3 -I scripts/check-wire-vectors.py`: 117 vectors, ok;
`--plant`: each planted change found. Planted in a codec: the MAC's input of `serve/tokens.rs` changed by one byte fails
`tokens::each_minted_token_is_the_page_s` and `tokens::each_token_is_taken_or_refused_as_the_page_says`. Clippy (the
gate's lints, with `pair,serve,grant` and with `serve,plain-ws,quick,quic`) clean; rustfmt applied. The draft's hand-moved
citations were put back and moved by `cargo todo remap` instead.

Step 4: COORD-107 (#304), opened from this text with the commit of the merge, `04f141b`:

> **COORD-NNN: the wire document of podssh, for T-120 (to podcrates)**
>
> podssh's `docs/wire.md` (wire version 1) is at commit COMMIT of PodUtils/podssh: the forward road,
> `/v1/mint`, the reverse road (pairs, frames of each leg, control messages, close codes), the
> resumable layer (records, handshake, secret, proofs) and grants, each rule one sentence. Its 117
> test vectors are `crates/podssh-relay/tests/vectors/*.json`; podssh's test reads them through
> `pod-session`, `pod-relay` and `pod-ws` at `v0.67.0`, and `scripts/check-wire-vectors.py` reads them
> from the page alone. For podcrates' T-120 (A-S-15, PodUtils/podcrates#35): take the page and the
> vectors at that commit; a change of a vector needs a new version of the page (its section 8).
>
> state: open at TIME (UTC)

# T-732: The relay role's byte cap let a fast target carry any amount past it, until the next tick

**Source:** the merge of T-704 (its test of `--max-session-mib 1`), 2026-11-09.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A session of podssh's relay role with a byte cap of 1 MiB carried 8 MiB of a target on the loopback
to the client, then closed with `1009 session byte cap`. The contract's cap is of the session's
payload, both ways together; a role that passes eight times its cap is no cap, and a client's
budget, which counts on the cap, is wrong by as much.

## Premise

- Read: `crates/podssh-relay/src/serve/forward.rs`: the pumps counted the bytes in `moved`, and only
  the limits' loop compared it with the cap, each `TICK` (500 ms); a target on the loopback sends 8
  MiB in less.
- Read: `crates/podssh-relay/src/serve/http_road/pumps.rs` and `sessions.rs`: the HTTP road's
  watch did the same, each 500 ms.

## Approach

Each pump charges its bytes against the cap before it passes them on, in one step (a compare and
swap on the forward road, the session's lock on the HTTP road): it passes what the cap still takes,
then ends the session with `1009 session byte cap`. The tick's check stays for the time and the idle
cut.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_limits --test http_road
```

A target that sends 8 MiB through a role capped at 1 MiB reaches the client with exactly 1 MiB, then
`1009 session byte cap`, on each road; planted, the code before the change, each test fails.

## Done

2026-11-09: `crates/podssh-relay/src/serve/forward.rs` (`charge`) and
`crates/podssh-relay/src/serve/http_road/pumps.rs`: each pump stops at the cap. The tests
`relay_serve_limits::the_byte_cap_ends_a_session_that_carries_more_with_1009` and
`http_road::the_byte_cap_stops_the_target_s_bytes_at_the_cap`: planted, the code before the change,
each fails (8 MiB and more than 1 MiB came); with the change, `--test relay_serve_limits` 2,
`http_road` 9 and `relay_serve_contract` 16 passed, and `--lib serve::` 130.

2026-11-10: a defect that its own test found at random. `the_byte_cap_stops_the_target_s_bytes_at_the_cap`
(`crates/podssh-relay/tests/http_road.rs`) failed 5 runs in 15 with `--all-features` beside the other
tests of the target, never alone: the client got 0 bytes, then `1009 session byte cap`. The cap
ends the session at once, and `Session::ready` (`serve/http_road/sessions.rs`) answered `Ended`
before it looked at the bytes due, so the bytes under the cap that waited for the client's next
fetch were never sent; it showed when the target's burst passed the cap before the first fetch.
`ready` now gives the bytes due before the end (a newer answer still gives way first), as the
forward road gives the cap's bytes before its 1009. Measured: 20 runs of `cargo test -p
podssh-relay --all-features --test http_road`, 0 failed (before: 5 of 15); `--lib` and the role's
serve targets, each passed.

# T-748: `relay serve`: a cap on the open connections of an address and in all, and a pause after a failed accept

**Source:** PodUtils/podnet#438 (COORD-020 of podnet, 2026-11-11): the owner's review of donor projects, relayed by the podnet session, block "airhand 13" (donor sqlpxc/airhand, MIT).
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The relay role's accept loop spawns a task for each TCP connection and bounds none: not for one address, not in
all. One client can hold thousands of connections (30 s each before TLS begins); past the descriptor limit,
`accept` fails and the loop retries at once, so the role uses a whole core while every client is refused.

## Premise

- The review: the accept loop of `crates/podssh-cli/src/relay_serve.rs` (`let Ok((tcp, peer)) = accepted else
  { continue };`, then a spawn), with no count and no pause (lines 448-454 at `4489df2`; the loop is at
  `crates/podssh-cli/src/relay_serve.rs:401` since the change).
- The review: `crates/podssh-relay/src/serve/brake.rs:76-104` (`Who`) already groups an IPv4 address and an
  IPv6 /64; `crates/podssh-cli/src/relay_serve/limits.rs:1-11` has no bound of connections.

## Approach

A slot for each connection, held for its life, counted by `Who` and in all: `--max-connections-per-address N`
and `--max-connections N` (0 no limit), published in `/relays.json` with the other limits; a refused connection
closed before TLS and said once a minute for each address; behind the edge, the visitor's address as
`brake.rs` reads it; after a failed `accept`, a pause of 100 ms and one line a minute. The defaults are a
Decision of the entry. The block's Proposal and Acceptance in PodUtils/podnet#438 are the full text.

## Decision

2026-11-11. The defaults: 256 open connections for each address, and no cap in all. One client session holds
one connection, so 256 leaves room for an office behind one address and still bounds one client's flood; a cap
in all stands only for the descriptors, which the pause after a failed accept now covers. A peer on the
loopback counts in all alone: a proxy or an edge in front of the role is on the loopback, and its visitors
would else share one count (at accept, before TLS, no visitor's address is known). Lost: the donor's 128 for
each address (made for a remote desktop); a cap in all by default (a number that fits no host's descriptors);
the visitor's address of `brake.rs` at accept (it is read from a request, after TLS).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay_serve serve_slots
```

Per address 2: a third idle connection is closed at once, and a new one is taken once one of two ends; two
addresses of one /64 share a count; a silent connection stops counting at `HANDSHAKE_WAIT`; with `ulimit -n 64`
and 200 idle clients, the role's CPU over 3 s is under a tenth of a core. Planted: no pause after a failed
accept, and the CPU test fails.

## Done

2026-11-11. `crates/podssh-relay/src/serve/slots.rs`: a slot for each accepted connection, held for its life
(`Slot::holding`), counted by `Who` and in all; over a cap the connection is closed before TLS and one line a
minute is said for its address; after a failed accept the loop pauses `ACCEPT_PAUSE` (100 ms) and says one line
a minute. The caps are `Limits::connections`, from `--max-connections-per-address` and `--max-connections`
(0 for none, to 1,000,000; `crates/podssh-cli/src/relay_serve/limits.rs`), published in `/relays.json` as
`max_connections_per_address` and `max_connections`; `docs/relay.md` and the flags' rows say so.
`crates/podssh-cli/src/relay_serve.rs` (500 lines before) gave its `ServeArgs` to
`crates/podssh-cli/src/relay_serve/args.rs`. Tests: `serve::slots` (an address over its cap, a place freed,
one /64 one count, the loopback in all alone, no cap, the line once a minute), 3 passed; `limits` (the
defaults, 0, a bad value refused); `/relays.json` publishes both; `--test relay_serve serve_slots`, 2 passed:
with `--max-connections 2` a third idle connection is closed at once and said, and a freed place is taken
again; with the role's descriptors lowered to 64 by `prlimit` and 200 idle clients, the role used under 30
ticks of CPU in 3 s and said that it pauses. Planted (`scripts/plants/t748-no-accept-pause.patch`): no pause,
and the role used 292 ticks in 3 s, the whole core; the test failed. clippy (serve's features) and rustfmt
clean; `-p podssh-relay --features serve --lib serve` 136, `-p podssh-cli --lib` 1,083, `--test relay_serve` 30,
each in a namespace with the loopback alone.

# T-764: `relay serve` serves a static cover site for each cover name, and an unknown name gets the site's own 404

**Source:** GitHub #225 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "A static site per
published name" and its rules COVER-1 to COVER-3. Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The relay role answers each name as itself: a visitor who opens it in a browser gets JSON or the
role's 404, and `/health` names the service and the version. The tester asks that a name that the
owner publishes as a cover answer as an ordinary site, from a static tree, and that no
unauthenticated response name PodUtils, the version or the contract.

## Premise

- One listener reads the name before any handshake (`crates/podssh-relay/src/serve/sni.rs:1-9`)
  and routes it (`crates/podssh-relay/src/serve/listener.rs:1-12`); a name of `--publish
  NAME=PAIR` goes to its pair's node, whose own TLS answers it
  (`crates/podssh-relay/src/serve/published.rs:1-13`).
- The role's router answers its contract's paths and a 404 of its own for the others
  (`crates/podssh-relay/src/serve/mod.rs:325-363`); no source file of `crates/podssh-relay/src/serve/` serves a static
  tree (searched 2026-11-13).
- `/health` names the service and the version
  (`crates/podssh-relay/src/serve/docs.rs:19-24`; docs/relay.md's "podssh's own relay",
  `docs/relay.md:63-66`).

## Approach

1. `podssh relay serve --cover NAME=DIR`: a name whose TLS the role ends (its own `--acme` name,
   or a name of its certificate) and whose requests with no token go to DIR's files: `index.html`,
   assets with their types, `robots.txt`, the site's own 404 page for an unknown path, a `Server`
   header of a common server, no header or body that names podssh (COVER-2, COVER-3).
2. An unknown name on the listener gets the cover's 404 where a cover is set (COVER-1).
3. Which requests reach the role behind a cover is T-767's (the surfaces), and the delegated
   handshake T-765's; this entry is the site.

## Decision

2026-11-13. The issue's title is marked "[DEFERRED]": its author asks that the work be recorded
and done later. So: P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10 (the author asked for it later; the role's documented
contract works without it), and `blocked` (the author's mark is a start condition).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_cover
```

`relay_serve_cover` asks the page, an asset, `robots.txt`, an unknown `Host`, a traversal and the
site's 404; each answer's `Server` is the configured one, and no body holds "podssh", "PodUtils",
"podcrates", "contract" or the contract's tag. Planted: the role's own 404 on the cover, and the
test fails.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `podssh relay serve --cover DIR --cover-server VALUE --cover-name NAME --control-socket PATH`
  serves the static site from `pod-cover::Site`, read once at the start; unknown names and
  traversal paths get the site's exact 404.
- Role listeners share one pair table (`serve/cover.rs`, `serve/listener.rs`), and the cleartext
  road answers the cover site under `--cover`.
- `crates/podssh-relay/tests/relay_serve_cover.rs`: 8 passed.

# T-765: The delegated handshake, server side: a temporary credential under the name's own chain for an authenticated client

**Source:** GitHub #225 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "Delegated handshake, server
side" and its rules DELEG-1 to DELEG-3. Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

Behind a cover site (T-764), the tunnel and the site share one name. The tester asks that the
server hold a certificate only for a name it owns, and that it answer an authenticated client
with a temporary credential that validates against the same chain and name (as TLS's delegated
credentials, RFC 9345, do), while any other connection gets the site. The tester rules that this
belongs in `pod-tls`, not in a road.

## Premise

- The role's TLS server is `pod-tls`'s (`crates/podssh-ws/src/tls_server.rs:1-12`), a crate that
  podssh took (`TODO/PROGRESS.md`, state item 7), whose work is done in PodUtils/podcrates (Rule
  Q3, `docs/decisions.md`).
- The role takes its certificate from `--cert` and `--key` or from ACME
  (`crates/podssh-cli/src/flags/relay.rs:57-62`), proven by TLS-ALPN-01 on the listener
  (`crates/podssh-relay/src/serve/listener.rs:115`).
- A published name's key is the node's, never the role's
  (`crates/podssh-relay/src/serve/published.rs:5-8`), as DELEG-1 asks.
- No source file of the workspace issues a delegated credential (searched 2026-11-13 for
  "delegated").

## Approach

1. Research first, in this entry's notes: RFC 9345 in rustls (none as of the reading) and in
   the servers and browsers that speak it; what "authenticated" means before the handshake
   (a value in the ClientHello that only a holder of the relay's key could make, as REALITY's
   clients do), and the replay of it (T-758).
2. Ask PodUtils/podcrates by a COORD issue `(to podcrates)` for the server side in `pod-tls`:
   a credential with a short validity signed by the name's leaf key, served to an authenticated
   ClientHello, the plain chain to any other.
3. podssh's role takes the tag and serves the cover to each other connection (DELEG-2).

## Decision

2026-11-13. The issue's two rows of the delegated handshake are two entries, this one and T-766,
as the table has them: the server side is the larger change, and each side has its own test; lost:
one entry for both, of more than a week's work (RULES: no XL). The issue's title is marked
"[DEFERRED]": so P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10, and `blocked` (the author's mark is a start condition). The
code belongs in `pod-tls` of PodUtils/podcrates (DELEG-3, Rule Q3), asked by a COORD issue when
the work starts.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_cover --test relay_serve_cover_credential
```

An unauthenticated probe of the name gets a valid chain and the cover's page; an authenticated
client gets a credential signed by the operator's pinned Ed25519 issuer key and bound to the
connection's TLS exporter; a capture of both shows one certificate chain.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `serve::routes::delegate` answers `POST /v1/delegate` for a token; credentials are signed by
  the pinned operator Ed25519 issuer key (`--cover-issuer-key`, `--cover-issuer-public`) and
  bound to the TLS connection's exporter (`serve/cover.rs`, `relay_serve/cover.rs`).
- The relay checks the pinned issuer key, name, validity window, exporter binding and single-use
  spent set on the live upgrade before opening a tunnel; wrong or replayed credentials get the
  site's exact 404.
- `crates/podssh-relay/tests/relay_serve_cover.rs` (8 passed, including `one_chain` comparison)
  and `crates/podssh-relay/tests/relay_serve_cover_credential.rs` (5 passed).

# T-766: The delegated handshake, client side: podssh verifies the temporary credential against the same chain and name

**Source:** GitHub #225 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "Delegated handshake, client
side" and its gate ("a test fails when the temporary credential has a different issuer or
validity window"). Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A client of the delegated handshake (T-765) must ask for it in a way that only an authenticated
client can, and accept the credential only when it chains to the name's certificate within its
validity; else it must refuse, never fall back to trusting it.

## Premise

- podssh's client TLS is `pod-tls`'s, with one verifier, rustls's `WebPkiServerVerifier`, and no
  way to turn checks off (`crates/podssh-ws/src/tls.rs:1-13`); `pod-tls` is taken (Rule Q3,
  `docs/decisions.md`).
- No client of the workspace asks for a delegated credential (searched 2026-11-13).

## Approach

1. Ask PodUtils/podcrates, in the same COORD issue as T-765, for the client side in `pod-tls`:
   the authenticated ClientHello, and a check of the credential's signature by the leaf, its
   validity (at most RFC 9345's 7 days, and within the leaf's), and its name, after the chain's
   own check.
2. podssh offers it only for a relay host that the user marked as a cover (a setting), and says
   in `doctor` whether the host answered with a credential.

## Decision

2026-11-13. A separate entry from T-765, as the issue's table has two rows (see T-765's
Decision). The issue's title is marked "[DEFERRED]": so P3, `backlog`, `open`, and the entry is in
"Parked open work" of `TODO/PROGRESS.md`. Lost: P2 in M10, and `blocked` (the author's mark is a
start condition). The code belongs in `pod-tls` of PodUtils/podcrates (Rule Q3), asked by a COORD
issue when the work starts.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib delegated
cargo test -p podssh-cli --test doctor_cover --test cover_credential
```

A credential of another issuer, one past its window, one of another name and one of another
exporter are each refused by name, and the session does not start.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `podssh_ws::delegated` verifies the Ed25519 signature against the pinned issuer public key, the
  name, validity window and TLS exporter binding on the live connection; `--cover-credential`
  enables it on the relay road (`cover_choice.rs`) and `podssh doctor --cover NAME` checks it
  (`doctor/cover.rs`).
- `cargo test -p podssh-ws --lib delegated`: passed; `crates/podssh-cli/tests/doctor_cover.rs`:
  2 passed; `crates/podssh-cli/tests/cover_credential.rs`: 4 passed.

# T-767: `relay serve --cover` takes the unauthenticated documents off the public listener, and a test lists each public route

**Source:** GitHub #225 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "Unauthenticated surfaces
removed" and its rules SURF-1 to SURF-3; its section "Relations" (PodUtils/podnet#168, the
surface half). Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The role answers `/health`, `/relays.json`, `/trace`, `/llms-full.txt` and `/v1/probe/*` to anyone.
Each tells an observer what the server is. The tester asks that they leave the public listener for
a local socket, that the token mint be the only public endpoint (a `POST` with a body), and that a
test fail when a new unauthenticated route appears without an entry in an allow-list.

## Premise

- The router: `crates/podssh-relay/src/serve/mod.rs:325-363`; the list of the role's own paths,
  `crates/podssh-relay/src/serve/mod.rs:292-295`.
- The probes need no token (`crates/podssh-relay/src/serve/probe.rs:11`).
- These documents are the relay contract's, which podssh's clients read from any relay host:
  `docs/relay.md:63-66` and the section "Diagnostics" (`docs/relay.md:991-995`); `podssh relay
  spec`, `relay status`, `relay info` and `relay trace` ask them, and `doctor --stream` asks the
  probes.
- The role has no local control socket: no file of `crates/podssh-relay/src/serve/` binds a
  `UnixListener` (searched 2026-11-13).

## Approach

1. The surfaces leave the public listener only with `--cover` (T-764): a role that answers as
   itself keeps its contract. Under `--cover`, the documents and the probes are served on a unix
   socket of the owner's (mode 0600), which `podssh relay status --socket PATH` reads; on the
   public listener they get the cover's 404 (SURF-1).
2. Under `--cover`, `/v1/mint` takes only a `POST` with a body (SURF-2); a key's signed mint
   (T-448) is already a POST with a body.
3. A test enumerates the router's public routes (a table that the router and the test share)
   and fails on a route that is not in the allow-list (SURF-3), with or without `--cover`.

## Decision

2026-11-13. The surfaces leave the public listener only under `--cover`. Lost: removing them for
every role, as SURF-1 reads, since they are the relay contract that podssh's own clients read
from each relay host (the rank, `relay spec`, `doctor --stream`); a role with no cover gains
nothing by hiding them, as its name is a relay's. A change of the contract itself would be the
operator's. The issue's title is marked "[DEFERRED]": so P3, `backlog`, `open`, and the entry is
in "Parked open work" of `TODO/PROGRESS.md`. Lost: P2 in M10, and `blocked` (the author's mark is a
start condition).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve --lib serve
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_cover --test relay_serve_cover_credential --test relay_serve_contract
```

Under `--cover`, each document's path and every unauthenticated role route on the public listener
gets the cover's exact 404 and the control socket answers the documents; without, the contract's
tests pass unchanged. Planted: a new route added to the router alone, and the enumeration test
fails.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `serve/surface.rs` holds the router allow-list; under `--cover`, all 9 `Reach::Token` routes
  and `/v1/pair` require a verified cover credential, documents and probes move to
  `--control-socket`, `/v1/mint` takes only a POST with a body, and the cleartext road serves
  only the cover site.
- `crates/podssh-relay/tests/relay_serve_cover.rs` (8 passed) and
  `crates/podssh-relay/tests/relay_serve_cover_credential.rs` (5 passed, including full router
  enumeration `every_route_is_the_sites_404_under_a_cover`).

# T-768: One name for each relay deployment: no wildcard shared across deployments, and a lapsed name fails closed

**Source:** GitHub #225 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "Certificate hygiene per
deployment" and its rules CERT-1 and CERT-2. Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Two deployments that present one wildcard certificate are linked by it. The tester asks for one
name per relay, from a public CA, renewed automatically, no wildcard shared across deployments;
and that a name whose node is gone fail closed.

## Premise

- `--acme NAME` gives one name from a public CA, renewed in the role; `--cert FILE` takes any chain
  (`crates/podssh-cli/src/flags/relay.rs:57-62`), with no check of a wildcard.
- A published name is refused with a wildcard (`crates/podssh-relay/src/serve/published.rs:67`).
- CERT-2 holds for a published name: a pair that ended, or none of that name, closes the
  connection, and no TLS of the role answers for it
  (`crates/podssh-relay/src/serve/reverse/publish.rs:48-55`).

## Approach

1. `relay serve --cert` with a chain whose leaf names a wildcard, or more than one name, says so
   on its first line (a warning, not a refusal: the owner may have one name's wildcard), and
   `--cover` (T-764) refuses it.
2. The manual's section of `relay serve` says why one name per deployment, and that `--acme` is
   the way to it.
3. A test of CERT-2 at the listener: a published name whose pair ended gets a closed connection,
   never the role's certificate.

## Decision

2026-11-13. A warning, not a refusal, without `--cover`. Lost: a refusal of each wildcard, which
would break owners who use one name's wildcard for one deployment. The issue's title is marked
"[DEFERRED]": so P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10, and `blocked` (the author's mark is a start condition).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test cover_refusal
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_publish --test relay_serve_cover
```

A wildcard leaf and an `--acme` mismatch are refused (78) in both modes; two names warn and each
must be named under `--cover`. A lapsed published name gets no certificate. Planted: skip the
leaf's names, and `cover_refusal` fails.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `relay_serve::cover::hygiene` refuses a wildcard leaf and an `--acme` name mismatch (exit 78)
  with or without `--cover`; `--cover-name` is required for each covered name on the certificate,
  and `--cover-name` overlapping `--publish` or `--cover-script` without `--cover` is refused (64).
- `crates/podssh-cli/tests/cover_refusal.rs`: 6 passed;
  `crates/podssh-relay/tests/relay_serve_publish.rs`: passed;
  `crates/podssh-relay/tests/relay_serve_cover.rs`: 8 passed.

# T-857: `relay serve --cover` on macOS refuses its control socket's long path, and `cover_credential` waits 30 s on the refusal unread

**Source:** the gate of `af95c50`, CI run 45155620101, job 137633396873 (macOS), 2026-11-23.
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On macOS, 2 of the 4 tests of `cargo test -p podssh-cli --test cover_credential` failed in 30.17 s:
`the_live_tunnel_takes_a_checked_credential_and_upgrades_on_that_connection` and
`a_covered_relay_refuses_a_credential_it_did_not_mint`, each with "the role's port, not within 30s;
the role said: <empty>" at `crates/podssh-cli/tests/serve_certs/mod.rs:138`. Linux passed the same
tests; the other two of the process (`the_credential_and_a_shape_are_refused_together`, and the
SIGHUP test of `serve_certs`, which starts a role with no cover) passed. The file came with
`e728db9f` (T-764 to T-768) and never passed on macOS. A gate that is red on one system is red.

## Premise

- The test's control socket is `std::env::temp_dir()/podssh-cover-credential-{tag}-{pid}-{hex8}/control.sock`
  (`crates/podssh-cli/tests/cover_credential.rs:55`, `:67`). macOS's `$TMPDIR` is
  `/var/folders/xx/<28 characters>/T/`, about 49 bytes: the path is 105 bytes with the tag `live`
  and 109 with `badtoken` (pid of 5 digits), and macOS's `sun_path` holds 104 bytes with the NUL
  (Linux's 108). The SIGHUP test binds no socket, and the shape test starts no role: both pass.
- `Control::bind` called `UnixListener::bind(path)` with no check of the length
  (`crates/podssh-relay/src/serve/control.rs:42` now, the one branch of a path that fits), and
  the standard library refuses a longer path ("path must be shorter than SUN_LEN"). The role ends
  at once with that line and 78 (`crates/podssh-cli/src/relay_serve.rs:214`), before its port file.
- The test sent the role's stderr to `Stdio::null()` (the line `cmd.stdin(Stdio::null())` of
  `Place::serve`, `crates/podssh-cli/tests/cover_credential.rs:89` now) and waited on the events of
  stdout and the port file alone, with `until` (`crates/podssh-cli/tests/serve_certs/mod.rs:134`),
  which does not look at the child: the refusal was thrown away, and the test waited out 30 s on a
  role that had ended.
- podcrates has `pod_core::files::bind_staged` (PodUtils/podcrates:crates/pod-core/src/files/socket.rs at `v0.82.0`):
  it stages a bind beside the path when the parent is at most 80 bytes, and binds at the path
  otherwise, so a long parent fails there too.

## Approach

1. `Control::bind` checks the path against the size of `sun_path` of this system. A path that
   fits binds as before. A longer one is bound through a short symbolic link of the process to its
   directory, made under `/tmp` (then `/var/tmp`), a directory that is sticky or this user's, under
   a random name: the kernel follows the link, so the socket's file is made at the path that the
   owner named; the link is removed at once, and the bind is refused if the socket did not arrive
   at the path. No `chdir`: the working directory is the whole process's. The first line says the
   path's length and that a client needs a shorter way to it. A path that no link serves (a file
   name too long for any, no short directory) is one line that says why, and 78.
2. `Place::serve` keeps the role's stderr in a file, and a new `until_role` of `serve_certs` fails
   at once when the role ended, with its exit status and each of its files; the SIGHUP test takes it
   too.
3. The manual (`--control-socket`'s row and the notes of `relay serve`) and `docs/relay.md` say how
   a long path is bound.

## Decision

2026-11-23. A short link to the directory, then the bind through it. Lost: a `chdir` to the
directory and a relative bind (the working directory is the whole process's, shared with each
thread that it has or makes); a bind at a short path under `/tmp` and a
`rename` to the named path (a rename across file systems fails, and `/tmp` is often a `tmpfs`);
binding at a short path in place of the named one (the owner's tools look at the path that they
named); a refusal alone (true, but a path in macOS's `$TMPDIR` is an ordinary choice). The test's
own path is kept as it is: shortening it would hide the defect that the role has. Shared code:
the same gap is in `pod_core::files::bind_staged` (a parent over 80 bytes binds at the path); the
module stays here, small, until podcrates takes the extension, which a COORD issue `(to podcrates)`
asks (the main session opens it).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --lib serve::control
cargo test -p podssh-cli --test cover_credential --test doctor_cover --test cover_refusal
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_cover --test relay_serve_cover_credential
```

`control::tests::a_path_fits_when_its_bytes_and_its_nul_do` pins the rule for 104 and 108
bytes; `control::tests::a_socket_in_a_directory_past_the_address_is_bound_at_its_path` binds
in a directory of 120 bytes and more, which the system refuses directly, and a client connects
through a link of its own; `control::tests::a_control_socket_past_the_address_is_bound_of_mode_0600_and_said`
checks the mode, the first line's words, the refusal of a second bind and the removal. Planted:
`Control::bind` with a plain `UnixListener::bind` in the place of `bind_staged`, and the test of
`control` fails on Linux too (a path of 120 bytes passes 108). The macOS job of the gate runs `cover_credential` green.

## Done

Draft, 2026-11-23: `control_link.rs` of `crates/podssh-relay/src/serve/` (new, gone since the take of `v0.82.1`: `room`, `fits`, `bind`
through a short link under `/tmp` or `/var/tmp`, sticky or this user's, and the check that the
socket arrived at the path) and `crates/podssh-relay/src/serve/control.rs` (`Control::bind` takes
the link for a path that does not fit; `Control::note` for the first line, said by
`crates/podssh-cli/src/relay_serve.rs`); `crates/podssh-cli/tests/serve_certs/mod.rs` (`until_role`:
a role that ended fails at once with its status and its files) and
`crates/podssh-cli/tests/cover_credential.rs` (the role's stderr kept, `until_role`); the manual
(`crates/podssh-cli/src/flags/relay.rs`, `crates/podssh-cli/src/man/notes_relay.rs`) and
`docs/relay.md`. Tests: `control_link::tests::a_path_fits_when_its_bytes_and_its_nul_do`,
`control_link::tests::a_socket_in_a_directory_past_the_address_is_bound_at_its_path` and
`control::tests::a_control_socket_past_the_address_is_bound_of_mode_0600_and_said`: merged and run
here (2026-11-23, Linux, Rust 1.100): `--lib serve::control` 3 passed and `serve::control_link` 2 passed
(`-p podssh-relay --features serve,plain-ws`). `--test cover_credential` 4, `doctor_cover` 6,
`cover_refusal` 2, `relay_serve` 32 passed; `-p podssh-relay --test relay_serve_cover` 8 and
`relay_serve_cover_credential` 5 passed. The macOS case on Linux: `TMPDIR` of 80 bytes, so that the
test's socket path is about 130 bytes, past Linux's 108: `--test cover_credential` 4 passed, each role
bound through the link. clippy and fmt clean. Its two sentences of the manual were cut to 25 words or fewer and `llms-full.txt` written again
(podssh-cli's `--lib man`, 116 passed), which the merge had missed. The planted run (no length check) waits for the release
check (T-251, Q88). The macOS job of the gate at `444b5181` (run 45213300602, 2026-11-23) passed, `cover_credential` among its
default tests: done. What waits: the COORD issue `(to podcrates)` for a long parent in
`pod_core::files::bind_staged`.

2026-11-24, the take of podcrates `v0.82.1` (COORD-152; podcrates' entry 1114, call C911, answering COORD-136, #343):
`pod_core::files::bind_staged` binds a socket at a path of any length: it binds in a new stage of mode 0700 beside the
path (through `/proc/self/fd/N` on Linux, else a short link under `/tmp` or `/var/tmp`, when the stage passes
`sun_path`), checks that the socket landed in the stage, sets the mode there and links it to the path with `link(2)`,
which refuses a path that is there. `Control::bind` (`crates/podssh-relay/src/serve/control.rs`) takes it with mode
0600, so the socket has its mode from the first instant (before: the umask's mode until the `chmod` after the bind).
`control_link.rs` is gone; `room` and `fits` stay in `control.rs` for the first line's note, and its two tests moved
there (`control::tests`). Changed: a file name past the 255 bytes of a name is refused with pod-core's line ("PATH: give
a file name of 1 to 255 bytes, not N"), where a name of 110 bytes in a long directory was refused before and binds now
(`link(2)` takes a path of any length); the manual's two sentences and `docs/relay.md` name the short way
(`/proc/self/fd`, else a link), and `llms-full.txt` is written again. Run here (2026-11-24, Linux, Rust 1.100): `-p podssh-relay --features serve,plain-ws
--lib serve::control` 3 passed, also with `TMPDIR` of 80 bytes (where the test's own client link had to move to `/tmp`:
under such a `TMPDIR` it passed `sun_path` itself); `--test relay_serve_cover` 8 and `relay_serve_cover_credential` 5
passed; `-p podssh-cli --test cover_credential` 4 passed, and 4 with `TMPDIR` of 80 bytes (each role bound through
`/proc/self/fd`), `doctor_cover` 2 and `cover_refusal` 6 passed; podssh-cli's `--lib` 1266 passed, the test of
`llms-full.txt` among them. The planted run (a plain bind in the place of `bind_staged`) waits for the release check
(T-251, Q88), and the macOS job of the gate for the bind on macOS (a link under `/tmp`, as macOS has no `/proc`).

# T-798: The resumable layer over the HTTP road, where the way refuses the WebSocket upgrade

**Source:** T-791's lane in `pod-lab`'s class `ws-upgrade-refused` (2026-11-16).
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Behind a proxy that refuses the WebSocket upgrade, `podssh ssh`, `proxy`, `pipe` and `cp` reach podssh's relay role over
its HTTP road (T-319), but the resumable layer's links are WebSocket upgrades too, so its first link is refused and the
session goes on with no resume: a cut of the client's link ends it (255). That class is the cloud container's, where a
dropped link is most common.

## Premise

- `scripts/pod-lab-serve-lane.sh`'s command 6 in `ws-upgrade-refused` (2026-11-16): "the class refuses the resumable
  layer, so the cut ended the session (255)", while in `proxy-only` "the session resumed after 0.1 s".
- `crates/podssh-cli/src/relay_layer.rs:69` says "the session goes on with no resume" when the first link fails.
- The client of each link is `pod-relay`'s (`forward_layer::client`, PodUtils/podcrates); the HTTP road's client takes a
  `Target` of a host and a port alone (`pod-relay/src/http_road/client.rs`, `Target`), so it cannot name the layer.

## Approach

1. Ask podcrates (COORD-095, #287) for a link of the layer over the HTTP road in `pod-relay`'s client: the HTTP road opened to
   the layer's endpoint of a session (a target that names the layer, its session id and its resume), each new link a new
   road session, in the forms that the road has.
2. podssh's relay role (`crates/podssh-relay/src/serve/http_road`, `serve/layer.rs`) hands such a road session to the
   layer as one link.
3. `relay_layer.rs` takes that link where the way refused the first link's upgrade, with one line.

## Decision

2026-11-17.

- The role's opens share the checks of `/v1/http/open/` (`checked` in `serve/http_road/mod.rs`): the token, its budget,
  the target by the policy, the bound of 256 sessions at once. Then, at `OPEN_LAYER` or `ONE_LAYER`, the session's far
  side is a new link of the layer (`serve/layer.rs`, `link`, factored out of `/v1/layer/`'s `connect`), not a dial.
  The layer dials the target after its handshake, so a link that never completes one costs no dial, as on
  `/v1/layer/`. Lost: a dial at the open, as `/v1/http/open/` does, which would dial again at each resume.
- A refusal of the token says `layer: missing or wrong token`, as `/v1/layer/` does, with the road's `X-Refuse: not
  allowed`. Lost: the road's `http: ...` words, which do not say which road refused.
- The pumps of a session of the road take two boxed halves (`Far`), a target's TCP or the layer's pipe. Lost: a second
  set of pumps for the layer, the same code twice.
- `limits.http` of `/relays.json` names `layer_paths`. A client that does not know it ignores it, and `pod-relay`'s
  client does not need it: it takes the road after the way refused an upgrade.
- `PODSSH_HTTP_ROAD` holds for the layer's links as for the contract's road (`relay_layer/links.rs`): `no` keeps each
  link an upgrade (`Dialer::link` and a carry of podssh's own over `resume::run`, as `pod-relay`'s `carry` does); a
  form that it names is each link's form (`with_road_form`). A word that it does not take keeps each link an upgrade,
  and the contract's road refuses that word where it runs. Lost: `link_or_road` whatever the variable says, which
  would take a road that the user turned off.
- The line of a link on the road is `pod-relay`'s note, said once: "the way refused the WebSocket upgrade of the
  layer's link; each link goes on the HTTP road". Lost: a second line of podssh's own, which would say it twice.
- A `404` of the road's open (a role of an older build, which serves the layer by the upgrade alone) keeps the kept
  offer, and the session goes on the contract's road with its own line. Lost: `unserved`'s line "no longer serves the
  resumable layer", which would forget an offer that still holds.
- The test of the role cuts a link with `sessions::end_each`, which ends each session of the road of one role, as a
  role that lost them. The one-POST form keeps no session in the table, so its test is a new session alone. The CLI's
  test cuts a link at the stand-in proxy: past 6 requests of the road's first session, it answers `404` with
  `X-Refuse: unknown session`.
- `scripts/pod-lab-serve-lane.sh` command 6: in `ws-upgrade-refused`, the destroyed TCP connections may be carried by
  the road's own retries (a request goes again for 60 s), so the layer loses no link and says no resume. The lane
  passes on "the session resumed", or on a session whose links went on the road with each line once; the old branch
  "the class refuses the resumable layer" is gone, and a session that ends at the cut fails.

## Prove

```sh
podlab run --serve 8443 --serve-ca PKI/ca.pem ws-upgrade-refused -- sh scripts/pod-lab-serve-lane.sh PODSSH PKI
```

Command 6 says "the session resumed" in `ws-upgrade-refused` too. Planted: the role refuses the layer over the road, and
command 6 ends the session.

## Correction

2026-11-17. podcrates `v0.65.0` (its T-801, COORD-125) gives the client: `forward_layer::Dialer::link_or_road` and
`carry_or_road` take the HTTP road for a link once the way refused a link's upgrade, each link a new session of the
road; the wire is `POST /v1/http/open-layer/HOST/PORT` and `/v1/http/one-layer/HOST/PORT` (`layer_route`). What stays
podssh's: the role serves the two opens (`crates/podssh-relay/src/serve/http_road`) and gives the bytes to its layer as
one link, and `relay_layer.rs` calls the two. podcrates' `tests/http_road_layer.rs` has a stand-in role that does it.

## Done

Done, 2026-11-17. Drafted on the branch `draft-t798`, then merged, built and run:

- The role: `crates/podssh-relay/src/serve/http_road/mod.rs` (`layer_route`, `reach`, `checked`, `Far`,
  `layer_paths`), `one.rs` (`ONE_LAYER`, `serve(.., layer)`; its HTTP/2 stream takes the path by `one::serves`),
  `pumps.rs` (any far side), `sessions.rs` (`end_each`), `serve/layer.rs` (`link`).
- The client: `crates/podssh-cli/src/relay_layer/links.rs` (`of`, `link`, `carry`), used by `relay_layer.rs` and
  `relay_layer/ssh.rs`; `unserved` keeps the offer on a `404` of the road.
- Tests: `crates/podssh-relay/tests/http_road_layer.rs` (split and serial: a new session, the role ends the road's
  session, the same session resumes on a second one, the target dialed once; the one-POST form; a wrong token final,
  in the layer's words); `crates/podssh-cli/tests/http_road_layer_cli.rs` (`podssh proxy` with
  `PODSSH_RELAY_LAYER=yes` through the stand-in proxy that refuses the upgrade and cuts the road's first session:
  "each link goes on the HTTP road", "the session resumed", two opens of the layer, none of `/v1/http/open/`, 4 MiB
  each way with equal digests), with `Bench::start_cutting` in `tests/http_road_cli_support/mod.rs`.
- The manual (`man/facts/http_road.rs`, `man/notes_relay.rs`), `docs/relay.md`, and command 6 of
  `scripts/pod-lab-serve-lane.sh`.

Results, 2026-11-17: `cargo test -p podssh-relay --features serve,plain-ws --test http_road_layer` 4 passed (a borrow
of a temporary in the draft's test mended); `--test http_road --test http_road_one --test session_relay_resume` 9, 6
and 6 passed; `--features serve,plain-ws,quick --test http_road_quick --test http_road_role` 2 and 4; `--features serve
--lib` 209. `cargo test -p podssh-cli --test http_road_layer_cli --test http_road_cli` 2 and 9 passed, once the road's
bench sets `PODSSH_RELAY_LAYER=no`: the role offers the layer, which now takes the road too, so the road's own tests
took the layer. A role's byte cap (`--max-session-mib`) ends one link of the layer, and the session resumes on the
next: by design, as `serve/layer.rs`'s head says each link keeps the contract's limits, and the WebSocket's links did
the same before. `cargo test -p podssh-cli` 2390 passed, 0 failed; clippy (the gate's lints, the role's features) and
rustfmt clean. Planted: the role refuses the layer's open on the road, and
`podssh_proxy_resumes_its_session_of_the_layer_on_the_http_road_after_a_cut` fails. The Prove: `podlab run --serve 8443
--serve-ca PKI/ca.pem ws-upgrade-refused -- sh scripts/pod-lab-serve-lane.sh PODSSH PKI` (`podlab` of `v0.63.0`): exit
0, command 6 "a session outlived a cut of its link: the session resumed after 0.1 s"; the four other classes pass the
lane too.

# T-801: The relay role drops a node's socket at once after a reset or a failed write, and says why a node does not open

**Source:** PodUtils/podnet#604 (COORD-098 of podnet), ask 1, passed to podssh by podcrates' COORD-124
(PodUtils/podcrates#214): the relay role is podssh's until `pod-relay-serve` (podcrates T-036), whose import takes
the fix.
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet saw a node that the relay answered `409` for its own socket for minutes after the node's link was lost: the
role still held the lost socket, so the node's new socket was refused and each operator's connection reached the old
one and stopped. A socket whose read reset or whose write failed is dead; the role should forget it at once, and an
operator whose node does not open should hear why.

## Premise

Read at `60d5426` (the drafting agent, 2026-11-17), and at the cited lines, which the fix did not change:

- The role keeps a node's socket in its pair's state, `NodeLink { serial, outbox }` in `state.node`
  (`crates/podssh-relay/src/serve/reverse/pairs.rs:126` says "pub node: Option<NodeLink>,"), and a second node's
  upgrade meets `409` while that field is set: `crates/podssh-relay/src/serve/reverse/node.rs:65` says
  "let held = state.node.is_some();", and `:73` answers "refusal(409, why, &[])". Only `detach` clears it
  (`crates/podssh-relay/src/serve/reverse/node.rs:267` says "state.node = None;"), at the end of the socket's
  loop, and its sessions' operators then hear `1011 node disconnected` (`:273`).
- A read that reset: the socket's reader task sends the error and stops, and the loop's last arm of the read,
  `_ => break` at `60d5426`, ended the loop at once, and `detach` ran. So a reset of the node's read already freed
  its name at once.
- A failed write: the socket's writer stops at its first failed write
  (`crates/podssh-relay/src/serve/reverse/outbox.rs:197` says "if sent.is_err() {") and says that it ended
  (`:206`). The node's loop took that end as the role's own Close and waited `CLOSE_WAIT`
  (`crates/podssh-relay/src/serve/reverse/mod.rs:64` says "pub const CLOSE_WAIT: Duration = Duration::from_secs(5);")
  for the node's Close, which never comes (`crates/podssh-relay/src/serve/reverse/node.rs:230` says
  "() = sleep_until(give_up), if give_up.is_some() => break,"): 5 s of `409` for a socket known dead, and an
  operator's `open` written to it was lost.
- A link lost with no reset (no read error, no failed write, as a NAT that forgot the connection): the socket was
  watched by the client's `watch_liveness(PING_EVERY, PINGS_ALLOWED)`, 20 s and 3, which ends a socket only after
  a first Pong: `PodUtils/podcrates:crates/pod-ws/src/session.rs:338` (at `v0.65.0`) says
  "if self.pongs_received() > 0 && missed >= allowed {". A node lost before the role's first Ping was answered
  (its first 20 s) held its name until the kernel gave the connection up, many minutes later; one lost after it
  held it for 60 s to 80 s. Each operator meanwhile got its `open` written into the dead connection and ended with
  `1013 node open timeout` (`crates/podssh-relay/src/serve/reverse/operator.rs:180`), the silent end of the
  Problem; and `pod-relay`'s node gives the route up after 60 s of `409` for its lost socket
  (`Settings::lost_hold`, `PodUtils/podcrates:crates/pod-relay/src/reverse/serve.rs:80`, podcrates' entry 805).

## Approach

1. On a reset of the node's read or a failed write to it, the role drops the socket from its table at once, so the
   node's next socket is taken with no `409`.
2. An operator's connection to a node whose socket the role dropped gets a Close whose reason says the node's link was
   lost, not a silent end.
3. A test: a node's socket reset (its TCP closed with RST), then the node's next socket is accepted at once and an
   operator reaches it.
4. (The Correction.) A node's socket that answers nothing is let go within 40 s of its last frame, under the
   node's 60 s of `409`, with no first Pong needed; a test proves it on paused time, and a test of a failed write
   proves item 1 for the write.

## Decision

- The operator's Close keeps the contract's reason `1011 node disconnected`, not new words such as "node link
  lost": `pod-relay` classifies a Close by its exact reason
  (`PodUtils/podcrates:crates/pod-relay/src/reverse/closes.rs:157`), and a reason of no row is `Unknown`, which
  neither reconnects nor resumes; podssh's own operator already reads the row as "the node's link to the relay
  ended" (`crates/podssh-cli/src/pairs.rs:236`). The cause goes to the role's line instead.
- A silent node is let go after 30 s to 40 s, not 60 s to 80 s: under `pod-relay`'s `Settings::lost_hold` of 60 s,
  so that the node finds its name free before it gives the route up. A live node pings the role each 10 s
  (`pod_ws::LIVENESS_EVERY`) and answers each Ping, so it is heard well within that. Lost: the client's watch
  with a shorter interval, which still waits for a first Pong and so never ends a node lost in its first seconds.
- A carrier's node keeps the client's watch: its stream is the user's and can be slow, and its role holds one
  node of its own process, whom no `409` reaches.
- The role does not take the name over from a held socket at a second node's upgrade: the contract's `409` stays,
  as another node of the name must not cut the one that holds it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve --lib serve::reverse
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_lost
```

A planted hold of the dead socket makes the test's second socket get `409`.

## Correction

A reset of the node's read was not held: the read's error ended the socket at once at `60d5426`. What held a dead
socket was a failed write (5 s, the wait for a Close that never comes) and, above all, a link lost with no reset
(60 s to 80 s, or many minutes before the first Pong), the case of "for minutes" in podnet's report. The Approach
now covers the three, and its test proves each:

1. A reset of the read: kept (the arm `Some(Err(e))` of the loop ends it, and says why); the test proves it.
2. A failed write: the writer says that it broke (`Outbox::broke`), and the node's loop ends at once on it,
   with no wait for a Close.
3. A silent link: the role watches a node's socket with `super::lost::silent`, a Ping each 10 s and no first
   Pong needed, and lets it go after 3 intervals with nothing heard, between 30 s and 40 s after the last frame,
   under the node's 60 s of `409`. A carrier's node keeps the client's watch.
4. The operator's Close stays the contract's row `1011 node disconnected`, which says that the node's link was
   lost; the role's own line names the cause: `reverse node lost: WHY`.

## Done

Done, 2026-11-17: drafted, then merged, built and run.

- `crates/podssh-relay/src/serve/reverse/outbox.rs`: `Outbox::broke`, set by the writer at a failed write.
- `crates/podssh-relay/src/serve/reverse/node.rs`: the loop ends at once on a broken writer and names the cause
  of a loss in the line `reverse node lost: WHY`; a node's socket is watched by the new
  `crates/podssh-relay/src/serve/reverse/lost.rs`, a carrier's by the client's watch.
- The tests in `crates/podssh-relay/src/serve/reverse/lost_tests.rs`, on pipes (a library's tests hold no
  listener, `scripts/check-repo.py`): a read that resets, then the node's next socket taken (`101`, not `409`) and
  an operator that reaches the node; a write that fails, then the operator's `1011 node disconnected` within 2 s
  and the next socket taken; a silent node let go between 30 s and 55 s (paused time), and a node that answers
  pings kept for 5 minutes. And `crates/podssh-relay/tests/relay_serve_lost.rs`: a real TCP connection of the
  node closed with RST (`SO_LINGER` 0) on the loopback, then its next socket and an operator, as above.
- Prove: `cargo test -p podssh-relay --features serve --lib serve::reverse` 46 passed; `--features serve,plain-ws
  --test relay_serve_lost` 1 passed; each `relay_serve*` and `reverse*` test of podssh-relay with `serve,plain-ws,pair`
  89 passed, 0 failed; `cargo test -p podssh-cli` 2390 passed, 0 failed; clippy (the gate's lints, the role's
  features) and rustfmt clean.
- Planted: the old watch for a silent node (`watch_liveness`, which waits for a first Pong) fails
  `a_node_that_answers_nothing_is_let_go_within_the_nodes_minute`; the broken writer not read (the old wait for a
  Close) fails `a_node_whose_write_failed_is_let_go_at_once_and_its_operator_hears_why`.
- Answered to podnet through podcrates in podssh's next COORD: its node's `409` held for minutes was the silent link
  that the role watched with the client's watch; the role lets such a node go in 30 to 40 s now, under `pod-relay`'s
  60 s `lost_hold`.

# T-803: `podssh relay serve` moved 16 MiB at two speeds on the loopback, 75 or 330 MiB/s

**Source:** COORD-127 (PodUtils/podcrates#217), from the owner's dig study of 2026-11-16 (`PodUtils/podcrates:docs/research/dig-study.md`):
podcrates' entry 813.
**Category:** measurement
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The study ran a local `podssh relay serve` (1.1.0-beta.3, `--mint anyone --cleartext yes --allow-private`, plain
`ws://` on the loopback): 16 MiB in chunks of 49,152 bytes, 64 in flight, five runs. Some runs went at 74.7 MiB/s,
the others at about 330 MiB/s (median 328.6), with no cause named. podcrates measured `pod-ws`'s bridge the same way at
521 to 1165 MiB/s, with no split, so the slow mode is in the role's own loop (its brake, its queue between the two
legs), its mint or session setup, or the study's client (tokio-tungstenite 0.24).

## Premise

- To be measured: the study's matrix (`poc/run-matrix.sh` of its archive) against podssh's role of `main`, in a release
  build, twenty runs.

## Approach

1. Run the study's shape twenty times against the role, and against the role with its brake off; record each rate.
2. If the slow mode comes back, find its part (the brake, the queue, the setup, the client) by a profile of a slow run
   beside a fast one, and repair it where it is podssh's; else ask podcrates where it is a shared crate's.
3. Answer COORD-127 with the numbers.

## Decision

2026-11-17. No change of the role. Its forward session is one task (`crates/podssh-relay/src/serve/forward.rs:387`,
both directions in one `select!`, no queue between its legs), and the split is the multi-thread runtime's placement
of the tasks that wake on each socket: on one thread the run has one mode. Lost: a runtime of one thread for the role
(its sessions would share one core), or a pinning of each session (a cost on every session for a rate that, in its
slow mode, is still far over any link that the role serves).

## Prove

The twenty runs' rates in `docs/STATUS.md`, with no run under half the median, or the slow mode's cause named and
repaired.

## Done

Done, 2026-11-17. `crates/podssh-relay/tests/relay_serve_rate.rs` (ignored, a measurement): the study's shape on the
loopback, plain `ws://`, 16 MiB in frames of 49,152 bytes, a new session for each of 20 runs, the rate to the last byte
that the target took. `cargo test --release -p podssh-relay --features serve,plain-ws --test relay_serve_rate --
--ignored --nocapture`, on this cloud host:
- four worker threads: two modes, 236.6 to 251.9 MiB/s in 11 runs, 557.8 to 687.3 MiB/s in 9 (median 251.9);
- two worker threads: the same two modes (203.7 to 638.6, median 236.7);
- one thread (`current_thread`): one mode, 380.9 to 429.7 MiB/s (median 406.5), no run under half the median.
So the slow mode comes back here (near 240 against near 650, where the study saw 75 against 330 on its machine), and
its part is the runtime's placement of the tasks across threads, not the role's brake, queue or setup. Answered on
COORD-127 (PodUtils/podcrates#217) through podssh's COORD-103.

# T-804: The ideas of the dig study for the relay server: a ban, PROXY's ranges, STUN, deadlines, an address check

**Source:** COORD-127 (PodUtils/podcrates#217), from the owner's dig study of 2026-11-16, its report 01 (podcrates'
entry 829); data for podssh's record, not an ask.
**Category:** research
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The study names five ideas for a relay server, checked against PodUtils' code: a ban after 20 strikes in 60 s, for
300 s, for each source; the trusted ranges of the PROXY protocol, so that a source behind a load balancer is the real
one; a STUN responder (5 answers each second for each source, 1,000 in all); deadlines of liveness (30 s, 90 s, 120 s,
10 s: a ping, a dead link, a session, a handshake); and a check of an advertised address against the observed source.
podssh's role has some of these already (its brake of mint and pair, T-801's 30 to 40 s for a silent node).

## Premise

- To be read: what podssh's role does today for each idea (`crates/podssh-relay/src/serve/`).

## Approach

For each idea: what the role does now, whether it fits Q63's role and the rules of `AGENTS.md`, and a P2 or P3 entry
for each that fits, or the reason in this entry where it does not.

## Prove

`cargo todo check`: an entry for each idea that fits, each with its Premise read.

## Done

Done, 2026-11-17. Each idea against the role of `main`:
- **A ban after 20 strikes in 60 s, for 300 s** (each source): the role's brake counts `/v1/mint` and `/v1/pair`, 120 a
  minute for each address, then `429` with `Retry-After` (`crates/podssh-relay/src/serve/brake.rs:1-8`), and its slots
  cap the sockets of an address (`crates/podssh-relay/src/serve/slots.rs:22`, 256). An upgrade with a wrong token is
  refused with `403` and counted nowhere: a token is a MAC, so guessing one is hopeless, but each try costs the role a
  handshake for free. Fits: T-806.
- **PROXY protocol's trusted ranges**: the role reads the visitor of Cloudflare's edge alone (`EDGE_VISITOR`,
  `crates/podssh-relay/src/serve/brake.rs:35`); behind a balancer of the user's own (haproxy, nginx's stream), the brake
  and the slots count the balancer as one address. Fits: T-807.
- **A STUN responder**: no road of podssh finds a UDP path through the role; the iroh road brings its own relays and
  their address discovery, and the role's UDP is QUIC's alone (`--quic`). Does not fit the role, and no entry.
- **Deadlines of liveness (30 s, 90 s, 120 s, 10 s)**: the role has its own, each with its reason: a handshake within 30
  s (`crates/podssh-relay/src/serve/listener.rs:30`), a ping of each reverse socket each 20 s, a silent node let go in
  30 to 40 s (T-801), the forward road's idle cut of the contract. No change: the study's numbers are another server's.
- **A check of an advertised address against the observed source**: no member of the role advertises an address (a
  node is known by its pair's name, a net's members by the owner's signed document). Nothing to check, and no entry.


# T-806: An upgrade of the relay role with a wrong token counts against its address

**Source:** T-804, the dig study's idea of a ban after strikes (COORD-127).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The role refuses an upgrade whose token is missing or wrong with `403` and counts it nowhere: guessing a token is
hopeless (a MAC), but each try costs the role a TLS handshake and a check, for free, as often as a client likes.

## Premise

- The brake counts `/v1/mint` and `/v1/pair` alone (`crates/podssh-relay/src/serve/brake.rs:1-8`).

## Approach

Each refused upgrade (`403` for its token, on either road) counts in the brake of its address, so that an address
that sends more than the brake's minute gets `429` with `Retry-After` before any other check; a refusal of a good
token by policy (a target not allowed) does not count.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve --lib serve::brake
```

Past 120 wrong tokens in a minute, an address gets `429`, and another address is not braked. Planted: the refusal not
counted, and the test fails.

## Correction

2026-11-17: the brake's file holds T-454's minute alone; it is at `crates/podssh-relay/src/serve/brake.rs`. The token is
checked in five places (`forward.rs`, `layer.rs`, the HTTP road's `checked`, `docs.rs`'s `/trace`, the cleartext road),
none of which knows the client's address. So the strike is counted once, where each request of TLS, HTTP/2 and the
cleartext road first comes in with its address (`serve_from`, `cleartext::serve`), before any road reads it.

## Done

2026-11-17. `brake::needs_token` names the upgrades and opens that need the forward token: `GET /connect/`, the layer's
links, and a session of the HTTP road (`open`, `one`, and their layer's forms; the road's later requests carry the
session's key). `Brake::held` reads an address's minute and counts nothing; `Brake::strike` counts one. `serve::strike`
(`crates/podssh-relay/src/serve/mod.rs`) runs before each road in `serve_from`, which HTTP/2's streams reach too, and
in `cleartext::serve`. An address whose minute is full gets `429` with `Retry-After`. Else a token that neither
`Tokens::check` nor `Tokens::is_once` accepts is a strike, and the road then refuses it (`403`) as before. A good
token refused later (its policy, a missing upgrade) counts nothing. `/trace`'s token is not counted: it dials nothing,
and its `403` costs a MAC alone. `docs/relay.md` ("The relay role's brake") says it.

Prove, 2026-11-17: `cargo test -p podssh-relay --features serve --lib serve::brake`, 7 passed. The new
`past_120_wrong_tokens_of_an_address_in_a_minute_its_upgrades_wait`: 120 upgrades with no token or a wrong one are each
`403`, and the 121st is `429` with `Retry-After: 60`. Then the same address's good token, its mint and its layer's link
each get `429`, while another address still gets `403`. 130 good tokens of a third address are never `429`, and the
first address gets `403` again after the minute. The test of T-454's mints now expects `429`, not `403`, for the
`/connect/` of an address whose minute is full. Planted: the strike not counted fails the new test
(`brake_tests.rs:189`).


# T-807: The relay role reads the client's address from PROXY protocol's header of a trusted balancer

**Source:** T-804, the dig study's idea of the trusted ranges of the PROXY protocol (COORD-127).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Behind a TCP balancer of the user's own (haproxy, nginx's stream module), each connection comes from the balancer, so
the role's brake and slots count every client as one address, and its log names the balancer.

## Premise

- The role reads the visitor from Cloudflare's header alone (`crates/podssh-relay/src/serve/brake.rs:35`).

## Approach

`podssh relay serve --proxy-protocol RANGES`: a connection from an address in RANGES must open with a PROXY protocol
header (v1 or v2), whose source is then the client's address for the brake, the slots and the log; a connection from
elsewhere with such a header, or from RANGES without one, is closed. With no flag, nothing changes.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve --lib serve::listener
```

A header of v1 and of v2 from a trusted address gives the client's address to the brake; one from another address is
refused; haproxy's bytes captured once are a test's input. Planted: the source not checked, and the test fails.

## Correction

2026-11-17: the slots of T-748 admit a connection in `podssh relay serve`'s accept loop
(`crates/podssh-cli/src/relay_serve.rs`), before any byte is read. A balancer's connection therefore takes its slot
after its header is read, in a task of its own (`listener::balanced`), so that a slow header does not hold the loop.
haproxy was installed in this session's container to capture its bytes; the test's input is those bytes.

## Done

2026-11-17. `crates/podssh-relay/src/serve/proxy_header.rs` (new) reads a header of version 1 (a line of 107 bytes at
most) or 2 (its block of 1024 bytes at most) byte by byte to its end, so the client's first bytes stay for the
listener's peeks. `LOCAL`, `UNKNOWN`, `AF_UNSPEC` and `AF_UNIX` leave the balancer's address. `Trusted` reads RANGES as
each flag of ranges does (`ranges::list`, strict). `client_of` gives the client of a balancer's connection, and closes
one without a header. It closes a connection of another peer whose first bytes begin a header, by a peek of six bytes,
and else leaves the peer. `listener::connection` calls it first; `listener::balanced` reads the header, then takes the
slot of the client it names. `podssh relay serve --proxy-protocol RANGES` (`flags/relay.rs`, `relay_serve/args.rs`)
fills `Door::proxy`, and the accept loop sends a balancer's connection to `balanced`. With no flag, nothing changes. A
closed connection is a line of the role's log (`closed a connection: ...`). `docs/relay.md` ("The relay role's
brake") says it.

Prove, 2026-11-17: `cargo test -p podssh-relay --features serve --lib serve::proxy_header`, 3 passed, haproxy 2.8.30's
`send-proxy` and `send-proxy-v2` bytes (a client at 127.0.0.2, captured once on this host) among them.
`cargo test -p podssh-relay --features serve --test serve_proxy_header`, 2 passed, on sockets of the loopback (the
test listener is in `tests/`). There a balancer's header of either version names the client and its bytes follow. A
balancer with no header is closed, and so is another peer with one; another peer's TLS keeps its address. Behind the
role's listener with a brake of one mint a minute, the second mint of the client that the balancer names is `429`,
another client's first is `200`, and a stranger's header is closed and said in the log. Planted: the stranger's header
not checked fails both tests; the header's source not used fails both. On 2026-11-17 the gate's `macos` job failed the
test: macOS's loopback has 127.0.0.1 alone, and the test bound 127.0.0.2 and 127.0.0.3. Each connection now comes from
127.0.0.1, and a stranger is a role whose `--proxy-protocol` names another address. The Prove's `serve::listener` filter names no test: the listener's are in `tests/serve_proxy_header.rs`.

What waits: IPv6's header captured from haproxy (this container has no IPv6; the binary block of version 2 for
AF_INET6 is tested by its layout), and nginx's stream module, whose header is the same version 1 line.



# T-1014: `relay serve` starts with a `--pairs` file that it cannot write, names no file of a missing certificate, and refuses offline in a client's words

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Three faults of the start of `podssh relay serve`. `--pairs /nonexistent/dir/p.json` started, and each later pair
answered 503 with the path; `--usage` the same. `--cert /nonexistent --key ...` said "/nonexistent: No such file or
directory", which names neither the certificate nor the key. And `PODSSH_OFFLINE=1 podssh relay serve` refused with
"podssh does not connect anywhere" (69), the words of a client.

## Premise

Read, at `9574133`: `Pairs::open` (`crates/podssh-relay/src/serve/reverse/pairs.rs`) and `Usage::open`
(`crates/podssh-relay/src/serve/usage.rs`) read a file that exists and take a missing one as empty, and nothing
looked at its directory until the first write. `Files::load` in `crates/podssh-cli/src/relay_serve/certs.rs` worded
a failed read as `PATH: ERROR`. `prepare` in `crates/podssh-cli/src/relay_serve.rs` refused offline in the words
of `podssh_relay::open`'s clients.

## Approach

1. `relay_serve/files.rs`: `writable(flag, path)`: the directory is there and is one, the file is no directory, and
   the directory takes a new file of a unique name (random, not a pid), removed at once; else 78, "--pairs PATH:
   the directory DIR does not exist", in the words of `podssh_ws::text::file_said`. `prepare` calls it for `--pairs`
   before anything listens, and `quota::of` for `--usage`.
2. `Files::load` names the file: "the certificate PATH: no such file", "the key PATH: ..."; ACME's one file is
   "the certificate and its key".
3. Under `PODSSH_OFFLINE` the role still does not start (69), in a listener's words: "PODSSH_OFFLINE is set, which
   forbids each connection: a relay takes them and dials its targets". The manual's row of `PODSSH_OFFLINE` says so.
4. The notes of `--pairs` and `--usage` say that a directory that cannot take the file stops the start.
5. A unit test of `writable`, and `crates/podssh-cli/tests/relay_serve_start.rs`: one table of the start's
   refusals, each one line headed `podssh relay serve:`.

## Decision

The directory is checked at the start, as the file's read is: a role that starts and then fails each pair is worse
than one that does not start. A probe file is the one portable test of "can be written" (a mode bit says nothing of
ACLs, a read-only mount or another owner); it is created new and removed at once, so nothing of the user's is
touched. Offline: the role keeps refusing, as `PODSSH_OFFLINE` forbids each connection, and a relay takes them and
dials its targets; serving with each outbound part refused one by one would be a relay that answers each client
502. Lost: letting it serve; refusing with the client's words.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib relay_serve
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test relay_serve_start --test relay_serve
```

By hand: `podssh relay serve --listen 127.0.0.1:0 --cert c --key k --pairs /nonexistent/d/p.json` exits 78 at once.

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1015: `relay serve` says a name that does not resolve in the words of the resolver's library

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh relay serve` said a target whose name does not resolve as "refused HOST:PORT: no address: failed to lookup
address information: Name or service not known": the words of the resolver's library, which name neither the
relay's host nor what the owner can do.

## Premise

Read, at `9574133`: `Policy::addresses` in `crates/podssh-relay/src/serve/policy.rs` worded a failed
`tokio::net::lookup_host` as `no address: ` and the error's text; `Refused::logged` puts it on the role's stdout.
The client hears the policy's 403 with no cause, which stays.

## Approach

1. `policy::NO_NAME`, "no address: the name does not resolve on the relay's host", in place of the library's text.
2. The test of the policy's refusals holds the whole line of a name that does not resolve.

## Decision

The owner's words: what failed (the name, at this host's resolver), not how the library says it. Lost: the
library's distinction of a name that does not exist from a resolver that did not answer; the role's host is the
owner's, and `podssh doctor` there tells the two apart. Kept: "no address:" first, which the line had and which a
reader of the log may look for.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-relay --lib serve::policy
```

By hand: `podssh proxy --relay-host ROLE no-such-name.invalid 22` against a role; its stdout has "refused
no-such-name.invalid:22: no address: the name does not resolve on the relay's host".

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1016: The event lines of `relay serve` name no client, no target and no time

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The event lines of `podssh relay serve` on stdout, `h2`, `upgrade`, `upgrade layer`, `close CODE` and `end gone:
the client went with no Close`, name no client, no target and no time: an owner who reads the log cannot tell
which session a line is of, or when it came.

## Premise

Read, at `9574133`: `Config::event` in `crates/podssh-relay/src/serve/mod.rs` writes the words that each road
gives; `connect` and `pump` of `crates/podssh-relay/src/serve/forward.rs` hold the target (`Asked`) but not the
client's address, which `connection` of `crates/podssh-relay/src/serve/listener.rs` has; `serve` of
`crates/podssh-relay/src/serve/http2/mod.rs` writes `h2`. The short words are a harness's protocol: tests read them
whole (`l == "upgrade"` in `crates/podssh-cli/tests/h2_shape_cli.rs` and `crates/podssh-cli/tests/h2_each_cli.rs`,
counts in `crates/podssh-cli/tests/serve_layer/unasked.rs`), as the stand-in relay prints the same words
(`scripts/fake-relay.py`).

## Approach

Done as drafted on 2026-11-26:

1. `crates/podssh-relay/src/serve/said.rs`: `Of { client, target }`, whose `line(words)` is `WORDS client=ADDR[
   target=HOST:PORT]` (`client=-` where the role knows no client, an IPv4 client of a socket of both families shown
   as IPv4, a space or a control character of a target shown as `?`); `stamped(line, time)` adds ` at=TIME`;
   `words(line)` takes the fields off the end, `field(line, key)` reads one. `Config::event_of(of, words)`.
2. The client's address, which `serve_from` already carries for the brake, goes to `forward::connect`,
   `layer::connect`, `mint` and `relays.json`; `forward::pump` and `layer::link` take the `Of` of their session. The
   forward road's `upgrade`, `close CODE`, `end ...`, `refused 502 ...` and the policy's refusal, the layer's `upgrade
   layer` and `layer resumed`, name the client and the target; `h2`, `quic`, `mint`, `mint once` and `relays.json`
   the client. A link of the layer that the HTTP road carries names its target, with `client=-`.
3. `podssh relay serve` ends each line on its stdout with `at=` the time in UTC (`crate::pairs::utc`), the reverse
   road's and the others' too. The node's role (stderr, `podssh node: LABEL: relay: ...`) takes the fields and no
   time, as the node's other lines.
4. The tests read the words (`said::words(l) == "upgrade"`) and check the fields: each `upgrade` of
   `relay_serve_h2` names `127.0.0.1` and its target, `h2` its client, each `end ...` its target, the 502 its client
   and target; `relay_serve_quic` and `relay_serve_cleartext` the same of their session; `h2_each_cli` the eight
   targets once each, the client and a time in UTC; `h2_shape_cli` and `serve_layer/unasked.rs` the client and the
   target.
5. The manual (`notes_relay.rs`, the role's paragraph) and `docs/relay.md` ("podssh's own relay") say the shape.

## Decision

`WORDS KEY=VALUE ...`, the fields last. The words stay first and whole, so that an owner's grep by the first words and a
harness's count keep working, and a reader of the words is one call that also takes the stand-in's lines, which have
no fields. `KEY=VALUE` (logfmt's form) names each field, so that a field that a line lacks is no shift of the others,
and a value has no space, so that the words end where the first field begins. Lost: `WORDS CLIENT TARGET` by
position (a line with no target, as `h2`, would read its client as a target, and a reader must know each event's
arity); the fields before the words (the first word would no longer be the event); JSON lines (a second format
beside the role's other lines, which an owner reads by eye).

The time is a field too, `at=` last, on every line of `relay serve`'s stdout, journal or not. Lost: the time first
(the first word would be a time, and a grep by the first word would miss each line); no time under a journal (two shapes of
one log, chosen by `JOURNAL_STREAM`, which a copy of the journal to a file loses; the journal's own stamp beside it
costs a few bytes). The time is the CLI's, not the crate's: the node's role writes to stderr among lines that carry
none, and the crate's tests compare words with no clock.

What waits: the HTTP road's lines (`http open`, `http close CODE`, `http one ...`) and the reverse road's (`reverse
node`, `reverse open`, ...) carry the time and no client: `http_road::serve` and `reverse::request` do not take the
client's address, and `reverse/mod.rs` is at 499 lines. A new entry, for the lead to file, gives them `Of` as this one gave the
forward road.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-relay --features serve --lib serve::said
CARGO_BUILD_JOBS=4 cargo test -p podssh-relay --features serve,quic,plain-ws --test relay_serve_h2 --test relay_serve_quic --test relay_serve_cleartext --test relay_serve_contract --test session_relay_resume --test http_road_layer
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test h2_shape_cli --test h2_each_cli --test relay_serve --test relay --test layer_cap
```

By hand: a session through the role prints `upgrade client=127.0.0.1 target=HOST:PORT at=TIME`, and its end `end
client client=127.0.0.1 target=HOST:PORT at=TIME`.

## Correction

The Premise holds at `0fc8640`, with one more reader: the role's stdout goes to the harness's
`fake-relay-normal-events.log` (`crates/podssh-cli/tests/throughput_harness/cells.rs`), which `layer_cap.rs` (`*l ==
"end close 1009 session byte cap"`, a count that must stay 0: a line with fields would pass it whatever happened),
`relay_signed` (`l == "mint"`), `serve_layer/ssh_layer.rs` (`relays.json`) and `serve_meet` (`ends_with(" is up")`)
read too. In `podssh-relay`'s own tests `relay_serve_h2.rs`, `relay_serve_quic.rs` and `relay_serve_cleartext.rs`
compare whole lines; the others look for words inside a line, which stay. `scripts/fake-relay.py` is the stand-in of
the default relay, not of the role: its lines have no fields, and the one reader takes them as they are. Two planted
defects quote the changed lines (`scripts/plants/t667-stream-unserved.patch`,
`scripts/plants/t671-close-ends-the-session.patch`): their context moves with them.

## Done

Drafted 2026-11-26 by a drafting agent; built and run by the lead the same day:

- `cargo test -p podssh-relay --features serve --lib serve::said`: passed (2 tests: the table of lines read
  back, and a line with no fields).
- `cargo test -p podssh-relay --features serve,quic,plain-ws --test relay_serve_h2 --test relay_serve_quic --test
  relay_serve_cleartext` and the other role tests of the Prove: passed.
- `cargo test -p podssh-cli --test h2_shape_cli --test h2_each_cli --test relay_serve --test relay --test
  layer_cap`: passed.
- `cargo todo remap docs/relay.md` (a paragraph of 30 lines went in after line 113), `cargo fmt -p podssh-relay -p
  podssh-cli -- --check`, clippy, and `llms-full.txt` made again: for the lead.
- Planted: `t671-close-ends-the-session` and `t667-stream-unserved` apply to the new lines (`patch --dry-run`); a
  plant of this entry (`event_of` writing the words alone) waits for T-251.

Merged 2026-11-26: `cargo test --locked -p podssh-relay --features serve,quic,plain-ws --no-fail-fast` and `cargo test
--locked -p podssh-cli --no-fail-fast`, 334 binaries passed; clippy clean, with the role's features and for
`x86_64-pc-windows-gnu`; `llms-full.txt` made again. The HTTP road's and the reverse road's lines, which name no client
yet, are T-1035. The planted run waits for T-251.


# T-1017: `relay rank --forget` says it forgot a rank that was not kept, and `--cached` shows a file with no rank as one of 0 hosts

**Source:** the eighth black-box pass (2026-11-26, a debug build of `0f1f64b`).
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podssh relay rank --forget` said "the rank kept is forgotten" a second time, when nothing was kept. And `relay
rank --cached` printed "rank of 0 hosts to , made at a time that this clock has not reached, for another egress"
for a file that held no rank (the samples alone, or another form): a rank that is not there, in words of a clock.

## Premise

Read, at `9574133`: `run` of `crates/podssh-cli/src/relay_rank.rs` forgot and said the same words whatever was
kept; `cached` took any file that parsed as a rank, and pod-relay's `Rank` reads each field with a default, so a
file of the samples alone parses as a rank of no hosts made at 0, whose `age` is none; that was said as a time from
the future.

## Approach

1. `kept(rank)`: a rank with hosts and a time it was made, else none. `cached`, `status_value` and `--forget` read
   through it.
2. `--forget` says "no rank is kept; nothing is forgotten" when none was kept, and removes the file all the same.
3. A rank made later than this host's clock says so: "made later than this host's clock says it is now".
4. A unit test of `kept` in `crates/podssh-cli/src/relay_rank_tests.rs`.

## Decision

A file with no hosts holds no rank to show; the samples that it may hold are a session's, which `status` and
`doctor` read on their own. Lost: showing an empty rank as one. The time from the future stays shown, as the rank
may be good and the clock wrong, in words that say which.

## Prove

```sh
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --lib relay_rank
CARGO_BUILD_JOBS=4 cargo test -p podssh-cli --test relay_rank
```

By hand: `podssh relay rank --forget` twice; the second says that no rank is kept.

## Done

Drafted 2026-11-26 by a drafting agent;

Merged 2026-11-26 from the worker's draft and built: `cargo test --locked -p podssh-relay -p podssh-ssh -p podssh-cli --no-fail-fast` passed after the merge's repairs (two manual sentences split under 25 words; two test types named for clippy; `ssh` reads `PODSSH_RELAY` unfiltered, so that its empty value reaches the refusal, and the unit tests of `settings` and `exit_road` that held "an empty variable is no variable" hold the refusal); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1035: The relay role's HTTP road and reverse road lines name their client and target, as T-1016 did for the others

**Source:** T-1016's merge (2026-11-26): its line shape `WORDS[ client=ADDR][ target=HOST:PORT] at=TIME` reached the
upgrade, the end, the refusal, the layer and the mint; the HTTP road's lines (`http open`, `http close`, `http one ...`)
and the reverse road's lines get the time alone.
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

An operator of the relay role reads, for most events, which client and which target; for the HTTP road and the reverse
road the line says what happened and when, not to whom.

## Premise

- Read: T-1016's `## Decision` (`TODO/relay.md`): `http_road::serve` and `reverse::request` do not receive the client's
  address, and `crates/podssh-relay/src/serve/reverse/mod.rs` is at 499 lines.

## Approach

Done as drafted on 2026-11-26:

1. `from` goes from `serve_surface` (`routes.rs`) into `http_road::serve`, `one::serve`, `open`, `reach` and `checked`,
   and into `reverse::request`, as T-1016 passed it into `forward::connect`. `reach` returns the session's `Of`
   (client and target as `shown` gives it); `Session::open` keeps it in `Session::of`, so that `http close CODE`, which
   the session's end says from any task, names the same two. The road's `http open`, `http open layer`, `http one
   open`, `http one open layer`, `http one close: ...`, `http close CODE`, its `refused 502 ...` and the policy's
   refusal take `event_of(&of, ...)`. A link of the layer that the road carries takes the road's client where T-1016
   gave it `client=-`.
2. `said::Of` has a third field, `pair`, and `with_pair(name)`; `said::KEYS` has `pair` between `client` and `target`
   (`client=ADDR pair=NAME target=HOST:PORT at=TIME`). The reverse road's request makes its `Of` from `from` and the
   pair once the token found it. Each line of `reverse/mod.rs` (`reverse stop`, `reverse connect token spent`,
   `reverse renew`, `reverse rotate`, `reverse leg token`, `reverse leg token refused`, `reverse pair` with the pair
   made, `/v1/pair: a key past its share ...` with the client alone), of `halt.rs` (`reverse halt`, `reverse resume`),
   of `operator.rs` (`reverse open`, `reverse spare taken`) and of `node.rs` (`reverse node`, `reverse node closed ...`,
   `reverse expired`, `reverse node lost: ...`, `reverse node gone`, `reverse spares N`, `reverse backpressure`,
   `reverse in flight: ...`) takes `event_of`. `node::join`, `operator::join`, `halt::serve_halt`, `serve_resume`,
   `renew`, `rotate` and `leg_upgrade` receive the `Of`; a carrier's node and leg (`node::carried`, `operator::leg`)
   make theirs with `client=-`; a published name's leg (`operator::leg_of`, from `publish::carry`) names the visitor.
3. `reverse/mod.rs` was at 499 lines: its tests moved to `reverse/mod_tests.rs` (a `#[path]` module, as `halt.rs`
   has `halt_tests.rs`), unchanged but for the new argument of `request`.
4. `Role::lines` and `Role::assert_named` of `tests/role_harness/mod.rs` read a line's words and its fields; the tests
   below call it. Exact comparisons of whole lines (`*l == "reverse open"`, `said == line`) read the words
   (`said::words`).
5. `docs/relay.md` (the paragraph of T-1016, which lists the lines that name a client) and the role's paragraph of
   the manual (`notes_relay.rs`) say the two roads and `pair=NAME`.

## Decision

The reverse road's lines carry `pair=NAME` and no `target=`. A reverse session's far end is the pair's node, whose
name is a label that the role drew, not a `HOST:PORT`: `target=` is what a reader parses as a host and a port (the
T-1016 tests and an owner's script do), and a name in it would break that reader. A key of its own keeps each
field's meaning and costs one entry in `said::KEYS`. Lost: `target=NAME` (one key for both, a reader must know
which road a line is of); no pair at all (an owner cannot tell which node a `reverse open` is of). The pair's name is
no secret of the role's: it is in the path of each request of the pair, and `publish ...` lines print it already.

The carrier's node and leg name `client=-`: they run in the client's own process, with no peer address. The lines of
`publish ...` keep their words (they name the visitor and the pair inside them, as before), and so do `leg drawn`
(`leg.rs`), `cleartext ...`, `sshd from ...`, `iroh:` and `derp:`: T-1016 left them, none belongs to the two roads, and
each is a one-line follow-up if the owner wants it. `proxy: ...` lines keep their words, as on the forward road.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve --lib serve::said
cargo test -p podssh-relay --features serve,quic,plain-ws --lib serve::reverse
cargo test -p podssh-relay --features serve,quic,plain-ws --test http_road --test http_road_one --test http_road_role --test http_road_layer --test relay_serve_contract
cargo test -p podssh-relay --features serve,quic,plain-ws --test relay_serve_reverse --test relay_serve_spares --test relay_serve_once --test relay_serve_halt --test relay_serve_lost --test relay_serve_h2 --test reverse_carrier --test reverse_restart
cargo test -p podssh-relay --features quick,serve,plain-ws --test http_road_quick
cargo test -p podssh-cli --test relay_serve
```

## Done

Drafted 2026-11-26 by a drafting agent. passed at the merge: nothing was built or run; the lead runs the Prove above, then:

- passed at the merge: `cargo fmt -p podssh-relay -p podssh-cli -- --check` (`reverse/mod_tests.rs` was dedented by hand from the
  inline module; `tests/http_road*.rs` and `relay_serve_lost.rs` have new lines), clippy with the role's features, and
  `x86_64-pc-windows-gnu`.
- passed at the merge: `cargo test -p podssh-relay --features serve,quic,plain-ws --no-fail-fast` and `cargo test -p podssh-cli
  --no-fail-fast` (the CLI tests that read `fake-relay-normal-events.log` look for words inside a line).
- passed at the merge: `cargo todo remap docs/relay.md` (the paragraph of T-1016 grew by 8 lines), `llms-full.txt` made again (it
  holds the manual's sentence and `docs/relay.md`), `python scripts/check-repo.py`, `cargo todo check`.
- passed at the merge: the planted defects that quote `http ...` or `reverse ...` lines, if any (`scripts/plants/`).

Merged 2026-11-26 and built: `cargo test --locked -p podssh-relay --features serve,quic,plain-ws --no-fail-fast`,
`http_road_quick` with `quick`, and `cargo test --locked -p podssh-cli --no-fail-fast`, 334 binaries passed after the
merge's repairs (`relay_serve_spares` asked the words "reverse spares", where the role says "reverse spares 1"; two
borrows and an unused import of the tests, for clippy); clippy clean with the role's features and for
`x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

# T-1050: `relay serve` says no line for a refusal of a port, a token or a halted pair

**Source:** the black-box pass of 2026-11-26 (a debug build of `b562ec9`), finding 7.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`relay serve` wrote no line when it refused port 25 (the client got "port 25 is refused (HTTP 403)"), when it
answered an operator of a halted pair 503, or a session with a missing token 403; the manual says "Each mint,
upgrade and refusal is a line on stdout".

## Premise

- Read, at `b562ec9`: `crates/podssh-relay/src/serve/forward.rs` and `crates/podssh-relay/src/serve/layer.rs`
  answered a wrong token and a key's budget with `request::refusal(403, ...)` and no line; a refusal of the policy
  had a line only where `Refused::logged` keeps a cause (a name not dialed); the HTTP road the same.
- Read, at `b562ec9`: `halt::refused` (`crates/podssh-relay/src/serve/reverse/halt.rs:228`) said in its comment that
  it writes no line, and the reverse road's 403 of a pair not found wrote none.

## Approach

1. One place: `Config::refused` (`crates/podssh-relay/src/serve/mod.rs:252`) gives the answer and its line, in
   T-1016's shape: `refused STATUS WHY client=ADDR [pair=NAME] [target=HOST:PORT] at=TIME`; where `Refused::logged`
   keeps a cause, that line in its place. `Config::say_refused` (`crates/podssh-relay/src/serve/mod.rs:280`) for
   the HTTP road, which answers in its own form.
2. `forward.rs` and `layer.rs`: the wrong token, the budget and the policy through it; the HTTP road's policy;
   `halt::refused` and the reverse road's 403 through it.
3. The manual's note of `relay serve` says how a refusal reads.

## Decision

- A halted pair's 503 is a line on each try. Lost: the quiet that the old comment kept; the owner who halted a pair
  wants to see who still tries, and the brake bounds the tries of an address.
- `check_upgrade`'s refusals (a request that is no upgrade) and the 400 of a path stay as they were: no session was
  asked, and they are a client's defect, not the role's refusal. The other 403 and 503 of the reverse road's calls
  (`pair`, `renew`, `rotate`) keep their own lines as before.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --test relay_serve_h2
cargo test -p podssh-relay --lib serve::
cargo test -p podssh-cli --lib man::
```

`each_refusal_is_a_line_with_its_client`: a wrong token gives `refused 403 forward: missing or wrong token` with
`client=127.0.0.1`; port 25 gives `refused 403 forward: ...` with `target=127.0.0.1:25`.

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-relay/src/serve/mod.rs`, `crates/podssh-relay/src/serve/forward.rs`,
  `crates/podssh-relay/src/serve/layer.rs`, `crates/podssh-relay/src/serve/http_road/mod.rs`,
  `crates/podssh-relay/src/serve/reverse/mod.rs`, `crates/podssh-relay/src/serve/reverse/halt.rs`,
  `crates/podssh-relay/tests/relay_serve_h2.rs`, `crates/podssh-cli/src/man/notes_relay.rs`.
- Result:

Merged 2026-11-26 from the worker's draft and built: the relay's tests with the role's features and `cargo test --locked -p podssh-ws -p podssh-ssh -p podssh-cli --no-fail-fast`, 398 binaries passed after the merge's repairs (`each_refusal_is_a_line_with_its_client` took the wrong token's line for port 25's, and now finds each case's line by its target too; `ssh_record` held 255 for a recording that exists, which T-1048 makes 73; one table line of EXIT STATUS joined with the file commands' merge); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.


# T-1080: `podssh relay lease --scope bootstrap-pair` and the renewal of a pair at the relay role

**Source:** GitHub #372 (the owner, 2026-11-28), requirement 4
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

podssh's relay role mints no single-use lease for a first registration, and has no sliding renewal of a pair, so a
self-hosted relay and PodUtils/podrelay-worker are not interchangeable.

## Premise

- The lease header on the forward and reverse roads is T-722 (`blocked`, a tag of podcrates).

## Approach

`podssh relay lease --scope bootstrap-pair --ttl DURATION`: a lease taken once, atomically; a replay gets 403.
`POST /v1/pair/NAME/renew` renews a pair before its TTL ends. Both over the shared `pod-relay` and `pod-relay-serve`
(PodUtils/podcrates#277).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay_serve_lease
```

## Blocker

PodUtils/podcrates: the relay role is podcrates' to build (the owner's ruling "Relays", 2026-12-08, `docs/decisions.md`;
COORD-169, #405), and podssh changes `crates/podssh-relay/src/serve/` and `crates/podssh-cli/src/relay_serve/` for fixes
only. The single-use lease and the renewal of a pair are new features of the role: they go into `pod-relay-serve`, as
PodUtils/podcrates#277 asks, and podssh takes them with the role's port. The start condition, T-722, is blocked too.

## Start condition

T-722 is done: the lease header exists on both roads.

## Correction

2026-12-09, the second lead: the entry was `open`, but since the ruling "Relays" its work is no longer podssh's to do in
place; set to `blocked` on podcrates, as the Blocker says. podssh's part, once the port lands, is the command line of
`podssh relay lease --scope bootstrap-pair` and its test (`relay_serve_lease`).


# T-1084: A client takes a relay role's session budget above 64 MiB, and the role's road window grows to 16 MiB

**Source:** GitHub #373 (the owner, 2026-11-28), requirement 2
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A self-hosted `relay serve` may publish a session budget up to 4096 MiB, but a client still opens a new session at
its own budget, so a long copy rotates each 64 MiB; and a pair's road holds a window of 768 KiB.

## Premise

- `crates/podssh-cli/src/flags/relay.rs:80-81`: `--max-session-mib` goes from 1 to 4096 (default 64), and "Above the
  default, a client still opens a new session at its own budget".
- `crates/podssh-ssh/src/pace/road.rs:21` says "pub const PAIR_CAP: u32 = 768 << 10;".

## Approach

A client takes the budget that the relay role publishes (`max_session_bytes`) when it is the user's own role, up
to `unlimited`; the role's road (`Road::Role`) holds a window up to 16 MiB. The public relay's limits stay.

## Decision

- The user's own relay: a host of a list that the user named (`--relay-host`, `PODSSH_RELAY`), not of the
  default deployment (its host, or a host of its pool's parent domain, as `doctor/ipv6.rs` tells it), whose
  `/relays.json` the client kept within a day with the offer of the layer (`forward_layer::kept`). Lost: any
  named host (the user may name the public relay's host itself; its 64 MiB stay, GitHub #373); a read of the
  document at the session (a second connection beside the session's, against Q96).
- Its cap above 64 MiB gives a budget of the cap less 4 MiB (the default relay's margin), or three quarters of
  the cap where that is more, as pod-relay's rule gives under a smaller cap; `unlimited` (published as
  `u64::MAX`) gives no budget. A cap below 64 MiB lowers the budget (it did not before at a named host: the
  process's limits came from the pool's cache alone). Lost: three quarters of a larger cap (a cap of 65 MiB would
  give 48 MiB, less than the default).
- The contract's road keeps the relay's window (1.5 MiB) at the user's own role: the margin of 4 MiB is sized
  for it (both directions' windows in flight, 3 MiB), and the client cannot tell podssh's role from another relay
  of the contract by its offer when the layer is off. Lost: 16 MiB there (a cut by a relay of the contract that
  closes a slow reader at 2 MiB, and a role's cap within the margin).
- `--max-session-mib unlimited`, in any case: the role's `limits.bytes` is `u64::MAX` (each count saturates),
  its layer's window stays its own (no quarter of a cap), and `/relays.json` publishes 18446744073709551615, which
  a client of an older build reads as a cap above its own. Lost: `null` (an older client then reads no limit and
  keeps 64 MiB, the same; but this build would not tell "none" from "not given").
- Memory: the 16 MiB window of `Road::Role` is one connection's: the session's bulk channels share it
  (`pace::target`, each 512 KiB at least), so podssh holds at most that, or 512 KiB a channel past 32 channels, of
  a session's bytes unread; the role keeps the session's replay buffer (4 MiB by default, within
  `--resume-budget`) and then waits, and on the contract's road each write of the role waits for its reader, with
  128 KiB unsent a socket (T-336).
- Asked of podcrates, by Rule Q3 and "Shared code first":

  To file as `COORD-NNN: the byte budget at the user's own relay (to podcrates)`, after the draft is on `main`:

  1. `pod_relay::relay::byte_budget_under_at(env: Option<&str>, limits: &Limits, own: bool) -> u64` (or a field of
     `Limits`, `own: bool`, that `opened` and a consumer set): the rule of
     `crates/podssh-relay/src/relay.rs::budget_under` (T-1084), with `UNLIMITED = u64::MAX`; `RelayBudget::meter_for`
     takes it from the context. podssh's glue then calls it and drops its copy.
  2. `pod_relay::relay::default_deployment(host) -> bool` and `own_cap(explicit, host, published)` beside
     `deployment()`.
  3. `Offer::fit_at(settings, own: bool)`: at the user's own relay, `move_bytes` of three quarters of a cap above
     the default (no move under `UNLIMITED`), within `pod_session::resume::cap::move_under`, so that a link of the
     layer moves each 192 MiB at a role of 256 MiB, not each 48 MiB; podssh's `relay_layer::paced` then passes
     whether the first host is the user's own.
  4. `Offer::role: bool`, whether the document is of podssh's role (its `forward` member), so that the contract's
     road at the user's own role may take a larger window where its budget's margin allows it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay_serve_budget
```

## Correction

- The row of `--max-session-mib` is `crates/podssh-cli/src/flags/relay.rs:81-82` (line 80 at `5923e09` is `--session-hours`'s,
  which says "Above the default, a client still stops at its own budget" of time, and stays); this entry
  replaces the words of line 82 at `5923e09`.
- `crates/podssh-ssh/src/pace/road.rs:21` is `PAIR_CAP`, the window of a node over the pair's road
  (`Road::Pair`), not of the role's road. `Road::Role` (the resumable layer at podssh's relay role) already holds
  `DIRECT_CAP`, 16 MiB, since T-662 (`road.rs:10` and `Road::cap`); a session of `podssh ssh` at a user's own role
  takes that road by default, as the client reads a named host's offer of the layer (Q96). So the window of the
  role's road needs no change. The pair's 768 KiB is the contract's bound of 1 MiB for a slow receiver, which the
  role keeps too (`crates/podssh-relay/src/serve/reverse/outbox.rs`): it is not this entry's (a finding for its
  own entry).
- The client's budget rule is pod-relay's (taken; Rule Q3): `pod_relay::relay::byte_budget_under` takes a
  published cap only below 60 MiB, and `pod_relay::forward_layer::Offer::move_bytes` moves a link of the layer at
  `min(48 MiB, 3/4 of the cap)`. The decision of the process's budget is podssh's glue
  (`crates/podssh-relay/src/relay.rs`, `byte_budget`), over pod-relay's context: the rule for the user's own
  relay is drafted there, and pod-relay is asked for it (below), so that the glue's copy goes.
- A session on the layer has no budget of its own (`podssh cp`'s meter has no relay status there): only the
  contract's road rotates at 60 MiB, where the layer is off (`--resume-budget 0`, `--no-resume`,
  `PODSSH_RELAY_LAYER=no`, a role with no room). The link of the layer still moves each 48 MiB at the role.

## Done

Drafted 2026-12-02 (not run in the draft: no build in the draft; the lead fills each result).

- `crates/podssh-relay/src/relay.rs`: `UNLIMITED`, `default_deployment`, `own_cap`, `budget_under`, `adopt`, and
  `byte_budget` by the rule of the user's own relay; one table test of the rule (13 rows: the default, a smaller
  cap, a larger one at the own relay and at another, `unlimited`, the variable), each budget under its cap and
  growing with it, and the own relay against the default host and its seed pool. not run in the draft.
- `crates/podssh-cli/src/ssh/transport.rs`: at a session that the contract's road opened, `adopt` and the line of
  `-v` (`near_cap::own_line`, with its test). not run in the draft.
- `podssh relay serve --max-session-mib unlimited` (`relay_serve/limits.rs`, with tests; `resumes.rs` keeps the
  layer's own window); `podssh relay status` says "no cap" for it (`relay_diag_text.rs`). not run in the draft.
- `crates/podssh-cli/src/ssh/window.rs`: a test of the roads at a role and of the budget's margin against the
  contract road's window. `crates/podssh-ssh/src/pace/road.rs`: the memory bound of `Road::Role` in its comment.
- The manual: `--max-session-mib` (flags/relay.rs), `relay serve`'s note (man/notes_relay.rs), "Session limits"
  (man/facts.rs); `docs/relay.md` and `docs/relay-operator.md`. `llms-full.txt` and the citations of `TODO/`
  (`cargo todo remap`) are not regenerated here.
- Prove: `cargo test -p podssh-cli --test relay_serve_budget`: not run in the draft (two tests: 72 MiB by `podssh cp
  --parallel 1` through `relay serve --max-session-mib 256 --resume-budget 0` named `relay-a.test` take one
  connection of the test's server and say the budget of 252 MiB, with no `1009` of the role; the same role under
  the default relay's name takes two connections or more and says nothing of its cap). `cargo test -p podssh-relay
  --lib relay::`, `cargo test -p podssh-cli --bin podssh near_cap window relay_serve::limits`: not run in the draft.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1084, T-1095 and T-1097 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`, and with `podssh-cli/ts`: clean after the merge's fixes; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,653 passed, and the failures were T-1083's (held out of this merge), the manual's rule of 25 words (sentences of these entries split), this entry's test (repaired: its `podssh cp` had no `--timeout`, which a run with no terminal needs), `job_far`'s three of the shell's `rm` stand-in, and T-1098; `podssh-cli --lib` then 1,457 passed. `--test relay_serve_budget`: 3 passed: 72 MiB in one SSH connection through `relay serve --max-session-mib 256` named as the user's own relay, and at least two connections under the default relay's name.

# T-1122: The relay role's iroh relay at version 3: the challenge bound to the relay's URL

**Source:** the take of podcrates `v0.88.0` (2026-12-03, T-684): iroh 1.6.0's clients offer `iroh-relay-v3`
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

iroh 1.6.0's clients offer `iroh-relay-v3`, in which the client signs its challenge with the URL that it dialed, so a
signature that one relay saw cannot be replayed at another. The relay role (`podssh relay serve --relay-roads iroh`)
runs iroh-relay's `handshake::serverside` with no relay URL, which cannot check such a signature: with v3 offered, 3 of
the 4 tests of `crates/podssh-relay/tests/relay_meet.rs` failed. The take keeps the role at v2 and v1
(`crates/podssh-relay/src/serve/meet_iroh.rs:61`), as iroh-relay's own server does with no relay URL, and allows the
deprecated `serverside` with a comment. The role thus lacks v3's protection against a replayed signature.

## Premise

- `OFFERED` holds `V2` and `V1` alone (`crates/podssh-relay/src/serve/meet_iroh.rs:61`).
- iroh-relay 1.6 marks `serverside` deprecated in favour of a handshake bound to `RelayUrls`.

## Approach

1. Build `RelayUrls` from the names that the role serves (`--host`, the TLS names of its certificate, the name of the
   request's SNI) and call the URL-bound handshake; offer v3 first, then v2 and v1.
2. Where the role has no name (a bare address), keep v2 and v1 and say so in `relay serve`'s first line.
3. Remove the `#[allow(deprecated)]` when no path calls `serverside`.

## Prove

```sh
cargo test -p podssh-relay --features serve,derp,iroh-serve --lib serve::meet
cargo test -p podssh-relay --features serve,derp,iroh-serve --test relay_meet
cargo test -p podssh-relay --features serve,derp,iroh-serve --test relay_meet_v3
cargo test -p podssh-cli --features iroh --lib relay_serve::roads
```

A client of iroh 1.6 meets through the role on v3; a v3 signature for another URL is refused; a client of v2 still
meets.

## Correction

`podssh relay serve` has no `--host` (`crates/podssh-cli/src/relay_serve/args.rs`). The names that the role holds are
the DNS names of its certificate (`Certs::facts`), the name of `--acme` (also before its certificate comes) and the host
of `--resume-host`, never a name of `--publish`. A request's SNI or `Host` is taken only where it is one of those names
or one label under a wildcard of the certificate: a name that the request alone gave would let a relay replay here a
signature for its own name, which is the attack that v3 stops. `serverside` stays for a handshake of v2 or v1 (a client
of an older iroh, or a role with no name), as iroh 1.6 has no other handshake that binds no URL; its
`#[allow(deprecated)]` moves onto the one function that calls it (`unbound`), and no path of v3 calls it. A client of
iroh 1.6 offers no version below its `min_protocol_version` and none above it, so "a client of v2" is a client that
offers each version, met at v2 where the role has no name.

## Done

Drafted 2026-12-03 (no build in the draft; the lead fills each UNVERIFIED).

- `crates/podssh-relay/src/serve/meet_iroh_urls.rs` (new): `Names`, the role's names and ports, held once for the
  process (`set_iroh_names`), and `Names::urls`, the `RelayUrls` of one request: `https://` and `http://` of each name,
  at the default port and at the listener's; the request's SNI or `Host` only where the role holds it (also one label
  under a wildcard), with the `Host`'s port; none with no name.
- `crates/podssh-relay/src/serve/meet_iroh.rs`: `OFFERED` is v3, v2, v1 where the request has URLs, else `UNBOUND`
  (v2, v1); v3 runs `handshake::serverside_url_bound` against them; v2 and v1 run `serverside` in `unbound`, the one
  item with `#[allow(deprecated)]`. A failed handshake's line names its version (`iroh: a handshake of iroh-relay-v3
  failed: ...`). `meet::request` takes the SNI from the role's routes.
- `crates/podssh-cli/src/relay_serve/roads.rs`: `Follow` (the role's names and port) with `start` and `again`;
  `relay serve`'s first line adds `(v3 for NAMES, and v2 and v1)` after iroh's road, or `(v2 and v1 alone: the
  certificate names no host, ...)` with none. `crates/podssh-cli/src/relay_serve.rs` calls `again` after SIGHUP's
  reload and at each tick of the watch (each minute: a changed `--cert` file, ACME's first or renewed certificate):
  names that changed are held for the next handshake, with the line `the certificate's names changed: ...`.
- Tests: `meet_iroh_tests.rs` (one table of the version for each offer, with a name and with none; the URLs of the
  names, a wildcard filled, a name that the role does not hold ignored, none with no name; texts that are no name);
  `tests/relay_meet_v3.rs` (a v3 signature for another URL refused with `signature invalid`; two clients of v3 alone
  meet, and one of each version; with no name a client of v3 alone is refused and one of each version meets at v2);
  `tests/meet_support/mod.rs`, the role and the clients that `relay_meet.rs` and `relay_meet_v3.rs` share;
  `roads.rs` (the names, never a published one; the first line's words; a change of the certificate's names held
  once, with its line, and the same names again a no-op); `relay_meet_v3.rs` also changes the names while the role
  runs, and a v3 client for the new name then meets.
- `docs/relay.md` ("The relay role as a meeting point"): v3 and the names of its URLs.
- Merged, built and run by the main session on 2026-12-04 (Linux x86_64, Rust 1.99.0, iroh 1.6.0's client):
  `cargo test -p podssh-relay --features serve,derp,iroh-serve --lib serve::meet`, 9 passed; `--test relay_meet`, 4
  passed; `--test relay_meet_v3`, 1 passed (each step of its table); the suite of `podssh-relay` whole with those
  features, 336 passed. `cargo test -p podssh-cli --features iroh --lib relay_serve::roads`, 6 passed, and 4 without
  the feature; with `iroh-test`, `--test relay_serve` 33, `relay_serve_start` 1, `relay_serve_iroh_net` 2,
  `relay_serve_node` 9, `relay_serve_budget` 3, `iroh_road` 5 (1 ignored) and `derp_road` 13 passed. Clippy `-D
  warnings` of `podssh-relay` with `serve,derp,iroh-serve` and with `serve,plain-ws,quick,quic`, and of `podssh-cli`
  with no feature, with `iroh` and with `iroh-test`: clean; rustfmt clean.
- Planted: `Names::urls` takes the request's `Host` where the role does not hold it (`Some(name)` in the place of
  `self.held(&name)`): the unit test `the_role_s_urls_come_from_its_names_and_a_request_s_name_only_where_it_holds_it`
  failed, and `relay_meet_v3` failed at its first step (the signature for another URL was taken); restored, both pass.
- A change of the certificate's names reaches v3 within one tick of the watch (60 s) after ACME's work, and at once
  after SIGHUP.

# T-1125: The relay role's words of itself: its certificate's refusal, its own `/llms-full.txt`, its refusal lines, a name in `--listen`

**Source:** the outside black-box pass of 2026-12-04 (a debug binary of `main` at 86294a7, documents alone), findings 5,
6, 12 and 13
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

- `podssh relay serve --listen 127.0.0.1:8444 --cert w.pem --key w.key` with a `*.example.test` leaf exits 78 with
  `--cover: the certificate names the wildcard *.example.test: one name from a public CA for each deployment (CERT-1)`.
  `--cover` was not given, `CERT-1` is an internal id, and "from a public CA" is false: a private CA's leaf of one name
  is served.
- The role's `/llms-full.txt` is the default relay's document: `# tcp.ssh.relay.ajam.dev`, "This deployment:
  **default**", the Workers VPC network binding, its colo pool and reverse endpoints at that host. `/health` and
  `/trace` rightly name `podssh`.
- The role's lines: each healthy node start logs `refused 403 reverse: forbidden client=127.0.0.1` with no `pair=` and
  nothing at the node (4 of 4 starts). A name that does not resolve, or not to a public address, logs `refused
  nohost.invalid:22: no address: ...`, not "refused STATUS and the words that the client got" as port 25's
  `refused 403 forward: ...` does. Each client attempt gives two lines. SIGHUP under `--mint anyone` prints `usage: no
  key carried a byte today or the day before`, though that mode counts no key.
- `relay serve --listen nohost.invalid:8444` resolves the name and exits 69 with the resolver's raw words (`failed to
  lookup address information: Name or service not known`); the exit table lists 69 for `relay serve` only for a port
  in use, and `serve --listen NAME` refuses a name at 64.

## Premise

- `hygiene` prefixed each line with `FLAG`, `--cover`, and ended it with `ONE`, "one name from a public CA for each
  deployment (CERT-1)", in both modes (`crates/podssh-cli/src/relay_serve/cover.rs:32`, as this entry changed it).
- The route of `/llms-full.txt` answered `docs::SPEC`, an `include_str!` of
  `crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt`, the pinned copy of the default relay's document
  (`crates/podssh-relay/src/serve/routes.rs:176`, as this entry changed it).
- A reverse request whose token opens no pair logged `cfg.refused(.., "reverse: forbidden", None)`, the client's words
  alone (`crates/podssh-relay/src/serve/reverse/mod.rs:145`, as this entry changed it).
- `Refused::logged` of a target not dialed was `refused {target}: {why}`
  (`crates/podssh-relay/src/serve/policy.rs:106`).
- SIGHUP chained `cfg.usage.lines()`, whose empty case is the line of no key
  (`crates/podssh-cli/src/relay_serve.rs:439`, `crates/podssh-relay/src/serve/usage.rs:266`).
- `listen_of` passed a name with a port on to the bind (`crates/podssh-cli/src/relay_serve/args.rs:189`), as T-943
  chose.

## Approach

1. `hygiene`: each line names the flag that gave the leaf (`--cert FILE` or `--acme NAME`), says "a deployment serves
   one name of its own", and names no id and no kind of CA. `docs/relay.md` ("One name for each deployment") says that
   any CA's leaf of one name serves.
2. `/llms-full.txt`: `serve::spec_doc::document`, made at each request from the role's facts: the request's `Host`
   (checked to be an authority, else `relay.invalid`), the version, the contract, who mints, the policy's targets, the
   resumable layer and the meeting points where they are on, and the limits in force. It keeps the contract's headings
   and each line of `crates/podssh-probe/facts/relay-facts.toml`, each number from the role's constant (`OPEN_WAIT`,
   `NODE_FRAME_MAX_WIRE`, `NODE_PAYLOAD_MAX`, ...), so `podssh relay spec` reads it. `docs::SPEC` goes.
3. Lines: a target not dialed logs `refused 403 forward: TARGET not in the ALLOW list: this relay dials no address of
   it (CAUSE)`; a reverse request that opens no pair logs `refused 403 reverse: forbidden (KIND: WHY)`, the kind from a
   fixed list and the cause (no pair's name, no token, no such pair held, a token that does not open it), never the
   client's text. SIGHUP prints no usage line where no key mints (`Config::usage_lines`).
4. `listen_of`: `pipe`'s `tcp_port`, as `serve --listen` reads it: an address of this host, `localhost` as 127.0.0.1;
   a name is 64 with its own words. The help, the manual and `docs/relay.md` say so.
5. Tests: one table of the role's refusal lines and a node start with none
   (`crates/podssh-cli/tests/relay_serve_doc.rs`), the document fetched from a role on the loopback and checked by
   `relay spec --document`; unit tables of `hygiene`, `forbidden`, `usage_lines`, `listen_of` and the document.

## Decision

- **The node's 403.** The draft could not name the request by reading alone: each request of a node's start that the
  code shows (`/v1/node/<name>` with the node token, the rotation by the stop token and its first use, the renewal, a
  status by the connect token) is one that the role takes. The role now says which kind of request it refused and why,
  and `a_healthy_node_start_makes_no_refusal` pins that a start makes none. Where that test fails, the line names the
  request, and the lead repairs its maker: podssh's glue (`node_rotate.rs`, `node_expiry.rs`), or a COORD issue `(to
  podcrates)` where the request is `pod-relay`'s (taken, Rule Q3). Lost: removing the line, which would hide a real
  refusal; logging the name or the token, which are the client's text and a credential.
  At the merge the line named the probe of a node's start (Q65), which the role now says as `probe 403` (Done).
- **Two lines for one attempt.** The role writes one line for each request and says so in the manual and in
  `docs/relay.md`. Lost: a mark of "the same attempt", which the role cannot know: two requests of one address may be
  one client's retry or two clients behind one NAT.
- **A name in `--listen` is refused (64)**, which supersedes T-943's decision to take it to the bind. The role binds an
  address of its own host; a name resolved there gives the resolver's raw words, can bind the first of several
  addresses without a word, and differs from `serve --listen`, which resolves no name. `localhost` stays, as
  127.0.0.1, as in `serve`. Lost: resolving the name with a true line and 69 in the exit table, which keeps two rules
  for two listeners of one binary.
- **The document's host** is the request's `Host`, as `/relays.json` names it, checked to hold only the characters of an
  authority: a role behind a name, a tunnel or the cover's socket names what its client dialed. Lost: a name of the
  certificate, which a role of `--cert` alone may lack (a bare address), and which a role of several names cannot pick.
- No change to a taken crate: each change is in `podssh-relay`'s role (`pod-relay-serve` is not taken yet) and
  `podssh-cli`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --lib -- serve::spec_doc serve::docs serve::policy serve::reverse
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_contract --test relay_serve_cover
cargo test -p podssh-cli --lib relay_serve
cargo test -p podssh-cli --test relay_serve_doc --test relay_serve --test relay_serve_start --test relay_serve_node
cargo test -p podssh-cli --lib man
cargo todo check
python scripts/check-repo.py
```

`a_wildcard_and_a_name_mismatch_are_refused_with_or_without_a_cover`: each line begins with `--cert c.pem:` or
`--acme NAME:` and holds neither `CERT-1` nor `public CA`. `the_roles_document_is_its_own_and_relay_spec_reads_it`:
the role's document begins `# relay-a.test:PORT`, holds none of the default deployment's words, and `relay spec
--document` exits 0 with `ok`. `each_refusal_line_reads_its_status_and_the_clients_words`: three rows, each
`refused 403 forward: ...`, the cause in parentheses where the client lacks it. `a_healthy_node_start_makes_no_refusal`.
`listen_is_an_address_and_a_port`: `localhost:8080` binds 127.0.0.1:8080, `relay.example:443` is 64 with "is a name".
By hand: `relay serve --listen nohost.invalid:8444 --cert c --key k` exits 64 in one line; SIGHUP of a role of
`--mint anyone` prints no `usage:` line.

## Done

Drafted 2026-12-04 by a drafting agent (no build in the draft).

- `crates/podssh-cli/src/relay_serve/cover.rs`: `hygiene` names the flag that gave the leaf (`given`), "a deployment
  serves one name of its own", no id, no kind of CA; its test is one table of the forms.
- `crates/podssh-relay/src/serve/spec_doc.rs` (new) and `spec_doc_tests.rs`: the role's own document;
  `crates/podssh-relay/src/serve/routes.rs` serves it; `docs.rs` loses `SPEC` and gains the test of `usage_lines`;
  `serve/mod.rs` declares the module and `Config::usage_lines`.
- `crates/podssh-relay/src/serve/policy.rs`: `Refused::logged` in the form of each refusal;
  `crates/podssh-relay/tests/relay_serve_contract.rs` reads it.
- `crates/podssh-relay/src/serve/reverse/mod.rs`: `forbidden`, the owner's cause of a reverse refusal;
  `reverse/pairs.rs`: `Pairs::holds`; `reverse/mod_tests.rs`: its table.
- `crates/podssh-cli/src/relay_serve.rs`: SIGHUP's `cfg.usage_lines()`, the bind of the parsed address;
  `crates/podssh-cli/src/relay_serve/args.rs`: `listen_of` on `pipe::address::tcp_port`, a name 64.
- `crates/podssh-cli/tests/relay_serve_doc.rs` (new): the document, the refusal lines, a node start with none.
- The manual: `crates/podssh-cli/src/man/notes_relay.rs` (the listener's address, the document, the cause in
  parentheses and one line for each request, no usage line where no key is counted) and the help of `--listen` in
  `crates/podssh-cli/src/flags/relay.rs`; the lead regenerates `llms-full.txt` of the manual. `docs/relay.md`: the
  role's document, its refusal lines, one name for each deployment.
- Citations to move (`cargo todo remap`): `docs/relay.md`, `crates/podssh-cli/src/relay_serve/cover.rs`,
  `crates/podssh-cli/src/relay_serve/args.rs`, `crates/podssh-cli/src/man/notes_relay.rs`,
  `crates/podssh-relay/src/serve/docs.rs`, `crates/podssh-relay/src/serve/routes.rs`,
  `crates/podssh-relay/src/serve/policy.rs`, `crates/podssh-relay/src/serve/reverse/mod.rs`,
  `crates/podssh-relay/src/serve/reverse/pairs.rs`, `crates/podssh-relay/src/serve/mod.rs`.

Merged and run 2026-12-04 by the main session (Linux x86_64, Rust 1.99.0). The imports of podcrates `v0.88.0` built
as drafted. `cargo test -p podssh-relay --features serve,plain-ws --lib` 258 passed (`serve::spec_doc`,
`serve::docs`, `serve::policy` and `serve::reverse` among them), `--test relay_serve_contract` 16 and `--test
relay_serve_cover` 8 passed; `cargo test -p podssh-cli --lib` 1532 passed, 1 ignored (after `llms-full.txt` was
written again; `llms.txt` did not change); `--test relay_serve_doc` 4, `--test relay_serve` 32, `--test
relay_serve_start` 1 and `--test relay_serve_node` 9 passed. By hand: `relay serve --listen nohost.invalid:8444 --cert
c --key k` exits 64 in one line; SIGHUP of a role of `--mint anyone` (a leaf of a private CA, `relay-a.test`) printed
the certificate's line and no `usage:` line. Clippy of podssh-relay (`--features serve,plain-ws`) and podssh-cli
(`-D warnings -A clippy::collapsible_if`) and `cargo fmt -p podssh-relay -p podssh-cli -- --check` clean.

`a_healthy_node_start_makes_no_refusal` failed at first, and its line named the request: `refused 403 reverse:
forbidden (a node's socket: it carried no token)`, before the node's socket. It is the probe of a node's start
(`pod-piping`'s `probe::upgrade`, called by `node_piping::unasked`, Q65): one upgrade of `/v1/node/<name>` with no
token, which wants the role's own 403 to tell it from a proxy's refusal. Neither podssh's glue nor a taken crate is
at fault, and the probe must stay. The repair is the role's (`serve::reverse::owner_line`): a node's socket of a
pair's name with no token is said `probe 403 reverse: forbidden (a node's socket with no token: a node's start asks
so whether its way takes the upgrade)`; the client still gets `403 reverse: forbidden`, as the contract and the probe
want. A row of `a_reverse_refusal_says_its_cause_to_the_owner_alone` holds it, the manual and `docs/relay.md` say it,
and the test passes. Lost: the probe sending a mark of its own (a header), a change of `pod-piping`, a taken crate,
and a COORD ask for a line alone; a role that logs no line for it, which would hide a node that lost its token. The
planted defects wait for the release checks (Q88).

The whole suite after the five merges of 2026-12-04 found one more test of the old line: `tests/cover_refusal.rs`,
`a_wildcard_certificate_is_refused_with_or_without_a_cover`, asked for `--cover` in the line without a cover too,
which is finding 5 itself. It now asks for the flag that gave the leaf (`podssh relay serve: --cert `) and no
`--cover` where none was given, and passes (`--test cover_refusal`, 6 passed).

# T-1133: The relay role as a deployment's middleware: Worker tokens, several ACME names, DERP's allowlist URL, STUN, QAD, `/health` roads, `/llms.txt`, `--print-unit`

**Source:** the operator's ruling of 2026-12-08 on relay middlewares (the contract "Relay middlewares", section "What
the role must have", items 1 to 8, in the operator's setup repository), given to this session by the operator's
setup session
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The operator makes VPS middlewares the default route of the three public relays (the ssh relay, the ts relay's DERP,
the iroh relay), each running `podssh relay serve` on its own DNS-only names, with each relay's Worker as the fallback.
The role lacked what that needs: a token of the role was its own (a random key of the run, a MAC in base64 of
`ephm1.EXP.forward`), so a Worker's token was refused there and the role's at the Worker; `--acme` took one name, and
a middleware has three; DERP admitted the keys of a file that its owner edits, not the ts Worker's allowlist; iroh's
`/relay` admitted each endpoint where the role mints for anyone, with no token; there was no STUN and no QUIC address
discovery; `/health` had no `roads`; there was no `/llms.txt`; and no unit of systemd for the role.

## Premise

- `Tokens::random` and `Tokens::mac` (`crates/podssh-relay/src/serve/tokens.rs:45`, before this entry) keyed the MAC by
  32 random bytes of the run over `ephm1.{expiry}.forward`, base64url without padding.
- `Source::Acme { name }` and `pod_acme::order::order(client, name, served)` (PodUtils/podcrates:crates/pod-acme/src/order.rs at
  `v0.88.0`) order one identifier; `pod_tls::server::Served` keeps one current pair and a
  challenge for each name.
- `derp::enable(keys)` read the file at the start, and the hub read it again at each login
  (`crates/podssh-relay/src/serve/derp_hub.rs:121`, before this entry).
- `meet_iroh::request` admitted each endpoint that `--mint` admits (`Door::on_connect`), with no token.
- `docs::health` had `ok`, `version`, `contract` and no `roads` (`crates/podssh-relay/src/serve/docs.rs:20`).

## Approach

1. Tokens: `ephm1.<expMs>.<scope>.<mac>`, `mac` the hexadecimal HMAC-SHA256, keyed by the bytes of a secret, of
   `ephm-token-v1\n<expMs>\n<scope>`, compared in constant time, 72 h at most (and 5 minutes of another host's clock).
   `--token-secret SCOPE=FILE`, repeatable, scopes `forward` and `iroh`; without it, the run's random secret, as
   before. `POST /v1/mint` mints `iroh` at a name with the label `iroh` where the role keys that scope, else `forward`.
   The shared vectors of the contract are a test table.
2. `--acme NAME`, repeatable: one order and one `Served` for each name (pod-acme orders one identifier at the pinned
   tag), and a resolver (`podssh_ws::tls_server::ByName`) that gives each handshake the pair of its name, a CA's
   validation that name's challenge, and another name the first's.
3. `--derp-keys-url URL` with `--derp-keys-token FILE` (a bearer token, read for each ask): the list asked each 60 s
   through the host's proxy, each answer that parses written whole over the file of `--derp-keys`, which DERP reads at
   each login and a restart reads first; DERP admits nobody until the first answer is written, nor once the copy is
   older than 30 days.
4. iroh's `/relay`: with an owner's secret of `iroh`, a live `iroh` token as `Authorization: Bearer TOKEN` or
   `?token=TOKEN`, else 401 before the upgrade.
5. `--stun ADDR:PORT` (pod-turn's codec: each Binding request gets its source in XOR-MAPPED-ADDRESS, any other
   datagram nothing) and `--iroh-qad ADDR:PORT` (iroh-relay's own QUIC server with its QUIC part alone, with the role's
   resolver).
6. `/health` gets `roads` (`forward`, `reverse`, `derp` while its list admits, `iroh`, `stun`, `qad`).
7. `/llms.txt`, the short index of the same facts as `/llms-full.txt`, at the name asked for; both list STUN and QUIC
   address discovery where they are on.
8. `--print-unit`: the system unit of the command line, rendered by `pod-unit`: `DynamicUser=yes`, the state directory
   as podssh's cache, the bind of a port under 1024 alone (given up after the bind, T-629), memory bounded for 1 GB,
   each secret file a credential of systemd (`LoadCredential=`, read as `cred:NAME`). And `--http-listen ADDR:PORT`
   for port 80: `/generate_204` with its challenge, and a redirect to HTTPS for each other request.

## Decision

- **One certificate for each name, not one certificate of three names.** The contract asks for one SAN certificate.
  `pod-acme` at the pinned tag orders one identifier, and podssh takes a crate only by a tag of PodUtils/podcrates
  (Rule Q3): an order of several identifiers is asked of podcrates, and the role switches to it at the take. Until
  then each name has its own order and pair, which a client cannot tell apart from one certificate. Lost: a copy of
  pod-acme's order in podssh (a second copy of a taken crate); waiting for a tag (the middleware waits with it).
- **5 minutes past 72 h for a token.** A Worker mints for the whole 72 h by its clock; a middleware whose clock is a
  second behind would refuse that token. Lost: the exact 72 h of the vectors' note, which refuses the deployment's own
  tokens at random.
- **The iroh token is checked before the upgrade (401), not in iroh's hook of access.** It costs no handshake, and a
  client's error says the token. Lost: iroh's own denial after the handshake, which costs a round trip of a client
  with no token.
- **A secret file is read once, its last line end cut.** A Worker's secret has no line end; an `echo` adds one. Lost:
  the bytes as they are, which would key the MAC with the line end.

## Prove

- Unit tables: the shared vectors, the scope of a mint by name, the iroh token's forms, `ByName`, the flags of each
  new road, the STUN answers, the unit's lines, the copy written whole.
- On a Linux host, a role on the loopback with each flag: a forward session with a token minted by the role and one
  made from the vectors' construction under the same secret; a reverse pair; DERP with a stock `derpprobe` or
  tailscaled and a stub of the allowlist URL; an iroh 1.6 client relaying with a minted token; a STUN binding; QUIC
  address discovery; `--print-unit` checked by `systemd-analyze verify`.
- A static musl x86_64 binary with the release's features.

## Done

2026-12-08, done (Linux x86_64 box, Rust 1.99.1):

- Each item of the contract: `--token-secret SCOPE=FILE` (and `PODSSH_TOKEN_SECRET_FORWARD`, `PODSSH_TOKEN_SECRET_IROH`
  where no flag names a scope), the mint of the scope of the name, the iroh token at `/relay`, `--acme` repeatable,
  `--derp-keys-url` with `--derp-keys-token` (and `PODSSH_DERP_KEYS_TOKEN`), `--stun`, `--iroh-qad`, `--http-listen`,
  `/health`'s `roads`, `/llms.txt`, `--print-unit`. `docs/relay.md` ("The relay role as a deployment's middleware")
  says each; the help and the manual have each flag and variable.
- `cargo test -p podssh-relay --features "serve iroh-serve derp quic" --lib`: 308 passed, the shared vectors among
  them (`tokens_tests.rs`). `--test relay_meet_token --test relay_meet` with `quick`: 6 passed: n0's `ClientBuilder`
  with a token of the deployment's construction relays, with none, with a forward token or with another secret's it is
  refused 401; iroh-relay's `QuicClient` learns its own address from `serve::qad` with the role's certificate.
  `cargo test -p podssh-ws --lib tls_server`, `cargo test -p podssh-ts`: passed. `cargo test -p podssh-cli --features
  iroh --lib`: 1552 passed. `cargo fmt --check`; clippy `-D warnings` of the four crates, of podssh-cli with
  `iroh-test`, and of podssh-relay with `iroh-serve`: clean.
- End to end, one debug binary of the role on the loopback with each flag, a CA of the run, a stub of the ts Worker's
  allowlist (HTTPS, the bearer checked) and a TCP echo target: 24 of the script's 25 checks passed, the 25th the
  script's own wrong flag; then `podssh relay conform --reverse` against the role with `--token-secret forward`,
  21 passed, 0 failed, 6 skipped (the checks of a target's bytes, with no public `--target`). Each of: `/health` with
  each road true; a mint at the ssh name `forward`, at the iroh name `iroh`; a forward session, banner and echo,
  with a token of the role and with one made by the vectors' construction in Python; an iroh token refused there;
  the iroh upgrade 401 with no token and with a forward one, 101 with `Authorization: Bearer` and with `?token=`;
  DERP of Tailscale's own `derphttp` (v1.106.4): a packet between the two listed keys and the third key refused; the
  list's copy on disk, kept while the URL is down and read by a restart with the URL down; a copy 31 days old admits
  nobody and `roads.derp` is false; a STUN binding read by Tailscale's `stun` package; port 80's `/generate_204`
  with its challenge and its 308; `/llms.txt` and `/llms-full.txt` of the name asked for; `--print-unit` through
  `systemd-analyze verify` (systemd 249: a warning that it cannot resolve `%d` outside a run, and exit 0).
- The unit of `--print-unit`, installed and started by the box's systemd 249 with the role's flags of a middleware
  (`--listen 0.0.0.0:443`, `--http-listen 0.0.0.0:80`, `--stun 0.0.0.0:3478`, `--iroh-qad 0.0.0.0:7842`, the three
  secrets root's of mode 0600 as credentials, a stub of the allowlist): 10 of 10 checks: each road true in `/health`,
  both mints, `/trace` with a token made by the vectors' construction, DERP of Tailscale's client with the fetched
  list, STUN, port 80's probe, `CapEff` 0 after the bind, the account of the service and not root, the copy of the
  list in the state directory; 10 MB of memory; `systemd-analyze security` 1.7 (OK). The first run found that
  systemd 249 drops `Environment=` with `%d` ("Invalid slot"), so the role started with no secret's path (64): the
  role now reads the credential of its name in `$CREDENTIALS_DIRECTORY` where no flag and no variable names a
  secret, and the run passed.
- A static musl x86_64 binary with the release's features (`iroh,warp,zerotier`) in the gate's image: in the
  operator's setup directory for the middleware (STATUS names its SHA-256).
- The feed's rules as the ts Worker serves them (settled 2026-12-08 with its session): a 200 is the list also with no
  key (deny each node, a warning), a 304 to the ETag keeps the copy fresh, a 503 or another answer keeps it, a
  `Retry-After` delays the next ask, and `/health` names `derp_list` (state, keys, age). Against a stub of the feed
  on the box: 12 of 12 checks (the ETag sent and the 304's fresh copy, a 503's copy kept, an empty 200's state
  `missing`, every node refused and the warning).
- Not run here: an order of Let's Encrypt for three names (the role on the middleware does it at its start), a stock
  tailscaled through the middleware, and an iroh endpoint's whole session with QUIC address discovery beside the
  relay. The one certificate of several names waits for T-1135's tag.

# T-1135: The relay client dials a preferred middleware first, and the iroh road lists the operator's relays with a minted token

**Source:** the operator's ruling of 2026-12-08 on relay middlewares (the contract "Relay middlewares", section
"Discovery and failover"), given to this session by the operator's setup session
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

- The ssh relay's `/relays.json` lists its middlewares in `pool` with `"kind": "middleware"` and a `state`; podssh's
  client must dial a `preferred` one before the default host, which stays the fallback.
- The iroh road must list the operator's relays first (`https://mw-lax-1.iroh.relay.ajam.dev`,
  `https://iroh.relay.ajam.dev`), each with an `iroh` token minted by `POST /v1/mint` on that host, then n0's.

## Premise

- The pool is `pod_relay::pool::parse_pool` (PodUtils/podcrates:crates/pod-relay/src/pool.rs at `v0.88.0`, line
  156): it reads `pool[].host` alone, and `select_relays` puts the default host first
  (PodUtils/podcrates:crates/pod-relay/src/relay.rs, line 160).
- iroh's relays are `pod_iroh::relays::default_urls()` (PodUtils/podcrates:crates/pod-iroh/src/relays.rs, line 20),
  n0's alone, and `pod_iroh::endpoint::relay_mode` builds each `RelayConfig` with no `auth_token`
  (PodUtils/podcrates:crates/pod-iroh/src/endpoint.rs, line 176).
- Each of these is a crate that podssh took (the rule of a taken crate, `docs/decisions.md`): the change is made in
  PodUtils/podcrates, and reaches podssh by a tag.

## Approach

1. podcrates: `pod-relay` reads `kind`, `state` and `probe_ms` of each pool host, keeps the preferred middlewares in
   its cache, and places them before the default host at the dial (`rank_list::placed_now`), so that `failures::order`
   still moves a middleware that failed behind it; the default host stays the key of the pool's cache and of the
   token's.
2. podcrates: `pod-services` gets `ajam-iroh-relay` (the operator's two relays) and the middleware of `ajam-ts-relay`;
   `pod_iroh::Options` gets a token for each relay URL, set as `RelayConfig::auth_token`.
3. podssh, at the take: `iroh_way::relays` lists the operator's relays before n0's, mints an `iroh` token for each
   (`pod_relay::token::mint` at that host), and sets the tokens; `podssh_ts::config::MIDDLEWARES` (T-1134) moves to
   `pod-services`.

## Prove

- podcrates: unit tables of the pool's order and of the token of a relay URL.
- podssh, at the take: an iroh session through a role with `--token-secret iroh=FILE` and `--relay-roads iroh`, with
  the token minted by the client; `podssh relay status` names the middleware first.

## Blocker

PodUtils/podcrates must release the changes of items 1 and 2 under a tag (asked by a COORD issue `(to podcrates)`);
podssh takes that tag (the rule of a taken crate, `docs/decisions.md`).

## Correction

The owner's ruling "Relays" (PodUtils/podcrates#312, 2026-12-08): podcrates owns the three relays end to end, and
podssh consumes its crates. podcrates' plan (its entries 3100 to 3114) takes this entry's items: the preferred middleware in
`pod-relay` and the iroh road's tokens in `pod-iroh` (PodUtils/podcrates@T-3113), the hosts in `pod-services` (PodUtils/podcrates@T-3102), and an
order of several names in `pod-acme` (PodUtils/podcrates@T-3105). Its COORD-175 (PodUtils/podcrates#313) asks podssh to freeze
`crates/podssh-relay/src/serve/` and `crates/podssh-cli/src/relay_serve/` to fixes, each told to podcrates; this
entry ends at the takes of `pod-relay-core` and `pod-relay-serve`, and its podssh side is `iroh_way::relays` and the
move of `podssh_ts::config::MIDDLEWARES` to `pod-services`.

# T-1136: The relay role takes a forward token in `?token=`, as the contract and the default relay do

**Source:** the operator's setup session, 2026-12-08: Node's global `WebSocket` (undici) opens no forward session on
the middleware `mw-lax-1` with `wss://HOST/connect/github.com/22?token=T`, where the default relay's Worker takes the
same URL
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A client that sets no header (a browser's `WebSocket`, Node's global `WebSocket`, the default relay's own
`shims/ssh-proxycommand.mjs` and its typed client) sends the token as `?token=`. The role answered such an upgrade
`403 forward: missing or wrong token`, over HTTP/1.1 and over HTTP/2 alike, so the middleware, the default route of the
ssh relay since 2026-12-08, refused a client that its Cloudflare fallback serves.

## Premise

- `forward::connect` read `head.header("x-relay-token")` alone (`crates/podssh-relay/src/serve/forward.rs:87`, before
  this entry), and so did the resumable layer, the brake's strike, the cover's gate and the usage meter; the reverse
  road read the header, else `?token=` (`reverse/mod.rs`, `token_of`).
- T-713 made `podssh relay conform`'s `token-in-query` check fail a relay that takes the query's token, as podssh's
  rule against credentials in URLs, while its Correction noted that the contract ("Tokens") has the query form.
- Node 22.23.5 and 26.14.0 on a Linux host, against a local role and against `mw-lax-1`: the header form opens a
  session (over HTTP/2's extended CONNECT with Node 26), and the query form gets the 403.

## Approach

1. `serve::token_of(head)`: `X-Relay-Token`, else the first non-empty `?token=`; the header wins. The forward road,
   the resumable layer, the strike, the cover's gate and the usage meter read it; the reverse road takes the same
   function. The cleartext road keeps its own check of a token of one session in the header. No line says a query.
2. `relay conform`'s `token-in-query`: a token of one session in the query must open the session (pass); a refusal
   fails. The stand-in's planted fault becomes `headeronly` (it takes the header alone).
3. The manual, `docs/cli.md` and `docs/relay.md` ("Tokens") say so.

## Decision

- **The query form is taken**, which supersedes T-713's rule for the role. The middleware serves the default relay's
  clients in place of its Worker, and a client that sets no header has no other form. Lost: the header alone, which
  keeps the credential out of URLs, but refuses each browser and Node client of the deployment. The role writes no
  query to its lines; a proxy or a log in front of it is the owner's.
- **No `/t/<token>/...` form**: no client of the deployment is known to send it. Lost: the whole contract's list,
  at the cost of a rewrite of each route's path.

## Prove

- Node 22 and 26 against a role on the loopback, each form, over HTTP/2 and with `--http2 no`; the same against the
  middleware once it runs the fix.
- `cargo test -p podssh-cli --test relay_conform`; the unit tests of podssh-relay.

## Done

2026-12-08, done (Linux x86_64, Rust 1.99.1, Node 22.23.5 and 26.14.0):

- Node's global `WebSocket` against a role on the loopback with an echo target, the token as `?token=` and as
  `X-Relay-Token`, with HTTP/2 offered (Node 26 takes extended CONNECT) and with `--http2 no`: 8 of 8 open the
  session, read the banner and the echo, and end with 1000. Before the fix the query form got the 403 in each case,
  and the header form opened, also against `mw-lax-1` (Node 22 and 26).
- `cargo test -p podssh-cli --features iroh --test relay_conform`: 6 passed (the role passes `token-in-query`, the
  stand-in `headeronly` fails it and exits 1); `cargo test -p podssh-relay --features "serve iroh-serve derp quic"
  --lib`: 308 passed; `cargo test -p podssh-cli --features iroh --lib`: passed; clippy `-D warnings`: clean.
- Under the freeze of `serve/` (COORD-175, PodUtils/podcrates#313) this is a fix that podcrates ports, told in the
  COORD issue of podssh's fixes.

# T-1137: The relay role's answers as the default relay's live suite reads a middleware: HTTP/2 requests, the path token, the frame cap, the order of checks, `auth`

**Source:** the default relay's live suite against the middleware `mw-lax-1` (its T-071, 2026-12-08: 3 passed, 25
failed, 18 skipped, each failure Node over HTTP/2), given by the operator's setup session; and the ts relay's
acceptance of the middleware (a refused key's line each 5 s)
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

- Node's `fetch` over HTTP/2 got `NGHTTP2_HTTP_1_1_REQUIRED` for each request but five documents and the mint
  (`/llms.txt`, `/v1/pair`, `/v1/status/...`); undici does not ask again over HTTP/1.1.
- `/t/<token>/connect/<host>/<port>`, the contract's path form of a token, got 404.
- A client frame of 300 KiB got Close 1002 with no reason; the contract's is `1009 frame larger than 262144 bytes`.
- `/connect/127.1/22` with no upgrade got 426, where the default relay checks the target first (400); each GET with no
  upgrade got 426 before its target, token, policy or route was checked.
- An IPv4 address with `?family=6` got 403 ("dials no address of it"), where the contract's is the 502 of no IPv6
  route out.
- `/relays.json` had no `auth` object.
- DERP said each refusal of a key: a stranger's client that retries each 5 s writes a line each 5 s.

## Premise

- `http2/stream.rs` `whole` served five paths and reset each other request with `HTTP_1_1_REQUIRED`.
- `forward::connect` checked the upgrade before the target and its policy.
- `pod-ws`'s session reader closes a frame past its receive cap with 1002 and no reason (PodUtils/podcrates:
  crates/pod-ws/src/session.rs at `v0.88.0`, line 363), a crate that podssh took.
- An IPv6 literal already got the 502 before the upgrade, measured on `mw-lax-1` over HTTP/1.1; over HTTP/2 that 502
  reaches undici as a bare error.

## Approach

1. Over HTTP/2, each request that is no extended CONNECT is answered whole, but the HTTP road's and the probes'.
2. `routes::path_token`: `/t/<token>/REST` is `/REST` with the token, its percent-encoding read, as `X-Relay-Token`
   where none came, as the default relay's `splitPathToken`; a broken encoding is 400.
3. A forward session reads frames up to four times `FORWARD_MAX_FRAME` and closes one past it with 1009 and the
   contract's words; past that size `pod-ws`'s 1002 stays, asked of podcrates in COORD-169.
4. `forward::connect`: the token, the target (digits and dots that are no IPv4 address of four parts are a bad
   target), the policy and the route, then the upgrade's 426.
5. `?family=6` with an IPv4 address on a host of no IPv6 route: the 502 of `NO_IPV6_ROUTE`.
6. `/relays.json` `auth`: `token_required`, `allow`, `token_forms`, as the default relay writes them.
7. DERP says a refused key once in ten minutes, with the count of the refusals between.

## Decision

- **The contract's version stays `2026-10-03-r2`** in `/health`. The default relay's `2026-12-08-rN` is the version of
  its deployment (`worker/src/config.js` `VERSION`), which moves with each Worker's change, and it holds the
  Worker's own parts (the middleware discovery, the flow control's `1013 client receive stalled`) that the role does
  not serve. podcrates' model of the contract (PodUtils/podcrates@T-3102, PodUtils/podcrates@T-3104) gives the version that each server states. Lost:
  the Worker's version in the role's `/health`, which would claim parts that the role lacks.

## Prove

- Against a role on the loopback: each of the seven, over HTTP/1.1 and HTTP/2; Node 26's `fetch`.
- The tests of the role: `cargo test -p podssh-relay` (each `relay_serve_*` and the unit tests), `cargo test
  -p podssh-cli` (the lib, `relay_conform`, `relay_serve*`, `relay_spec`, `cover_*`).

## Done

2026-12-08, done (Linux x86_64, Rust 1.99.1, Node 26.14.0):

- Against a role on the loopback: `/connect/[2606:4700:4700::1111]/853`, the same bare and `1.1.1.1:853?family=6`
  each 502 `this relay's host has no IPv6 route out`; `/connect/127.1/22` with no upgrade 400 and
  `/connect/github.com/22` 426; `/t/<token>/connect/127.0.0.1/9022` 101 with the banner and an echo, with a bad token
  403; over HTTP/2 `/health`, `/relays.json`, `/llms.txt`, `/llms-full.txt`, `/v1/status/...`, `/trace` and
  `POST /v1/pair` each answered over HTTP/2; Node 26's `fetch` of `/health`, `/llms.txt`, `/v1/status/...`,
  `POST /v1/pair` and `POST /v1/mint` each an answer; a frame of 262144 bytes taken and one of 307200 closed `1009
  frame larger than 262144 bytes`; `auth` in `/relays.json`.
- `cargo test -p podssh-relay --features "serve iroh-serve derp quic quick plain-ws"` with each `relay_serve_*` and
  `relay_meet*`: passed (the first run found `[::1]?family=6`, the host's own loopback, refused by too wide a check;
  the check is now an IPv4 address's alone); the lib, 310 passed. `cargo test -p podssh-cli --features iroh --lib
  --test relay_conform --test relay_serve --test relay_serve_budget --test relay_serve_doc --test
  relay_serve_iroh_net --test relay_serve_node --test relay_serve_start --test relay_spec --test cover_credential
  --test cover_refusal`: passed (1553 in the lib).
- Under the freeze of `serve/` (COORD-175), a fix that podcrates ports (COORD-169).

# T-1138: The relay role's sockets send each write at once (`TCP_NODELAY`), as iroh-relay's own server does

**Source:** the iroh relay's live suite through the middleware `mw-lax-1` (2026-12-08, the iroh relay's O-2): RTT p50
100 to 102 ms where two hops are about 60 ms and the Worker's is 72 to 96 ms, and QUIC loss of 0 to 3.3 % (up to 8 %
with mixed homes) where the Worker's is 0 %; given by the operator's setup session
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Through the middleware, iroh's relay path is no faster than the Worker's and loses datagrams, on a host that is not
busy (57 s of CPU in 25 minutes).

## Premise

- No socket that the role accepts, nor a target that its forward road dials, set `TCP_NODELAY`: `sockets::bound_unsent`,
  which each of them passes, set `TCP_NOTSENT_LOWAT` alone (`crates/podssh-relay/src/serve/sockets.rs:16`, before this
  entry). Nagle's rule holds a small write back until the last is acknowledged, up to a delayed ACK's 40 ms, which fits
  the RTT above two hops.
- iroh-relay's own server sets it on each stream (PodUtils/podcrates:vendor/iroh-relay/src/server/streams.rs, line
  220).
- The role's relay code is not the bottleneck: on one CPU of the Linux box, two clients of n0's code blasting 20000
  datagrams of 1200 bytes over plain HTTP on the loopback, the role carried 75 to 118 MiB/s and lost fewer than
  iroh-relay's own server (68 to 70 MiB/s); each drops past its client's queue, as iroh designs it. The live rates
  (1.6 to 2.6 MiB/s) are far under both.

## Approach

`bound_unsent` sets `TCP_NODELAY` too, on each socket that it bounds: each accepted connection (the listener and
behind a balancer) and each target that the forward road dials.

## Decision

- **Measured live, not on the loopback.** Nagle's rule shows on a path whose RTT is tens of milliseconds; the box's
  loopback, shared with other sessions' tests, takes no delay of its own. The middleware runs the fix and the iroh
  relay's live suite is run again; where its RTT stays above two hops, the A/B with iroh-relay's own binary on the
  host is next. Lost: a delay on the box's loopback, which would disturb the other sessions.

## Prove

- A unit test: a socket that `bound_unsent` took sends at once.
- The iroh relay's live suite through the middleware, against the numbers above.

## Done

2026-12-08, done: `sockets::tests::a_socket_of_the_role_sends_at_once` (an accepted and a dialed socket, Nagle's rule
before, `TCP_NODELAY` after); the role's tests (`cargo test -p podssh-relay`, each `relay_serve_*`): passed. The live
suite's run with the fix is the operator's setup session's (the iroh relay's O-2); its numbers go in STATUS when they
come.

# T-1139: The relay role's HTTP/2 WebSocket serves undici before 8.12.0 (Node 26.7): an accept in the 200, and a reset where the client keeps its side open

**Source:** the operator's setup session, 2026-12-08: Node 26.7.0 (undici 8.9.0, as it ships on the operator's PC)
gets an immediate bare `TypeError` for each WebSocket form against the middleware `mw-lax-1`, where Node 22 and Node
26.14 open; the default relay's live suite on Node 26.7: 5 passed, 23 failed (each WebSocket case)
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Node 26.7.0 takes the role's HTTP/2 with extended CONNECT (RFC 8441) for `WebSocket`, gets the role's 200, and fails
the connection at once with no message; and once a session is open, it says no close after the closing handshake.

## Premise

- undici 8.9.0 (`lib/web/websocket/connection.js`, `processResponse`) checks `Sec-WebSocket-Accept` against its
  `Sec-WebSocket-Key` over HTTP/2 too, where RFC 8441 (section 5) does without both; the role answered 200 with no
  accept. undici 8.12.0 skips the check on HTTP/2, citing the RFC (8.10.0 and 8.11.0 do not), and since then also
  ends its side of the stream when the server ends its own (`allowHalfOpen = false`). Node 26.14.0 bundles undici
  8.12.4.
- The role's 200 carried no field (`http2/stream.rs`, `websocket`), and its stream ended with END_STREAM alone, after
  which undici 8.9 waits for a close of the stream that does not come.

## Approach

1. Where an extended CONNECT carries `Sec-WebSocket-Key`, the 200 carries its `Sec-WebSocket-Accept`; a client of the
   RFC ignores it.
2. When the role's side of a session ends, END_STREAM as before; a client that does not end its side within 2 s gets
   `RST_STREAM(NO_ERROR)`, so that the stream ends and undici 8.9 says its close.

## Prove

- Node 26.7.0, 22.23.5 and 26.14.0, the token in the query and in the header, over HTTP/2 and with `--http2 no`,
  against a role on the loopback; the role's HTTP/2 tests.

## Done

2026-12-08, done (Linux x86_64, Node 26.7.0 with undici 8.9.0, 22.23.5, 26.14.0 with undici 8.12.4):

- Before: Node 26.7.0 against the static binary of `b5355506` and against `mw-lax-1`, each form: `error` at once, close
  1006. After, on the loopback: Node 26.7.0 opens, reads the banner and the echo, and closes `1000 target closed`
  cleanly about 4 s after its own Close (the role's 2 s for the client's Close, then 2 s for its end of the stream);
  Node 26.14.0 closes as before, at 2 s; each of the three Nodes, query and header, HTTP/2 and HTTP/1.1, carries the
  session.
- A unit test of the accept (RFC 6455's example); `cargo test -p podssh-relay` `--test relay_serve_h2` (16),
  `--test relay_serve_contract` (9), `--test relay_serve_reverse` (6): passed; clippy `-D warnings`: clean.
- Under the freeze of `serve/` (COORD-175), a fix that podcrates ports (COORD-169).

# T-1140: The relay role's answers to the default relay's live suite, second list: a bad target by its form, one-segment targets, the mint's 405, the pair's body, a node's close

**Source:** the default relay's live suite against the middleware `mw-lax-1` at `1b257772` (its T-071, commit
`3fc6f8f`), given by the operator's setup session
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

1. `GET /connect/nonexistent.invalid/22` with a token and no upgrade got `403 ... not in the ALLOW list`; the
   contract's is `426` for a plain GET.
2. `203.0.113.1`, `db.internal`, `host.corp` and the like got the same `403`, which tells a client that its token is
   good and the target is not allowed; the contract's is `400`, a bad target, before any dial.
3. `/connect/[2606:4700:4700::1111]:22` got `400 the path is /connect/HOST/PORT`; the contract takes `[v6]:PORT` in one
   segment.
4. `GET /v1/mint` got `404`; the contract's is `405`.
5. `POST /v1/pair` with `{"x":1}` got `200`; the contract takes `{}` or nothing alone.
6. After a node's `close {id}`, the role sent the node no `close {id}`; a conformance waits for it.

## Premise

- The default relay refuses a target by its form with `RelayError`, whose status is `400` (its `worker/src/targets.js`
  `validateHostName`, `validateTarget`): an address that is not dialable, a numeric host that is no dotted quad, port
  25, a name of `DEFAULT_BLOCK_SUFFIXES`; its plain GET of `/connect/...` checks the form, the token and the route,
  and resolves nothing, before its `426`.
- The role refused each with `Refused::Policy` or `Refused::NotDialed` (`403`), the latter by design for what a
  resolver found (GitHub #126); a plain GET ran the whole plan, a resolver's lookup in it.
- A node's `close` forgot its session before the operator's leg ended, so the leg's end found no session to tell the
  node of (`reverse/node.rs`, `reverse/operator.rs`).

## Approach

1. `Policy::bad_target`: a port never dialed, an address that is not public and in no range of the owner's, a name of
   an internal suffix (only where the owner lists no range); each `400` before any resolver, with the default
   relay's words. What a resolver found for a name keeps #126's one answer (`403`).
2. A GET of `/connect/...` with no upgrade: the token, the form and, for an address or `?family=6`, the route; then its
   `426`, with no resolver.
3. `asked`: `[v6]:PORT` and `HOST:PORT` in one segment.
4. Any method of `/v1/mint` but POST: `405` with `Allow: POST`.
5. `POST /v1/pair`, where anyone mints: `{}` or nothing, else `400`; a role that mints for keys takes the body of the
   key's proof, as before.
6. A node's `close` or `reject`: `close {id}` back to the node, after the operator's leg was closed.

## Decision

- **#126 stays for a name's resolved addresses.** A `403` of one sentence for a name that does not resolve and one that
  resolves into the role's network keeps a holder of a token from mapping it; the default relay says `502 does not
  resolve` and `400 resolves into private address space`. What the form alone shows (an address, a suffix, a port)
  maps nothing, so it takes the contract's `400`. Lost: the default relay's words for a resolver's answers, which
  would undo #126.

## Prove

- Against a role on the loopback with no `--allow-private`: each of the six; the role's tests.

## Done

2026-12-08, done (Linux x86_64, Rust 1.99.1):

- On the loopback: `GET /connect/nonexistent.invalid/22` with no upgrade 426; `/connect/203.0.113.1/22`,
  `/connect/10.1.2.3/22` 400 `private, loopback and link-local addresses are refused`; `/connect/db.internal/22`,
  `/connect/host.corp/22` 400 `... is an internal-only name and is refused`; `/connect/127.0.0.1/25` 400 `port 25 is
  blocked`; `/connect/[2606:4700:4700::1111]:22` read as its target (502, no IPv6 route out); `GET /v1/mint` 405
  `Allow: POST`; `POST /v1/pair` with `{"x":1}` 400 and with `{}` 200.
- `relay_serve_reverse::a_nodes_close_of_a_session_comes_back_to_it` (the leg closed 1000, the node told `close
  {id}`); the tests that pinned the old `403`s now pin the `400`s (`relay_serve_contract`, `relay_serve_routes`,
  `relay_serve_h2`); `cargo test -p podssh-relay` (each `relay_serve_*`, `relay_meet*`, the lib) and `cargo test -p
  podssh-cli` (the lib, `relay_conform`, `relay_serve*`, `relay_spec`, `cover_*`): passed; clippy `-D warnings`: clean.
- Under the freeze of `serve/` (COORD-175), a fix that podcrates ports (COORD-169).

# T-1142: TLS's record layer ran at about 35 MiB/s a core in a release build: the AEADs at `opt-level = "z"`

**Source:** the A/B of the relay role against stock iroh-relay 1.6.0 on the operator's middleware `mw-lax-1`, asked by
the operator's setup session (2026-12-08)
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On `mw-lax-1` (one vCPU, a 2.1 GHz E5-2683 v4 with AES-NI), the role spent 6.8 to 10.9 s of CPU on a 32 MiB iroh pair
run, where stock iroh-relay on the same host spent 2.9 to 3.5 s; throughput and loss were the path's on both. On the
build box over loopback the role spent 2.7 s on 32 MiB at 19 MiB/s, stock 0.53 s at about 97 MiB/s.

## Premise

- `perf` of the role (a build of `f97f1eb3` with `strip = false`) during a 64 MiB pair: 46 % of its CPU in the AES-CTR
  keystream of `aes-gcm` 0.11.1 (`apply_keystream_partial`), sealing and opening TLS records; 28 % in musl's `memcpy`,
  under it; `hybrid_array`'s helpers as calls of their own, not inlined.
- The release profile is `opt-level = "z"` with fat LTO (`Cargo.toml:211`). A bench of 1200-byte records in the
  same static musl build: `aes-gcm` 0.11.1 seals 2525 MiB/s at `opt-level` 3 and 30 to 38 MiB/s at "z";
  `chacha20poly1305` 0.11.0 519 and 60 to 63; ring 3700 to 4300 at either.

## Approach

`[profile.release.package.*] opt-level = 3` for pod-tls, which instantiates the AEADs of its pure provider, and for
RustCrypto's crates under it (aes, aes-gcm, ctr, ghash, polyval, chacha20, poly1305, chacha20poly1305, cipher,
universal-hash, aead, inout, crypto-common, hybrid-array). The rest stays at "z".

## Decision

- Overrides of the crates of the record layer, not the whole profile at 3: the release keeps its size (a slim build
  exists for small hosts, T-1086) and the bench shows the overrides give 1390 MiB/s, 47 times "z". Lost: the
  whole profile at 3 (2525 MiB/s, a larger binary for every road).
- Not ring's provider for the role: pod-tls's pure provider is the process's (T-684), ring is in the binary only with
  the iroh road, and the overrides reach the client's TLS too. Lost: ring (faster still, C in each build).
- The overrides name crates in podssh's own `Cargo.toml`; pod-tls itself is unchanged.

## Prove

- The release build in the build image, `cargo build --locked --release --target x86_64-unknown-linux-musl -p
  podssh-cli --features iroh,warp,zerotier`, then the role (`podssh relay serve --listen 127.0.0.1:9443 --cert C
  --key K --mint anyone --relay-roads iroh`) beside stock iroh-relay 1.6.0 on the loopback: the CPU of each process
  (`/proc/PID/stat`) over one `relay-live pair --bytes 33554432` of the iroh relay's suite, before and after.
- A bench of 1200-byte records of the three AEADs in the same static musl build, at "z", with the overrides, and
  at 3 (numbers above).

## Done

2026-12-08, done: the overrides in `Cargo.toml`. The static musl release build (`--features iroh,warp,zerotier`) on
the build box, both relays on the loopback, one 32 MiB pair run of the iroh relay's `relay-live`, three runs each:
the role 0.67, 0.60, 0.58 s of CPU at 88.5, 97.5, 101.7 MiB/s; stock iroh-relay 1.6.0 0.57, 0.53, 0.54 s at 94.4,
96.3, 93.3 MiB/s; the role before the fix 2.76, 2.68, 2.63 s at 19 to 20 MiB/s. The binary grew 284 KiB (34594432
to 34885248 bytes). SSH's AEADs are ring's or aws-lc's in russh (`vendor/russh/src/cipher/`), so the change does not
touch them; only its aes-ctr and cbc, rare, are RustCrypto's. The role on `mw-lax-1` after the fix waits for the
operator's install of the binary.

# T-1143: The relay role's answers to the default relay's live suite, third list: a refused upgrade over HTTP/2 for Node 26.7, IPv6 literals and `0x` hosts, the pair's 413, iroh's drop counts

**Source:** the operator's setup session, 2026-12-08: items 9 to 12 of the ssh relay's live suite (tcp.ssh T-071, its
records `fba3696` and `d99faff`) against `f97f1eb3` on `mw-lax-1`, and the iroh session's ask for the role's counts of
dropped datagrams
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

- Item 9: over HTTP/2, Node 26.7's WebSocket got no error for a refused upgrade (a wrong token, a stopped pair, a
  token of the other role), only its own timeout of 30 s with 1006; over HTTP/1.1 the refusal came at once.
- Item 10: `/connect/[not-an-ip]/22`, `/connect/[fe80::1%eth0]/22` and `/connect/1::2::3/22` were taken as names, and
  a plain GET got 426; the default relay answers 400.
- Item 11: `/connect/0x7f.0.0.1/22` got 426; the default relay answers 400, as for `127.1`.
- Item 12: a body of 3000 bytes at `POST /v1/pair` got 400; the default relay answers 413, its size checked first.
- The QUIC loss of iroh paths through the middleware (up to 1.9 %, 1.5 to 5.5 % mixed with the Worker): whether the
  role drops datagrams was not seen anywhere.

## Premise

- undici 8.9.0 (`lib/web/fetch/index.js`, `onRequestUpgrade`): over HTTP/2 a status other than 200 returns `false`,
  and `lib/dispatcher/client-h2.js` `onUpgradeResponse` then removes the stream's listeners, so neither the role's
  END_STREAM nor a reset after the headers settles the request; 8.12.0 aborts it there. The role's refusal went
  back with its status and body (`crates/podssh-relay/src/serve/http2/stream.rs:155`). Reproduced on the build box:
  each of nine refusals over HTTP/2 hung for Node v26.7.0.
- `forward_asked.rs` took any host with brackets trimmed, and refused only digits and dots that are no IPv4 address
  (`crates/podssh-relay/src/serve/forward_asked.rs:20`).
- `pair` read the body's form alone (`crates/podssh-relay/src/serve/reverse/mod.rs:209`).
- iroh-relay's server counts each datagram dropped (`send_packets_dropped`: a peer gone, or its client's queue
  full) in the `Metrics` that the role gives `Clients::register`, which nothing read.

## Approach

1. A refusal of an extended CONNECT whose client sent `Sec-WebSocket-Key` (undici always does; RFC 8441 asks for
   none, and podssh's own client sends none) is `RST_STREAM(CANCEL)` before any header; a client with no key keeps
   the status and the words.
2. `host_of`: in brackets, or with a colon, an IPv6 literal with no zone; else letters, digits, dots and hyphens; a
   host of digits and dots, or one that starts `0x`, a plain IPv4 address of four parts.
3. The pair's body: 413 past 1 KiB where anyone mints, past 4 KiB where a key's proof comes in it, before it is read.
4. `/health` `iroh`: iroh-relay's counts of the role's relay since the start, `null` before the first client.

## Decision

- A reset for a client of a key, not a status with a reset after it: no frame after the headers reaches undici
  8.9's request. Lost: the status for undici 8.12 and later, whose WebSocket tells its caller no status anyway.
- The counts in `/health`, not a log line: the iroh session reads them before and after a run. Lost: a line each
  time a datagram drops (a flood of lines under loss).

## Prove

- `cargo test -p podssh-relay --features iroh-serve` (`relay_serve_h2::a_refused_connect_with_a_key_is_reset_and_
  without_one_says_its_status`, `forward::tests`, `relay_serve_routes::the_pair_s_body_is_empty_or_bare_and_small`,
  `relay_meet::two_clients_of_iroh_relay_meet_through_the_role_and_carry_1_mib_each_way` with the counts).
- The static build against Node's global WebSocket, each refusal over HTTP/2 and HTTP/1.1, v26.7.0, v22.23.5 and
  v26.14.0; the contract script of the build box for items 10 to 12.

## Done

2026-12-08, done. On Linux x86_64: `cargo test -p podssh-relay --features iroh-serve`, each target: passed (the h2
table of three refusals, with a key and without; the table of `asked`, eleven bad hosts and two good; the pair's
body, `{}`, nothing, `{"x":1}`, `[]` and 3000 bytes; the counts after 1 MiB each way); clippy of the gate's flags:
clean. The static build (`--features iroh,warp,zerotier`) against Node's global WebSocket, nine refusals (403 of a
wrong token and of none, 400 of a bad and of a private target, 404 of no route and of a node of no pair, 405 of the
mint, 403 of a pair of none, 502 of an unreachable target): v26.7.0 over HTTP/2 an error and a close 1006 within 1 to
3 ms each, where each hung before; over HTTP/1.1 and v26.14.0 both ways, within 5 ms. v22.23.5 fires its error at once
and no close, with the binary before too: its own. The contract script: `[not-an-ip]`, `[fe80::1%25eth0]`, `1::2::3`
and `0x7f.0.0.1` 400, a pair's body of 3000 bytes 413. Under the freeze of `serve/` (COORD-175), a fix that podcrates
ports (COORD-169).

# T-1145: The documents of a middleware's names: DERP's at a name of `ts`, iroh's at a name of `iroh`, with the deployment's host of each road

**Source:** the operator's setup session, 2026-12-08: item 7 of the contract "Relay middlewares" asks for documents
generated for the `Host` asked for; `mw-lax-1` served the WebSocket relay's document on its three names
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

At `mw-lax-1.ts.relay.ajam.dev` and `mw-lax-1.iroh.relay.ajam.dev`, `/llms.txt` and `/llms-full.txt` were titled
"WebSocket ⇄ TCP relay", with DERP and iroh as extra rows; the name of DERP's said nothing of admission.

## Premise

- `spec_doc::document` and `spec_doc::index` make one document for each name, its addresses at the name asked for
  (`crates/podssh-relay/src/serve/spec_doc.rs:42`).
- The role knows its deployment's ts host only through `--derp-keys-url`, and its iroh host not at all; AGENTS.md
  says that podssh adds no hardcoded host of another party.

## Approach

1. `spec_doc_roads.rs`: the subject of a name, DERP at a label `ts` where DERP is on, iroh's relay at a label `iroh`
   where it is on; each other name the relay's document as before.
2. DERP's: `/derp` and its probes, `/generate_204` on port 80 where it listens, STUN, self-service admission at the
   deployment's `/v1/admit` with the Worker's one curl, `/derpmap.json`, the fallback. iroh's: the relay URL, the
   `iroh` token (minted here or at the deployment), Bearer or `?token=`, QAD, `/ping`, the fallback. Then "Also on
   this host": a line each, and in `/llms-full.txt` the relay's table of addresses.
3. `--fallback ROAD=URL` (forward, derp, iroh), its origin alone; DERP's default the origin of `--derp-keys-url`.

## Decision

- The deployment's hosts from the owner's flags, not from `pod-services`: a middleware serves the deployment that
  runs it, whoever that is. Lost: a document with no flag that names the Workers.
- The relay's document stays whole at each other name, so `podssh relay spec` reads it as before.

## Prove

- `cargo test -p podssh-relay --lib serve::spec_doc` (the subject's table, each document's facts);
  `cargo test -p podssh-cli --lib relay_serve::fallback`.

## Done

2026-12-08, done. On Linux x86_64: `cargo test -p podssh-relay --features iroh-serve --lib` (274 passed, the
subject's table of eight names and each document's facts with and without fallbacks among them), `cargo test -p
podssh-cli --lib` (1544 passed, `relay_serve::fallback` and the manual's rules among them); clippy of the gate's
flags: clean; `llms-full.txt` written again for the flag. The documents of `mw-lax-1`'s names wait for its install
with `--fallback iroh=...`.

# T-1151: The relay role's DERP dropped bursts of more than 32 packets, wrote a record a packet, and moved its read buffer a frame at a time

**Source:** the operator's setup session, 2026-12-08: stock tailscaled to stock tailscaled through `mw-lax-1`'s DERP
carried 0.80 to 0.91 MiB/s at a 61 ms round trip (tcp.ts.relay.ajam.dev T-024, `2f5a4cc`), where the role carried
iroh at 3 to 10 MiB/s on the same host; `/health` said nothing of DERP
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A TCP stream inside WireGuard over the role's DERP ran under 1 MiB/s, and nothing showed whether the role dropped.

## Premise

- A bench of Tailscale's own DERP client (`tailscale.com/derp/derphttp` v1.106.4, two keys, packets of 1300 B), the
  server pinned to one core on the build box: in bursts of 45 packets (one TCP segment of 64 KiB inside WireGuard)
  at 2 MiB/s the role lost 21 to 26 %, stock derper 10 to 12 %; in bursts of 64, 45 % and 23 %. Through `mw-lax-1`
  (`3a7306b9`) from the build box: 2.7 % at 1 MiB/s in bursts of 45, 9.4 % at 2 MiB/s.
- Each client's queue held 32 packets, as derper's (`crates/podssh-relay/src/serve/derp_hub.rs:24`); a full queue
  dropped the packet with no count (`forward`); the writer wrote and flushed each frame alone, one TLS record a
  packet (`write_queue`); the reader removed each frame with `drain`, moving the rest of each read once a frame.

## Approach

1. A queue of 512 packets (iroh-relay's depth), and 256 KiB at most for one client, so that its memory stays
   bounded also for DERP's largest packets.
2. The writer takes each frame that waits, up to 64 KiB, into one write and one flush, as derper's flushes when its
   queue is empty.
3. The reader keeps a cursor in its buffer, and reads into its spare room with no buffer zeroed a read.
4. `/health` `derp`: links, accepted, refused, forwarded and their bytes, and dropped by reason (no peer, queue full,
   write).

## Decision

- A deeper queue than derper's, bounded by bytes: derper's 32 drops TCP's bursts on a host of one core as the
  writer drains; 256 KiB is four such bursts, and at most 256 KiB for each client. Lost: derper's 32 (its losses),
  or 512 with no bound of bytes (32 MiB for a client of DERP's largest packets).

## Prove

- `cargo test -p podssh-relay --features iroh-serve,derp --lib serve::` (the counts, the bound of 512 packets and of
  256 KiB); the bench of bursts on the loopback, before and after, against derper; the operator's stock-to-stock
  run through `mw-lax-1` once it serves the fix.

## Done

2026-12-08, done in podssh. On Linux x86_64: `cargo test -p podssh-relay --features iroh-serve,derp --lib serve::`
194 passed; clippy: clean. The bench of bursts at 2 MiB/s on the loopback, the server on one core, the loss in
bursts of 10, 32, 45, 64: the role before 0, 0, 23.9, 45.6 %; after 0, 0, 0, 0 %; stock derper 0, 0, 9.6, 22.6 %.
The run through `mw-lax-1` waits for the install.

# T-1160: A relay host that does not serve the reverse road is refused early, and said to be one: `relay pair`, `relay status`, `doctor` and the docs

**Source:** GitHub #394 (the owner's hostile-network pass of 2026-12-07 on `v1.1.0-beta.3` at `9f6a2aa` (author Azathothas)) and its comment; GitHub #403 (COORD-167, ask 2)
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`/relays.json` lists 37 hosts, and `/health` says `reverse.enabled: true` on `tcp.ssh.relay.ajam.dev` alone. The 36
pool hosts answer `POST /v1/pair` with `503 reverse: unavailable`. A node therefore has one relay, and the forward
road's ranking and failover do not apply to it. The owner asks that the user is told where the choice is made, and
that a host that cannot serve the reverse road is refused with one line that names the road, in place of a 503 after
a connect.

## Premise

- Corrected against the issue's example: `podssh ssh --relay-host HOST node://lab` is refused already, with exit 64
  and "--relay-host does not apply to node://lab: the pair names its relay" (`crates/podssh-cli/src/node_relay.rs:20`,
  T-697). The pair's own relay carries the session, and a resumed session comes back through the control host
  (`docs/relay.md:958`: "Only the control host serves the reverse road", measured 2026-10-09). No document of this
  repository says that a `node://` session fails over across the pool.
- Read: `podssh relay status` with no NAME asks each host's `/health` and prints a line for each; the line says
  "its reverse road is off" when `reverse` is false (PodUtils/podcrates:crates/pod-relay/src/health.rs, `line`;
  `crates/podssh-cli/src/relay_diag.rs:79`), and `--json` has `reverse` (`crates/podssh-cli/src/relay_diag.rs:111`).
  It names nothing when the road is on, and it does not say that pairs are or are not made there.
- Read: `podssh relay pair --relay-host HOST` makes its pair at `relays.primary()` whatever that host serves
  (`crates/podssh-cli/src/relay_cmd.rs:296`), so a pool host gets the 503 after the connect. The same holds for the
  relay of `podssh serve` and `podssh node`.
- The pool's own change (the pool serving `/v1/pair`) is an ask of podcrates: COORD-167, ask 2, GitHub #403.

## Approach

1. Before `relay pair`, `serve` and `node` ask a host for a pair, read its `/health` (one GET, through
   `HTTPS_PROXY`, bounded); on `reverse.enabled: false` refuse with one line: "HOST does not serve the reverse road
   (pairs and nodes); use tcp.ssh.relay.ajam.dev or a host that does", exit 64 for a flag and 69 otherwise. A host
   whose `/health` says nothing is tried as now.
2. `relay status` says "reverse road on" or "off" in each line, and "pairs: yes" or "no".
3. `doctor` names the relay hosts that serve the reverse road, and the manual and `docs/relay.md` get a table of the
   hosts of the pool with the two roads.

## Decision

Item 1 changes (the lead, 2026-12-09): podssh does not read `/health` before the pair request, as rule 2 of
`AGENTS.md` allows one outbound connection. The relay's own answer to `POST /v1/pair`, `503` with `reverse:
unavailable` (`PairError::NotIssued` of `pod-relay`), becomes the one line "HOST does not serve the reverse road (pairs
and nodes); use a relay host whose /health says reverse.enabled (podssh relay status shows it)", exit 69. The line
names no other host: the list of relay hosts is `pod-services`' data (`AGENTS.md`, the migration). Exit 64 before any
connection is not possible: `/relays.json` carries no reverse flag for a host (only `/health` does), so no cached
datum says that a host has no reverse road. Lost: a `GET /health` before the pair (a second connection).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib relay_diag
cargo test -p podssh-cli --test relay_rank
```

- A stand-in relay whose `POST /v1/pair` answers `503 reverse: unavailable` makes `relay pair --relay-host` exit 69
  with the line; one that makes pairs gets the pair.

## Done

2026-12-09.

- `crates/podssh-cli/src/relay_reverse_host.rs` (new): `not_served`, `line`, `refusal_at(e, host)`, `status_words`.
  `relay pair` (`relay_cmd.rs`), the temporary node (`node_temp.rs`) and the forward of `serve` (`serve_forward.rs`)
  map the `503` with the host's name; any other pairing answer keeps `pairs::refusal`.
- `relay status` (`relay_diag.rs`) adds "; reverse road on, pairs: yes" or "; pairs: no" to each host's line (the
  crate's line already says "its reverse road is off"), and `--json` has `pairs` beside `reverse`.
- The manual (`man/notes_relay.rs`) and `docs/relay.md` (the reverse path, a table of the hosts by road).
- Tests: `relay_reverse_host_tests.rs`: `a_503_that_names_the_reverse_road_is_one_line_and_exit_69` (table of
  answers to refusal and code; another answer keeps its code) and `status_says_whether_pairs_are_made`.
- `cargo test -p podssh-cli --lib` 1552 passed, the two tests above and the manual's among them; clippy as the gate
  runs it, no warning (2026-12-09, Linux x86_64). The line names no other host (the lead's change at the merge).
- UNVERIFIED: a stand-in relay that answers the `503` end to end.
- Item 3's `doctor` line, the lead's: each host's line `relay` ends with pairs: yes or pairs: no, and the line
  `reverse road` names the hosts of the run's list whose `/health` says reverse.enabled, or says that none does
  (`crates/podssh-cli/src/doctor/relay_checks.rs`, `relay_reverse_host::doctor_words`; the manual's `DOCTOR_REVERSE`).
  No connection is added: doctor already reads each host's `/health`. Test:
  `doctor_names_the_hosts_that_serve_the_reverse_road` (a table); `--test doctor --test doctor_ipv6` passed.
- A node's registration `503` on a host with no reverse road still loops in the crate: T-1179 (COORD-167, ask 6).

# T-1176: Rank the relays by client, relay and target: both legs shown, and a rank kept for each target

**Source:** GitHub #401 (the owner's hostile-network pass of 2026-12-07 on `v1.1.0-beta.3` at `9f6a2aa` (author Azathothas)), P2
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

In a matrix of 15 relays against `test.rebex.net:22` the client leg did not predict the session: a host of 200 ms open
and 7 ms ping took 2472 ms for the session, and a host of 397 and 184 took 2013. The target leg dominates, by about
2.8 times between the best and the worst. `relays.json`'s `score_ms` is a static estimate (every `ap` host is
5/5/10, every `eu` host 130/130/260).

## Premise

- Corrected against the issue: `podssh relay rank --target HOST:PORT` exists. Each probe is a session of `ping`'s
  relay leg to that target, timed from the dial to the upgrade, which the relay answers once it reached the target, so
  one figure holds both legs (`crates/podssh-cli/src/relay_rank.rs:108`, `crates/podssh-cli/src/flags/relay.rs:46`,
  `crates/podssh-cli/src/ping/relay.rs:26`). The default target is `github.com:22`, which is why the issue's
  numbers, taken for another target, did not agree.
- Read: the rank file holds one `target` and one rank for each egress (PodUtils/podcrates:crates/pod-relay/src/rank.rs,
  `Rank`), kept 24 h; a session to another target uses the same order. Both are in a crate that podssh took.
- Read: `/relays.json`'s `score_ms` is shown as a score today (`crates/podssh-cli/src/relay_diag_text.rs:109`).
- Not measured here: the matrix. UNVERIFIED.

## Approach

1. `relay rank` prints the client leg (the time to the upgrade of a session with `?dial=lazy`, no target dialed, as
   Q89's rank does) and the total with the target, and their difference as the target leg; the order is by total, the
   client leg breaks a tie.
2. `relay status` and `relay rank --cached` say which target the rank is for, and `doctor` names it.
3. The output and `relay info` say that `score_ms` is the relay's own static estimate, not a measurement of this host.
4. A rank for each (relay, target) with a short TTL is an ask of podcrates (`pod-relay`'s `rank`), by a COORD issue
   `(to podcrates)`; until the take, podssh keeps the target of the last rank and says when a session's target
   differs from it.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test relay_rank
cargo test -p podssh-cli --lib relay_rank
```

- A stand-in relay with a client leg and a target leg that disagree in order: the rank orders by total and shows both.
  UNVERIFIED: the order matches a measured 3-sample session for at least 10 relays in two target regions.

## Correction

2026-12-09, measured live: the Premise's "the upgrade, which the relay answers once it reached the target" does not
hold for each relay. Two runs of `relay rank --rounds 2` and `--rounds 3` to `test.rebex.net:22` (Prague) found relays
far from the target whose session to it upgraded as fast as a session that dialed nothing (`tcp-us-east-1` 0 ms,
`tcp-mx-central-1` 50 ms): those answer the upgrade before the dial ends, so a time to the upgrade does not hold the
target leg, and a difference of upgrades said 0 for a target an ocean away. A second fault: of two connections to a host
250 ms apart, the second opened 60 to 200 ms faster in every round (a warm path through this host's proxy and the
relay's edge), so the whole opens of the lazy session and the session beside it do not compare either. The Approach's
item 1 so takes the target's first byte (an SSH server speaks first) and compares only what follows each session's TLS.

## Done

2026-12-09, Linux x86_64. `podssh relay rank` opens, beside each probe, a session with `?dial=lazy`, and times the
target's first byte of the probe (`ping::relay::leg_to_first_byte`). Each round gives the probe's connect and TLS, its
time to the first byte, and the lazy session's upgrade; the target leg is the median of (first byte - connect and TLS -
lazy upgrade), the client leg the median of (connect and TLS + lazy upgrade) (`crates/podssh-cli/src/relay_rank_legs.rs`,
`two`). The hosts go in pod-relay's order by the whole session; a tie (`rank::before` either way) goes by the client leg.
Each line and `--json` (`client_leg_ms`, `target_leg_ms`) give both legs; a target that does not speak first gives none.
`relay status` (`relay_rank.target`) and `doctor` ("measured to TARGET") name the rank's target, and a session to
another target on the default list says at `-v` that the order is another target's. Item 3 held already: `relay info`
says that the pool's rank and score are the relay's estimate from its edge, not a measure of this host
(`crates/podssh-cli/src/relay_diag_text.rs`). Item 4: COORD-170's Ask 4 (#406), amended with the method.

Measured: `cargo test -p podssh-cli --lib` (1612 passed, with the table tests of `relay_rank_legs`), `--test relay_rank`
(6 passed: a stand-in relay slow to dial has its 600 ms in its target leg, not its client leg) and `--test ping`; clippy
and fmt of the gate clean. Live, 38 hosts of the default pool, `relay rank --rounds 3` to two targets:
to `test.rebex.net:22` (Prague) the European hosts' target leg was 19 to 175 ms, the American 147 to 476, most Asian 400
to 740; to `github.com:22` the American 45 to 159, the European 256 to 407, the Asian 360 to 600. The order of the two
ranks differs as the regions say. Not proved: three Asian hosts read under 100 ms to Prague in that run (a round's noise
that three rounds do not outvote); the rank for each target waits for pod-relay (COORD-170, Ask 4).

# T-1201: A relay failure says each host's own note once: `Failure::lines_unsaid` of podcrates v0.91.0

**Source:** the take of podcrates `v0.91.0`, 2026-12-09 (the worker's notes)
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod-relay` `v0.91.0` keeps each try of a failure as a `Tried` with its `noted` mark, and gives `Failure::lines_unsaid`,
the lines of the tries whose note was not already said. podssh still prints `Failure::lines`, so a host whose failure a
progress line said already can be named twice.

## Premise

- Read: `crates/podssh-relay/src/open.rs:72` documents the lines "as `Failure::lines` gives them"; the take kept
  `lines` so that no line changed in that commit.

## Approach

1. Where a progress line has said a host's failure (`noted`), take `lines_unsaid`; else `lines`.
2. A test of a failure over two hosts, one said: the last line names the other host alone, with each hint kept.

## Prove

`cargo test -p podssh-relay --lib open` and `cargo test -p podssh-cli --test io_error_lines`.

## Correction

The Premise's `open.rs:68` documents `words`, but the print of the end goes through `Heard::words` (T-1126), which
already drops a line that a shown note said, by a match of words (`crates/podssh-relay/src/open.rs`, `Heard::words`;
its callers: `crates/podssh-cli/src/ssh/transport.rs:251`, `pipe/gateway.rs:64`, `pipe/relay.rs:90`). `Tried::noted`
says only that `pod-relay` emitted a note, and a note that the log level hides (`-o LogLevel=ERROR`) leaves its line to
the end, so the mark alone cannot replace the sink's own knowledge of what was shown.

## Done

Done 2026-12-09, Linux x86_64. `Heard::words` takes `Failure::lines_unsaid` once a note was shown (the crate's `noted` marks name the hosts; each hint
of the last error stays) and `Failure::lines` while none was shown; the match of words stays beside it for a note that
the crate did not mark. The plain `words` (doctor, `words_tests`) keeps `Failure::lines`: no note preceded it. A test of
a failure over two hosts, one noted and said: the last line names the other host alone, each hint kept, and a hidden
note leaves both hosts. Measured 2026-12-09 at the merge: `cargo test -p podssh-relay --lib` 87 passed
(`the_end_names_the_host_that_no_note_said_with_each_hint` among them), `cargo test -p podssh-cli --test io_error_lines`
6 (a scan of source text; this change adds no `io::Error` print), clippy and `cargo fmt --check`: passed.


# T-1202: `--lease-file` and a relay session budget, the settings that pod-relay v0.91.0 offers

**Source:** the take of podcrates `v0.91.0`, 2026-12-09 (the worker's notes)
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_relay::Settings` has `lease` (a lease file of the relay, `Origin::Lease` of a token) and `session_budget` since
`v0.90.0`. podssh sets both to none, so a user cannot give a lease or bound a session's time at the relay.

## Premise

- Read: `crates/podssh-relay/src/context.rs:93` sets `lease: None` and `crates/podssh-relay/src/context.rs:108` sets
  `session_budget: None`.

## Approach

1. Read the two settings in `pod-relay` at the tag: what a lease file holds, what the budget bounds, and what the
   relay answers at its end.
2. Offer `--lease-file FILE` (and `PODSSH_LEASE_FILE`; the file read by `secret_file::read`, never in argv) and a
   setting for the budget, where the relay role serves them (T-1080 asks the lease at the role).
3. doctor and `status` name a token's origin `lease`; the manual and `docs/relay.md` say each.

## Decision

- **What the settings are.** Read at `pod-relay` v0.91.0 (`settings.rs`, `lease.rs`, `token.rs`, `relay.rs`): `lease`
  is the text of one lease file (`pod-lease/1`, then base64url: the issuer's key, `nbf`, `exp`, a nonce, the audience
  host, the target path and an Ed25519 signature). `token.rs` puts it, in the place of each token, in
  `X-Relay-Lease`, to the audience host alone, with `Origin::Lease`; a text that is no lease, or a lease for another
  host, is a token error that names the setting and never a byte of it. `token_given` is true with a lease, so no pool
  is asked for more hosts. `session_budget` is a size in bytes (1 MiB or more) that lowers, and never raises, the
  byte budget of each session of the run; text under 1 MiB or that is no size is ignored and the relay's budget
  stays. At its end the relay closes the session as it does at its own cap: podssh's existing words of the near cap
  and of the cut apply, and nothing new is said.
- **The lease: `--lease-file FILE` on `ssh`, and `PODSSH_LEASE_FILE` for each command that reaches a relay.** The
  flag wins. The file is read by `crate::secret_file::read` (T-1081), then its form is checked with
  `Lease::read`; each refusal is one line of `SOURCE: why`, exit 78 (`EX_CONFIG`), as each secret file's is, naming
  the file and never a byte. The text goes to a process-wide slot of `podssh_relay::context` (`give_lease`), as the
  settings file's keys do, and `settings()` hands it to each context. The variable is read in `relays_from`, the one
  function that each relay road calls, unless the flag already gave a lease. Lost: a flag on each verb (about twenty
  tables copy `--relay-failover`; a lease is one use, so `ssh` is the one verb that a user means it for, and the
  variable serves the others); `pod_relay::lease::read_file` (it follows a link that the user gives, which
  `secret_file` refuses since T-1081); a settings-file key (a lease is one use: a key that names a file of an
  old lease would fail the second run); putting the lease text in the variable (argv and environment of other
  processes).
- **`--lease-file` goes with `--carrier`'s refusals** (a node has no relay), as `--relay-failover` does, and is passed
  on by `podssh containers`, as the other road flags are.
- **The session budget: no new flag.** `PODSSH_SESSION_BUDGET` exists since T-137 and podssh's `cp`, `mv` and `ssh`
  read it; `settings()` now gives the same variable to `Settings::session_budget` through
  `Settings::session_budget_from`, so that the relay client's own sessions agree with podssh's. Lost: podnet's
  `--relay-budget` spelling (a second flag for one value; the variable has the same rule), and a settings-file key
  (`SessionBudget`: the variable is the one place that a test and a script already use).
- **doctor, ping and `status`.** doctor and ping already have the `Origin::Lease` arm (the take). `status` read only
  the variable and the cache, so its `token.source` is now `lease` when `PODSSH_LEASE_FILE` is set (a lease goes
  before a token in `token.rs`); it does not read the file. Lost: reading and checking the file in `status` (a
  read of a credential by a command that must be safe to run first).

## Prove

```sh
cargo test -p podssh-relay --lib context
cargo test -p podssh-cli --lib lease_file
cargo test -p podssh-cli --test flag_table
```

- Passed 2026-12-09: `cargo test -p podssh-relay --lib context` (the lease and the budget reach the settings; `Debug`
  shows none), `cargo test -p podssh-cli --lib lease_file` (the table of the flag, the variable, the refusals and the
  order), `cargo test -p podssh-cli --test flag_table`, `--lib man::` and `--test status`.
- With T-1080's role: a lease minted by `pod_relay::lease::mint` for a stand-in relay role is taken once at `podssh
  ssh --lease-file`; the second use is refused by the relay.

## Done

Done 2026-12-09: drafted, merged, built and run the same day. Done: `podssh_relay::context` (`give_lease`,
`lease_given`, `settings()` gives `lease` and `session_budget`, a unit test), `podssh_relay::lease` (a re-export),
`crates/podssh-cli/src/lease_file.rs` and its table test, `--lease-file` of `ssh` (`flags.rs`, `ssh/args.rs`,
`ssh/resolve.rs`, `ssh/carried.rs`, `containers/list.rs`), `PODSSH_LEASE_FILE` (`relay_settings.rs`), `status`
(`token.source` `lease`, a case of `tests/status.rs`), the manual (the flag row, `man/facts/lease.rs`, FILES) and
`docs/relay.md` ("Tokens"). Found at the merge: `status` refused with 78 for a lease file that cannot be read, as
`relays_from` read it; status now takes `relays_for_status`, which reads no lease, as the Decision says; and
`PODSSH_SESSION_BUDGET`'s row moved to `man/facts/lease.rs` (`facts.rs` at 500 lines). Measured 2026-12-09: `cargo
test -p podssh-relay --lib` 87 passed (`context` among them), `-p podssh-cli --lib` 1652 (`lease_file`,
`man::`), `--test flag_table` 9, `--test status` 14, clippy and `cargo fmt --check`: passed. Waits:
the Prove's live item, a lease minted for a relay role and refused at its second use (T-1080's role).

# T-1205: `relay_serve_h2::a_refused_connect_with_a_key_is_reset_and_without_one_says_its_status` fails at random

**Source:** the worker of T-1173, 2026-12-09: one failure in about 15 runs of `cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_h2`; twelve more passed
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test failed once in about 15 runs on this host, with no change of the code it runs (it uses a raw h2 client against
the relay role). The failing assertion was not kept. A test that fails at random is repaired before other work
(`AGENTS.md`, section 6).

## Premise

- Verified 2026-12-09: the cause is not in the role. `Tls::start` (`crates/podssh-relay/tests/relay_serve_h2.rs`)
  wrote the test's CA to a directory named by the pid and a tag, and two tests gave the same tag, "refused": run at once,
  each wrote its root over the other's (and each `Drop` removed the other's directory), so a TLS connect failed with
  `InvalidCertificate(BadSignature)`. The test alone passed 100 runs of 100; the whole file failed 6 of its first 10.

## Approach

1. Run the test in a loop (`RUST_BACKTRACE=1`, 100 runs) and keep the failing assertion.
2. Repair the race in the role (`crates/podssh-relay/src/serve/`, a fix: tell podcrates in COORD-169) or in the test.

## Prove

`cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_h2` passes 100 runs in a row.

## Done

2026-12-09, Linux x86_64. `Tls::start` writes each call's CA to a directory of its own (the pid, the tag, a count of the
calls and the time in ns), and the second test's tag is "refused-with-a-key". The whole file
(`cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_h2`, its 10 tests at once) passed 50 runs of 50
in a loop, where it failed 6 of 10 before, and 20 of 20 again once the directory moved to `h2_certs::scratch_dir` (the file had passed 500 lines). A fix of a test of the relay role, told to podcrates in COORD-169. Not run:
the 100 runs of the Prove for the whole file (50 here; the test alone passed 100).

# T-1206: A hostc server that the user names (`PODSSH_HOSTC=URL`) has its tunnel names worded as localhost.run's

**Source:** the draft of T-1204 (the log of `hostc interop` at `9f2d6ef`), 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A node behind a hostc server that the user names says "the hostc road"; a client of its name says "the localhost.run road,
a last fallback: NAME, a tunnel's name at localhost.run". `hostc::owns` (`crates/podssh-relay/src/hostc/mod.rs`) knows
the zone of the hosted hostc alone (from `pod-services`); a server named by `PODSSH_HOSTC=URL` has no zone, so its names
fall to localhost.run's words. The line is not true of that name.

## Premise

- Read in the draft: `hostc::owns` takes the zone from `pod-services` only (`Service::parse` sets `zone: None`), and `ssh_http::word_of_name` falls back to localhost.run's word, whose line `client_line` words as "a tunnel's name at localhost.run". The zone of a named server is not the name less its first label (the test's server is `hostc.stand-in.test`, its zone `tunnels.test`), and the node's pair file carries the name only.

## Approach

1. A way to tell the client the zone of a named hostc server (the node's pair file or link already carries the name; the
   zone is the name less its first label), or words that do not name a service where none is known ("a tunnel's name of
   a server that podssh does not know").
2. A table test of the client's words for a name of the hosted zone, of a named server's zone, and of an unknown name.

## Decision

The client words a name that no known zone holds (a zone of `pod-services`) with words that name no service
(`ssh_http::client_line_of`: "the tunnel road, a last fallback: NAME, a tunnel's name of a server that podssh does not
know ..."). The switch stays `PODSSH_LOCALHOST_RUN`, the road that such a name takes, and the line says so. No setting.
Lost: (a) a zone setting for the client or `PODSSH_HOSTC` read on the client: the zone is the server's own
`TUNNEL_DOMAIN`, which the server's name does not give, so a new setting and its manual page would be needed for words
only; (b) the name less its first label: wrong for hostc (`hostc.stand-in.test` against `tunnels.test`); (c) a zone in
the node's pair file: a change of the wire for words. A localhost.run name (`lhr.life`) has no zone in `pod-services`
either, so it also gets the neutral words, true of it, and no host of another party is hardcoded.

## Prove

`cargo test -p podssh-cli --test hostc_road`: the client's line of a named server's tunnel names no service (it says "a server that podssh does not know", not localhost.run).

## Done

2026-12-09, Linux x86_64. A tunnel's name that no zone known to `pod-services` holds is worded with no service's name:
"the tunnel road, a last fallback: NAME, a tunnel's name of a server that podssh does not know, a third party that nobody
vouches for ...", and the line names `PODSSH_LOCALHOST_RUN`, the switch of the road that such a name takes
(`crates/podssh-relay/src/ssh_http/mod.rs`, `client_line_of`; `crates/podssh-cli/src/ssh/road_ssh_http.rs`). A name of
the hosted hostc zone keeps hostc's words (`hostc::client_line`, first). A name at localhost.run gets the same neutral
words, as `pod-services` keeps no zone for it: true of it, and no host of another party is written here.
`cargo test -p podssh-relay --features ssh-http --lib ssh_http` (16 passed, with the table of a Sandhole name, a name at
localhost.run, a named server's zone and an unknown name), `cargo test -p podssh-cli --lib` (1658) and `--test hostc_road`
(7 passed on this host, the tests of the job's server aside); clippy and fmt of the gate clean. `hostc interop` on `main`
runs the job's own server against the new line.

# T-1215: `relay rank` gives a client leg larger than the time to open, and a target leg of 0 to a far target

**Source:** the fifth outside black-box pass of T-809, 2026-12-09 (20 of 38 rows with legs that sum past the open by more than 60 ms); seen in the second lead's own run of T-1176 too (`tcp-asia-east1`, open 635, client leg 1271)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`relay rank --rounds 2 --target test.rebex.net:22`: `tcp-asia-east1 ... open p50 437 ms ... client leg 1269 ms, target leg
0 ms`; `tcp-us-west-1 ... open p50 265 ms, client leg 788 ms, target leg 0 ms`. A leg of the session cannot be longer
than the session.

## Premise

- Read: `relay_rank_legs::two` takes the lazy session's upgrade as the relay's answer with no dial. On some hosts that
  upgrade is slower than the upgrade of the session that dials the target (the relay's answer to `?dial=lazy` is not
  its quickest), so the client leg (connect and TLS + that upgrade) passes the open, and the target leg falls below 0.

## Approach

1. The relay's own answer is at most the faster of the two upgrades of a round: take `min(lazy upgrade, full upgrade)`
   for it, so that the client leg is never above that round's open and the target leg keeps the dial.
2. A table row of a round whose lazy upgrade is the slower.

## Prove

`cargo test -p podssh-cli --lib relay_rank`; `relay rank --rounds 3` to two targets: no client leg above its open p50.

## Done

2026-12-09, Linux x86_64. Each round takes the relay's own answer as the faster of its two upgrades
(`relay_rank_legs::Round::of`): the client leg (connect and TLS + that upgrade) is never above the round's open, and the
target leg keeps the dial. `cargo test -p podssh-cli --lib relay_rank` (the table row of a lazy upgrade of 900 ms beside a
full one of 150 ms: client leg 350, target leg 250), `--test relay_rank` (6 passed). Live, `relay rank --rounds 2 --target test.rebex.net:22` over the 38 hosts of the default pool: no client leg above its open p50, and no host before another whose median is lower by more than the tie.

# T-1216: The order of `relay rank` puts a host 60 ms and 25 % faster behind slower ones

**Source:** the fifth outside black-box pass of T-809, 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`relay rank --rounds 2` (to `github.com:22`): `tcp-kathmandu`, open p50 224 ms, came tenth, behind hosts of 287 to 294 ms;
six more such pairs. The manual says the hosts go by the share that failed, then the median, with a tie of 50 ms or 10 %
going by the client leg.

## Premise

- Read: pod-relay's `rank::order` (its `rank.rs` in PodUtils/podcrates at `v0.91.0`) inserts each host and stops at the first
  neighbour that it is not `before`; two medians within 50 ms or 10 % are not `before` either way, and that relation is not
  transitive, so a fast host stops behind a slow one that is "tied" with a host between. podssh's tie-break
  (`relay_rank_legs::order`) moves a host past each tied neighbour, the same fault again.

## Approach

1. podssh orders its rank itself, transitively: by the share that failed, then the median; a run of hosts whose medians
   are each within the tie of the run's fastest goes by the client leg. One table test of a chain of ties.
2. Ask podcrates for the same in `rank::order` (a COORD issue); podssh drops its own at the take.

## Prove

`cargo test -p podssh-cli --lib relay_rank`: no host before another whose median is lower by more than the tie.

## Done

2026-12-09, Linux x86_64. podssh orders its rank itself (`relay_rank_legs::order`): a stable sort by the share that failed,
the median and the p95, then each run of hosts whose medians are within the tie of the run's fastest by the client leg, so
that no host goes before one whose median is lower by more than the tie. `cargo test -p podssh-cli --lib relay_rank` (a
chain of 224, 240, 260 and 287 ms: 287 stays last whatever its client leg, and the property over each pair). Live, `relay rank --rounds 2 --target test.rebex.net:22` over the 38 hosts of the default pool: no client leg above its open p50, and no host before another whose median is lower by more than the tie.
The same fault in pod-relay's `rank::order` is asked of podcrates (COORD-181); podssh drops its own at the take.

# T-1217: A rank in which no host opened takes the place of a good one, and `--cached` says it holds

**Source:** the fifth outside black-box pass of T-809, 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`relay rank --relay-host nonexist.invalid --rounds 1`: exit 69, "no relay host opened a session", and "kept in the cache;
it holds 24 h for this egress". The good rank of 38 hosts was gone; `relay rank --cached` said "rank of 1 hosts ... it
holds", and `doctor` said that no rank holds.

## Premise

- Read: `crates/podssh-cli/src/relay_rank.rs` saves the rank that a run made (`rank::save(&made)`) whatever it holds.

## Approach

1. A run in which no host opened keeps nothing: the rank kept stays, and the line says so.
2. `--cached` and `doctor` say the same of a rank (one reader of whether it holds).
3. A test with the stand-in relay: a good rank, then a run of a host that answers nothing; the good rank stays.

## Prove

`cargo test -p podssh-cli --test relay_rank`.

## Done

2026-12-09, Linux x86_64. A run of `relay rank` in which no host opened keeps nothing: "not kept, as no host opened; the
rank kept before stays", exit 69, and `--json`'s `kept` is false (`crates/podssh-cli/src/relay_rank.rs`). The manual says
so. `cargo test -p podssh-cli --test relay_rank`: a good rank of 3 hosts, then a run of the host that answers nothing
(69, the line, no "kept in the cache"), then `--cached` still gives the rank of 3 hosts.

# T-1218: A relay host that lost the race to open is said to have failed, and is tried last

**Source:** the fifth outside black-box pass of T-809, 2026-12-09
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

After a session whose race another host won, each next `podssh ssh` said "trying tcp.ssh.relay.ajam.dev last: it failed
1 s ago (it said nothing while another host opened)", and `doctor` listed it among the failed relays, while the same host
passed `doctor`, `ping` and the rank (best, 217 ms) in the same minutes. A host cancelled because another won did not fail.

## Premise

- Read: the words are pod-relay's (its `failures.rs`, `SILENT`, in PodUtils/podcrates at `v0.91.0`): the record of failures
  keeps a host that was silent while another opened.

## Approach

Ask podcrates (a COORD issue): a host cut because another won is not a failure, or not one that puts it last; podssh takes
it at the tag.

## Prove

The test of pod-relay; in podssh, `cargo test -p podssh-cli --test relay` at the take.

## Done

2026-12-10, at the take of podcrates `v0.93.0`, Linux x86_64. `open` no longer records a host that a won race cut
(`Raced::silent`) as failed, and `failures::SILENT` is gone (PodUtils/podcrates@T-4140); podssh kept no workaround of
its own, so no code of podssh changed. Measured: `cargo test -p podssh-cli --test relay` and the workspace's suite
(T-684's take of `v0.93.0`) passed; pod-relay's test pins the rule.

# T-1219: The smaller lines of `relay rank`, `doctor` and ECH from the fifth outside pass

**Source:** the fifth outside black-box pass of T-809, 2026-12-09
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. `relay rank --cached` with no rank kept exits 69; EXIT STATUS gives 69 for "no host opened or PODSSH_OFFLINE", and
   `--cached` connects nothing (`--forget` with nothing kept exits 0).
2. `PODSSH_ECH=strict podssh doctor`: "FAIL ech strict: HOST: HOST: its sealed hello failed ...", the host twice.
3. `doctor`'s line of ECH on a fresh cache: "its list was not read again; its sealed hello failed within the last 5
   minutes", where no earlier run sealed a hello; it does not say plainly that the relay's path refuses a sealed hello.
4. `doctor`'s `http2 shape` line gives the SETTINGS of `--h2-shape existing` and not those of the default, which is the
   same shape.
5. `tcp-kathmandu` measures 30 ms from a host in the US and 63 ms from GitHub: its name is not its place. The relay's
   operator's (GitHub #410).

## Premise

- UNVERIFIED: each as the tester saw it at `f065795`.

## Approach

Each item: the true line, or the manual's sentence; item 5 goes to #410 for the operator.

## Decision

Item 1: `relay rank --cached` with none kept exits 0 with its line, as `--forget` does: it connects to no host, so
69 ("no host opened or PODSSH_OFFLINE") is not true of it. The line stays on stderr; `--cached --json` prints `null`
on stdout, as `podssh status` does. Alternative that lost: keeping 69 and documenting it; no script or test relied on
it except `tests/relay_rank.rs`, which is changed.
Item 3: the cooldown of `pod-tls` is in the memory of the process, so a `Cooled` outcome in `doctor` is that run's
own failure; the line says "its sealed hello failed earlier in this run, so a plain hello named it", and does not
say that a list was not read again. The words of `Outcome::Cooled` in `pod-tls` (podcrates) stay; a COORD ask is
open if its other users should say the same.
Item 5: not a code change. The relay's operator's: it goes to GitHub #410 (`tcp-kathmandu` measures 30 ms from a
host in the US and 63 ms from GitHub), and a comment there says so once the draft is merged.

## Prove

`cargo test -p podssh-cli --lib` and the targets of `doctor` and `relay_rank`.

## Done

2026-12-09, Linux x86_64. 1. `relay rank --cached` with no rank kept exits 0, as `--forget` does, and `--json` prints
`null` (the Decision). 2. `PODSSH_ECH=strict podssh doctor` names the host once. 3. `doctor`'s ECH line of a sealed hello
that failed says it failed earlier in this run, where it said "within the last 5 minutes". 4. The `http2 shape` line of
the default gives the SETTINGS of `existing`, as the word does. 5. `tcp-kathmandu` is the operator's: GitHub #410, known
problem 8. `cargo test -p podssh-cli --lib` (1664 passed), `--test relay_rank` (6), `--test doctor` (13) and
`--test doctor_tls` (3); clippy and fmt of the gate clean.

# T-1246: `proxy`'s end after the cleartext road reads the road's note words, where `Tried` names the road

**Source:** podcrates `v0.92.0` (PodUtils/podcrates#328, COORD-183 of podcrates, section "podssh"; its notes, PodUtils/podcrates:docs/releases/v0.92.0.md), at its take, 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Since `v0.92.0`, `pod-relay`'s cleartext road gives a `Tried` with `road: Road::Cleartext` in `Failure::attempts`, its error `OpenError::Connect` or `OpenError::Mint`, and `Failure::last()` is that attempt when the road ran (PodUtils/podcrates@T-3982, PodUtils/podssh#415). podssh parses the note's words to learn the relay's answer (T-1195), and each match on the class of a failed open may now see the cleartext attempt last.

## Premise

`crates/podssh-cli/src/cleartext_end.rs:13` (`MARK`) and `:51` (`settle`), called by `proxy`; `failure.last()` at `crates/podssh-cli/src/ssh/transport.rs`, `proxy::sysexit`, `forwarder::fallback::answered` and `http_road`'s `after_relay`.

## Approach

Read the attempt of the cleartext road from `Failure::attempts` by its `road`, and drop the note's parse; check each match on `failure.last()` against a failure whose last attempt is the cleartext road's, in one table test.

## Decision

One rule classes a failed open, `cleartext_end::cause` (`crates/podssh-cli/src/cleartext_end.rs`): the last attempt of
`Road::Cleartext` whose error is the relay's answer to the upgrade (`OpenError::Connect` with `ConnectError::Refused`, the
set that the note's parse read), else the TLS road's last attempt, else `Failure::last()`. `cleartext_end::code` is
`proxy::sysexit` of it. So a run where the cleartext road reached the relay is classed by the relay's answer (T-1195's
rule, now from the type), and a run where it reached no relay (a mint cut or silent, a bound, a proxy's refusal of its
CONNECT) keeps the TLS road's class, as before `v0.92.0` gave that road's attempts. Each place that classed a run by
`failure.last()` takes it: `proxy` (`settle`), `ssh`'s transport, `pipe`'s `relay:` and its gateway's status, `chat`'s IRC
road, and the resumable layer's two ends. `http_road::refused_at` reads the TLS road's attempts alone: the HTTP road goes
over TLS, and a refusal on the way of the cleartext road's upgrade says nothing of it. `proxy`'s `answered` after a
relay's answer is `forwarder::fallback::about_the_target` of that answer, as T-1195 classed the rebuilt refusal.

Lost: `failure.last()` as it is now at each place (the cleartext road's mint with no answer would class nothing new, but
a proxy's 407 or 403 to its upgrade's CONNECT would give 77 where the TLS road's failure gives 69, and the gateway's 504
of a TLS bound would become 502); the relay's answer at a later host only, by order (of two deployments, a host whose
mint was cut after one whose relay answered would hide the answer, which the note's parse found); a `Failure` of the TLS
attempts alone for the lines (`OpenError` is not `Clone`, `TokenError` is not, so each of six callers would have to give
up its `Failure`). The lines of a failure stay the crate's: where the cleartext road reached no relay, `proxy`'s end
names the TLS failure last as `HOST: LINE`, the crate's form of a failure of two attempts, since `v0.92.0`; the
cleartext attempt is noted (`Tried::noted`), so a shown note is not said again. Where that attempt was a proxy's 407,
its hint ("the proxy does not allow connections to the relay") ends the lines, also the crate's.

## Prove

`cargo test -p podssh-cli --lib cleartext_end`; `--test relay_serve_cleartext`; the table of the class of a failed open.

```
cargo test -p podssh-cli --lib cleartext_end
cargo test -p podssh-relay --features serve --test relay_serve_cleartext
```

## Correction

Read at `db78017c` (the take of `v0.92.0`): the take already moved two things that the Premise does not name.
`cleartext_end::of` said the first road with `failure.last()`, which since `v0.92.0` is the cleartext road's attempt where
that road ran: its first line named the relay's refusal twice, not the TLS failure. And `http_road::refused_at` read each
attempt, so a refusal on the way of the cleartext road's upgrade (a proxy's page, 403 or 426) sent the HTTP road, over
TLS, to a host whose TLS had failed. `forwarder::fallback::answered` and `pipe`'s gateway read the cleartext road's
answer now too: the first as T-1195 wants it (no forwarder after the relay answered about the target), the second classed
by `cause`. The Prove's `--test relay_serve_cleartext` is podssh-relay's, with its feature `serve`.

## Done

Merged 2026-12-10, Linux x86_64. The take of `v0.92.0` had broken two things beyond the Premise (the Correction): `proxy`'s
line of the first road named the cleartext attempt, and the HTTP road could go to a host whose TLS had failed. Now
`crates/podssh-cli/src/cleartext_end.rs` reads the cleartext road's attempts by their `road` (no `MARK`, no words of a
note): `answer` finds the relay's refusal of the cleartext upgrade, `cause` gives it, else the TLS road's last failure;
`proxy`, `ssh/transport.rs`, `pipe/relay.rs`, `pipe/gateway.rs`, `chat/irc.rs`, `relay_layer.rs` and `relay_layer/ssh.rs`
class a failed open by it; `http_road::refused_at` reads the TLS road's attempts alone. At the merge one binding lacked
`mut` (fixed). Measured: `cargo test -p podssh-cli --lib` 1693 passed (`cleartext_end_tests.rs`'s table of 11 failures:
each command's code, `proxy`'s last line and `answered`, the gateway's status and the HTTP road's host);
`cargo test -p podssh-relay --features serve --test relay_serve_cleartext` 3 (the cleartext road's 502 last, after the
TLS attempt); `--test proxy` 17, `proxy_exit` 1, `doctor_cleartext` 4; clippy clean.

# T-1257: The iroh Worker's 500s and `mw-lax-1`'s old contract, which podcrates' conform run found

**Source:** podcrates' COORD-184 (PodUtils/podcrates#334, 2026-12-10, to podssh as the operator of the relays)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** blocked

## Problem

podcrates' `podrelay conform` (run 48491715093, 2026-12-10 07:08 UTC): `iroh.relay.ajam.dev` answered 500 to
`/llms.txt`, `/llms-full.txt`, `/relays.json` and `/v1/mint` for two minutes; `mw-lax-1` serves podssh
1.1.0-beta.3 with the contract `2026-10-03-r2`, where the Workers give `2026-12-08-r8` (ssh, ts) and `2026-12-08-r6`
(iroh): its `/relays.json` names the ssh relay's service for the ts and iroh names, and its documents miss close codes.
The second run (48501825514, 08:10 UTC, PodUtils/podcrates#334): the same three GETs again answered 500 with the
body `error code: 1101`, Cloudflare's code for a Worker's script that threw, at the rays `a67ac5d09e97ff03-PDX`,
`a67ac5d0bed0ff03-PDX` and `a67ac5d0ef08ff03-PDX`; `/health`, the login and the datagrams passed; `mw-lax-1` had not
changed.

## Premise

As podcrates' run gives it; the Worker's logs and the middleware's host are the operator's.

## Approach

The operator reads the Worker's logs of 07:06 to 07:08 UTC on 2026-12-10 and fixes the fault, and runs `mw-lax-1` on
podcrates' `podrelay` of a tag with the current contract; podcrates' next conform run is the proof.

## Prove

podcrates' `podrelay conform` against the three relays passes the iroh Worker's documents and `mw-lax-1`'s contract.

## Blocker

The operator (the owner of the relays): the two actions, asked in PodUtils/podssh#410 (known problem 9, question 3);
told to podcrates by COORD-192 (#437).

# T-1283: The relay role's DERP over WebSocket sent messages of up to 64 KiB, which Tailscale's client refuses above 32 KiB

**Source:** tcp.ts.relay.ajam.dev's bench of 2026-12-10 (its research note bench-2026-12-10-relays): a patched
tailscaled 1.106.4 (WebSocket DERP compiled in) through `mw-lax-1` (`3d268a64`) carried 1 to 2 Mbit/s over WebSocket,
against 4 to 8 over `Upgrade: DERP` on the same host, with no drop in the client's queue; the client logged
`websocket: connected to https://mw-lax-1.ts.relay.ajam.dev/derp` 9 times in one run of a few minutes
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

DERP over WebSocket through the role stalls and dials again under load.

## Premise

- Tailscale's WebSocket DERP client (`derp/derphttp/websocket.go` at v1.106.4) wraps coder/websocket v1.8.15 with
  `wsconn.NetConn` and sets no read limit; that library reads each message with a default limit of 32768 bytes and
  closes the connection with 1009 above it (`read.go`, `SetReadLimit`: "By default, the connection has a message read
  limit of 32768 bytes"). Upstream's PR #22293 (open) would lift it in the client.
- T-1151's writer puts each frame that waits, up to 64 KiB, into one send; on a WebSocket link one send is one
  message (`crates/podssh-relay/src/serve/derp.rs`, `Link::send`). Under load a batch passes 32 KiB, and the client
  ends the link.
- The upgrade's form is a byte stream and keeps the batch of 64 KiB.

## Approach

1. A bound for each form of link: 16 KiB of whole frames in one WebSocket message, 64 KiB for the upgrade's form
   (`Link::batch_most`).
2. `fill` takes frames while the batch stays within the bound; a frame that does not fit is kept for the next batch,
   and a frame larger than the bound goes alone. No frame is cut, so a client that wants one frame or several in a
   message is served alike.

## Decision

- 16 KiB, half the client's limit and one TLS record: a message always fits the limit with a frame of the usual size
  (1300 B and its header). Lost: a split of each payload into messages at any byte (`with_max_message`), which would
  cut frames across messages.

## Prove

- `cargo test -p podssh-relay --features iroh-serve,derp --lib serve::derp` (whole frames, the bound, the frame given
  back); a patched tailscaled over WebSocket through a local role, before and after; the bench through `mw-lax-1`
  once it serves the fix.

## Correction

2026-12-10, the other lead of the same day: its commit `71e93672` (T-1276 to T-1281) was made over this one by a soft
reset onto a `main` that already held `3e351536`, so it undid this code in `serve/derp.rs`, `serve/derp_hub.rs` and
`serve/derp_tests.rs` (the record stayed). The next commit of that lead restored the three files as `3e351536` has them,
and wrote the check of the two bounds as `const { assert!(..) }`, which the gate's clippy of Rust 1.99.1 asks
(`assertions_on_constants`: the lint step of run 48551624760 failed on it). Measured on the restore: `cargo test -p
podssh-relay --features iroh-serve,derp` (298 passed in the library, each other target passed) and its clippy with
`-D warnings`, clean.

## Done

Numbered T-1282 when drafted, and so named in the code commit `3e35153`; a parallel session gave T-1282 to an
entry of ECH in the same hour (`71e93672`), so this entry is T-1283.

2026-12-10, done in podssh. `cargo test -p podssh-relay --features iroh-serve,derp --lib serve::` 192 passed (rust
1.99 beta, Windows). Built static (release.yml's image and features) and installed on `mw-lax-1` at 13:43 UTC
(`vps-setup/relays/install-middleware.sh`, sha256 `25257eda…`). The bench of tcp.ts.relay.ajam.dev, before and after,
a patched tailscaled 1.106.4 over WebSocket through `mw-lax-1` from a VM 71 ms away: the client dialled 2 to 6 times a
run before, once after; one stream, up / down Mbit/s: clean 1.71 / 2.15 → 2.37 / 2.51; an emulated 300 ms path 1.26 /
0.38 → 15.0 / 5.3; with 0.5 % loss 0.53 / 0.84 → 1.08 / 2.14. Left: the role's queues still drop (`/health`
`queue_full` 931 in 15 min of bench) and the upgrade's form stays at 1 to 7 Mbit/s on that path; the cause is not
yet known (the role's CPU was 8 %).

# T-1315: The relay role's DERP road drops packets (`queue_full`) and a reader waits behind its writer

**Source:** GitHub #444 (2026-12-10)
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A bench of the live role saw 931 `queue_full` drops in 15 minutes, and a client that reads slowly can delay its own
pongs and sends.

## Premise

- A client's queue holds 512 frames and 256 KiB, and a full queue drops the newest packet
  (`crates/podssh-relay/src/serve/derp_hub.rs:24`, `crates/podssh-relay/src/serve/derp_hub.rs:257`).
- The reader sends the pong itself on the same link as the data
  (`crates/podssh-relay/src/serve/derp_hub.rs:335`); that this delays it is read in code, not measured.

## Approach

Measure first: per-client counters and a trace. Then as the issue asks: a pong that never waits behind data, and a
drop policy that fits a long round trip. `serve/` changes for fixes only (COORD-169, #405), so each fix is told there and
podcrates ports it (PodUtils/podcrates#338).

## Prove

A client that reads slowly still gets its pong within its round trip plus 50 ms, and the reader keeps reading its
sends; under the issue's netem profile `queue_full` falls by ten times.

# T-1317: The public middleware runs a commit that is in no branch: the Split-HTTP road cannot be built again

**Source:** GitHub #450 (2026-12-23)
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** open

## Problem

The middleware of the three relays runs a build of commit `3a22fd39`, which is not in this repository. The next
build of `main` would drop the Split-HTTP road that it serves.

## Premise

- As #450 gives it: the commit is on no branch of GitHub. Not checked whether it is on the machine that built it.
- The role of this repository has no such road in `crates/podssh-relay/src/serve/`.

## Approach

Push the commit from the machine that built it. If it is lost, serve the road from `pod-relay-serve` of a newer
podcrates tag (the ruling "Relays"). Say the source of each binary that a public relay runs in #410, and mark a build of
a tree that is not pushed.

## Prove

The commit of the running middleware is on a branch or tag of this repository, or a build of a pushed commit serves
`/s/<sid>` with `"transports": ["ws", "split"]` in `/relays.json`.

# T-1458: The relay role ends each session at 64 MiB, where the default relay has no such cap

**Source:** read while T-671 was brought to the contract of today, 2027-01-02, no issue
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A session through podssh's own relay role ends with `1009 session byte cap` after 64 MiB, both ways together. The default relay has no cap of a
session since its version 2026-12-25. A copy or a tunnel through an own relay opens a new session each time, and a program that is not podssh
loses its stream.

## Premise

- Read: `docs/relay.md`, "Limits that users see": none by default at the default relay, 64 MiB where a relay publishes nothing.
- Read: the budget of a key is checked as a session opens, and the sessions that it holds open can pass it by 64 MiB each (T-636).

## Approach

No cap by default (`--max-session-mib unlimited` exists). The budget of a key then ends a session of that key once it is spent, so that no session
passes it: the count is there at each frame.

## Prove

`cargo test -p podssh-relay --features serve,plain-ws`: 65 MiB through one session with no flag; a key with a budget of 2 MiB stops at 2 MiB.

## Decision

With `--quota` the cap of 64 MiB stays, and `--max-session-mib` moves it: to end a session in its middle once the budget of its key is spent
would cut a copy for each of the key's users. Without `--quota` the cap protects nothing.

## Done

2027-01-02. No cap by default on the forward roads (`crates/podssh-relay/src/serve/mod.rs`) and none for a session of a pair, which had a fixed one
with no flag and is no part of a quota. `/relays.json` says both. `cargo test -p podssh-relay --features serve,plain-ws` and
`cargo test -p podssh-cli --lib relay_serve` on Linux: 68 MiB go through one session of each road, and `--quota` keeps the 64 MiB.
