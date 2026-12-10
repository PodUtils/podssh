This file holds the work on `podssh-ws`, the crate that reaches the relay: TCP and proxies, TLS
with podssh's own pure-Rust provider, and the WebSocket client. W10, W13 and W14 are rows of the
former defects page (`git show 3ee70dc:docs/defects.md`); the features come from the
`podssh-ws` item of ROADMAP M4 and `docs/design.md:624-628`, and from GitHub issues. The crate
must build with no C compiler (`scripts/gate.sh:198-214`).

# T-063: W10: the frame decoder does not check a received control frame

**Source:** the former defects page (`git show 3ee70dc:docs/defects.md`), row W10 (medium);
RFC 6455 section 5.5. Confirmed here on `3ee70dc` by reading the code.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The decoder accepts a Close, Ping or Pong frame that is fragmented or that has more than 125
bytes. RFC 6455 section 5.5 forbids both. podssh then answers a fragmented Ping, and reads an
oversized Close as a normal end of the session.

## Premise

Read on `3ee70dc`, the defect holds; the lines below are those of `3b60753`. `frame::decode`
(`crates/podssh-ws/src/frame.rs` lines 113-225 at `076e3ce`) checks the reserved bits (lines 124-128 at `22c3b88`), the
opcode (129-135), the mask direction (141-150) and the length caps (152-194). It never compares
`fin` or the length with `MAX_CONTROL_PAYLOAD` (lines 33-37 at `076e3ce`) for the opcodes 0x8 to 0xA. The
constant only stops the answer to a large Ping, and the session goes on
(`crates/podssh-ws/src/session.rs` lines 181-187 at `076e3ce`; `crates/podssh-ws/src/client.rs` lines
331-335). A Ping with FIN clear becomes `Event::Pong` and gets an answer (`client.rs` lines
371-373). A Close or a Pong of any size is accepted (`session.rs` lines 188-199 at `076e3ce`). A Close of 1
byte is read as a Close with no code (`session.rs` lines 275-278 at `076e3ce`); RFC 6455 section 5.5.1 allows
0 bytes, or 2 and more.

## Approach

1. In `frame::decode`, when the length is known and before the payload is copied
   (`crates/podssh-ws/src/frame.rs` line 208 at `3b60753`): for an opcode of 0x8 or more, return
   `WsError::Frame` when `fin` is clear or the length is over 125. Name the rule in the message.
2. Refuse a Close payload of 1 byte in the same place.
3. The read then fails (`crates/podssh-ws/src/session.rs` line 176 at `3b60753`). Today a failed
   read sends no Close (`crates/podssh-ssh/src/relay_stream.rs:292-294`): send 1002 (protocol
   error) there, as lines 130-137 do for an unexpected frame. `podssh proxy` exits as for a
   broken session.
4. `PodUtils/podssh:crates/podssh-ws/tests/rfc6455.rs` has 486 lines: put the new tests in a new file,
   crates/podssh-ws/tests/control_frames.rs.
5. Record the repair in `docs/STATUS.md` (Components, `podssh-ws`) in the same commit.

## Decision

2026-10-09: the Close 1002 of step 3 is sent by the session, not by `relay_stream.rs`.
`RelaySession::read_frame` fails the connection (`fail`, RFC 6455 section 7.1.7) for each error
of the decoder (1002) and of the reassembly of a message (1002, or 1009 for a message over 16
MiB); a broken socket or an end of stream sends nothing, because no peer is left to tell.
`read_frame_over`, the reader of one stream that the tests script, does the same. Lost: the Close
in the error arm of `relay_stream.rs`, which cannot tell a protocol error from a broken socket,
and which `podssh proxy`, on the same session, would not have had. The size guard before a Pong
stays as a second line.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test control_frames   # new
CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws
```

The frames are bytes written from the RFC, not made by podssh's encoder: a Ping with FIN clear,
a Ping and a Close of 126 bytes (the 16-bit length form), and a Close of 1 byte, each refused;
the controls of 0 and 125 bytes, each accepted. A session test: a fragmented Ping gets no Pong,
and the read ends with an error. Planted defect: remove the check; the four refusal tests fail,
and the two controls pass.

## Correction

The test target `control_frames` of `podssh-ws` moved to `pod-ws` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-ws --all-features` there runs it, with its names.

## Done

2026-10-09, in the commit "A control frame that RFC 6455 forbids fails the connection".

- `frame::decode` refuses, as soon as the length is known, a Close, Ping or Pong that is
  fragmented or carries more than 125 bytes (RFC 6455 section 5.5), and a Close of 1 byte
  (section 5.5.1); each message names the rule.
- The session fails the connection with a Close 1002 after such a frame, and after a reassembly
  error (1009 for a message over 16 MiB); see Decision. `podssh ssh` and `podssh proxy` then end
  as for a broken session.
- `PodUtils/podssh:crates/podssh-ws/tests/control_frames.rs` (new): the four refusals, each a test on bytes written
  from the RFC; the controls of 0 and 125 bytes for each control opcode; a fragmented Ping and a
  Close of 126 bytes on a session (no Pong, the read ends, a Close 1002 goes out); a continuation
  with no message (a Close 1002). `read_frame_does_not_answer_an_oversized_ping_or_one_after_a_close`
  of `handshake_tail.rs` became two tests: the oversized Ping is refused with a Close 1002, and a
  Ping after a Close gets no answer.
- Prove: `cargo test -p podssh-ws --test control_frames`: 7 passed. `CC=/nonexistent
  CXX=/nonexistent cargo test -p podssh-ws`: 142 passed, 0 failed. `cargo test --no-fail-fast`:
  792 passed, 0 failed, 7 ignored.
- Plants, each restored: the check removed: the four refusal tests and the session test failed,
  and the two controls passed; the Close of `fail` removed: both session tests of
  `control_frames.rs` failed.

# T-064: W13: `OsRng::fill_bytes` panics when the system gives no random bytes

**Source:** the former defects page (`git show 3ee70dc:docs/defects.md`), row W13 (low).
Confirmed here on `3ee70dc` by reading the code; two more call sites found.
**Category:** defect
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

When the operating system gives no random bytes, podssh's random source panics instead of
returning an error. Its callers expect an error: the comment of the masking key says "It is a
`Result`, not a panic". A panic ends the whole process, not one session.

## Premise

Read on `3ee70dc`, the defect holds; the lines below are those of `510d86f`. `OsRandom::fill`
calls `rand::rngs::OsRng.fill_bytes` and always returns `Ok`
(`PodUtils/podssh:crates/podssh-ws/src/crypto/random.rs` lines 13-23 at `c56792f`), and its comment (lines 15-19 at `c56792f`) says that
this cannot fail. It can: `Cargo.lock` gives `podssh-ws` `rand` 0.8, whose `rand_core` 0.6.4
implements `fill_bytes` for `OsRng` as `try_fill_bytes` and a panic on an error (read in the
cargo registry copy, `rust-random/rand:rand_core/src/os.rs`, lines 61-64 at `22c3b88` of that release).
`generate_key` and `masking_key` map an error that never comes
(`crates/podssh-ws/src/handshake.rs` lines 23-29 and 256-271 at `c56792f`). Two more sites, not in the W13
row, panic the same way: `rng.fill_bytes` for the X25519 secret
(`PodUtils/podssh:crates/podssh-ws/src/crypto/kx.rs` lines 52-56 at `c56792f`) and `EphemeralSecret::random` for P-256 (line
66).

## Approach

1. In `random.rs`, call `OsRng.try_fill_bytes`, and map an error to
   `rustls::crypto::GetRandomFailed`; rustls 0.23.45 turns it into
   `Error::FailedToGetRandomBytes` (read in its `src/error.rs`). Correct the comment.
2. X25519 (`PodUtils/podssh:crates/podssh-ws/src/crypto/kx.rs` lines 52-56 at `510d86f`): fill the 32 bytes through
   `OsRandom::fill`, and return `Error::FailedToGetRandomBytes` on a failure.
3. P-256 (line 66): draw 32 bytes the same way, make the secret with
   `p256::SecretKey::from_slice` (draw again, a few times at most, when it is zero or out of
   range), and compute the shared secret with the `diffie_hellman` function of `elliptic-curve`
   0.13. Check the API of `p256` 0.13.2 first. No generator that can panic goes in.
4. Make the source a parameter in the tests, so a failing source can be planted.
5. Add a test that reads the crate's source, as `crates/podssh-cli/src/man/facts/tests.rs:14-48`
   does, and fails on `fill_bytes(` or `OsRng` outside `random.rs`.

## Decision

2026-10-09:

1. P-256 is proven against a TLS stack that podssh did not write by the live relay, not by an
   `openssl s_server` in the container gate: `each_group_alone_completes_a_handshake_with_the_relay`
   offers one group at a time with the configuration that ships (`tls::client_config_with`, new)
   and asserts the group that the relay chose. The live tests are in the default suite, so the
   gate and CI run it. Lost: an OpenSSL server in the gate, a second peer for the same proof, and
   its setup in the image.
2. The source is a parameter as `&dyn SecureRandom` (`kx::start_with`,
   `handshake::masking_key_from`, `handshake::generate_key_from`) and as `&mut impl RngCore`
   (`random::fill_from`, under `OsRandom`): the first plants a source that fails, the second plants
   an `RngCore` whose `fill_bytes` panics, as that of `OsRng` does.
3. P-256 draws eight times at most; a source that gives only zero or out-of-range draws is
   `FailedToGetRandomBytes`, as one that gives none.
4. The scan also refuses `::random(&mut`, a generator that takes an RNG, beside `fill_bytes(` and
   `OsRng` outside `crypto/random.rs`.

## Prove

```sh
export CARGO_BUILD_JOBS=4
CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws
cargo test -p podssh-ws --test live_handshake -- --ignored   # the live relay, on request
```

New tests: with a failing source, `fill` returns `GetRandomFailed` and `masking_key` returns
`WsError::Frame`, with no panic; the source scan finds no `fill_bytes(` call. A handshake still
completes with each group: X25519 against the live relay, and P-256 against a server that offers
only P-256 (`openssl s_server -groups P-256` in the container gate). Planted defect: call
`fill_bytes` again; the failing-source test panics, and fails.

## Correction

The test target `live_handshake` of `podssh-ws` moved to `pod-tls` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-tls --all-features` there runs it, with its name.

## Done

2026-10-09, in the commit "No draw of random bytes can panic".

- `random::fill_from` reads with `try_fill_bytes` and maps a failure to `GetRandomFailed`;
  `OsRandom::fill` calls it with `OsRng`. Its comment says why.
- `kx::start_with(group, random)`: X25519 fills its 32 bytes through the source (and wipes the
  copy on the stack); P-256 makes its secret with `p256::SecretKey::from_slice` from 32 drawn
  bytes (see Decision) and computes the shared secret with `p256::ecdh::diffie_hellman`. No
  generator that can panic is left; `KxGroup::start` calls `start_with` with `OsRandom`.
- `handshake::generate_key_from` and `masking_key_from`; `tls::client_config_with`.
- `PodUtils/podssh:crates/podssh-ws/tests/random_source.rs` (new): a source that gives no bytes is an error for
  `fill_from`, both WebSocket keys and both groups; P-256 draws again after out-of-range draws;
  P-256 agrees with `p256`'s own `EphemeralSecret` on the shared secret; X25519 agrees with
  itself; the source scan. `live_handshake.rs`: each group alone completes a handshake with the
  relay.
- Prove: `CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws`: 151 passed, 0 failed, 2
  ignored; among them the live handshakes, X25519 alone and P-256 alone. `cargo test
  --no-fail-fast`: 804 passed, 0 failed, 7 ignored.
- Plant: `fill_from` calls `fill_bytes` again: `a_source_that_gives_no_bytes_is_an_error`
  panicked ("fill_bytes was called"), and the scan named `crypto/random.rs`.

# T-065: W14: `probe::PrintChain` accepts each certificate, and is a public export

**Source:** the former defects page (`git show 3ee70dc:docs/defects.md`), row W14 (medium);
`SECURITY.md` lines 78-80 at `4e817d7`; the `podssh-ws` item of ROADMAP M4 and `docs/design.md`
line 104 at `4e817d7` ("behind a feature"). Confirmed here on `3ee70dc` by reading the code.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podssh_ws::probe::PrintChain` is a certificate verifier that accepts each certificate and each
signature. It is a public export of a library that podbox is to use. A caller can install it by
mistake and turn TLS verification off, with no flag and no warning.

## Premise

Read on `3ee70dc`, the defect holds; the lines below are those of `4e817d7`. `pub mod probe;`
(`crates/podssh-ws/src/lib.rs` line 22 at `510d86f`). `verify_server_cert` prints the chain and returns
`ServerCertVerified::assertion()` (crates/podssh-ws/src/probe.rs, gone since this entry, lines
24-39); both signature checks accept (lines 41-57 at `22c3b88`); a library prints to stdout (lines 32-37 at `510d86f`). Its
only user is the example (`crates/podssh-ws/examples/inspect_peer_chain.rs` lines 25-29 at `510d86f`). The
module comment says that the test suite asserts that the shipped configuration does not use it
(`probe.rs` lines 9-12 at `510d86f`), but no test names `PrintChain`: a search finds it only in `probe.rs`,
the example and the documents. Also, lines 134 and 178 at `510d86f` of `probe.rs` index the certificate with
no bound check, so a short certificate panics the probe. The shipped configuration calls
`.dangerous()` to install the WebPKI verifier (`PodUtils/podssh:crates/podssh-ws/src/tls.rs:310-314`), so a scan
cannot look for that word alone.

## Approach

1. Move `PrintChain` and its DER helpers into the example
   (`crates/podssh-ws/examples/inspect_peer_chain.rs`), and remove `pub mod probe;`. Keep each
   file under 500 lines.
2. Add the test that `probe.rs` (lines 9-12 at `510d86f`) promised: a scan of the source of `podssh-ws`,
   `podssh-relay`, `podssh-ssh` and `podssh-cli`, as `crates/podssh-cli/src/man/facts/tests.rs:14-48`
   reads source. It fails on `impl ServerCertVerifier` and on `set_certificate_verifier`.
3. In the example, replace the two unchecked indexes with `get`, so a short certificate gives
   "cannot read" and no panic.
4. Change in the same commit: `SECURITY.md` (lines 78-80 at `4e817d7`: the gap is closed),
   `docs/design.md` (line 104 at `4e817d7`), and `docs/STATUS.md` (Components, `podssh-ws`).

## Decision

Recommendation: move the verifier into the example; then no build of the library can contain
it. A cargo feature lost: cargo joins the features of all the crates of one build, so one crate
in podbox's tree that turns the feature on gives the verifier to each crate of that build.

## Prove

```sh
export CARGO_BUILD_JOBS=4
CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws   # with the new source scan
cargo build -p podssh-ws --examples
! grep -rn PrintChain crates/podssh-ws/src
```

The scan passes on the tree, and the example still builds. Planted defect: add an
`impl ServerCertVerifier` to `crates/podssh-ws/src/tls.rs`; the scan fails and names the file.

## Done

2026-10-09, in the commit "No crate carries a verifier that accepts each certificate".

- `PrintChain` and its DER helpers moved into `crates/podssh-ws/examples/inspect_peer_chain.rs`;
  crates/podssh-ws/src/probe.rs and `pub mod probe;` are gone, so no build of the library
  contains them.
- `crates/podssh-ws/tests/no_permissive_verifier.rs` (new) scans the `src` of each crate of the
  workspace (166 files; it fails when it reads 100 or fewer) for `ServerCertVerifier for` (an
  impl, however the trait is named), `set_certificate_verifier` and
  `ServerCertVerified::assertion`, and names each file. The shipped configuration installs its
  WebPKI verifier with `with_custom_certificate_verifier`, which the scan allows.
- In the example: the two unchecked indexes use `get`, and a field that a short certificate does
  not hold prints "cannot read". A defect found while moving it is repaired too: the walk to the
  `signatureAlgorithm` began at offset `0x30` (the tag) instead of 0, so it read whatever
  SEQUENCE sat at byte 48. Three tests in the example (`cargo test -p podssh-ws --example
  inspect_peer_chain`). Against the live relay it read the chain of three certificates:
  ecdsa-with-SHA256, ecdsa-with-SHA384 and sha256WithRSAEncryption.
- `SECURITY.md` (the design rule on TLS says so; the gap is gone), `docs/design.md`,
  `docs/ROADMAP.md` (M4: out of the library, not behind a feature) and `docs/STATUS.md`.
- Prove: `CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws`: 143 passed, 0 failed, 2
  ignored. `cargo build -p podssh-ws --examples`: no warning. `grep -rn PrintChain
  crates/podssh-ws/src`: exit 1, no line. `cargo test --no-fail-fast`: 796 passed, 0 failed,
  7 ignored.
- Plant: `// impl rustls::client::danger::ServerCertVerifier for Planted {}` added to
  `crates/podssh-ws/src/tls.rs`: the scan failed and named that file; restored, it passed. The
  first form of the scan looked for `impl ServerCertVerifier` and would have missed that path.

# T-066: A `rustls::ClientConfig` that the caller supplies, for podbox

**Source:** the `podssh-ws` item of ROADMAP M4; `docs/design.md:586-587` and 102-104. Read here
on `3ee70dc`.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podbox is to use `podssh-relay`, and to keep its own TLS: the `ring` provider, and TLS 1.2 for
proxies that intercept TLS. `podssh-ws` always builds its own configuration with podssh's
provider, so podbox cannot.

## Premise

Read; the lines of `podssh-ws` are those of `c56792f`. `open_tls` builds the trust anchors and
the configuration on each call (`crates/podssh-ws/src/client.rs` lines 187-207 at `723d90b`, through
`crates/podssh-ws/src/tls.rs` lines 153-180 at `723d90b`). `WsClientConfig` carries only a `Trust`
(`client.rs` lines 47-61 at `723d90b`). The same `Trust` goes through `podssh-relay`: `Request`
(`PodUtils/podssh:crates/podssh-relay/src/open.rs:157-169`), `MintContext`
(`PodUtils/podssh:crates/podssh-relay/src/token.rs:95-100`), the pool refresh
(`PodUtils/podssh:crates/podssh-relay/src/pool.rs:178-186`), and the `https_*` functions (`client.rs` lines
261-287). podssh's configuration offers no ALPN (`tls.rs` lines 174-177 at `723d90b`), because the upgrade is
HTTP/1.1 only (`docs/relay.md:882`). The `tls12` feature of `rustls` is on in the workspace
(`[workspace.dependencies]` of `Cargo.toml`).

## Approach

1. A type in `podssh-ws` for the TLS choice: podssh's own (`Trust`, as now), or an
   `Arc<rustls::ClientConfig>` of the caller. Use it where `Trust` is used for a connection:
   `WsClientConfig`, `open_tls`, `https_get` and `https_post_json`.
2. Carry it through `podssh-relay`: `Request`, `MintContext` and the pool refresh.
3. Refuse a caller's configuration that offers ALPN, with a message that says why. Never change
   a caller's configuration silently.
4. The caller owns its verifier: `podssh-ws` cannot check it, and the documentation says so.
   podssh's binary never uses the caller form; the source scan of T-065 also fails on it in
   `podssh-cli`.
5. `podssh-ws` must not depend on `ring`, also not in its tests: the gate builds the tests with
   no C compiler. The tests make the caller's configuration with podssh's own provider.
6. The default stays `Trust`, so the binary does not change.
7. Change `docs/design.md:624-628` and `docs/architecture.md` in the same commit.

## Decision

2026-10-09:

1. The type of step 1 is `Trust` itself, with a third variant `Trust::Caller(CallerConfig)`, made
   only by `Trust::caller`, which refuses ALPN. Each place that carries a `Trust` for a
   connection (`WsClientConfig`, `open_tls`, the `https_*` functions, and in `podssh-relay`
   `Request`, `MintContext` and the pool refresh) then carries the caller's choice with no new
   parameter, which is step 2 with no change there. Lost: a new type beside `Trust`, which
   changes about 60 places for the same result.
2. `CallerConfig` equals itself only (the same `Arc`): a `ClientConfig` has no equality, and two
   can differ in a verifier that no field shows.
3. The doctor of `podssh-ws` reports a caller's configuration as `????`: podssh cannot check its
   roots or its verifier. The doctor of `podssh-cli` matches the forms with a wildcard, so the
   binary names no caller form, as the scan of step 4 requires.
4. The tests reach the server by `open_tls`, which `connect` and the `https_*` functions call:
   those take the server name from the host, and a loopback server for a test name cannot be
   reached by that name on each host.

## Prove

```sh
export CARGO_BUILD_JOBS=4
CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws -p podssh-relay
```

A new test connects through the caller form to a local TLS test server (as
`PodUtils/podssh:crates/podssh-ws/tests/hostname_verification.rs:55` starts one), with a caller configuration
whose only root is the test CA, which the default store does not hold. A configuration with the
ALPN `h2` is refused. podbox's own test with two clients is the exit check of M4 (T-085).
Planted defect: ignore the caller's configuration and build podssh's; the test CA is then
unknown, and the test fails.

## Done

2026-10-09, in the commit "A library can bring its own rustls configuration".

- `crates/podssh-ws/src/tls.rs`: `Trust::Caller(CallerConfig)` and `Trust::caller(config)`,
  which refuses a configuration that offers ALPN and says why; `tls::config_for(trust)`, the
  caller's configuration as it is or podssh's own. `open_tls` uses it, so `connect` and the
  `https_*` functions do too. `roots_for` refuses a caller's configuration (podssh cannot list
  its roots).
- `PodUtils/podssh:crates/podssh-ws/tests/caller_tls.rs` (new): through the caller form, `open_tls` reaches a
  loopback TLS server whose only root is a test CA, and reads what it sends; the control, the
  default store, fails on the unknown issuer; a configuration with `h2` and `http/1.1` is
  refused; the configuration is used as it is. `tests/no_permissive_verifier.rs`: the source of
  `podssh-cli` names no caller form.
- `docs/architecture.md` (the trust store) and `docs/design.md` say so.
- Prove: `CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws -p podssh-relay`: 182
  passed, 0 failed, 4 ignored (155 of `podssh-ws`). `cargo test --no-fail-fast`: 808 passed,
  0 failed, 7 ignored.
- Plants, each restored: `config_for` building podssh's own for a caller: the server test failed
  (the test CA was unknown) and so did the test of the same configuration; a line naming
  `Trust::caller` in `crates/podssh-cli/src/proxy.rs`: the scan failed and named that file.

# T-067: TLS 1.2, for intercepting proxies

**Source:** `docs/STATUS.md` (Components, `podssh-ws`: "No TLS 1.2 (some intercepting proxies
need it)"); `docs/design.md:586-587`. podssh has not measured such a proxy.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Some proxies that intercept TLS speak only TLS 1.2. podssh offers only TLS 1.3, so the handshake
with such a proxy fails, also when its CA is in the trust store (`--ca-file`, `SSL_CERT_FILE` or
the system bundle).

## Premise

Read: the provider has two suites, both TLS 1.3 (`PodUtils/podssh:crates/podssh-ws/src/crypto/suites.rs`, line 55
at `0d3d13a`), and its comment says that TLS 1.2 suites are absent on purpose (lines 7-11 at `0d3d13a`). The configuration
enables both versions (`PodUtils/podssh:crates/podssh-ws/src/tls.rs:310-312`); rustls accepts that, because one
suite is usable, and then offers no TLS 1.2 suite (rustls 0.23.45, `with_protocol_versions` in
its `src/builder.rs`, read in the cargo registry). The `tls12` feature of `rustls` and
`tokio-rustls` is on (`Cargo.toml`). The provider has HMAC
(`PodUtils/podssh:crates/podssh-ws/src/crypto/hmac.rs`), AES-GCM and ChaCha20-Poly1305
(`PodUtils/podssh:crates/podssh-ws/src/crypto/aead.rs`), the ECDHE groups (`PodUtils/podssh:crates/podssh-ws/src/crypto/kx.rs`),
and RSA and ECDSA verification (`PodUtils/podssh:crates/podssh-ws/src/crypto/sign.rs`). The stand-in relay
requires TLS 1.3 (`scripts/fake-relay.py`, lines 426-427 at `0d3d13a`).

## Approach

1. Add TLS 1.2 suites: ECDHE-ECDSA and ECDHE-RSA, each with AES-128-GCM, AES-256-GCM and
   ChaCha20-Poly1305. Each needs a PRF (rustls has one on top of an HMAC provider) and a TLS 1.2
   AEAD: GCM with a 4-byte implicit salt and an 8-byte explicit nonce; ChaCha20-Poly1305 with
   the nonce of RFC 7905.
2. The TLS 1.3 suites stay first in `ALL_CIPHER_SUITES`, and `self_check`
   (`PodUtils/podssh:crates/podssh-ws/src/crypto/suites.rs:87-129`) checks the new suites too.
3. No CBC suite, no RSA key exchange, no SHA-1 suite.
4. Test each suite against software that podssh did not write: `openssl s_server -tls1_2` with
   one suite at a time in the container gate, and `scripts/fake-relay.py` with an option for TLS
   1.2 only.
5. The relay line of `doctor` names the version
   (`PodUtils/podssh:crates/podssh-relay/src/health.rs:102-107`, which `doctor` and `relay status` share); the live relay must still give TLS
   1.3.
6. Change the comment of `suites.rs`, `docs/architecture.md` (line 46 at `0d3d13a`), the Trust item of the manual
   (`crates/podssh-cli/src/man/facts.rs` lines 408-424 at `59b67e6`) and `docs/STATUS.md` in the same commit.

## Decision

Recommendation: offer both versions in each ClientHello, and let rustls choose. A server with
TLS 1.3 answers with 1.3, and the downgrade value of RFC 8446 section 4.1.3, which rustls
checks, stops a forced fall to 1.2. A second attempt with 1.2 after a failed 1.3 handshake lost:
that attempt is the downgrade that the value cannot show, and it doubles the time to fail. A flag
that turns 1.2 on lost: the hosts that need it see a failure first.

Taken, with these calls made in the work (2026-10-11). The PRF of each TLS 1.2 suite is rustls's
own over this provider's HMAC (`PrfUsingHmac`), and its records are `crypto/tls12.rs` on the
provider's AEAD. ECDSA with the other hash on each curve joined the verifiers: TLS 1.2 does not
bind the hash to the curve, and OpenSSL's `s_server` signed its key exchange with a P-256 key and
SHA-384, which failed as `BadSignature` until then; rustls's own providers map each scheme to both
curves with its hash. RSA PKCS #1 got its three schemes, for a TLS 1.2 key exchange; rustls takes
them for TLS 1.2 only. The checks are `s_server` with one suite at a time, natively and in the
gate, whose library step installs openssl and sets `PODSSH_TEST_OPENSSL`, so that a missing
openssl fails rather than skips. The stand-in relay's TLS 1.2 mode is a mode (`tls12`), so that
the cells of the harness and the faults of the gate start it as they start the others.

## Prove

```sh
export CARGO_BUILD_JOBS=4
CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws
sh scripts/dev.sh check                                      # openssl s_server -tls1_2, each suite
cargo test -p podssh-ws --test live_handshake -- --ignored   # the live relay still gives TLS 1.3
```

Each TLS 1.2 suite completes a handshake and moves data with OpenSSL. The stand-in relay in its
TLS 1.2 mode carries a session. The live test asserts TLS 1.3. Planted defect: remove one suite
from the list; its OpenSSL check fails.

## Correction

The test target `live_handshake` of `podssh-ws` moved to `pod-tls` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-tls --all-features` there runs it, with its name.

## Done

Done on 2026-10-11. Six TLS 1.2 suites follow the two of TLS 1.3
(`PodUtils/podssh:crates/podssh-ws/src/crypto/tls12.rs`): ECDHE_ECDSA and ECDHE_RSA, each with AES-256-GCM,
AES-128-GCM and ChaCha20-Poly1305, the PRF rustls's own over the provider's HMAC. The verifiers
gained ECDSA P-256/SHA-384 and P-384/SHA-256, and the handshake gained the three schemes of RSA
PKCS #1, for TLS 1.2. `self_check` checks that TLS 1.3 comes first, and that each TLS 1.2 suite is
ECDHE with a hash that its PRF can run. The stand-in relay has a mode `tls12`. The manual's Trust
item, `docs/architecture.md`, `SECURITY.md` and `docs/STATUS.md` say so, and the gate's library
step installs openssl and sets `PODSSH_TEST_OPENSSL`.

Prove, on Windows: `CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws --test tls12`, 9
passed against OpenSSL 3.5.7's `s_server`, held to TLS 1.2 and to one suite at a time: each of the
six suites carried 20 lines each way, reversed by the server; a key exchange signed with PKCS #1
v1.5 (`-sigalgs RSA+SHA256`); TLS 1.3 from a server that speaks it; and no handshake with a CBC
suite alone. The whole crate with no C compiler, 173 passed, with the live handshake, which now
asserts that the live relay gives TLS 1.3. `tests/signatures.rs`: ECDSA with the other hash
verifies under its own algorithm only. `cargo test -p podssh-cli --test relay`: through the
stand-in in its mode `tls12`, `relay status` names TLS 1.2, and a trace and an SSH session work.
Planted, each caught by its check: a suite removed from the list (HandshakeFailure, the Prove's
plant), the P-256/SHA-384 verifier taken out of the mapping (`BadSignature`), and a wrong explicit
nonce of GCM (`BadRecordMac`). In the build image: the same 9 checks with Alpine's OpenSSL 3.5.9
and `PODSSH_TEST_OPENSSL` set; `scripts/interop.sh` 286 passed, 0 failed, with a stand-in relay
that speaks only TLS 1.2 carrying an OpenSSH session.

# T-068: Plain `ws://` to loopback, for tests only

**Source:** the `podssh-ws` item of ROADMAP M4; `docs/design.md:625-626`.
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The tests of podbox, and a stand-in relay written in Rust, need a WebSocket session over plain
TCP on the loopback. `podssh-ws` always does TLS, so each such test needs a CA and certificates.

## Premise

Read: `connect` always calls `open_tls` (`crates/podssh-ws/src/client.rs` lines 162-184 at
`23b5d82`), and the upgrade takes the TLS stream type (the same file, lines 212-256 at
`23b5d82`). `RelaySession` is
generic over its stream (`PodUtils/podssh:crates/podssh-ws/src/session.rs:40`), so a session over `TcpStream`
is possible. `podssh-relay` gives the TLS type back (`Opened`,
`PodUtils/podssh:crates/podssh-relay/src/open.rs:171-178`). The tests use in-memory streams
(`PodUtils/podssh:crates/podssh-ws/tests/session.rs:34-36`) or local TLS servers
(`PodUtils/podssh:crates/podssh-ws/tests/hostname_verification.rs:55`). `dial::is_loopback` exists
(`PodUtils/podssh:crates/podssh-ws/src/dial.rs:133-141`).

## Approach

1. Add `connect_plain_loopback` behind a cargo feature, `plain-ws`, off by default. It gives
   `RelaySession<TcpStream>`.
2. It refuses each host that `is_loopback` refuses, and it uses no proxy: a token over plain TCP
   must not leave the host.
3. Make `upgrade` generic over the stream, so both paths share it.
4. The runners of `podssh-relay` (T-079, T-081) must take any stream type, so that podbox's
   tests can use them.
5. The binary never enables the feature; a check in the gate proves it.
6. Change `docs/design.md:625-626` in the same commit.

## Decision

Recommendation: the feature and the loopback check together. The feature keeps the code out of
the binary; the check holds in each build that enables the feature. The check alone lost: the
code would be in the binary, one mistake from use.

The session that built it (2026-10-09) made these calls:

- **The resolved address is checked too.** A name such as `x.localhost` goes through the resolver,
  which could answer with an address that is not the loopback; only a loopback answer is used, so
  the token stays on the host whatever the resolver says. The plant of the first check showed the
  second: 192.0.2.1 was still refused, as "resolved to no loopback address".
- **The check of the binary is a script**, `scripts/no-plain-ws.sh`, that reads the exit code of
  `cargo tree` on its own (the command of the Prove passes when `cargo tree` itself fails).
- **Step 4 is a step of T-079**, the node runner, which now says it; T-081 is the facade for
  podbox's production, which needs no plain stream.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --features plain-ws --test plain_loopback   # new
! cargo tree -p podssh-cli -e features | grep -q plain-ws
```

A local listener on 127.0.0.1 answers the upgrade with the bytes that `scripts/fake-relay.py`
writes for a `101` (lines 136-138 at `22c3b88`), and the session carries data both ways. The host 192.0.2.1
is refused with no connection attempt. The second command shows that the binary does not enable
the feature. Planted defect: remove the loopback check; the refusal test fails.

## Correction

The test target `plain_loopback` of `podssh-ws` moved to `pod-ws` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-ws --all-features` there runs it, with its names.

## Done

2026-10-09, in the commit "A plain ws:// session to the loopback, for tests".

- `crates/podssh-ws/src/plain.rs` (new, feature `plain-ws`, off by default):
  `plain::connect_loopback(host, port, path, token, timeout, idle)` gives a
  `RelaySession<TcpStream>`. It refuses a host that `is_loopback` refuses, before any connection;
  it uses only a loopback address of what the name resolves to; it uses no proxy; the path and the
  token meet the rules of `connect`. `upgrade` is generic over the stream, and both paths share
  it.
- `scripts/gate.sh`: the test of the feature, and `scripts/no-plain-ws.sh` (new), which fails
  when `cargo tree -p podssh-cli -e features` names `plain-ws`. `docs/development.md`,
  `docs/design.md` and T-079 (step 10) say so.
- Prove: `cargo test -p podssh-ws --features plain-ws --test plain_loopback`: 2 passed (the
  upgrade answered with the 101 of `scripts/fake-relay.py`, `hello` down and `ping` up, the token
  in its header; 192.0.2.1, `example.org`, 10.0.0.1, `[2001:db8::1]`, 0.0.0.0 and
  `localhost.example` refused at once). `sh scripts/no-plain-ws.sh`: exit 0. `cargo test
  --no-fail-fast`: 810 passed, 0 failed, 7 ignored.
- Plants, each restored: the loopback check removed: the refusal test failed; `features =
  ["plain-ws"]` on the dependency of `podssh-cli`: `scripts/no-plain-ws.sh` exited 1 and showed
  the feature.

# T-069: Typed session errors in `podssh-ws`

**Source:** the `podssh-ws` item of ROADMAP M4; `docs/design.md:626-627`.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The methods of a relay session return `String` errors. A caller cannot tell a dead link from a
protocol error, a stalled write or an end with no Close, except by matching text. The reverse
runners and the retry rules (T-025) need these classes.

## Premise

Read; the lines of the files that this entry changed are those of `723d90b`. `send_binary` and
`send_text` (`crates/podssh-ws/src/session.rs` lines 86-94 at `23b5d82`), `send_close` (104-109),
`read_frame` (170-221) and `write` (223-228) return `Result<_, String>`; `watch_liveness`
returns a `String` (142-166). The callers keep or pass the text:
`crates/podssh-ssh/src/relay_stream.rs` lines 95-96 and 138-140 at `23b5d82` put it in `RelayEnd::Failed`;
`crates/podssh-cli/src/pipe/relay.rs:144-228` prints it; `podssh-transport` makes a write error
`TransportError::Unexpected` (crates/podssh-transport/src/socket.rs at `e8bbd4d` lines 104-113, 143, 161
and 185), and, since T-072, a read error `Aborted` with its text. Tests and the gate match the
text: `PodUtils/podssh:crates/podssh-ws/tests/session.rs` lines 108 ("continuation") and 172 ("without a
WebSocket Close"), and `scripts/interop-faults.sh:273` ("pings unanswered").
`WsError` exists (`PodUtils/podssh:crates/podssh-ws/src/error.rs:56-76`), but the session does not use it.

## Approach

1. Add `SessionError` to `crates/podssh-ws/src/error.rs` (96 lines; `session.rs` has 282):
   `Io` (the kind and the text), `Idle` (no data for the read limit), `WriteStalled` (the write
   limit), `Protocol` (a frame or a message that RFC 6455 forbids), `Dead` (from
   `watch_liveness`), `ClosedWithoutClose`, and `TooLarge` (the limit).
2. Each session method returns it; `watch_liveness` returns `Dead`.
3. `Display` gives the same text as now, so the tests and the gate still match.
4. The callers keep their behaviour: `RelayEnd::Failed` takes the error; `podssh proxy` keeps
   its exit codes; `podssh-transport` maps each class (T-073 uses them later). T-072, done
   first, keeps the text of a read error in `Aborted { detail }`; the class decides between
   `Aborted` and `Unexpected` (see Decision).
5. Record the change in `docs/STATUS.md` (Components) in the same commit.

## Decision

2026-10-09:

1. Each class keeps the text that the session gave before, and `Display` prints it: a message and
   the checks that read it do not change. `From<SessionError> for String` lets a caller that
   reports text keep its `?`, so `podssh proxy` needed no change.
2. `podssh-transport` maps each class to its retry rule (`socket::lost`): a frame or a message
   that RFC 6455 forbids, and a message over the limit, are `Unexpected` (never retried); each
   other class is a link that broke, `Aborted` (reconnect). The class is not carried in
   `TransportError`: its `retry` is what a runner needs, and the text is kept. Lost: a second
   error type inside `TransportError`.
3. A write that has no bytes for its masking key is `Io` (kind `Other`); a ping that cannot be
   sent keeps the class of that write, with its context; only unanswered pings are `Dead`.
4. `read_frame_over`, the reader of one stream that the tests script, keeps its `String`: it is
   not a method of a session.

## Prove

```sh
export CARGO_BUILD_JOBS=4
CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws -p podssh-transport
cargo test -p podssh-ssh -p podssh-cli
sh scripts/dev.sh check   # interop-faults still finds "pings unanswered"
```

New tests make each class with a scripted peer on an in-memory stream: a peer that sends nothing
(`Idle`), a peer that never reads (`WriteStalled`), a fragment with no start (`Protocol`), an end
of stream with no Close, and a peer that stops answering pings (`Dead`). The tests that match
the text still pass. Planted defect: map each error to `Io`; the class tests fail.


## Correction

2026-10-31 (T-361): T-082 moved the codecs of `podssh-transport`, with their tests, into
`podssh-relay`, and the crate is gone: this Prove's `cargo test -p podssh-transport` runs as `cargo
test -p podssh-relay` since.

## Done

2026-10-09, in the commit "A session's failure has a class".

- `crates/podssh-ws/src/error.rs`: `SessionError` (`Io` with the kind, `Idle`, `WriteStalled`,
  `Protocol`, `TooLarge`, `Dead`, `ClosedWithoutClose`), each with its text; `context` adds a
  prefix and keeps the class. Each method of `RelaySession` returns it, and `watch_liveness`
  returns `Dead`.
- `RelayEnd::Failed` takes the error (`crates/podssh-ssh/src/relay_stream.rs`); an unexpected
  frame on the forward path is `Protocol`. `podssh-transport`: the seam `WsSession` takes the
  class (`adapt::SessionError`), and `WsSocket` maps it (see Decision).
- Tests: the tests of `PodUtils/podssh:crates/podssh-ws/tests/session.rs` that read the text assert the class too
  (`Protocol`, `Idle`, `ClosedWithoutClose`, `Dead`), and a new one: a write to a peer that never
  reads is `WriteStalled`. crates/podssh-transport/tests/socket.rs at `e8bbd4d`: each class has its retry.
- Prove: `CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws -p podssh-transport`: 240
  passed, 0 failed. `cargo test --no-fail-fast` (`podssh-ssh` and `podssh-cli` among them):
  810 passed, 0 failed, 7 ignored. The gate of the commit (CI) runs `interop-faults.sh`,
  whose check still reads "pings unanswered".
- Plant: each class of `session.rs` made `Io`: five tests of `session.rs` and one of
  `control_frames.rs` failed.

# T-070: A SOCKS5 proxy for the egress

**Source:** yituorou/meatshell (an outbound SOCKS5 and HTTP proxy, GitHub #22) and
sleepinginsummer/agent-ssh-cli (a `socksProxy` for each connection, GitHub #21). Read in the
reports, not verified here. No SOCKS proxy was measured on a target host.
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh speaks only HTTP CONNECT to a proxy. A host whose only way out is a SOCKS5 proxy, often
given as `ALL_PROXY=socks5h://...`, cannot reach the relay: podssh refuses the setting.

## Premise

Read, at `dab5669`: `HttpProxy::parse` refuses each scheme but `http`, with "proxy scheme
socks5:// is not supported; podssh speaks HTTP CONNECT to an http:// proxy"
(`crates/podssh-ws/src/dial.rs`, lines 53-63). `proxy_from_vars` reads `https_proxy`,
`HTTPS_PROXY`, `all_proxy` and `ALL_PROXY` (lines 163 and 184), and parses the first that is set
(line 192). `dial` makes the error `DialError::BadProxy` (line 232), which stops the failover at
once (`PodUtils/podssh:crates/podssh-relay/src/open.rs:79`) and gives exit 78 in `podssh proxy`
(`crates/podssh-cli/src/proxy.rs:487`). `doctor` reports it as `FAIL`
(`crates/podssh-cli/src/doctor/net.rs`, lines 101-107). Two tests assert the refusal:
`crates/podssh-cli/tests/doctor.rs`, lines 144-153, and `PodUtils/podssh:crates/podssh-ws/tests/dial.rs`, lines
50-58.

## Approach

1. A proxy type with two forms, HTTP and SOCKS5, in `dial.rs`; `ProxyChoice::Via` takes it
   (`crates/podssh-ws/src/dial.rs:31-40`). Parse `socks5://` and `socks5h://` with an optional
   `user:password@`, decoded as for HTTP (now `PodUtils/podssh:crates/podssh-ws/src/proxy.rs:177-195`).
2. The SOCKS5 exchange (RFC 1928): offer the method 0x00, and 0x02 only with credentials; the
   user and password of RFC 1929, each of 1 to 255 bytes; CONNECT with the address type 3, the
   host name, so the client needs no DNS (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:6-9`). Read exactly the
   length of the reply: the bytes after it belong to TLS, as `read_head_exact` keeps them
   (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:297-320`). Bound each step.
3. When the proxy answers 0x08 (address type not supported), resolve the name in podssh's own
   order (pinned, system, DNS over HTTPS), and try once with the address.
4. Map each answer to the HTTP case that `another_host_may_help`
   (`PodUtils/podssh:crates/podssh-relay/src/open.rs:73-126`) and the exit codes of `podssh proxy`
   (`crates/podssh-cli/src/proxy.rs:481-496`) already treat: a refused user or password as 407
   (the same for each host: stop); 0x02 (not allowed) as 403; 0x03, 0x04 and 0x05 as 502.
5. Credentials never in output: `Display` shows the host and port only (now
   `PodUtils/podssh:crates/podssh-ws/src/proxy.rs:70-75`).
6. `doctor` names the SOCKS5 proxy, and its proxy checks
   (`crates/podssh-cli/src/doctor/net.rs:205-266`) work for both forms. The two tests above
   plant `ftp://` and `socks4://` instead; `socks4` and `socks4a` are refused by name.
7. Change the proxy variables in VARIABLES (`crates/podssh-cli/src/man/facts.rs:47-65`),
   `docs/architecture.md` and `docs/cli.md` in the same commit.

## Decision

Recommendation: send the host name for `socks5://` too, with the 0x08 fallback above. curl
resolves the name on the client for `socks5://`, but the hosts that podssh is made for often
have no DNS (`docs/STATUS.md`, "In the operator's real sandboxes, measured"), so a local lookup
fails first there. Following curl lost for that reason.

Decided in the work (2026-10-11):
- The answer to the user and password is taken with the version 1 of RFC 1929, or with SOCKS's
  own 5, which a few servers send; curl reads the status alone. Refusing a 5, as Go's x/net and
  PySocks do, lost: the status decides, and the hosts that podssh is for do not choose their
  proxy.
- The iroh road and `podssh ts` refuse a SOCKS5 proxy by name, as their dials (iroh's relay
  client, the fork's DERP dial) speak CONNECT only; a SOCKS5 dial in each is T-280 and T-281. A
  quiet direct connection in its place lost: such a host often has no other way out, and the
  setting would be ignored with no word.
- `podssh status` gives the proxy's kind (`http` or `socks5`), and `relay status`, `doctor` and
  `ping` say `SOCKS5 CONNECT` for a request through one, so that the protocol of the egress is
  known with no connection.

## Prove

```sh
export CARGO_BUILD_JOBS=4
CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws --test dial
cargo test -p podssh-cli --test doctor
sh scripts/dev.sh check   # interop: through the SOCKS5 server of OpenSSH (ssh -D)
```

A stand-in on 127.0.0.1, as in `PodUtils/podssh:crates/podssh-ws/tests/dial.rs:128-150`, checks the bytes: the
greeting, the user and password, and a CONNECT with the address type 3 and the relay's name. In
the gate, the SOCKS5 server of OpenSSH (`ssh -N -D 127.0.0.1:PORT` to the test server) carries a
session to the stand-in relay, and a password in the proxy URL never appears in the output.
Planted defect: send the address (type 1); the stand-in refuses it, and the test fails.

## Correction

The test target `dial` of `podssh-ws` moved to `pod-proxy` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-proxy --all-features` there runs it, with its names. There `socks5://` resolves the name in podssh and sends the address, as curl does, and `socks5h://` sends the name (`PodUtils/podcrates:crates/pod-proxy/README.md`, the changes for podssh).

## Done

2026-10-11, in the commit that closes this entry.
- `Proxy` (`PodUtils/podssh:crates/podssh-ws/src/proxy.rs`) has two kinds: HTTP CONNECT (`http://`, or a bare
  `host:port`; port 80) and SOCKS5 (`socks5://` and `socks5h://`; port 1080); `HttpProxy` is its
  old name. The user and the password are split before they are decoded, so an escaped `:` stays
  in the user; for SOCKS5 each has 1 to 255 bytes. `socks4` and `socks4a` are refused by name.
- `PodUtils/podssh:crates/podssh-ws/src/socks5.rs`: the greeting offers 0x00, and 0x02 only with credentials;
  RFC 1929; CONNECT with the address type 3 and the name, so this host needs no DNS; the reply
  read to exactly its end; on reply 8, one more try with an address that podssh resolves in its
  own order; each step within the dial's limit. A refused password, or no method that podssh
  offered, is a 407; reply 2 a 403; replies 1 and 3 to 6 a 502; reply 7 and a broken answer a
  fault of the protocol. So the failover and the exit codes treat SOCKS5 as HTTP.
- The iroh road and `podssh ts` refuse a SOCKS5 proxy by name (T-280, T-281). `doctor` names
  the SOCKS5 proxy; `podssh status` gives `kind`; `relay status`, `doctor` and `ping` say
  `SOCKS5 CONNECT`. The manual's VARIABLES and its note on `status`, `docs/architecture.md`,
  `docs/cli.md` and `README.md` say it.
- Native, Windows 11: `CC=/nonexistent cargo test -p podssh-ws`, each suite passed: `--test
  socks5` 9 (the greeting, RFC 1929 and CONNECT by name, byte for byte, through a stand-in; each
  reply mapped; a bound name and an IPv6 address read to their end; one more try with an address
  on reply 8; an answer to the password with the version 5), `--test dial` 14. `cargo test -p
  podssh-cli --test doctor` 10, `--test status` 5, `--test ping` 11, `--test relay` 9, `--lib`
  204; `cargo test -p podssh-relay --lib` 20; `cargo test -p podssh-iroh --features test-relay
  --test relays` 7; `cargo test -p podssh-ts --test config` 8. `cargo clippy --all-targets` with
  `-D warnings`: the default crates, and with the feature `iroh-test`. `cargo test --workspace
  --no-fail-fast`: 1443 passed, 0 failed, 49 ignored, and no scratch left.
- Planted, then restored: the name sent as the address 127.0.0.1 (type 1) failed
  `a_tunnel_goes_by_name_and_needs_no_dns` and the test of reply 8 (7 passed, 2 failed).
- `scripts/interop-socks.sh`, which `scripts/interop-faults.sh` runs in the build image:
  OpenSSH's `ssh -D` as the SOCKS5 proxy carries `podssh ssh` to the stand-in relay and `relay
  status` to its `/health`, ssh's own `-vv` log shows each request with the relay's name, and the
  password of the proxy URL appears in no output. In CI at `385486f` (run 38111621670): the step
  `release`, interop 288 passed, 0 failed; the step `lint`, clippy with the feature `ts`, passed.

# T-242: The frame decoder accepts a length that is not in the minimal form

**Source:** found by the writer of `TODO/repo.md` (2026-10-08) in
`crates/podssh-ws/src/frame.rs`; RFC 6455 sections 5.2, 7.1.7 and 7.4.1. Confirmed here on
`3ee70dc` by reading the code.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

RFC 6455 section 5.2 says that a frame must give its payload length in the minimal number of
bytes. podssh's decoder accepts a 16-bit length below 126 and a 64-bit length below 65536. A
peer that sends one breaks the protocol, and podssh reads the frame as valid.

## Premise

Read on `3ee70dc`, the defect holds. `frame::decode` reads the 16-bit length with no lower
bound (`PodUtils/podssh:crates/podssh-ws/src/frame.rs:185-200`). It reads the 64-bit length and checks only the
size of the platform and the forward cap of 262144 bytes (lines 166-186 at `22c3b88`); that cap also refuses
a value with its top bit set, which section 5.2 forbids too. `frame::encode` writes the minimal
form (`:111-119`). The tests check the encoder at the boundaries 125, 126, 65535 and 65536
(`PodUtils/podssh:crates/podssh-ws/tests/rfc6455.rs:92-117`), and no test decodes a length that is not
minimal. The only caller in the code is `next_event`, for the frames of the relay
(`PodUtils/podssh:crates/podssh-ws/src/client.rs:421-429`). The stand-in relay writes the minimal form
(`scripts/fake_ws.py:21-29`); the frames of the real relay were not checked for it.

## Approach

1. In `frame::decode`, refuse a 16-bit length below 126 and a 64-bit length below 65536 with a
   `WsError::Frame` that names the rule (`PodUtils/podssh:crates/podssh-ws/src/frame.rs:185-225`), before the
   payload is copied.
2. A client that receives such a frame fails the WebSocket connection (RFC 6455 section 7.1.7):
   it sends a Close with 1002, a protocol error (section 7.4.1), and then closes the TCP
   connection. Since T-063 the session sends that Close for each error of the decoder
   (`PodUtils/podssh:crates/podssh-ws/src/session.rs:411-418`), so this entry needs no new path.
3. The rule holds in both directions (`Role::Client` and `Role::Server`), so a stand-in relay in
   Rust (T-068) checks podssh's own frames with it too.
4. `PodUtils/podssh:crates/podssh-ws/tests/rfc6455.rs` has 486 lines: put the tests in a new file,
   crates/podssh-ws/tests/frame_lengths.rs.
5. Record the repair in `docs/STATUS.md` (Components, `podssh-ws`) in the same commit.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test frame_lengths   # new
CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws
```

The frames are bytes written from the RFC, not made by podssh's encoder. Refused: the marker 126
with a length of 125, and the marker 127 with a length of 65535. Accepted: the marker 126 with
126, and the marker 127 with 65536. A session test: such a frame ends the read with an error,
and the client sends a Close with 1002. Planted defect: remove the check; the two refusal tests
fail, and the two controls pass.

## Correction

The test target `frame_lengths` of `podssh-ws` moved to `pod-ws` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-ws --all-features` there runs it, with its names.

## Done

2026-10-13.

- `frame::decode` (`crates/podssh-ws/src/frame.rs`) refuses, as soon as the length field is read
  and before the masking key and the payload, a 16-bit length below 126 and a 64-bit length below
  65536, with a `WsError::Frame` that names RFC 6455 5.2 and the minimal form. The check is in
  `decode`, so it holds for `Role::Client` and `Role::Server` alike. A 64-bit length with its top
  bit set stays refused by the forward cap, as before.
- The session needed no change: since T-063 it fails the connection with a Close 1002 after each
  error of the decoder (`RelaySession::read_frame`, through `fail`).
- `PodUtils/podssh:crates/podssh-ws/tests/frame_lengths.rs` (new), on bytes written from the RFC, each in both
  directions (a server's frame unmasked, a client's masked with the key of section 5.7):
  `a_16_bit_length_below_126_is_refused` (125, 1 and 0) and
  `a_64_bit_length_below_65536_is_refused` (65535, 126, 125 and 0), each from the whole frame and
  from its header alone, so that nothing waits for a payload that it will refuse; the controls
  `the_16_bit_form_from_126_is_accepted` (126 and 65535) and
  `the_64_bit_form_from_65536_is_accepted` (65536 and the forward cap); and
  `a_length_not_in_the_minimal_form_fails_the_connection_with_1002`: through a session, a frame
  in the minimal form is read first, then the same payload with the marker 126, or 127, ends the
  read with `SessionError::Protocol` and a Close 1002 goes out.
- `docs/STATUS.md` (Components, `podssh-ws`).
- Prove, Windows 11: `cargo test -p podssh-ws --test frame_lengths`, 5 passed;
  `CC=/nonexistent CXX=/nonexistent cargo test -p podssh-ws`, 212 passed, 0 failed (the property
  tests of T-202 among them). Planted, both checks turned off: the two refusal tests and the
  session test failed, and the two controls passed; restored, 5 passed.
- Nothing waits for T-251. The frames of the real relay were not read for the minimal form; a
  live test that met a frame that is not minimal would now end with a Close 1002.

# T-265: A silent first address holds the whole of a direct dial

**Source:** `podssh doctor` in a build with the feature `iroh` (T-162),
2026-10-09: the line of n0's first relay failed after 15 s, where curl
reached the same relay at once.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A direct connection resolves its host and tries each address in turn, but
the first address gets the whole time limit. An address that never answers,
as an IPv6 address with no route can, uses up the limit, and the next
address is never tried. A host with broken IPv6 then fails each direct dial
to a host whose first address is IPv6.

## Premise

Measured on this machine, 2026-10-09: `aps1-1.relay.n0.iroh.link.` resolves
to an IPv6 and an IPv4 address; curl got `/ping` over IPv4 in 0.68 s, and
the doctor's dial timed out after 15 s on the IPv6 address. Read, at
`fc01756`: connect_direct of crates/podssh-ws/src/dial.rs awaits each
address with the dial's whole deadline, in the order of the resolver.

## Approach

1. Start each address 250 ms after the one before, or at once when the one
   before failed (RFC 8305's attempt delay); the first that connects wins,
   and the others stop.
2. Let the two families take turns, the first family first (RFC 8305,
   section 4), so a family that does not work costs one delay.
3. A test with a name pinned to a silent documentation address, then the
   loopback: the dial connects in well under the limit.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test dial_race --test dial
```

The dial connects to the second address within 3 s; a planted attempt delay
of 600 s (each address in turn, as before) waits for the silent address and
fails.

## Correction

The test targets `dial_race` and `dial` of `podssh-ws` moved to `pod-proxy` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-proxy --all-features` there runs them, with their names.

## Done

2026-10-09, with T-162.

- `crates/podssh-ws/src/dial.rs`: the attempts of a direct dial start
  `ATTEMPT_DELAY` (250 ms) apart, or at once after a failure, in the order
  of `interleave`; the first that connects wins, and dropping the set stops
  the others.
- Prove, native: `cargo test -p podssh-ws --test dial_race --test dial`: 16
  passed. `192.0.2.1`, then the loopback: connected in 0.27 s. Planted, an
  attempt delay of 600 s: the dial waited for the silent address until its
  limit of 10 s, and the test failed.
- `podssh doctor` in a build with the feature `iroh`: the line of n0's first
  relay now passes, `/ping` in 576 ms over IPv4.

# T-311: podssh in a Claude Code cloud container: an agent proxy, and an egress that intercepts TLS

**Source:** the operator, 2026-10-30: a cloud session's own container is
"another unique scenario: how would podssh work here".
**Category:** measurement
**Milestone:** none
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The testers' sandboxes are of several kinds (`docs/target-environment.md`). A
Claude Code cloud container is one more: its documented way out is a local
agent proxy (`HTTPS_PROXY` on the loopback) that re-terminates TLS with a CA
of its own, and its documentation says that WebSocket upgrades, ports other
than 443 and raw TCP do not go through. Nobody had measured podssh there.

## Premise

Read: the container's description of its proxy (outside the repository)
names the CA bundle in `SSL_CERT_FILE` and the other CA variables, and lists
the WebSocket upgrade as not supported. Not measured: what podssh meets.

## Approach

1. `podssh doctor`, with and without `SSL_CERT_FILE`.
2. The certificate that arrives for the relay and for github.com, through the
   proxy and directly.
3. `podssh proxy github.com 22`, and `podssh ssh -T git@github.com` with a
   throwaway key, through the relay; the same with `--direct`.
4. The results in `docs/STATUS.md` and `docs/target-environment.md`; an
   entry for each defect found.

## Prove

The commands of the approach, with their results in `docs/STATUS.md`.

## Done

2026-10-30, with `target/debug/podssh` built in the container at
`9b6dda2`; the results are in `docs/STATUS.md` ("In a Claude Code cloud
container, measured") and `docs/target-environment.md`.

- `podssh doctor`: 31 ok, 0 FAIL, 0 ????, exit 0: the relay's four hosts with
  TLS 1.3 and a verified chain, a token minted, github.com:22 through the
  relay with GitHub's ED25519 key. With `SSL_CERT_FILE` unset: 32 ok.
- Through the proxy, the relay's own chain (Google Trust Services WE1), and
  for github.com a certificate of the proxy's CA; direct TLS on port 443, a
  certificate of the egress's CA.
- `podssh proxy github.com 22`: GitHub's banner. `podssh ssh -T
  git@github.com` with a throwaway key: `Permission denied (publickey)`, 255.
- `podssh ssh --direct`: 255 with `Connection reset by peer`, after the
  proxy's `200` (T-317).
- The defects found: T-313, T-314 and T-315 in the tests, T-316, T-317 and
  T-318 in podssh; the research of the same day added T-319 and T-320.

# T-315: The live handshake tests dial the relay directly, past `HTTPS_PROXY`

**Source:** the native tests of 2026-10-30 in a Claude Code cloud container
(T-311): four tests of `PodUtils/podssh:crates/podssh-ws/tests/live_handshake.rs` failed with
`InvalidCertificate(UnknownIssuer)`.
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The tests open TCP to the relay themselves and check its chain against the
compiled-in roots. Where an egress intercepts direct TLS, the chain is the
egress's, and podssh's verifier refuses it, as it must: the tests fail for a
fact of the place, not of podssh. podssh itself goes through `HTTPS_PROXY`,
which there carries the relay's own chain.

## Premise

Measured on 2026-10-30: direct TLS to the relay presents a certificate of
"Egress Gateway SDS Issuing CA (production)"; through the agent proxy, the
relay's own chain (Google Trust Services WE1).

## Approach

1. The tests reach the relay as podssh does: through the proxy that
   `HTTPS_PROXY` names, when one is set (`podssh_ws::dial::dial` with
   `ProxyChoice::FromEnvironment`), and directly else, as before.
2. No skip for a chain of another issuer: a broken store of roots gives the
   same error, and these tests exist to find it. With no proxy, behind an
   egress that intercepts TLS, they fail, as podssh itself would.

## Prove

```sh
cargo test -p podssh-ws --test live_handshake
```

The tests pass in the container through its proxy, with the relay's own
chain; in CI they pass with no proxy, as before.

## Correction

The test target `live_handshake` of `podssh-ws` moved to `pod-tls` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-tls --all-features` there runs it, with its name.

## Done

2026-10-30. The dial of `PodUtils/podssh:crates/podssh-ws/tests/live_handshake.rs` is
`podssh_ws::dial::dial` with `ProxyChoice::FromEnvironment`: through the
proxy that `HTTPS_PROXY` names, else directly, as before.

- In the container, through its proxy: the 4 tests passed with the relay's
  own chain, in the run of the whole suite; before, they failed with
  `InvalidCertificate(UnknownIssuer)` against the egress's chain.
- For CI, with no proxy: the run of this commit.

# T-316: `no_proxy` with CIDR blocks: an address inside a listed block goes through the proxy

**Source:** the research of 2026-10-30 on the proxies of sandboxes, and the
`NO_PROXY` of a Claude Code cloud container (T-311), which lists
`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `100.64.0.0/10` and
`169.254.0.0/16`.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`no_proxy_matches` (`crates/podssh-ws/src/dial.rs`) compares names only: an
entry `10.0.0.0/8` matches the host `10.0.0.0/8`, and no address. So
`podssh ssh --direct 10.1.2.3` and a tailnet address in `100.64.0.0/10` go to
the proxy, where curl, Go and Python's requests go directly.

## Premise

Read: curl matches an address against a CIDR entry since 7.86, and Go's
`httpproxy` and Python's `requests` do too; wget does not. Not read here: a
client that reads CIDR entries for names (none of them does).

## Approach

1. An entry `ADDR/BITS` (IPv4 or IPv6) matches a target that is an address
   inside the block; a name is never resolved for the match.
2. The man page's note on `no_proxy` and `docs/cli.md` say it; `doctor`'s
   line names the entry that matched.

## Prove

```sh
cargo test -p podssh-ws --test dial
cargo test -p podssh-ts --test derp_proxy
cargo test -p podssh-cli --test doctor
```

A unit test for each form: `10.1.2.3` in `10.0.0.0/8`, `100.100.1.1` in
`100.64.0.0/10`, `fd7a::1` in `fd7a::/16`, `10.1.2.3` not in `10.0.0.0/16`
of another block, a name never in a block. The Tailscale fork reads the
list for the node, and must agree case for case. Planted: the CIDR test
removed from the matcher; the tests fail.

## Correction

The test target `dial` of `podssh-ws` moved to `pod-proxy` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-proxy --all-features` there runs it, with its names.

## Done

2026-10-30. A block `ADDR/BITS`, IPv4 or IPv6, matches each address inside
it, and an IPv4 address written as IPv6 (`::ffff:10.1.2.3`) as the IPv4
address; a name never matches a block, and a block with bits out of range
or no address matches nothing (`crates/podssh-ws/src/dial.rs`,
`no_proxy_entry` and `in_block`). The Tailscale fork reads the list by the
same rules (`vendor/tailscale-rs/ts_http_util/src/proxy.rs`, patch 0023),
and the test of their agreement has nine cases of blocks more. `doctor`
names the entry that kept the relay host off the proxy: "NO_PROXY's entry
10.0.0.0/8 excludes 10.1.2.3". The manual's row of `no_proxy`,
`docs/architecture.md` and `docs/tailscale.md` say it.

- Linux, 2026-10-30: `cargo test -p podssh-ws --test dial`, 15 passed;
  `cargo test -p podssh-ts --test derp_proxy`, 6 passed; `cargo test -p
  podssh-cli --test doctor`, 11 passed (2 ignored, live);
  `--lib man::` 35 and `--test man_page` 10 passed. clippy of the three
  crates and rustfmt clean.
- Planted: the block test removed from podssh-ws's matcher, the test of
  blocks failed ("10.1.2.3 is inside a block of ..."); removed from the
  fork's, the agreement failed ("10.0.0.0/8" for "10.1.2.3"); restored, each
  passed.

# T-317: A proxy that answers `200` to CONNECT and then carries no SSH: `doctor` says that plain ssh can leave, and `--direct` ends with a bare reset

**Source:** T-311, 2026-10-30: through the container's agent proxy, `CONNECT
github.com:22` gets `200 Connection Established`, then the server's banner
never comes (the proxy waits for TLS); `podssh doctor` printed
"CONNECT github.com:22: allowed ... plain ssh can leave this way too", and
`podssh ssh --direct` ended with "Connection reset by peer", 255.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A `200` proves that the proxy took the CONNECT, not that the tunnel carries
bytes as they are. A proxy that intercepts TLS for a name waits for a
ClientHello and drops SSH. `doctor` then gives wrong advice, and `--direct`
gives no reason.

## Premise

Measured on 2026-10-30: `CONNECT github.com:22` and `CONNECT
github.com:443` get 200, and nothing comes in 15 s; `CONNECT
ssh.github.com:443` gets 200, then a reset. Through the relay, the same
host's banner comes at once.

## Approach

1. `doctor`'s check of port 22 reads the server's first bytes after the 200,
   for 5 s: `SSH-2.0-` is "plain ssh can leave this way"; nothing, or a
   reset, is "the proxy took the CONNECT and carried no SSH: it may expect
   TLS; use the relay".
2. `podssh ssh --direct`: a reset or silence before the banner, after a 200,
   names the proxy and the same cause, with the advice to leave `--direct`
   out.

## Prove

```sh
cargo test -p podssh-cli --lib doctor::net
cargo test -p podssh-cli --test direct_proxy
```

Against a stand-in proxy that answers 200 and then sends nothing, and one
that resets, the line and the message name the cause; against one that
carries the bytes, the line says that plain ssh can leave. Planted: the 200
alone trusted; the tests fail.

## Done

2026-10-30. `doctor` reads the first bytes of github.com port 22 for 5 s
after the proxy's 200, and on the direct road too: only a line that starts
with `SSH-` says that plain ssh can leave; silence, a close, a reset or other
bytes say that the proxy took the CONNECT and carries no SSH
(`crates/podssh-cli/src/doctor/net.rs`, `no_ssh_banner`). `podssh ssh
--direct` through a proxy watches for the first byte that comes back
(`crates/podssh-cli/src/ssh/transport.rs`, `Heard`); a session that fails with
none adds the line that names the proxy and the relay as the way
(`crates/podssh-cli/src/ssh/mod.rs`). The manual's note of `doctor` and the
help of `--direct` say it.

- Linux, 2026-10-30: `cargo test -p podssh-cli --lib`, 349 passed (2 new:
  a banner, a banner after other lines, a TLS alert, a close, a reset, and
  silence bounded by 5 s); `--test direct_proxy`, 3 passed (a stand-in that
  resets after its 200, one that stays silent, ended within the connect
  timeout of 3 s, and one that sends a banner, which is not blamed);
  `--test doctor` 11, `--test man_page` 10, `--test ssh_args` 26.
- Planted: the 200 alone trusted in `doctor`, both new unit tests failed;
  the proxy never named by `--direct`, the reset and silent tests failed.
- Live, in a Claude Code cloud container through its agent proxy: `doctor`
  says "github.com:22: 127.0.0.1:35713 took the CONNECT (140 ms), then
  nothing came in 5 s: it carries no SSH, and may expect TLS", 31 ok; `podssh
  ssh --direct git@github.com` ends after 2 s with the reset and then "the
  proxy 127.0.0.1:35713 took the CONNECT, and no byte of an SSH server came
  back: it may expect TLS and carry no SSH. Without --direct, the relay
  carries SSH over HTTPS", 255.

# T-318: A relay's name pinned to a loopback address goes to the proxy

**Source:** the native tests of 2026-10-30 (T-313): `--relay-host
relay-a.test:PORT --relay-addr relay-a.test=127.0.0.1` with `HTTPS_PROXY`
set sends `CONNECT relay-a.test` to the proxy.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh never sends a loopback target to a proxy, as the proxy's loopback is
not this host's (`crates/podssh-ws/src/dial.rs`, `proxy_from_vars`). A name
that `--relay-addr` pins to a loopback address is such a target, but the
choice reads the name only, so the proxy gets a name that it cannot reach.

## Premise

Read: the manual says that through a proxy podssh sends names and needs no
DNS, and that `--relay-addr` is used with no proxy. A pin to a loopback
address is only for a relay on this host, which no proxy can reach.

## Approach

1. A relay host whose pinned addresses are all loopback addresses goes with
   no proxy, as a loopback name does; a pin to another address keeps today's
   rule.
2. The manual's note on `--relay-addr` says it.

## Prove

```sh
cargo test -p podssh-ws --test dial_pinned
```

A unit test: a pin to 127.0.0.1 gives no proxy; a pin to 203.0.113.5 keeps
the proxy. Planted: the pin not read; the first test fails.

## Correction

The test target `dial_pinned` of `podssh-ws` moved to `pod-proxy` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-proxy --all-features` there runs it, with its names. The pins come from the resolver of the dial (`crates/podssh-ws/src/dial.rs`, `Resolver`).

## Done

2026-10-30. `proxy_from_vars` takes a name whose pins are all loopback
addresses as a loopback target, and gives it no proxy; a name with a pin to
any other address, or with none, keeps the proxy
(`crates/podssh-ws/src/dial.rs`, `pinned_to_loopback`). The help of
`--relay-addr` says it.

- Linux, 2026-10-30: `cargo test -p podssh-ws --test dial_pinned`, 1 passed
  (a pin to 127.0.0.1; to `::1` and 127.0.0.2, with the name's case and
  final dot; to 203.0.113.5; one pin on loopback and one not; no pin);
  `--test dial` 15; podssh-cli's `--lib man::` 35, `--test man_page` 10,
  `--test ssh_args` 26; clippy and rustfmt clean.
- Planted: the pin not read; the test failed ("pinned to 127.0.0.1");
  restored, it passed.
- Later, 2026-10-30: the gate failed at `472adff`, in its steps m6 and
  release. The runs of `m6_exit` and `faults` and the interop checks
  `faults.proxy_502.failover`, `roost.cut` and `upgrade.cut` go through a
  stand-in proxy whose map names relay-a.test, and pinned that name to the
  loopback too; since this entry the pin sent them around the proxy, and no
  fault came. They pin no address now (`scripts/interop-faults.sh`,
  `scripts/interop-roost.sh`, `scripts/interop-upgrade.sh`,
  `crates/podssh-cli/tests/m6_exit.rs`, `crates/podssh-cli/tests/faults.rs`),
  and the runs of `m6_exit` and `faults` clear the machine's proxy
  variables first: a cloud container's `https_proxy` is read before the
  test's `HTTPS_PROXY`, and here sent them to the container's proxy.

# T-320: A `407` names the proxy's authentication scheme

**Source:** the research of 2026-10-30 on the proxies of sandboxes: Go,
wget, requests and reqwest send Basic only, curl also NTLM and Negotiate,
and enterprise proxies ask for each of them.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh sends Basic credentials from the proxy URL, and on a `407` does not
read `Proxy-Authenticate`: a user behind an NTLM or Negotiate proxy reads
that the proxy refused, with no reason that podssh could have given.

## Premise

Read: RFC 9110, section 11.7.1: a `407` carries `Proxy-Authenticate` with
the schemes that the proxy accepts. Not measured: a real NTLM proxy.

## Approach

1. On a `407`, the message names each scheme of `Proxy-Authenticate`, and
   says which podssh can use (Basic, from the URL's user and password).
2. `doctor`'s proxy line says the same.

## Prove

```sh
cargo test -p podssh-ws --test dial
```

Against a stand-in proxy that answers `407` with `Proxy-Authenticate: NTLM`
and `Negotiate`, the message names both and says that podssh sends Basic
only. Planted: the header not read; the test fails.

## Correction

The test target `dial` of `podssh-ws` moved to `pod-proxy` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-proxy --all-features` there runs it, with its names. The words of a `407` are pod-proxy's: they name each scheme, what podssh sent, and that podssh supports Basic and Digest only; a Digest challenge gets its answer.

## Done

2026-10-30. On a `407`, the reason names each scheme of the
`Proxy-Authenticate` headers, once each and in order, two challenges in one
header and a comma inside a quoted parameter included, and says what podssh
can give: with a proxy that takes no Basic, that podssh sends Basic only;
with Basic and no user in the URL, how to give one; with Basic and the
URL's user and password sent, that the proxy refused them
(`PodUtils/podssh:crates/podssh-ws/src/proxy_auth.rs`, from `connect_via` in
`crates/podssh-ws/src/dial.rs`). `doctor`'s CONNECT lines print the same
error.

- Linux, 2026-10-30: `cargo test -p podssh-ws --test dial`, 16 passed (NTLM
  and Negotiate in two headers; Basic with a quoted realm and Digest in one,
  with and without the URL's credentials; a 407 with no header); `cargo test
  -p podssh-ws`, 214 passed; clippy and rustfmt clean.
- Planted: the header not read; the test failed; restored, it passed.
- Not measured: a real NTLM proxy.

# T-324: `doctor` tells the three failures of the upgrade apart, and samples each probe

**Source:** GitHub #54 (Nemo-010, 2026-10-30), with its comment on samples.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`doctor` gives one verdict for the WebSocket upgrade and one time for each
probe. A refused upgrade, an answer of 101 with a wrong
`Sec-WebSocket-Accept`, and a connection that dies after a valid 101 are
three failures with three ways out, and one sample cannot tell a path that
refuses from one that was slow, nor a steady path from a lossy one.

## Premise

- Read: the proxy's probes give one time each
  (`crates/podssh-cli/src/doctor/net.rs`, `through_proxy`), and the relay's
  checks one verdict for the upgrade and one SSH handshake
  (`crates/podssh-cli/src/doctor/relay_checks.rs`).
- Read: since T-317 the probe of port 22 reads the server's banner after the
  200; nothing else reads what the path does to a stream.
- Read (#54's comment): the best of nine samples or more is the path's floor,
  the median its cost, the 95th percentile what a keystroke sometimes pays,
  and the share of timeouts and resets its loss. Not measured here.

## Approach

1. The upgrade's verdict, three ways: not 101 (with the status and the
   first line of the body), 101 with a wrong `Sec-WebSocket-Accept`, and a
   connection that dies within 5 s after a valid 101.
2. Each probe that connects runs at least nine times over at least a
   second, and its line gives best, median, 95th percentile, loss (timeouts
   and resets counted apart) and jitter; `--json` the same fields.
3. A bound on the whole: `doctor` stays under a minute on a path that
   answers.

## Decision

- Only the probes of TCP are tried nine times: each `CONNECT` through the
  proxy, and `direct TCP`. The relay's `/health`, its upgrade and the SSH
  handshake stay one each: each is a request to the relay's Worker, on its
  operator's quota, and a session to GitHub, and nine of each in each run
  would multiply that load for a time that the `CONNECT` to the relay's
  host already gives. Lost: the upgrade sampled too (#54's comment: the loss
  tells a refused upgrade from a dropped one), as its three verdicts tell
  those apart at one try.
- A first try that timed out ends the probe; a later try waits four times
  the first try's time, from 3 s to 8 s; and no try starts that could end
  more than 10 s after the first began
  (`crates/podssh-cli/src/doctor/samples.rs:129`). Lost: nine tries always,
  72 s for one probe on a path that does not answer; one short bound for
  each try, which counts the tries of a slow path as lost.
- A refusal (the proxy's `403`, a port that refuses) is an answer, not a
  loss, as #54's comment counts timeouts and resets. Lost: a refusal counted
  as a loss, which would call a strict proxy lossy.
- The banner of port 22 is read on the first connection that opened, held
  while the other tries run: no tenth connection.
- The meaning of a wrong accept is podssh-ws's
  (`PodUtils/podssh:crates/podssh-ws/src/handshake.rs:231`), so `podssh ssh` says it too; the
  death after a valid 101 is doctor's
  (`crates/podssh-cli/src/doctor/relay_checks.rs:259`), as a session of
  `podssh ssh` already names the relay's end.

## Prove

```sh
cargo test -p podssh-cli --test doctor
cargo test -p podssh-cli --test doctor_upgrade
cargo test -p podssh-cli --lib doctor::
cargo test -p podssh-ws --test rfc6455
```

Against a stand-in relay that answers 403 (`scripts/fake-relay.py`, mode
`refuse:403`), one that answers 101 with a wrong accept (`badaccept`), and
one that closes after a valid 101 (`hangup:200`), each line names its own
failure. Against a stand-in that drops one probe in three, the loss reads
33 %. Planted: one verdict for the three; the test fails.

## Correction

2026-10-30. Item 1 was met in part before this entry: `check_response`
gives an answer other than 101 its status and its text
(`PodUtils/podssh:crates/podssh-ws/src/handshake.rs:205` says "if status != 101 {"), and a
101 with a wrong or no `Sec-WebSocket-Accept` its own error, and the
forward line carries each (`crates/podssh-cli/src/doctor/relay_checks.rs:205`).
Measured against the stand-in relay before the change: a wrong accept read
"Sec-WebSocket-Accept was ..., expected ...", with nothing of what it means,
and a valid 101 that the stand-in ended 200 ms later read "the connection
closed unexpectedly (the relay connection failed: peer closed connection
without sending TLS close_notify ...)", which named neither the 101 nor the
cut. What was left of item 1: the meaning of a wrong accept, and the third
failure. The Prove names the new test `doctor_upgrade`, which runs the
stand-in relay, and the test of podssh-ws.

The test target `rfc6455` of `podssh-ws` moved to `pod-ws` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-ws --all-features` there runs it, with its names.

## Done

2026-10-30. Each probe of TCP in `doctor` (each `CONNECT` through the
proxy, and `direct TCP`) is tried nine times, 125 ms apart
(`crates/podssh-cli/src/doctor/samples.rs`), and its line gives the best
time, the median, the 95th percentile, the jitter and the loss, the
timeouts and the other breaks apart, with each refusal counted as an
answer; `--json` gives the same as `samples` (`tries`, `connected`,
`best_ms`, `median_ms`, `p95_ms`, `jitter_ms`, `timed_out`, `broke`,
`refused`, `ms`). A 101 with a wrong or no accept says that something
between answered in the relay's place; a valid 101 after which the
connection ends with no Close says that the upgrade passed, when the
connection ended, and that something between drops the stream after the
upgrade. The stand-in relay has two modes for them, `badaccept` and
`hangup:MS`. The manual and `docs/cli.md` say it.

- Linux, 2026-10-30: `cargo test -p podssh-cli --lib doctor::`, 27 passed
  (the summary of nine tries, a lossy path's 33 %, refusals, a first try
  that timed out, the budget of 10 s on tokio's paused clock, and the three
  ends after a valid 101); `--test doctor`, 12 passed (through a stand-in
  proxy that drops each third CONNECT, each line says "loss 3 of 9 (33 %: 3
  broke)", and `--json` 9 tries, 6 connected and 3 broke); `--test
  doctor_upgrade` passed (the stand-in relay in `refuse:403`, `badaccept`
  and `hangup:200`: three lines, each with its own failure and none of the
  words of the others); `cargo test -p podssh-ws --test rfc6455`, 25
  passed; `--test man_page` 10 and `--test flag_table` 8; clippy and rustfmt
  clean.
- Planted: one verdict for the three ("the forward session failed"):
  `doctor_upgrade` failed; one try for each probe (`TRIES` 1): the test of
  the lossy proxy failed; restored, both passed.
- Live, in a Claude Code cloud container through its agent proxy,
  2026-10-30: `podssh doctor`, 31 ok and 0 FAIL in 15 s.
  "tcp.ssh.relay.ajam.dev:443: allowed by 127.0.0.1:35713; best 202 ms,
  median 238 ms, p95 264 ms, jitter 14 ms; loss 0 of 9"; github.com:443
  best 118 ms, median 128 ms; github.com:22 took the CONNECT and carried no
  SSH, with its nine tries (best 101 ms, median 129 ms).
- Not measured: a real proxy that loses tries, and a real hop that drops
  the upgraded stream.

# T-325: `doctor` measures what the path does to a stream: buffering, a cap on bodies, an idle limit

**Source:** GitHub #54 (Nemo-010, 2026-10-30).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Which road can work through a proxy depends on what the proxy does to a
stream: whether it holds a response until its end, holds a request body
until its end, refuses a body above a size, or ends a quiet stream after a
time. `doctor` measures none of these, and the road of T-319 is to be
chosen by such a probe.

## Premise

- Read: no check of `doctor` sends a body or holds a stream quiet
  (`crates/podssh-cli/src/doctor/net.rs`,
  `crates/podssh-cli/src/doctor/relay_checks.rs`).
- Read (#54): a 408 at 60 s is the default idle limit of an AWS load
  balancer, a 504 at 60 s nginx's `proxy_read_timeout`, a 524 at 125 s
  Cloudflare's, and 1 MiB nginx's `client_max_body_size`. Inferred from
  their documented defaults, not measured.
- Read (`docs/relay.md`): the relay has no endpoint that streams a response
  in chunks or takes a body, so the probes have nothing of podssh's to ask.

## Approach

1. With the relay's operator: an endpoint that sends a response in timed
   chunks, and one that takes a body in chunks and says when each came.
2. Four probes against the relay's own host: response streaming (the time
   of the first byte against the last), request streaming (a stall between
   chunks), the body cap (doubling until 413 or 431), and the idle limit (a
   quiet stream, and the time and status when it ends).
3. A table of fingerprints in the source, as `relay-facts.toml` is for the
   contract, so that a line names the product, never as a fact: "looks like".
4. The results go to T-319's choice of the split or the serial form.

## Decision

2026-11-03 (the drafting agent), each call with what lost:

- **The endpoints are go-httpbin's**, `/drip` and `/anything` with their queries, under
  `/v1/probe`, so that one client asks the role and go-httpbin (`-prefix /v1/probe`) alike; the
  answer of `/anything` adds the time of each part, which go-httpbin's echo has not. Lost: shapes of
  podssh's own (a second client for go-httpbin), and a response in chunked encoding, as the node of a
  quick tunnel passes an origin's body as it comes and drops its `Transfer-Encoding`
  (`crates/podssh-relay/src/quick/origin.rs:206`), so a visitor would read the chunks' framing.
- **They are the role's**, and a node serves them behind its tunnel when it runs the role
  (`--relay`), as T-428 gives each path under `/v1/` to the role; `quick/serve.rs` is unchanged.
  Lost: the probes at the tunnel of each node, also with no `--relay`: each node would answer
  requests that it does not need, in both serve loops (HTTP/2 and QUIC).
- **No token**, at most 16 probes at once, and each with its bound of time and size. Lost: a relay
  token (go-httpbin takes none, and a role of `--mint keys` would need the client's key on its list
  to be measured); the brake, which counts the mints and pairs of the contract.
- **`--stream URL` runs alone** after this host's checks, as `--hop` does. Lost: a section among
  the others, where a user who asks about one path waits for every other probe.
- **`--full`**: the four probes at the relay that the user named, and the quiet socket at the
  default relay, as the Correction asks, in a part of its own that runs last, so that its hold
  holds no other section's lines. Lost: before the iroh and DERP sections, whose lines would wait
  for the hold.
- **The hold is 130 s by default**, `--stream-idle SECONDS` from 1 to 600, past the 125 s of
  Cloudflare, the longest default that the table names. Lost: 70 s (it names no limit above it);
  a variable in place of a flag.
- **The cap doubles from 64 KiB to 8 MiB**, or to the server's own cap. Lost: 16 MiB or more
  (32 MiB uploaded in each run); a bisection, more requests for a finer size.
- **Each measured property is `ok`**, a fact that podssh works with; `FAIL` is a server that
  cannot be reached, which the user named; `????` a probe that cannot tell. Lost: `FAIL` for a path
  that holds a stream, which no road of podssh's needs today.
- **Behind a node, the node's own limits** go in the role's `/relays.json` by a task-local of the
  request that the node gives the role (`behind_node`). Lost: a field of the role's `Config`, which
  each constructor of it would take, in other entries' work too; a header of the node's, on each
  request of each quick tunnel.
- **The numbers of each probe go in `samples`** of `--json`, for T-319. Lost: a key of its own in
  the schema, which `doctor/mod.rs`, near its 500 lines, would grow by.
- **The quiet socket at the default relay is of a pair made for the check**, stopped after it
  whatever the socket did; a run that is killed leaves it to its 72 h. Lost: a pair of the store,
  whose node may run, as a second node gets `409`. So the runs of `doctor --full` in
  `.github/workflows/quick-tunnel-live.yml`, each under `timeout 120` or `180`, take
  `--stream-idle 5`, so that their pair is stopped within the bound.

## Prove

```sh
cargo test -p podssh-cli --test doctor_stream
```

Against stand-ins that buffer a response, buffer a body, refuse 1 MiB and
end a quiet stream at 3 s, each line names the property and the size or
the time. Planted: the chunk times ignored; the buffering test fails.

## Correction

2026-11-03 (the drafting agent): the node of a quick tunnel, behind which the role serves the
probes, takes a request's body whole before it gives it to the role, 32 KiB at most
(`crates/podssh-relay/src/quick/origin_h2.rs:37`, `crates/podssh-relay/src/quick/origin.rs:26`),
and ends an answer whose bytes stop for 60 s (`crates/podssh-relay/src/quick/origin.rs:32`). Behind
it, the probes of a body and of a quiet stream measure the node first; the role's `/relays.json`
there names those limits as the node's, and the lines say them so. Of #54's defaults, Cloudflare's
documentation of its 524 gives 125 s now (read 2026-11-03); the others stay inferred.

2026-11-02 (the drafting agent). Until that day this entry was blocked, and its `## Blocker`
read, moved here as `cargo todo check` refuses a Blocker on an open entry:

> The relay's operator: the relay has no endpoint that streams a response or
> takes a body (`docs/relay.md`).

Lifted on 2026-11-02 by Q63: see below.

The Premise holds for the default deployment. By Q63 (2026-11-02, `docs/decisions.md`;
docs/mesh.md, section 4) the relay is a role of podssh itself, so this entry is podssh's work:
the two endpoints of Approach item 1 are served by podssh's relay role (T-169) and by a node's
quick tunnel (T-428), whose node today answers each request that is not a visitor's WebSocket
with 404 (`crates/podssh-relay/src/quick/serve.rs:8`). The entry's Prove was offline already;
what lacked was a live server, which podssh now runs.

What the client does (the research of 2026-11-02 on the client's side): the four probes against
stand-ins; `doctor --stream URL` at a node's quick tunnel or at a relay that the user names; and,
for the default relay, the idle probe alone, on a quiet node socket of the reverse road, which
that relay never cuts for idleness and sends no keepalive. Each line says where it measured,
never "the relay's path" for another host, as a proxy can treat names apart (#74).

The new Approach, in place of the one above:

1. The two endpoints (a response in timed chunks; a body taken in chunks, with the time each
   came) in podssh's relay role and in the quick tunnel's node, with their limits in
   `/relays.json`, so that a cut below them is the path's.
2. The four probes of item 2 above, at the relay that the user names, at a node's quick tunnel
   (`doctor --stream URL`), and, for the idle limit alone, on a quiet node socket of the
   default relay under `doctor --full`.
3. Items 3 and 4 above hold: the table of fingerprints, and the results for T-319's choice.
4. go-httpbin (`/drip`, `POST /anything`), software that podssh did not write, as a second
   server: the response and cap probes give it the same verdicts as podssh's endpoints.
5. What `tcp.ssh.relay.ajam.dev` lacks here is no blocker: a note of docs/relay-operator.md
   (item 6).

The new Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test doctor_stream
```

Offline: the cases of the Prove above, then podssh's relay role and a quick tunnel's node behind
the stand-in edge of T-300 as the servers of the endpoints, then go-httpbin where it is found.
Planted: the chunk times ignored; the buffering test fails. Live, from a GitHub runner:
`podssh doctor --stream` against a quick tunnel of the run and against `podssh relay serve` on
the runner, each line naming its host.

## Done

Drafted 2026-11-03 (`fbda4ad`), merged and built by the main session the same day. The test
against go-httpbin (v2.26.0, built here with Go) found a defect that the draft could not see:
go-httpbin's `/drip` waits 2 s before its first byte by default (`delay`), and the role took 0 for
go-httpbin's default, so the quiet probe measured 8 s there and 6 s at the role. `doctor` asks
`delay=0` of each server now, and the role's default is go-httpbin's 2 s (`drip_of`, its unit test,
the stand-in `scripts/fake_stream.py`, and `docs/relay.md`).

- The role: `GET /v1/probe/drip` and `POST /v1/probe/anything`, go-httpbin's shapes under
  `/v1/probe`, with no token, 16 at once at most, and their limits in `limits.probe` of
  `/relays.json`, the node's own behind a quick tunnel (`crates/podssh-relay/src/serve/probe.rs`);
  `docs/relay.md`, "The relay role's probes".
- `doctor --stream URL` and `--stream-idle SECONDS`: this host, then the section `stream` alone
  (`stream server`, `response`, `request body`, `body cap`, `quiet stream`); with `--full`, the
  section last, at the relay that the user named, or a quiet socket of the default relay's reverse
  road for a pair made and stopped (`crates/podssh-cli/src/doctor/stream/`); the fingerprints in
  `crates/podssh-cli/src/doctor/stream/prints.rs`; the numbers of each probe in `samples` of
  `--json`, for T-319. The manual (`notes_doctor.rs`, the flag rows), `docs/cli.md`.
- The stand-in: `scripts/fake_stream.py`, the probes in `scripts/fake-relay.py` with the modes
  `buffer`, `bodybuffer`, `bodycap:BYTES` and `idle:SECONDS`.

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test doctor_stream
cargo test -p podssh-cli --lib -- doctor::stream doctor::sections
cargo test -p podssh-relay --features serve,quick --lib serve::probe
cargo test -p podssh-relay --features quick,serve,plain-ws --test quick_relay_probe
cargo test -p podssh-cli --lib man::
sh scripts/plant-each.sh --here t325-chunk-times-ignored t325-parts-times-ignored t325-cap-not-doubled t325-quiet-end-ignored
```

- `cargo test -p podssh-cli --test doctor_stream`: 9 passed, go-httpbin among them (on PATH): against
  the stand-in with no fault and against podssh's relay role, each of the four probes names a clean
  path; a held response (`buffer`), a held body (`bodybuffer`), a cap of 1 MiB (`bodycap:1048576`,
  named as nginx's `client_max_body_size`) and a quiet stream ended at 3 s (`idle:3`) are each named;
  go-httpbin gives the response and the cap the role's verdicts, and the body's parts `????`.
- `cargo test -p podssh-cli --lib -- doctor::stream doctor::sections`: 15 passed; `--lib man::`: 40
  passed; `--lib`: 814 passed. `cargo test -p podssh-relay --features serve,quick --lib serve::probe`:
  10 passed (`serve::` 56). `--features quick,serve,plain-ws --test quick_relay_probe`: 3 passed,
  `quick_relay` 4, `quick_relay_quic` 4; the role's other targets each passed.
- `-p podssh-cli --test doctor` 13 (2 ignored), `--test doctor_jobs` 3, `--test flag_table` 9, the
  manual's 21, `--test relay_serve` 14, `--test mcp` 6.
- Planted (`sh scripts/plant-each.sh --here t325-chunk-times-ignored t325-parts-times-ignored
  t325-cap-not-doubled t325-quiet-end-ignored`): 4 caught.
- `cargo clippy` of both crates with `-D warnings`: clean; `cargo fmt --check`: clean after one file
  of the draft was formatted.
- Repaired after the merge, 2026-11-03: a test of the verdicts named the default relay by its literal,
  which `PodUtils/podssh:crates/podssh-relay/tests/default_relay.rs` allows in one place of the sources alone; it
  takes `DEFAULT_RELAY_HOST` now (`--test default_relay`, 1 passed; `--lib doctor::stream`, 12).
- Waits (Q88): the live run from a GitHub runner, `doctor --stream` through a quick tunnel of the
  run and at `podssh relay serve` on the runner, which no workflow runs; T-319's use of the numbers.

# T-326: A cleartext road on port 443, probed after the TLS road fails

**Source:** GitHub #56 (Nemo-010, 2026-10-30).
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Each road starts with TLS. A proxy that tunnels CONNECT but decides by the
SNI or the certificate that it sees could pass a WebSocket upgrade in
cleartext on port 443 where it intercepts TLS. podssh has no such road and
no probe for it.

## Premise

- Read: the relay's token goes in a header, never in the URL
  (`crates/podssh-ws/src/handshake.rs`); in cleartext the header is readable
  by each hop. SSH inside stays encrypted end to end.
- Measured (2026-10-30, in a Claude Code cloud container, through its agent
  proxy): `CONNECT tcp.ssh.relay.ajam.dev:443` got 200, then a cleartext
  `GET /` was reset with no answer, as a hop that expects TLS resets it.
- Not measured: what Cloudflare's edge answers to cleartext on port 443
  from a path with no such proxy (GitHub Actions can measure it).

## Approach

1. A variant of the connection with no TLS in `podssh-ws`; the upgrade is
   the same request over any stream.
2. Tried only after the TLS road failed, and only when the operator has
   ruled on the token in cleartext (Q45); `doctor` names which road on 443
   answered, and tells a refusal by policy (403) from a reset.

## Decision

2026-10-30, the operator (Q45, `docs/decisions.md`): the road is allowed,
tried only after the TLS road failed, with a relay token minted for that
one session and never cached; `doctor` names the road that answered.

2026-11-04, the drafting agent, within Q45:

1. **The session's type.** `RelaySession`'s default stream is now TLS or TCP alone
   (`podssh_ws::url::Stream`, the enum of the URL road's), so that a session of either road goes to
   each caller of `podssh_relay::open` (`ssh`, `proxy`, `pipe`, `cp`, `chat`, `doctor`, the blocking
   facade) unchanged; the three roads that built a default session from TLS (`cloudflare`, `iap`,
   `eice`) and `podssh ping` wrap it. Lost: a second `Opened` of another type (each caller twice); a
   boxed stream behind a trait object (the address of the connection lost, and a second vtable on
   each read and write of each session).
2. **Where the road runs.** In `podssh_relay::open`, after the rounds of the TLS road and before its
   failure returns (the end of `crates/podssh-relay/src/open.rs`), so that it is the relay's last road, before
   the direct road (T-363) and the forwarders (T-370), which send the target to others. Its failures
   are notes alone: the run's failure, its exit code and the forwarders' fallback (Q69) stay the TLS
   road's. Lost: in the CLI's transport after the direct road (`proxy` and `pipe` would need it twice,
   and the blocking facade not at all); its failures as attempts of the failure (a refusal in cleartext
   by the default relay's edge would change the code and the fallback's rule).
3. **Which hosts.** A host whose TLS failed in TLS itself (`podssh_ws::cleartext::tls_failed`: a
   certificate that is not the relay's, a reset or a close in the handshake, or its bound), for the mint
   or the upgrade; the first of each deployment alone, as the hosts of one deployment share their front;
   one at a time, each within 45 s. Lost: each host (a pool of one front repeats one answer, a
   connection each); the first host alone (a list of the user's roles of different owners); a dial's
   failure too (its CONNECT is the same).
4. **The token.** A token of one session that the relay mints in cleartext, `POST /v1/mint?once=1`
   (the query of a pair of one upgrade, T-226), signed by the client's key where the relay asks
   (T-448); the role's form `once1.<expiry-ms>.<nonce>.<mac>`, 5 minutes, spent at its first
   `/connect/` whatever its end, 65536 spent tokens kept to their end and one more refused past them.
   The client takes it only when the answer says `"once": true` with an end within 10 minutes, never
   caches it, and sends no other token in cleartext, `PODSSH_RELAY_TOKEN`'s and the cache's included.
   Lost: a mint over TLS (it fails where TLS fails); the cached token of 72 h (Q45 forbids it); a token
   in the URL (logs); a token taken at the upgrade's success alone (a hop could replay one that met a
   `502`).
5. **The role serves it by default**, on the listener that the user asked for, by the first byte
   (`crates/podssh-relay/src/serve/listener.rs`), and serves only `/health`, the mint of a token of
   one session and `/connect/` with one there; `--cleartext no` serves TLS alone. Lost: off by
   default (a user behind such a proxy would need the role's owner to know first; in cleartext the
   role gives no more than one session for one mint); a second listener for cleartext (Q1: the user
   asks for one).
6. **The switch.** `PODSSH_CLEARTEXT=no` turns off the client's road and the forwarders' `ws://` form;
   another word is said in a line and the road is not tried, as the opener is a library's with no exit
   code. Lost: no switch (a user who refuses each cleartext road has none); a refusal of 78 at each
   command's start (each command twice).
7. **`doctor`.** The line `cleartext` in the section `relay`, after `ipv6`: the first host that
   answered over TLS, else the first host, at its port and at 80 beside 443, one probe after another;
   `ok`, a fact, and `????` when the proxy setting cannot be read; with `--forwarder`, the same line for
   each forwarder's host. Lost: `FAIL` on a reset (a path where TLS answers needs no cleartext); the
   forwarders' hosts with no `--forwarder` (T-509: doctor asks no forwarder unasked).
8. **The forwarders' `ws://` form.** In the fallback, after each built-in forwarder's `wss://` failed:
   a probe of each one's host on the port of its `ws://` form (80), one at a time, 5 s each, then the
   `ws://` form of each that passed, in the same order. Lost: the upgrade with no probe (the target in
   cleartext to a path that carries none); the probes at once (rule 2).
9. **Rule 2 of AGENTS.md.** One outbound connection at a time, through `HTTPS_PROXY` when it is set:
   the mint's connection, then the upgrade's; `doctor`'s probes one after another in its section; the
   forwarders' probes one at a time. The client listens nowhere; the role's listener is the one that the
   user asked for (Q1), and the cleartext road adds none.

## Prove

```sh
cargo test -p podssh-ws --test cleartext_road
```

Against a stand-in proxy that intercepts TLS and passes cleartext, the
session opens on the cleartext road after the TLS road fails; against one
that resets cleartext, `doctor` says so. Planted: the road tried first; the
test fails.

## Correction

2026-11-02 (the drafting agent). Until that day this entry was blocked, and its `## Blocker`
read, moved here as `cargo todo check` refuses a Blocker on an open entry:

> The relay's operator: an endpoint that takes the upgrade in cleartext on
> port 443 (Cloudflare's edge serves TLS there).

Lifted on 2026-11-02 by Q63: see below.

The Premise holds, and so does its "Not measured" (GitHub Actions can measure it). By Q63
(2026-11-02, `docs/decisions.md`; docs/mesh.md, section 4) the relay is a role of podssh itself,
so this entry is podssh's work: the endpoint is podssh's relay role (T-169) on a listener of its
user's, whose front is podssh's own, not Cloudflare's edge. On one port it can tell a TLS
ClientHello from an HTTP request by the first byte, and take the upgrade in cleartext beside
TLS. Q45 holds: a token minted for that one session and never cached; the role mints one that
lives for minutes and is spent at its upgrade, the tokens used once of T-226.

What the client does (the research of 2026-11-02 on the client's side): #56 asks for "one
probe, one line in `doctor`": a CONNECT to a relay's host on 443, a cleartext `GET /health`, and
the answer read as a reset, the edge's refusal, or an answer; the same at port 80. A forwarder
carries no relay token, so Q45's concern does not arise for one: the built-in forwarders can
take a `ws://` form where the probe passed and their `wss://` failed.

The new Approach, in place of the one above:

1. Items 1 and 2 above: the road with no TLS in `podssh-ws`, tried only after the TLS road
   failed, with a token of one session.
2. podssh's relay role takes the upgrade in cleartext on its listener, by the first byte, with
   a token of one session that it mints on request and refuses at a second use.
3. The probe of #56 in `doctor`, at 443 and 80, for the default relay, a relay that the user
   names, and the forwarders' hosts, with its three outcomes named.
4. A `ws://` form of the built-in forwarders, tried last, only where the probe passed.
5. What `tcp.ssh.relay.ajam.dev` lacks here (its edge serves TLS on 443) is no blocker: a note
   of docs/relay-operator.md (item 7).

The new Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test cleartext_road
cargo test -p podssh-relay --test relay_serve_cleartext
```

Offline: through a stand-in proxy that intercepts TLS and passes cleartext, the session opens on
the cleartext road to podssh's relay role after the TLS road failed, OpenSSH's sshd as the
target; its token works once, and a second use is refused; through one that resets cleartext,
`doctor` says so. Planted: the road tried first; the test fails. Live, from a GitHub runner: the
probe's lines for the default relay and the forwarders, and the road to `podssh relay serve` on
the runner.

2026-11-04 (the drafting agent). The Premise holds: the token goes in the `X-Relay-Token` header
of the upgrade, `PodUtils/podssh:crates/podssh-ws/src/handshake.rs:60`, and nowhere else. The Prove above needs
two repairs, and the Prove below takes them:

- `relay_serve_cleartext` is compiled with the feature `serve` alone (`#![cfg(feature = "serve")]`),
  so `cargo test -p podssh-relay --test relay_serve_cleartext` with no feature runs no test and
  passes on nothing; the Prove names `--features serve`, as the gate does.
- "OpenSSH's sshd as the target": at the relay's level the target sends OpenSSH 9.6p1's version
  line, as captured (`relay_serve_cleartext`, as T-253's test does); end to end, `podssh ssh` runs
  a session to the test's own SSH server through the road (`doctor_cleartext`). A run against
  OpenSSH's sshd itself through the road is the live run's.

The Prove, in place of the one above:

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test cleartext_road
cargo test -p podssh-ws --lib cleartext::
cargo test -p podssh-relay --features serve --test relay_serve_cleartext
cargo test -p podssh-relay --features serve --lib serve::
cargo test -p podssh-relay --lib cleartext::
cargo test -p podssh-cli --test doctor_cleartext
cargo test -p podssh-cli --lib -- doctor::cleartext:: forwarder::cleartext:: man::
sh scripts/plant-each.sh --here t326-cleartext-first t326-once-twice t326-long-token-in-cleartext \
  t326-reset-unnamed t326-tls-failure-unread t326-doctor-reset-unnamed
```

## Done

2026-11-04, drafted (DRAFT T-326, `27a97cf`) and merged by the main session:

- The road (`crates/podssh-ws/src/cleartext/mod.rs`, `crates/podssh-relay/src/cleartext.rs`, the end
  of `podssh_relay::open`): after the TLS road failed in TLS itself, a host of each deployment, a token
  of one session minted in cleartext, then the upgrade with it; `Opened::cleartext`, `-v` and the line
  `forward` name it. `RelaySession`'s default stream is TLS or TCP alone.
  `cargo test -p podssh-ws --test cleartext_road`: 4 passed; `--lib`: 169 passed, `cleartext::` 3.
- The role (`crates/podssh-relay/src/serve/listener.rs`, `serve/cleartext.rs`, `serve/tokens.rs`):
  the first byte, the routes of the road, tokens of one session spent at their upgrade; `podssh relay
  serve --cleartext no`. `cargo test -p podssh-relay --features serve --test relay_serve_cleartext`:
  3 passed; `--features serve --lib serve::`: 55 passed; `--lib cleartext::`: 3 passed; each test of
  the crate with `--features serve,plain-ws,quick,pair,grant`: no failure.
- `doctor`'s line `cleartext` and the forwarders' `ws://` form (`crates/podssh-cli/src/doctor/cleartext.rs`,
  `crates/podssh-cli/src/forwarder/cleartext.rs`). `cargo test -p podssh-cli --test doctor_cleartext`:
  4 passed; `--lib`: 823 passed (`doctor::cleartext::` 2, `forwarder::cleartext::` 1); `forwarder_cli`
  16, `doctor` 13, `doctor_tls` 3, `doctor_upgrade` 2, `doctor_ipv6` 3, `doctor_exit` 3, `relay` 12,
  `relay_rank` 6, `relay_serve` 14, `relay_serve_node` 5, `relay_spec` 3, `faults` 1 (12 ignored),
  `ipv6_fallback` 4, `direct_fallback` 4, `ssh_tls_hop` 5: passed. `doctor_jobs` 3, after its filter of a
  host's own line skips the new `cleartext` line of a forwarder's host, as it skips the line `rank`.
- Planted (`sh scripts/plant-each.sh --here t326-cleartext-first t326-once-twice
  t326-long-token-in-cleartext t326-reset-unnamed t326-tls-failure-unread t326-doctor-reset-unnamed`):
  6 caught, each as its EXPECT says.
- Repairs at the merge: a local `opened` of T-563 in `podssh_relay::open` shadowed the draft's
  function of that name (renamed `opened_host`); three `.err().expect(..)` of the tests, which clippy
  refuses, are `let Err(..) = .. else` with the same words, which the plants expect.
- `cargo clippy` of podssh-ws, podssh-relay (`--features serve,plain-ws,quick,pair,grant`) and
  podssh-cli, each `--all-targets -D warnings`: clean; rustfmt: clean.
- Live, 2026-11-04, `podssh doctor --quick` from this cloud container through its proxy: "in
  cleartext, tcp.ssh.relay.ajam.dev:443: reset, with no answer: a hop that expects TLS cuts cleartext;
  tcp.ssh.relay.ajam.dev:80: an answer: the relay's /health, tcp-ssh-relay 2026-10-03-r2; the TLS road
  answered, and podssh needs no cleartext road here".
- Not tested offline: the forwarders' `ws://` form in the fallback end to end (the stand-in proxy of
  the forwarders' tests takes TLS on each tunnel, so no probe passes there); its probe and its forms
  are tested apart.
- Waits (Q88): the live run from a GitHub runner, the probe's lines for the default relay and the
  forwarders' hosts at 443 and 80, what Cloudflare's edge answers to cleartext on 443 from a path with
  no intercepting proxy, and the road to `podssh relay serve` on the runner with OpenSSH's sshd as the
  target.

2026-11-13 (T-771, a draft): `t326-tls-failure-unread` is removed, as `tls_failed` is `pod-ws`'s and `pod-relay`
reads it: `the_tls_road_fails_at_the_proxy_and_the_cleartext_road_carries_the_session` (PodUtils/podcrates,
crates/pod-ws/tests/cleartext_road.rs) holds it, and podssh's `podssh_ssh_opens_its_session_in_cleartext_after_its_tls_failed`
end to end. `t326-reset-unnamed` is planted again in podssh's glue of the probe (`crates/podssh-ws/src/cleartext/mod.rs`),
caught by doctor's test of a path that resets cleartext.

# T-340: On Windows and macOS podssh reads no store of the system, and `UnknownIssuer` comes with no hint

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 5.
**Category:** defect
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh trusts its compiled-in roots, a `podssh-ca.pem` next to the binary and the first bundle at
a Unix path. A proxy that re-terminates TLS with a root that an administrator put in the system's
store (by GPO or MDM) makes each relay connection fail with rustls's `UnknownIssuer`, and no
command says what to do. Four of the eight release binaries are for Windows and macOS.

## Premise

- Read: the system's bundles are Unix paths (`PodUtils/podssh:crates/podssh-ws/src/tls.rs:99-108`), and the
  default roots were the compiled-in Mozilla roots, `podssh-ca.pem` next to the binary and the
  first bundle that reads (`crates/podssh-ws/src/tls.rs` lines 180-200 at `59b67e6`). An explicit
  file (`--ca-file`, `SSL_CERT_FILE`) is used alone and never widened
  (`PodUtils/podssh:crates/podssh-ws/src/tls.rs:35-36`).
- Read: a failed handshake gives rustls's text: `PodUtils/podssh:crates/podssh-ws/src/client.rs:142` says "TLS
  with the relay failed: {why}", and `crates/podssh-ws/src/client.rs` lines 202-203 at `1316e53`
  kept rustls's words. doctor adds a hint for the
  clock's errors only (`crates/podssh-cli/src/doctor/relay_checks.rs` lines 96-105 at `b9e007c`), and its test
  asserts none for `UnknownIssuer` (`:405`).
- Read: the release builds two binaries for macOS and two for Windows
  (`.github/workflows/release.yml:383-399`, `:436-452`).
- Read: `windows-sys` 0.61 is already a dependency of `podssh-relay` on Windows
  (`crates/podssh-relay/Cargo.toml:304-305`), a crate with no C; `rustls-native-certs` 0.8.4,
  `schannel` and `security-framework` are in the lock through other crates
  (`Cargo.lock:6955-6956`).
- Read: one proxy that re-terminates TLS was measured, with its CA in `SSL_CERT_FILE` and in the
  system's store of Linux (`docs/target-environment.md:61-67`).
- Inferred: on macOS, `/etc/ssl/cert.pem` lacks a root that an administrator added to a keychain;
  on Windows, no path of the list exists. No Windows or macOS host behind such a proxy was
  measured.

## Approach

1. One hint, in podssh-ws, for a handshake that failed with `UnknownIssuer` (rustls's
   `CertificateError::UnknownIssuer`, and its text as the fallback): the issuer is not trusted
   here; a proxy that re-signs TLS needs its CA, in `--ca-file FILE` or `SSL_CERT_FILE` (which
   replace the store) or in `podssh-ca.pem` next to the binary (which adds to it). Each command
   gets it with the error's text (`PodUtils/podssh:crates/podssh-ws/src/client.rs:258`,
   `PodUtils/podssh:crates/podssh-ws/src/tls.rs:151`), and doctor too. T-345 adds the clock's errors to the same
   function.
2. Windows: the stores `ROOT` and `CA` of the current user and of the machine, read through
   `windows-sys` (its feature `Win32_Security_Cryptography`: `CertOpenSystemStoreW`,
   `CertEnumCertificatesInStore`), as a source of the default trust after `podssh-ca.pem`; an
   explicit file stays alone. doctor names each store and its count. A store that does not open
   is passed over with a note, never an error.
3. macOS: on a macOS runner, add a root to the System keychain and compare `/etc/ssl/cert.pem`.
   If the file lacks the root, read the keychains through the Security framework's Rust bindings
   (`security-framework`) in the same way.
4. The manual's section on TLS and `docs/architecture.md` give the sources in their order, for
   each system.

## Decision

`windows-sys` won: the workspace builds it already, the call is two functions, and podssh keeps
its own order of sources. `rustls-native-certs` lost: its sources and their order are its own on
each system (Inferred), and on Linux it would read again what podssh reads.

Decision 2, the stores of Windows: `ROOT` of the user and of the machine, as roots. `CA` lost: its
certificates are intermediates, which Windows trusts only through a root, and a process of the
user adds one to the user's `CA` with no prompt, where an addition to the user's `ROOT` asks the
user (Inferred); read as roots, they would widen what Windows trusts. A certificate counts as
Windows counts it for TLS: its usage, from the extension and the store's property
(`CertGetEnhancedKeyUsage`), is all or holds server authentication, it is valid today, and no
`Disallowed` store holds it. Each certificate of `ROOT` lost: it would trust a root that Windows
limits to another usage, or that an administrator distrusted.

Decision 3, macOS: `security-framework` won, as `windows-sys` did: it compiles no C, it is in the
lock, and podssh reads with it only the trust settings of the user and of the administrator,
where an addition goes; the user's decide first, as in the framework. The System domain is
Apple's own roots, which `/etc/ssl/cert.pem` holds (Inferred), beside podssh's compiled-in roots.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib tls
cargo test -p podssh-cli --test proxy
```

A stand-in relay whose certificate no root of podssh signs: `podssh proxy` and `podssh ssh` end
with the hint, which names `--ca-file`. In CI on `windows-2025`: a root added to the user's
`ROOT` store lets a session through a stand-in that it signs, and doctor names the store.
Planted: the match of `UnknownIssuer` removed; the test of the hint fails.

## Correction

Approach item 2 named the stores `ROOT` and `CA`, `CertOpenSystemStoreW`, and a proof with a root
in the user's `ROOT`. Decision 2 reads `ROOT` alone; `CertOpenStore` with the store's place opens
the machine's too, where `CertOpenSystemStoreW` opens the user's only; and CI adds the root to the
machine's `ROOT`, which the user's view of `ROOT` holds too, as an addition to the user's asks its
user in a dialog that a runner cannot answer (Inferred). Approach item 3's experiment is a step
of the same test: on the runner it asserts that no bundle of `SYSTEM_BUNDLES`, `/etc/ssl/cert.pem`
among them, holds the root that the keychain trusts. On GitHub's macOS runners no root can be put in
either domain of trust settings: `security add-trusted-cert -d` asks for the right
`com.apple.trust-settings.admin` in a dialog that no one answers, and granting the right fails as
root too, `security authorizationdb write com.apple.trust-settings.admin allow` giving "NO
(-60005)", errAuthorizationDenied (build runs 41176904479 and 41177809365, `macos-15`). The macOS
step reads both domains with no root of the test in them; the run with a root in a domain needs a
Mac whose administrator answers the dialog, and is not made (Done).

## Done

2026-10-31: done. Done here, items 1, 2, 3 and 4. Windows in CI at `eee611a` (build run 41171716387, the
job `windows`): with the root out of the store, the server that it signs was refused with
`UnknownIssuer`; with the root in the machine's `ROOT` store (`Import-Certificate`), the same
server passed with the default trust, the root coming from the user's view of `ROOT` (340 roots,
339 before; 225 passed over as no root for TLS), no bundle file holding it; doctor said "trust
store 458 anchors: 118 compiled-in roots (webpki-roots 1.0.11 of 2026-10-23) + 340 from the
current user's ROOT store" and named both stores. macOS in CI at `7b402d0` and `1a9aefe` (the job
`macos`, `macos-15`): podssh read both domains of trust settings, "the user's trust settings: 0
root(s); the administrator's trust settings: 0 root(s)", and a server that the test's root signs
was refused; the root could not be put in a domain (the Correction), so the step that wanted it
is now `the system's trust settings, read`: the same control and doctor's line, with no root
added. Not measured: podssh's read of a domain that holds a root, on macOS; the logic that sorts
a store's certificates is the unit test's below, the same on each system:

- `podssh_ws::tls::handshake_hint` and `handshake_failure`: rustls's
  `CertificateError::UnknownIssuer`, found in the `io::Error` by its type and
  by its text as the fallback, gets `UNKNOWN_ISSUER_HINT`, which names
  `--ca-file FILE`, `SSL_CERT_FILE` and `podssh-ca.pem` next to the binary.
  `ConnectError::Tls`, `tls::connect_over` and the query of DNS over HTTPS
  give it, so each command and doctor's relay line say it.
- Tests: the hint by type and by text, none for a wrong name or a reset
  (`cargo test -p podssh-ws --lib tls`, 1 passed); a server whose root is in
  no store gives the hint through `connect_over` with the default trust, and
  through a file of its root it passes (`--test hostname_verification`, 4
  passed); through the stand-in relay with no `--ca-file`, `podssh ssh`,
  `podssh proxy` and `podssh doctor` end with it
  (`cargo test -p podssh-cli --test faults -- --ignored a_relay_whose_issuer`,
  1 passed), and the gate's `scripts/interop-faults.sh` has the same check,
  `faults.issuer`. Planted, the match of `UnknownIssuer` removed: each of the
  three failed.
- `podssh_ws::stores` (`PodUtils/podssh:crates/podssh-ws/src/stores/`): on Windows, `ROOT` of the current user
  and of the machine through crypt32 (`CertOpenStore` read-only, `CertEnumCertificatesInStore`,
  `CertGetEnhancedKeyUsage`, `CertVerifyTimeValidity`), less what a `Disallowed` store holds; on
  macOS, the trust settings of the user and of the administrator through `security-framework`
  3.7 (no C; both already in the lock). `tls::default_roots` adds each store's roots after
  `podssh-ca.pem`; a store that does not open is passed over with its note. doctor's line
  "system stores" names each store with its count, on Windows and macOS only. Tests: the sort
  of a store's certificates (usage, `Disallowed`, a root given by an earlier store) and the
  summary (`cargo test -p podssh-ws --lib stores`, 3 passed; planted, the `Disallowed` check and
  the dedupe each removed: each failed); `cargo clippy -p podssh-ws --all-targets` for
  `x86_64-pc-windows-gnu` and `aarch64-apple-darwin`, `-D warnings`, clean.
- `PodUtils/podssh:crates/podssh-ws/tests/system_store.rs`, which the jobs `windows` and `macos` of
  `.github/workflows/build.yml` run: the test's root written, a server that it signs refused
  with `UnknownIssuer` while no store holds it, then trusted with the default trust once the root
  is in the machine's `ROOT` (`Import-Certificate`) or in the System keychain with the
  administrator's trust (`security add-trusted-cert -d`), no bundle file holding it; doctor offline
  names each store; the root leaves the store in each case. Here, with no store: the control
  passes and the run that wants the root in a store fails.
- The manual's Trust item (now `crates/podssh-cli/src/man/facts/trust.rs`, out of `facts.rs` at
  its 500 lines) and `docs/architecture.md` give the sources in their order on each system and
  the hint.

# T-344: DNS over HTTPS: two operators, one encoding, and no memory of the addresses that worked

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 9.
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

On a host with no working resolver and no proxy, podssh asks DNS over HTTPS of two operators, at
four known addresses, in their own JSON form. A firewall that blocks those addresses, or a change
of that form, leaves `--relay-addr` alone. podssh keeps no address that carried a session.

## Premise

- Read: the resolution goes from an IP literal to the pins, the system's resolver, then DNS over
  HTTPS (`crates/podssh-ws/src/resolve.rs`, lines 1-11 at `927eb24`); with an HTTP proxy none of it runs for the
  target, and TLS always checks the target's name (lines 12-15 at `927eb24`).
- Read: the resolvers are Cloudflare's and Google's, by IP literal, each with its JSON path
  (lines 28-32 at `927eb24`); each query dials port 443 directly (lines 144-163 at `927eb24`),
  with `Accept: application/dns-json` (line 156 at `927eb24`), for A and then AAAA (line 125 at `927eb24`).
- Read: the relay's pool is cached on disk at a mint (`PodUtils/podssh:crates/podssh-relay/src/pool.rs:176-204`);
  nothing caches an address.
- Inferred: RFC 8484 defines the wire form, `application/dns-message`, and no standard defines the
  JSON form; firewalls that block the known addresses of public resolvers are common.

## Approach

1. A cache of addresses: when a session through the relay reached `101`, the address that carried
   it, under its name, in the cache beside the pool, with the time. It is tried after the system's
   resolver fails and before DNS over HTTPS; TLS still checks the name, so a wrong address fails
   the handshake. An old address is still tried, last.
2. A third operator by IP literal, after the four of today (Quad9 is a candidate; Inferred: it
   serves RFC 8484 at `/dns-query`).
3. RFC 8484's wire form beside the JSON form: a GET with `?dns=` and
   `Accept: application/dns-message`, with a small encoder of the query and a decoder of A, AAAA
   and SRV answers in podssh-ws, by hand, and a fuzz target (T-198). The JSON form stays first where an
   operator serves it; the wire form is its fallback, and the only form for an operator with no
   JSON. T-339 takes the SRV answer.
4. doctor names the source of each address it used: a pin, the system, the cache, or DNS over
   HTTPS.

## Decision

A codec by hand won: three record types and a fuzz target. `hickory-proto` lost: a large crate
for so little, and a parser of untrusted bytes that podssh does not fuzz. Both are pure Rust.

Decided in the work (2026-10-31):

- **Where the cache stands in the order.** Its addresses are asked only once the system resolver
  failed, so a host whose resolver works never meets them: those younger than 7 days
  (`podssh_ws::resolve::FRESH`) before DNS over HTTPS, an older one after it, last. A week: the
  relay's names keep their addresses for months (the address that `docs/STATUS.md` measured for
  `--relay-addr` is one that each operator gave on 2026-10-31), and a host that runs podssh once
  a week finds its own still fresh. Lost: the record's TTL (300 s), which would leave nearly each
  run's address old, behind DNS over HTTPS; no window, which would keep a stale address before
  DNS over HTTPS for good.
- **A dial hands over to the next source.** `resolve` gave the addresses of one source; now the
  dialer (`PodUtils/podssh:crates/podssh-ws/src/race.rs`) asks the sources after the cache when none of its
  addresses connects within 4 s (`SOURCE_WAIT`), and DNS over HTTPS ends 4 s before the dial's
  limit when an old address waits. The system resolver's answer, a pin and an IP literal hand
  over to nothing, as before. Lost: the cache's addresses alone, which would put a stale address
  in the place of DNS over HTTPS for a week; a race of the sources, which would open more than
  one connection at once (`AGENTS.md`, rule 2 of section 5).
- **What is kept, and what goes.** The address of a session's `101`, when the dialer reached it
  straight (through a proxy it is the proxy's), for a name that no pin holds, and not this
  host's own; 4 addresses a host and 32 hosts, a time written again after an hour at most. An
  address goes when a host failed at it after its connection opened, as no relay would: TLS
  refused the name, the upgrade broke, or another server answered, as Cloudflare's edge does
  with a valid certificate at an address of another of its sites (`docs/STATUS.md`, the row of
  a wrong `--relay-addr`); the relay's own refusals (a token, the policy, a target that it
  cannot reach) keep it. Lost: forgetting at a TLS failure alone, which would keep such an
  address of Cloudflare's for a week; forgetting at a failure of TCP, which would empty the
  cache in the hour that a network is down, the hour when it is needed next.
- **The JSON form first, the wire form for a miss of its form.** An answer that is not of the
  form asked (a status of 4xx but 429, a body that does not read) goes to the wire form at the
  same address, which then answers the next record type too; a failure of the way (TCP, TLS, no
  answer in time, 429, 5xx) goes to the next resolver, and a status of the resolver's own
  (NXDOMAIN, SERVFAIL) is its answer. Lost: the wire form after each failure, which would double
  the cost of each address that a firewall drops.
- **Quad9 third, its two addresses, in the wire form alone.** Read on 2026-10-31 through
  fetch.web.pkgforge.dev: `https://dns.quad9.net/dns-query` answered RFC 8484's GET in the wire
  form (`PodUtils/podssh:crates/podssh-ws/tests/fixtures/doh/README.md`), and the JSON API's query with
  `400 DoH unable to decode BASE64-URL`; the certificate that `dns.quad9.net` presented (serial
  `0cc33029e45df0257de872a8fccf1731`, read from crt.sh) names 9.9.9.9 and 149.112.112.112 among
  its IP addresses. Its filter of malware's names takes no relay's name.
- **A resolver's connection has 3 s** (`DOH_CONNECT`) of its 5 s: a firewall that drops the four
  addresses of Cloudflare and Google costs 12 s, not 20 s, so Quad9 is asked within a step's
  20 s. Lost: 5 s as before, which would leave Quad9 unasked behind four dropped addresses.
- **The wire form checks the question** of its answer, name and type, case aside: an answer for
  another question is refused. A label holds printable ASCII and no dot, and a pointer goes back
  before its run of labels, so that each walk ends. The JSON form is read as before.
- **The dialer keeps the source of each connection** (`podssh_ws::resolve::dialed`, the last
  32), which `health` reads for doctor's relay lines and the opener for the address to forget.
  Lost: the source in the stream's type, which would change `open_tls` and each of its callers.
- **The system resolver has no bound of its own**, as before: a bound would change which answer
  wins where the resolver is slow; a fresh address of the cache needs no network, so it is
  asked within a step once glibc's resolver gives up (Inferred: 5 s, twice, by default).
- **Files under 500 lines**: the race of addresses moved from `dial.rs` to
  `PodUtils/podssh:crates/podssh-ws/src/race.rs`, doctor's DNS checks from `net.rs` to
  `crates/podssh-cli/src/doctor/names.rs`, and the tests of `resolve.rs` to
  `PodUtils/podssh:crates/podssh-ws/src/resolve/tests.rs`; `podssh_ws::dial::interleave` and `connect_direct` stay
  where their callers find them.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib resolve
cargo test -p podssh-ws --test doh_wire
```

A wire answer captured from each operator (bytes that podssh did not write) decodes to its
addresses; a cached address is tried when the system's resolver and DNS over HTTPS fail; a wrong
cached address fails TLS on the name. Planted: the cache asked before the system's resolver; the
test of the order fails.

## Correction

- Premise, the second item: since T-339, `doh_srv` asks the same resolvers for SRV records
  through the proxy when one is set (`crates/podssh-ws/src/resolve.rs`, lines 224-253 at
  `5877a00`): only the lookup of addresses dials port 443 directly. Both take the wire form now.
- Premise, the Inferred item: Read, RFC 8484 (through fetch.web.pkgforge.dev): a GET with `dns=`
  in base64url with no padding, `application/dns-message`, and the ID 0 that a cache wants
  (sections 4.1 and 6). Approach item 2's Inferred is measured (Decision).
- Prove: at the dialer, the test of a cached address after the system resolver and DNS over
  HTTPS fail takes a name that no resolver can be asked for (with a `+`), so that it needs no
  network; DNS over HTTPS's own failure is the unit test's, with a stand-in for its answer.

The test target `doh_wire`, the tests `resolve` of the library and the fixtures of `tests/fixtures/doh/` of `podssh-ws` moved to `pod-dns` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-dns --all-features` there runs them, with their names. Its plant `t642-length-past-end` moved there too: `PodUtils/podcrates:scripts/plants/dns-length-past-end.plant`; the fuzz target `dns_wire` is in `PodUtils/podcrates:fuzz/`.

## Done

2026-10-31, done: drafted, then merged and measured; the fuzz run waits for T-251 (below).

- `podssh_ws::resolve` asks, in order, an IP literal, the pins, the system resolver, the fresh
  addresses that carried a session, DNS over HTTPS, then the old ones
  (`PodUtils/podssh:crates/podssh-ws/src/resolve/order.rs`); `resolve_from` resumes after a source, and `Found`
  names the source and whether another follows. The dialer races each source's addresses, hands
  over after 4 s when another follows, and keeps the source of each connection
  (`PodUtils/podssh:crates/podssh-ws/src/race.rs`, `PodUtils/podssh:crates/podssh-ws/src/resolve/memory.rs`). The wire form is
  `PodUtils/podssh:crates/podssh-ws/src/resolve/wire.rs`: the query, its base64url, and the decoder of A, AAAA
  and SRV. `DOH_RESOLVERS` gives each resolver's forms, Quad9's two after the four; `doh_ask`
  names the form that answered, and `doh_srv` takes the wire form too.
- `podssh_relay::addresses` keeps `relay-addresses.json` in the cache
  (`crates/podssh-relay/src/addresses.rs`): the opener keeps the address of each session's
  `101`, and forgets one of the cache at which a host failed as no relay would; `pins::apply`
  and the opener give the record to the dialer.
- doctor: a line `cached` with each address, its age and its turn; the line of DNS over HTTPS
  names the form that answered; each relay line names the source of its address, as
  `TCP ADDRESS (SOURCE)` (`crates/podssh-relay/src/health.rs`).
- The manual (THE RELAY's DNS, the cache of FILES, doctor's note), `docs/architecture.md` (the
  way to the relay, three limits), `docs/design.md`, `docs/development.md` (the seeds), and
  `docs/STATUS.md`.
- Bytes that podssh did not write: 15 answers of Cloudflare, Google and Quad9
  (`PodUtils/podssh:crates/podssh-ws/tests/fixtures/doh/`), and RFC 8484's own queries and answer in the unit
  tests. The fuzz target `dns_wire`, seeded by the 15 answers (`scripts/fuzz-seeds.py`).
- Measured at the merge (2026-10-31): `cargo test -p podssh-ws --lib resolve` passed 15 (the
  order with stand-ins, the codec against RFC 8484's examples, the forms and their misses, the
  memory); `--test doh_wire` passed 8 (the 15 answers; each cut refused, no changed byte a panic;
  the system resolver before the cache; a fresh address that does not connect hands over to the
  old one; a wrong address of the cache refused by TLS on the name). Planted, `Source::Cache`
  before `Source::System` in `ORDER`: the two tests of the order in the unit tests and the one of
  `doh_wire` failed. `cargo test -p podssh-relay --lib addresses` passed 4 and `--lib open` 7;
  `--features quick --test quick_tunnel` 7; `cargo test -p podssh-cli --lib doctor` 37 and `--test
  doctor` 13, T-366's case of names and addresses among them, now on `names.rs`. clippy `-D
  warnings` asked for tokio's lock in `doh_wire`, which held std's across an await; rustfmt.
- The fixtures are what the operators send: asked again from this host through its proxy on
  2026-10-31, Cloudflare's A answer was the same 72 bytes, and Google's the same two records in
  the other order (it turns them).
- The sweep of the default relay's name failed on the unit tests of `resolve/tests.rs`, a test
  module in a file of its own, which it read as library code; it now skips a file that its parent
  declares under `#[cfg(test)]`, and planted, the name at the top of `resolve/order.rs` still
  failed it.
- The live run (less than 5 minutes) cannot run on this host: its sandbox answers TLS to any
  address with a certificate for `default.domain`, which podssh refused for each of the six. It
  runs in GitHub Actions, `PodUtils/podssh:.github/workflows/doh-live.yml`, by hand. Its first run (41203490598,
  at `298761e`) found a defect that no test here could: the four of Cloudflare and Google answered
  in each form, and Quad9 answered `HTTP 505`, as it serves HTTP/2 alone (curl through this host's
  proxy: 505 to HTTP/1.1, 200 to HTTP/2). Repaired: a resolver marked `http2` is asked over HTTP/2
  with ALPN `h2` (`PodUtils/podssh:crates/podssh-ws/src/resolve/h2.rs`, h2's client, pure Rust), directly and
  through a proxy. `cargo test -p podssh-ws --test doh_h2` passed 3 against h2's own server behind
  TLS: Quad9's captured answer came whole and decoded, a server of HTTP/1.1 alone was refused before
  a request, an answer over the bound was refused; planted, no ALPN offered, the two that need an
  answer failed. podssh-ws, 254 passed; clippy clean. Its second run (41205878813, at `22d9de6`)
  passed: each of the six resolvers answered `github.com` by its address through verified TLS,
  each in the wire form, Quad9's two over HTTP/2, and a reserved name stopped at the first answer
  (NXDOMAIN).
- Waits for T-251: `dns_wire` for 120 s in `fuzz.yml` (UNVERIFIED).

# T-345: Only `doctor` names the clock when a certificate has expired or is not valid yet

**Source:** the audit of hardcoded assumptions of 2026-10-31, finding 11.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A host whose clock is wrong sees each certificate as expired, or as not valid yet. `doctor` says
that certificates are checked against this host's clock, and gives its reading; `ssh`, `proxy`
and each other command print rustls's words alone. An error should tell what to do
(`docs/architecture.md:351`).

## Premise

- Read: doctor's hint (`crates/podssh-cli/src/doctor/relay_checks.rs` lines 96-105 at `b9e007c`) and its tests
  (`:402-405`).
- Read: the other commands print the error's text: `PodUtils/podssh:crates/podssh-ws/src/client.rs:142` says "TLS
  with the relay failed: {why}"; the TLS of IRC and of the quick tunnel's edge gives the text of
  `PodUtils/podssh:crates/podssh-ws/src/tls.rs:151` (`crates/podssh-relay/src/quick/edge.rs:162-164`).
- Read: rustls 0.23.46 (`Cargo.lock:6905-6906`) has the errors `Expired`, `ExpiredContext`,
  `NotValidYet` and `NotValidYetContext`, and writes the two with a context as "certificate
  expired: verification time" and "certificate not valid yet: verification time" (its
  `src/error.rs`, read in cargo's registry); doctor's match of the text ("expired", "not valid
  yet") holds for both.
- Read: the expiry of a cached token is read against the local clock, and a token that the relay
  refuses is minted again once (`PodUtils/podssh:crates/podssh-relay/src/cache.rs:99`;
  `PodUtils/podssh:crates/podssh-relay/src/open.rs:389-401`): that case needs no hint.

## Approach

1. The function of T-340 in podssh-ws (this entry makes it, if it comes first): a handshake that
   failed with one of the four time errors (their text as the fallback) gets the clock's hint,
   with this host's clock in UTC, in doctor's words.
2. Each place where podssh-ws makes the text of a TLS error uses it: `ConnectError::Tls`
   (`PodUtils/podssh:crates/podssh-ws/src/client.rs:258`), `tls::connect_over` (`PodUtils/podssh:crates/podssh-ws/src/tls.rs:151`)
   and the query of DNS over HTTPS (`PodUtils/podssh:crates/podssh-ws/src/resolve.rs:180-183`). doctor's `clock_hint`
   calls it, so that the words are the same.
3. Tests through a stand-in relay with an expired certificate: `podssh ssh`, `podssh proxy` and
   `podssh cp` each name the clock and its reading.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib tls
cargo test -p podssh-cli --test proxy
```

A stand-in relay with a certificate that ended a day ago: the error of each command names this
host's clock. Planted: the match of `ExpiredContext` removed; the test with rustls's error with a
context fails.

## Correction

Approach item 3 and the Prove named `--test proxy` for a stand-in relay with an expired
certificate: the stand-in relay with its own CA is the fault harness's (`--test faults`, and
`scripts/interop-faults.sh` in the gate), where T-340's test of an unknown issuer is; the new
test is there, beside it. doctor's date is podssh-ws's now (`podssh_ws::clock`), which doctor's
words and each command's share, so item 2's "doctor's `clock_hint` calls it" holds by its words.

## Done

2026-10-31: each command names this host's clock when a certificate has expired or is not valid
yet. `podssh_ws::tls::handshake_hint` gives, beside T-340's hint of an unknown issuer, the clock's
words for rustls's `Expired`, `ExpiredContext`, `NotValidYet` and `NotValidYetContext`, by type
and by text; `ConnectError::Tls`, `tls::connect_over` and the query of DNS over HTTPS take it
through `handshake_failure`, as they took T-340's. `podssh_ws::clock` holds the words and the
IMF-fixdate that doctor wrote before (doctor's `clock.rs` takes them from there), and doctor adds
its own only to a text that does not hold them.

- Through the fault harness's stand-in relay, with a leaf that its CA signed and that ended a day
  before it began (`openssl x509 -days -1`): `podssh ssh` said "TLS with the relay failed:
  invalid peer certificate: Expired; certificates are checked against this host's clock, which
  reads Sat, 31 Oct 2026 07:47:07 GMT", and `podssh proxy` and `podssh cp` say the same
  (`cargo test -p podssh-cli --test faults -- --ignored a_relay_whose_certificate`, 1 passed;
  with T-340's of the issuer, 2 passed). Planted, the clock's branch taken away: that test and
  the unit test failed.
- Unit tests: the four errors by type and one by text get the words, a name mismatch none
  (`cargo test -p podssh-ws --lib tls`); the date and the words of a given clock
  (`podssh_ws::clock::tests`); podssh-ws 231 passed in 33 binaries; doctor 33, `--test doctor`
  12, `--test proxy` 9; clippy `-D warnings` and rustfmt clean.
- The gate: `scripts/interop-faults.sh` makes the expired leaf, starts a stand-in with it and
  checks `faults.clock`; `scripts/interop-baseline.txt` holds it, and the floor of `faults` is
  39 (`cargo todo interop`: 617 ids of 44 harnesses meet the baseline). Its run is CI's.
- `docs/architecture.md` and the manual's Trust item say it.
- 2026-10-31, after the close: the gate's step `release` failed at 925c94b (build run
  41185627815): the build image's OpenSSL 3.5.9 refuses `x509 -days -1` ("Error: end date before
  start date"), where this host's 3.0.13 took it, and as that leaf was a step of the chain of
  certificates, faults.certs, faults.standins and faults.clock failed. The leaf is now made by
  `openssl ca` with `-startdate 20200101000000Z -enddate 20200102000000Z`, in a step of its own,
  so that its failure is faults.clock's alone, with names relative to the certificates'
  directory, as OpenSSL reads a path in its config with escapes; the fault harness of the Rust
  tests makes it the same way, when a cell asks for it. Measured: in an Alpine 3.24.3 container,
  OpenSSL 3.5.9, the recipe made a leaf that `openssl verify` calls expired, and the old command
  gave the CI's error; here, the script's changed part made each certificate and started each
  stand-in, and with `openssl ca` planted to fail, each other certificate and stand-in still;
  `--test faults -- --ignored a_relay_whose_certificate`, 1 passed.
- 2026-10-31, the gate's step `release` at 91c62c8 (build run 41188615860): the leaf of 2020
  was made and its stand-in started, and podssh said "invalid peer certificate: certificate
  expired: verification time ..., but certificate is not valid after ...; certificates are checked
  against this host's clock, which reads Sat, 31 Oct 2026 09:31:41 GMT", which is right; but
  faults.clock looked for "Expired", rustls's word for a leaf that ends before it begins, and failed.
  It now takes either of rustls's two words after "invalid peer certificate", and a refusal that
  names the host `relay-expired.test` does not match. And `cargo todo interop` found the new file
  a harness that the baseline did not name, as it printed `faults.certs`: it prints no id now and
  sets `FAULT_CERTS`, which `interop-faults.sh` says, and the baseline names it a support file;
  `cargo todo interop`, 617 ids of 44 harnesses, and `--test interop`, 11 passed.


# T-366: `doctor` asks the proxy for an address as well as for names, and says which of the two it takes

**Source:** GitHub #74 (Nemo-010, 2026-10-31).
**Category:** feature
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Each CONNECT of `doctor` names a host, as each road of the release binaries does. A proxy that
allows listed names only and a proxy that takes any public address give those probes the same
answers. A road that must ask for an address works through the second only: an address that the
user gives to `--direct`, WARP's endpoint (T-352), and Tor's first hops (T-353), which the
consensus names by their addresses (Inferred). So `doctor` cannot say which of those roads this
host has.

## Premise

- Read: through a proxy, `doctor` asks for the relay's host and for `github.com` on ports 443 and
  22, each by name (`crates/podssh-cli/src/doctor/net.rs:19-22`, `:205-274`), and
  `crates/podssh-cli/src/doctor/net.rs:142` says "podssh asks it to CONNECT by name, so no DNS is
  needed".
- Read: the dialer gives a proxy the relay's name and never an address, and a pin of the relay's
  name to an address that is not the loopback keeps the name for the proxy
  (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:6-9`, `:124-130`); a CONNECT names the host as it was given
  (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:255-264`). So no road of the release binaries asks a proxy for an address, but `--direct`,
  `pipe tcp:` and a target of `-R`, each to an address that the user gives.
- Read: with no proxy, `doctor` reaches addresses already: DNS over HTTPS to the resolvers'
  address literals (`crates/podssh-cli/src/doctor/net.rs:334-405`;
  `crates/podssh-ws/src/resolve.rs:29-36`), each checked by TLS for its address
  (`PodUtils/podssh:crates/podssh-ws/src/resolve.rs:173-183`).
- Read: the proxy of the measured sandbox gave `200` for public names on ports 443, 80 and 8443,
  and `403 not a public host` for private and metadata addresses
  (`docs/target-environment.md:21`); no public address literal was asked. The box's proxy
  resolves each name and checks its addresses, so it takes a public literal as it takes a name
  (`scripts/box/proxy.py:189-197`).
- Read: the study of carriers takes it as Inferred that a proxy which allows listed names only
  refuses WARP's address literal (`docs/carriers.md:85-93`).
- Read: a test of `doctor` counts the lines whose check is `CONNECT`, and wants three
  (`crates/podssh-cli/tests/doctor.rs:345-372`).

## Approach

1. Through a proxy, one more probe: a CONNECT to the first address of `DOH_RESOLVERS` on port 443,
   sampled as the other probes are (T-324), then the TLS handshake of that resolver for its
   address, so that a `200` that carries nothing is named, as T-317 names it for port 22. The
   probe has a check name of its own, not `CONNECT`, so the three `CONNECT` lines and their test
   stay as they are.
2. Its line gives the proxy's answer as the proxy gave it: a `403` with its reason, a `407`, a
   `502`, or a loss, which T-324 counts.
3. One line names the case: names and addresses; names only (a road that asks for an address
   cannot leave here); addresses only (the relay's name is refused here, and a road by address
   can leave); neither. With no proxy, the same line comes from `direct TCP` and DNS over HTTPS.
4. `--json` gives the probe and the case (T-049).
5. `scripts/box/proxy.py` gets a mode that takes names only and one that takes addresses only.
6. The manual's note of `doctor`, and the item of WARP in `docs/carriers.md`: the probe that
   measures the case, with the date and the host of each measurement.

## Decision

- The address is the first of `DOH_RESOLVERS`: podssh depends on it already, it is public and
  long lived, and it serves TLS on port 443 with a certificate for its address. Lost: an address
  of `github.com`, which a cage cannot resolve and a proxy resolves only for itself; an address
  compiled in for this probe alone, one more fact to keep.
- P3, not P2: no road of the release binaries asks a proxy for an address (Premise). The fact
  serves `--direct` to an address, and the roads of T-352 and T-353, which wait for Q52.
- A road to the relay by its address, where a proxy refuses names and takes addresses, is not in
  this entry: #74 does not ask for it, and no host of that kind was measured.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test doctor
cargo test -p podssh-cli --lib doctor::net
```

Three stand-in proxies on the loopback: one takes names and refuses each address literal with
`403 not on the allowlist`, one takes literals and refuses names, one takes both. The line of the
case names each of the three, and the three `CONNECT` lines stay. Planted: the probe sent by name;
the case "names only" is not found, and its test fails. In the box, with its proxy in each mode:
the same. Live, behind the agent proxy of a cloud session (a host that a session may measure): the
probe's line and the case, in `docs/STATUS.md`.

## Done

2026-10-31: `doctor/address.rs`: through a proxy, the line `IP CONNECT` asks for the first resolver
of DNS over HTTPS by its address on port 443, sampled nine times as the other probes are, then does
its TLS for that address on the first connection that opened; the line `egress takes` names the
case, which with no proxy comes of `direct TCP` and of DNS over HTTPS; `--json` gives both, the
probe with its samples. `scripts/box/proxy.py` takes `--take names|addresses|both`. `cargo test -p
podssh-cli --test doctor` passed 13: through three stand-in proxies, of names only (literals
refused with `403 not on the allowlist`), of addresses only and of both, each piping what it takes
on port 443 to a TLS server of the test's own for the resolver's address, the line of the case
named each, and the three `CONNECT` lines stayed; `--json` gave both checks. Planted, the probe
sent by name with its TLS for the address: the names-only proxy took it, and the test failed. `cargo
test -p podssh-cli --lib doctor::` passed 35; clippy clean. Live, on this cloud session's host
behind its agent proxy: `IP CONNECT` 1.1.1.1:443, the CONNECT taken and its TLS reset; `egress
takes` names only. The manual's note of doctor, `docs/cli.md` and WARP's item of
`docs/carriers.md` say it. The box's run, with its proxy in each mode, waits for the checks of the
release (T-251), as each run in a container does.

# T-377: The keys of podssh's own AEAD ciphers outlive their use, since chacha20poly1305 0.11

**Source:** T-355's reading of chacha20poly1305 0.11 for the fork (#67), 2026-10-31: the fork's
`ts_noise` warns that 0.11 makes the zeroize of a key a feature.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The TLS provider of podssh-ws keeps each session's AEAD key in a cipher of RustCrypto. When the
session ends, the key stays in the freed memory, where a dump of the process, or a later bug
that reads freed memory, finds it; x25519-dalek's secrets are wiped for this reason. T-333 moved
podssh to chacha20poly1305 0.11, which wipes its key only with a feature that podssh does not
turn on, where 0.10 always did. AES-GCM and the block cipher of QUIC's header protection never
wiped theirs.

## Premise

- Read: the root `Cargo.toml` asked for `chacha20poly1305` 0.11 with `alloc` alone, `aes-gcm`
  0.11 with `aes` and `alloc`, and `aes` 0.9 with no feature, where x25519-dalek takes `zeroize`
  with the reason (`Cargo.toml` lines 141-149 at `3218fc6`).
- Read, in cargo's registry: chacha20poly1305 0.10.1 wipes its key in the `Drop` of
  `ChaChaPoly1305` and implements `ZeroizeOnDrop` with no condition; 0.11.0 does both only under
  `#[cfg(feature = "zeroize")]`, a feature that also turns on `chacha20/zeroize`. aes-gcm 0.10.3 and 0.11.1 implement `ZeroizeOnDrop` only with their
  optional `zeroize`, and aes 0.9.3 wipes its key schedule only with its optional `zeroize`.
- Read: podssh-ws makes the ciphers of TLS from a session's key
  (`PodUtils/podssh:crates/podssh-ws/src/crypto/aead.rs:79-85`) and those of QUIC
  (`PodUtils/podssh:crates/podssh-ws/src/crypto/quic.rs:67`).

## Approach

1. The root `Cargo.toml`: `zeroize` for chacha20poly1305, aes-gcm and aes, with the reason beside
   x25519-dalek's.
2. A test of podssh-ws that each cipher type it holds (ChaCha20-Poly1305, AES-128-GCM,
   AES-256-GCM, AES-128 and AES-256) implements `ZeroizeOnDrop`, as the fork's `ts_noise` checks
   its own: it fails to compile when a feature is gone.
3. `cargo deny` (zeroize is already in the tree), STATUS.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib crypto
cargo test -p podssh-ws
```

The test compiles and passes; planted, `zeroize` taken from chacha20poly1305 alone, it fails to
compile and names `ZeroizeOnDrop`.

## Done

2026-10-31: the root `Cargo.toml` turns on `zeroize` for chacha20poly1305, aes-gcm and aes, with
the reason beside x25519-dalek's; the lock adds zeroize to chacha20poly1305's dependencies, and
`fuzz/Cargo.lock` follows (with base64 0.23, which 1a9aefe left at 0.22 there).

- `crypto::tests::each_cipher_wipes_its_key_when_dropped` in podssh-ws asks `ZeroizeOnDrop` of
  ChaCha20-Poly1305, AES-128-GCM, AES-256-GCM, AES-128 and AES-256: 1 passed. Planted,
  chacha20poly1305 without `zeroize`: the test does not compile, "the trait `ZeroizeOnDrop` is
  not implemented for `ChaChaPoly1305<...>`".
- `cargo test --locked -p podssh-ws -p podssh-relay`, 452 passed in 81 binaries; the live
  handshakes with the relay (`--test live_handshake`), 6 passed; clippy `-D warnings` and rustfmt
  clean for podssh-ws.

# T-413: The test of DoH over HTTP/2 failed in CI: two equal bounds raced

**Source:** CI's job `gate (libs)` at `abf1322` (run 41300580735, 2026-11-01), which changed nothing
of podssh-ws: `an_answer_comes_over_http2` failed with `Elapsed`, after 10.05 s.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A test that fails at random keeps the gate red at commits that did not touch its code, and hides
the next real failure.

## Premise

- Read: the test's server sent its answer, then drove the connection until the client went, for
  10 s at most, and only then gave back what it was asked; the test waited for that with its own
  bound of 10 s, which started later (`PodUtils/podssh:crates/podssh-ws/tests/doh_h2.rs`, at `abf1322`). When the
  server does not see the client go, the two bounds race, and the test's lost by a hair in CI.
- Measured here: 60 runs, and 30 more under four busy loops, each in about 0.1 s, none failed; the
  client aborts its connection's task after its answer (`get` in
  `PodUtils/podssh:crates/podssh-ws/src/resolve/h2.rs`), so the server sees its end at once here. Why it did not in
  CI's run is not known.

## Approach

The server gives back what it was asked as soon as it answered, on a channel of its own; its wait
for the client's end has its own bound and its own verdict, which the test reads with a bound twice
as long, so that no two bounds race. A client that keeps its connection open fails the test by
name.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test doh_h2
```

## Correction

The test target `doh_h2` of `podssh-ws` moved to `pod-dns` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-dns --all-features` there runs them, with their names.

## Done

2026-11-01: the test is deterministic, and names a client that does not end its connection.

- `PodUtils/podssh:crates/podssh-ws/tests/doh_h2.rs`: `Served` gives `asked` (a oneshot, sent once the answer went)
  and `ended` (whether the client ended the connection within 10 s of the answer); the test waits
  for the second with a bound of 20 s, so the server's bound decides.
- `cargo test -p podssh-ws --test doh_h2`: 3 passed, in 0.05 s. Planted, a client that keeps a
  handle of its connection after its answer: the test failed, "the client left its HTTP/2
  connection open 10 s after its answer". The gate's next runs say whether CI's case was the
  client's.

# T-418: The test of DoH over HTTP/2 spun on h2's repeated error, and the client tore its socket

**Source:** CI's job `gate (libs)` at `7855981` (run 41329018777, 2026-11-01), the commit of
`v1.0.0-beta.4`'s version, which changed nothing of podssh-ws: `an_answer_comes_over_http2` failed,
"the client left its HTTP/2 connection open 10 s after its answer"; T-413's repair did not hold.
With it, `doh-live.yml` at the same commit (run 41329049296): 9.9.9.9 alone gave "no connection
within 3 s" a moment after the same address answered in the wire form.
**Category:** defect
**Milestone:** none
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A test that fails at random keeps the gate red at the commit of a beta, which may not be tagged
until the gate is green on it; and a live check that fails on one lost connection says nothing of
the resolver.

## Premise

- Read: the test's server drives its connection after its answer with
  `while connection.accept().await.is_some() {}` (`PodUtils/podssh:crates/podssh-ws/tests/doh_h2.rs`, at
  `7855981`). h2's server (0.4.20, `src/proto/connection.rs`, `handle_poll2_result`) ends the
  connection at a read's `UnexpectedEof` only when its own buffer is empty; any other error of the
  socket, a reset among them, it returns, and returns again at the next call, as it does an error of
  its own shutdown on a socket that the client closed. The loop spins on `Some(Err(_))` until its
  bound.
- Read: the client aborts the task that drives its connection once it has its answer
  (`get` in `PodUtils/podssh:crates/podssh-ws/src/resolve/h2.rs`), so its socket closes with no GOAWAY and no TLS
  close_notify: a reset, where data waited unread, or an end that rustls calls an error.
- Measured here: 60 runs alone and 120 under 24 at once, all passed; with the client changed to end
  its connection itself and the old loop, 8 of 40 failed as CI's run did. With a trace of the
  server's reads: the client's GOAWAY came (17 bytes), then `accept` gave `None` or
  `Some(Err("broken pipe"))`, the server's own close on the client's gone socket.
- Read: `doh_lookup_with` with one resolver has no next one, and `get_direct` connects within 3 s
  (`DOH_CONNECT`, `crates/podssh-ws/src/resolve.rs`); `live_doh.rs` asked each resolver alone once.

## Approach

1. The client lets h2 end its connection: once the request's handles are gone, h2 sends GOAWAY and
   shuts TLS down with close_notify. The end runs in the background, bounded by 2 s, then aborted,
   so that the answer waits for nothing and no caller's bound can lose it.
2. The test's server stops at an error as at the end, and its TLS stream notes a read that failed:
   the test fails when the client tore its socket, with no GOAWAY before it, which the old abort
   always does, and not at random.
3. `live_doh.rs` asks a resolver alone twice at most: a resolver that fails each time is still the
   fallback that never works.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test doh_h2
cargo test -p podssh-ws
cargo clippy -p podssh-ws --all-targets -- -D warnings
```

The test 40 times alone and 144 times 24 at once; planted, the old abort; `doh-live.yml`.

## Correction

The test target `doh_h2` of `podssh-ws` moved to `pod-dns` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-dns --all-features` there runs them, with their names.

## Done

2026-11-01:

- `PodUtils/podssh:crates/podssh-ws/src/resolve/h2.rs`: `get` no longer aborts its connection's task; a task of its
  own waits for h2's end (GOAWAY, then close_notify) for 2 s (`CLOSE`), then aborts it.
- `PodUtils/podssh:crates/podssh-ws/tests/doh_h2.rs`: the server stops at `Some(Err(_))`; `Watched` wraps its TLS
  stream and notes a read that failed; the test fails by name, "the client tore its socket, with no
  GOAWAY".
- `PodUtils/podssh:crates/podssh-ws/tests/live_doh.rs`: each resolver alone, and each in the wire form, is asked
  twice at most (`TRIES`), each attempt printed.
- `cargo test -p podssh-ws --test doh_h2`: 3 passed; `an_answer_comes_over_http2` 40 times alone
  and 144 times 24 at once: none failed. Planted, the old abort at once: 48 of 48 failed, "the
  client tore its socket, with no GOAWAY". `cargo test -p podssh-ws`: each passed; clippy
  `-D warnings` and rustfmt clean.
- `doh-live.yml` at `5ae713a` (run 41333616391): 4 passed, each resolver at its first attempt.

# T-405: DoH asks by an address, which a proxy that refuses addresses refuses

**Source:** the operator, 2026-11-01: the study of Azathothas/cfrs (T-398's Source); its finding
C11 (cfrs's GitHub #9 and #21: a sandbox's proxy refuses CONNECT to an IP literal).
**Category:** defect
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Through a proxy that allows names alone, each DoH request of podssh fails, and the quick tunnel
falls back to the edge's fixed names after a wasted attempt; other lookups of DoH fail the same way.

## Premise

- Read: `doh_srv` dials each resolver by its address through the proxy
  (`crates/podssh-ws/src/resolve.rs:184`).

## Approach

Through a proxy, ask each resolver by its name first (`cloudflare-dns.com`, `dns.google`), then by
its address. A mode of `scripts/box/proxy.py` that refuses an IP literal tests it.

## Decision

- **The names**, read on 2026-11-01 through domain.web.pkgforge.dev (`/tls/HOST`, the handshake
  and the chain, and `/certs/` of Certificate Transparency): `dns.google` and `dns.google.com`
  are both in the certificate that each presented (with `*.dns.google.com`, `8888.google`), and
  `dns.google.com/resolve` answered the JSON form; `dns.quad9.net` and `dns9.quad9.net` are both
  in Quad9's certificate (serial `0cc33029e45df0257de872a8fccf1731`, the one that T-344 read for
  its addresses); `cloudflare-dns.com` is in Cloudflare's logged certificates, and
  `https://cloudflare-dns.com/dns-query` answered the SRV question in the JSON form. Cloudflare's
  two addresses share `cloudflare-dns.com`. Lost: `one.one.one.one` for 1.0.0.1, which the
  service could not read (it refuses a host that Cloudflare fronts), so it is not proven.
- **Each name once a lookup**: Cloudflare's second address does not ask its name again. Lost: a
  name of its own for each address, which no read proves for Cloudflare.
- **The address after the name, for a failure of the way** (the proxy refused, TLS, a status of
  429 or 5xx): a proxy that takes addresses alone refuses the name at once, and the address
  passes; **the next resolver for the resolver's own status** (SERVFAIL), which it gives by
  either. Lost: the next resolver after a failed name, which would never ask an address through
  a proxy of addresses alone.
- **The name only through a proxy**, by the dialer's own choice (`no_proxy` too): with none, a
  name would need the resolver that DNS over HTTPS stands in for. Lost: the name everywhere.
- **The box's mode exists** (see the Correction): the tests in podssh-ws use a stand-in of it in
  Rust, a proxy that refuses an address literal with its words; the live run uses the box's.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib resolve::
cargo test -p podssh-ws --test doh_names
```

Live, in GitHub Actions (`PodUtils/podssh:.github/workflows/doh-live.yml`, by hand): the edge's SRV record through
`scripts/box/proxy.py --take names`, whose log shows a resolver's name taken. Planted: `hosts`
that gives the address alone: `doh_names` fails, the proxy having been asked the address and
refused it.

## Correction

- Read: the box's proxy has the mode already: `--take names` refuses an address literal with
  `403 not on the allowlist` (T-366; `scripts/box/proxy.py:18-21`, `:111-113`). This entry uses
  it, and adds none.
- Read: no other lookup of DNS over HTTPS goes through a proxy. `doh_lookup` dials each
  resolver's address directly (`PodUtils/podssh:crates/podssh-ws/src/resolve.rs:154`), as the source of the
  resolver's order (`PodUtils/podssh:crates/podssh-ws/src/resolve/order.rs:124`), which the dialer runs only
  with no proxy (`PodUtils/podssh:crates/podssh-ws/src/dial.rs:235`, `:239`; `PodUtils/podssh:crates/podssh-ws/src/race.rs:51`);
  doctor's line asks `doh_ask`, the same direct way
  (`crates/podssh-cli/src/doctor/names.rs:108`). So "other lookups of DoH fail the same way" does
  not hold: the change is `doh_srv`'s alone.

The test target `doh_names` and the tests `resolve::` of the library of `podssh-ws` moved to `pod-dns` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-dns --all-features` there runs them, with their names. The live test `live_doh` and its workflow `doh-live.yml` leave podssh: pod-dns runs `cargo test -p pod-dns --test live_doh -- --ignored`.

## Done

2026-11-01: drafted in a worktree (branch `worktree-agent-a6aea62e1b3910649`), merged, built and
run the same day; at the merge a test's temporaries are bound before the lookup that borrows them.

- `crates/podssh-ws/src/resolve.rs`: `Doh` has the `name` of each resolver; `doh_srv` asks, for
  each resolver, the hosts of `Doh::hosts`: through a proxy its name first, then its address,
  each name once a lookup; with none, its address alone, as before. A failure of the way goes to
  the address, the resolver's own status to the next resolver. `doh_srv_with` takes the
  resolvers and the trust, for the tests; `h2::get_via` asks the proxy for a name too.
- `resolve::tests::through_a_proxy_a_resolver_is_asked_by_its_name_first`: the order of the
  eleven hosts, the address alone with no proxy, each name a name for TLS.
  `cargo test -p podssh-ws --lib resolve::`: 17 passed.
- `PodUtils/podssh:crates/podssh-ws/tests/doh_names.rs`, against a stand-in proxy of names alone (403 to an
  address literal, as the box's `--take names`) and h2's server with Quad9's SRV answer:
  `a_proxy_of_names_alone_carries_the_question_by_the_resolver_s_name` (the records, the proxy
  asked the name alone) and `the_address_follows_a_name_refused_and_a_name_is_asked_once`.
  `cargo test -p podssh-ws --test doh_names`: 2 passed. Planted, `hosts` of the address alone:
  both failed. `cargo test -p podssh-ws`: 366 passed; clippy `-D warnings`: clean.
- Live: `the_edge_s_record_comes_through_a_proxy_of_names_alone` in
  `PodUtils/podssh:crates/podssh-ws/tests/live_doh.rs`, which `PodUtils/podssh:.github/workflows/doh-live.yml` runs through
  `scripts/box/proxy.py --take names`, with the check that the proxy took a resolver's name: at
  `87645d1` (run 41298470792), the edge's SRV record (`region1` and `region2.v2.argotunnel.com`,
  port 7844) came through the proxy of names alone, which logged `200 CONNECT
  cloudflare-dns.com:443`; the job's three other live tests of DoH passed too.
- `docs/design.md` (the edge's SRV record) and `docs/STATUS.md` (the row of DNS over HTTPS).

# T-487: `doctor` says once that each TLS handshake was reset, and tells a reset from a timeout

**Source:** GitHub #99 (Nemo-010, 2026-11-02), with `podssh 1.0.0 (35a0d19d)` in a sandbox whose
egress resets TLS for the names that it does not list (the reporter's measurement: `github.com`,
`cloudflare.com`, `pypi.org` and `registry.npmjs.org` complete a handshake;
`tcp.ssh.relay.ajam.dev`, `example.com` and `www.google.com` are reset; a ClientHello with no SNI
is reset everywhere). Distinct from GitHub #74 (T-366), which is about a proxy.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

On a host whose egress allows TLS to listed names alone, each relay host and each resolver of DNS
over HTTPS fails with `Connection reset by peer`, each on a FAIL line of its own: 14 of them, and
no diagnosis. The fact is one sentence: this host resets TLS for each name that it does not list,
so each road through the relay's name stays closed until that name is listed. A reset tells this
from a path that drops packets, which times out, and the report does not say which of the two it
met.

## Premise

- Read: each relay host gets a line of its own (`crates/podssh-cli/src/doctor/relay_checks.rs:53-75`),
  and DNS over HTTPS one line with each resolver's error
  (`crates/podssh-cli/src/doctor/names.rs:147`); the end of the report gives the counts alone
  (`crates/podssh-cli/src/doctor/report.rs:133-155`).
- Read: a failed handshake reaches `doctor` as text: `ConnectError::Tls` holds a String
  (`crates/podssh-ws/src/client.rs` line 115 at `38f424c`), and `HealthError::Connect` the
  error's text (`crates/podssh-relay/src/health.rs` line 69 at `38f424c`). The kind of the I/O
  error, a reset or a timeout, is then in the system's words alone, which differ on Windows (os
  error 10054).
- Read: with no proxy, `doctor` reaches `github.com` by TCP on port 22 alone
  (`crates/podssh-cli/src/doctor/net.rs:166-190`, `:296-322`), and makes TLS only where a road
  needs it: each relay host, each resolver by its address, each DERP server
  (`crates/podssh-cli/src/doctor/derp.rs:16-54`) and, in a build with iroh, n0's relays
  (`crates/podssh-cli/src/doctor/iroh.rs:1-6`). Each failure is a line of its own, and no
  handshake is made with a name that no road needs, as a reference. Through a proxy, `doctor` asks
  for `github.com` on port 443 by CONNECT, with no TLS
  (`crates/podssh-cli/src/doctor/net.rs` lines 198-243 at `38f424c`), and a reference probe is
  `ok` with what it met
  (`crates/podssh-cli/src/doctor/net.rs:262-267`).
- Read: T-366 tells a proxy that takes names from one that takes addresses
  (`crates/podssh-cli/src/doctor/address.rs:1-9`); it does not look at TLS with no proxy, nor at
  the name of the handshake, which is this case.

## Approach

1. The kind of each failure: the dial and the TLS of `podssh-ws` keep the `std::io::ErrorKind` of
   the error that ended them (reset, refused, timed out, closed with nothing, other) beside their
   words, and `podssh_relay::health` gives it back; `doctor` reads the kind, never the words.
2. One more probe in the section `egress`, with no proxy: TLS with `github.com` on port 443 by its
   name, its certificate checked, as a reference, `ok` with what it met (a handshake, a reset, a
   timeout), as the reference probes of CONNECT are.
3. After the counts, a diagnosis where the probes show a case, one line each, and in `--json` as
   `diagnosis` (`kind`, `detail`, `evidence`):
   - each TLS handshake of a road (the relay hosts, the resolvers, the DERP servers, n0's relays)
     was reset, and that of `github.com` completed: this host resets TLS for the names that it
     does not list; `github.com` is on the list and the relay's name is not; each road through the
     relay's name is closed until it is listed, or a road through a listed name serves
     (`--forwarder`, `--via`, a relay of the user's own). Its evidence names each name whose
     handshake completed, the reference's and a road's;
   - each was reset, that of `github.com` too: this host resets each TLS handshake on port 443;
   - each timed out: the path drops each handshake on port 443 and resets none, as a firewall
     that drops does, not one that lists names;
   - the same cases through a proxy, by its answers to CONNECT and the TLS after them.
   A diagnosis adds no count.
4. The notes of `doctor`, `docs/cli.md`, `docs/target-environment.md` (the case of an egress that
   lists names) and `docs/STATUS.md`.

## Decision

- After the counts, not above the failures: each line goes out as its check ends
  (`crates/podssh-cli/src/doctor/mod.rs:452-456`), so a line about them all comes once they are
  known. Holding each line back until the end lost: a check of a minute would look like a hang.
- One reference name, `github.com`, which `doctor` uses already
  (`crates/podssh-cli/src/doctor/net.rs:19-22`). A list of names that an allowlist often holds
  (`pypi.org`, `registry.npmjs.org`) lost: it guesses at an allowlist, and adds connections to a
  check that must stay short.
- A ClientHello with no SNI is not probed: no road of podssh sends one but to an address (the
  resolvers'), which their line covers.
- A diagnosis counts as nothing: the same fact told twice does not grow the count of FAIL.
- The kind is a type of `podssh-ws`, `Cut` (reset, refused, timed out, closed with nothing,
  other), read from the `std::io::ErrorKind`: `ConnectError::Tls` holds a `TlsFailure`, its words
  and its cut, and `DialError::Connect` its cut beside its words; `HealthError::Connect` keeps the
  `ConnectError` whole, whose text is the line's. A refusal of the handshake itself (a
  certificate, a name, kind `InvalidData`) has no cut, as it says nothing of the path. Lost: the
  kind's word inside the String, which a reader would parse again, as the words are parsed now.
- A close with nothing before the ServerHello reads as a reset, as a reset does: a proxy that
  carries the far end's RST closes its client's connection, which then sees an end with nothing.
- Through a proxy, the reference rides the first stream that the proxy took for the CONNECT probe
  of `github.com:443`, so it opens no connection; with no proxy it is one dial of its own. The
  cases through a proxy (item 3) need the TLS after the CONNECT, which the probe of names lacked.
- The text gives `diagnosis: DETAIL` on a line of its own after the counts, with no label, so the
  counts' line and the labels of the check lines stay as their readers read them; `--json` gives
  `diagnosis`, a list, empty when none, in schema 1, as a key added to the object.
- The case of a list of names asks each relay host reset, no road timed out and the reference
  completed; a DERP server whose name is listed may complete, and is evidence. Lost: each road
  reset, which a listed DERP server, the case's own evidence, would never meet.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib                 # the kind of a reset and of a timeout, kept
cargo test -p podssh-cli --lib doctor::
cargo test -p podssh-cli --test doctor
cargo test -p podssh-cli --test doctor_tls
```

Stand-ins on the loopback, named by `--relay-host` and `--relay-addr`: one that resets each
connection after the ClientHello for the relay's name and completes TLS for the reference (a TLS
server of the test's own, with the reference pinned to it): each relay line FAIL, and the
diagnosis of a list of names; one that resets each: the second case; one that takes the
ClientHello and never answers: the third. In CI's job `windows`, the same kinds from os error
10054. Planted (new, t487-reset-as-timeout): a reset read as a timeout; the test of the first case
fails.

## Correction

2026-11-03, the draft:

- The stand-ins are reached through a stand-in proxy on the loopback
  (`crates/podssh-cli/tests/doctor_tls.rs`), which plays the egress behind it, not by
  `--relay-addr`: a pin gives an address and no port, so the reference `github.com:443` cannot
  reach a server of the test's own on a port of the loopback, and with no proxy the egress asks
  the public resolvers of DNS over HTTPS, which a test must not reach. So the Prove's stand-ins
  test the cases through a proxy (item 3, its last case); the cases with no proxy, the same
  function with the words of this host, are held by the unit tests of `doctor::diagnosis`, and the
  kinds by the unit tests of `podssh_ws::cut` on a far end in memory.
- The diagnosis counts the handshakes whose kind podssh keeps: each relay host's `/health`, each
  DERP server's probe, and the reference. The resolvers of DNS over HTTPS answer through
  `podssh_ws::resolve::doh_ask`, whose errors are words (its file, `crates/podssh-ws/src/resolve.rs`,
  is near 500 lines), and n0's relays through `podssh_iroh::relays::ping`, in a build with iroh;
  their lines stay as they are, and keeping their kinds is work for an entry of its own, which the
  main session files when it merges this draft.
- `doctor`'s samples read a refusal from the cut of `DialError::Connect`, no longer from the word
  "refused" in its detail (`crates/podssh-cli/src/doctor/samples.rs`), as item 1 says.

## Done

2026-11-03, drafted by an agent and merged here; the results are the merge's. The Premise holds
at the cited lines, read at `38f424c`.

- `PodUtils/podssh:crates/podssh-ws/src/cut.rs` (new): `Cut` and `Cut::of`, `TlsFailure` (its words, its cut)
  and `TlsFailure::of`, `DialError::cut` and `ConnectError::cut`. Unit tests: each kind (Windows'
  10054 on Windows), a certificate's refusal with no cut, and `tls_over` against a far end in
  memory that resets after the ClientHello, closes with nothing, or stays silent to the bound.
  `crates/podssh-ws/src/lib.rs`: the module, and `Cut` and `TlsFailure` at the root.
- `crates/podssh-ws/src/client.rs`: `ConnectError::Tls(TlsFailure)`; `crates/podssh-ws/src/tls_wrap.rs`
  keeps the cut. `crates/podssh-ws/src/dial.rs`: `DialError::Connect` has `cut`, which
  `PodUtils/podssh:crates/podssh-ws/src/race.rs` (the last attempt's kind, and a source's wait as a timeout) and
  `crates/podssh-ws/src/plain.rs` fill. `PodUtils/podssh:crates/podssh-ws/tests/doh_wire.rs` reads the words of a
  `TlsFailure`.
- `crates/podssh-relay/src/health.rs`: `HealthError::Connect(ConnectError)`.
  `PodUtils/podcrates:crates/pod-derp/src/servers.rs`: `Missed` and `probe_kept`, which `probe` wraps.
  `crates/podssh-relay/src/serve/reverse/carrier.rs` and the test of `crates/podssh-relay/src/open.rs`:
  a `DialError::Connect` with no cut.
- `crates/podssh-cli/src/doctor/diagnosis.rs` (new): `Met`, `Of`, `Handshake`, `met`, the
  reference handshake (`TLS reference`, in the section `egress`), and `diagnose`, the three cases
  and none; `crates/podssh-cli/src/doctor/diagnosis_tests.rs` (new): what each end met, each
  case, the runs with none, and the line after the counts and `--json`'s `diagnosis`.
- `crates/podssh-cli/src/doctor/mod.rs`: the report keeps the handshakes, prints each diagnosis
  after the counts, and gives `diagnosis` in `--json`; `crates/podssh-cli/src/doctor/parts.rs`:
  a part's handshakes. `crates/podssh-cli/src/doctor/relay_checks.rs` and
  `crates/podssh-cli/src/doctor/derp.rs` record each handshake; `crates/podssh-cli/src/doctor/net.rs`
  runs the reference, through a proxy on the CONNECT probe's first stream to `github.com:443`.
  `crates/podssh-cli/src/doctor/samples.rs`: a refusal by its cut, and a unit test.
  `crates/podssh-cli/src/ping/relay.rs` and the test of `crates/podssh-cli/src/node_target.rs`:
  the new shapes.
- The manual: the note `DOCTOR_DIAGNOSIS` of `crates/podssh-cli/src/man/notes_doctor.rs`, which
  `crates/podssh-cli/src/man/notes.rs` takes, with `diagnosis` in the note of `--json`.
- `crates/podssh-cli/tests/doctor_tls.rs` (new): a stand-in proxy of names, of resets and of
  drops, a TLS server of the test's own for `github.com`; the three cases.
- `docs/cli.md` (doctor's rules, `--json`), `docs/target-environment.md` (an egress that lists
  names, with no proxy) and a row of `docs/STATUS.md`.
- `scripts/plants/t487-reset-as-timeout.patch` and `.plant`: a reset read as a timeout.
- Results, at the merge: `cargo test -p podssh-ws --lib`: 164 passed (`cut` 4); `cargo test -p
  podssh-ws --test doh_wire`: 8; `cargo test -p podssh-relay --lib` with its features: 220;
  `cargo test -p podssh-cli --lib doctor::`: 53; `--test doctor`: 13; `--test doctor_tls`: 3;
  `--lib node_target` 1 and `--lib man::` 37; the lib 746; the same kinds in CI's job `windows`:
  the gate at the push. `cargo check --workspace --all-targets`, and clippy with `-D warnings` on
  the workspace and on `podssh-cli` with each of `iroh`, `tor`, `warp` and `ts`, and on
  `podssh-relay` with `plain-ws` and its other features: clean. Planted (`sh
  scripts/plant-each.sh --here t487-reset-as-timeout`): caught. The resolvers of DNS over HTTPS and
  n0's relays, which the Correction leaves out of the diagnosis, are T-604.

# T-604: `doctor`'s diagnosis of the TLS handshakes counts no resolver of DNS over HTTPS and no relay of n0's

**Source:** T-487's Correction (2026-11-03, merged at its commit): the diagnosis reads the kind
of each cut that podssh keeps, and two roads of `doctor` keep words alone.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

On a host whose egress resets TLS to each name but a few, the diagnosis counts the relay's hosts,
DERP's servers and the reference, and leaves out the resolvers of DNS over HTTPS and n0's iroh
relays, whose failures are words: their lines say what failed, and the diagnosis is weaker than
it could be by what they saw.

## Premise

- Read: `crates/podssh-ws/src/resolve.rs`, `doh_ask` gives its errors as text, and the file is
  near the limit of 500 lines.
- Read: `podssh_iroh::relays::ping`, in a build with `iroh`, gives words too.

## Approach

1. `doh_ask` keeps the `Cut` of its failure (`podssh_ws::cut`), in a file of its own beside
   `resolve.rs`; n0's ping keeps its kind the same way.
2. The diagnosis counts them as it counts the relay's hosts.

## Decision

- A resolver's handshake counts beside the reference only when the reference went with no proxy:
  a resolver goes straight to its address, and through a proxy its way is not the reference's.
  Lost: counting it always, which mixes two ways out in one case.
- A resolver that timed out does not stop the case `tls-names`: it is asked by its address with no
  name, so its silence says nothing of a list of names, and an egress of names may drop what names
  nothing. n0's relays go by their names, as the relay hosts do, and their timeouts count. Lost:
  the rule of the other roads for the resolvers too, which would hide the case on such an egress.
- A resolver that answered once (an answer of another form, a status) completed a handshake, so a
  later cut of its asking is not kept. Lost: the last cut, which would count a resolver that
  passed as reset.

## Prove

```sh
cargo test -p podssh-cli --lib doctor::diagnosis
cargo test -p podssh-cli --test doctor_tls
```

A resolver that a stand-in proxy resets is counted in `tls-names`; planted, its kind dropped: the
test fails.

## Correction

2026-11-03: `doctor` asks the resolvers of DNS over HTTPS only with no proxy
(`crates/podssh-cli/src/doctor/names.rs:26`, `direct`), straight at their addresses
on port 443, so no stand-in proxy reaches them and `doctor_tls`, whose egresses are a proxy's,
cannot count one. A stand-in resolver on the loopback at a port of its own proves the cut where
it is kept (`PodUtils/podssh:crates/podssh-ws/src/resolve/tests/cuts.rs`), and the diagnosis's own test counts the
resolvers and n0's relays as roads. `resolve.rs` had 478 lines: the asking of one resolver moved to
`PodUtils/podssh:crates/podssh-ws/src/resolve/direct.rs`, which keeps its cut.

## Done

2026-11-03.

- `PodUtils/podssh:crates/podssh-ws/src/cut.rs`: `Missed`, the words of a failure and its cut; the resolver's
  asking (`resolve/direct.rs`, `doh_ask_kept`), the TLS of the resolvers over HTTP/2
  (`resolve/h2.rs`, `get_over_kept`) and n0's `/ping` (`podssh-iroh`'s `relays::ping_kept`) keep
  it; `doh_ask` and `ping` give the same words as before.
- `doctor`: each resolver that `DNS over HTTPS` asked and each relay of n0's (a build with iroh)
  is a handshake of the diagnosis (`Of::Doh`, `Of::Iroh`), as the relay hosts and DERP servers are.
- `cargo test -p podssh-ws --lib resolve`: 19 passed, two new: a stand-in that resets the
  ClientHello is a reset over HTTP/1.1 and over HTTP/2, a close a close, silence a timeout, a port
  with nothing a refusal. Planted, the cut dropped (`cut = ended` made `None`): both failed, "http2
  false: 127.0.0.1: TLS: Connection reset by peer". `cargo test -p podssh-cli --lib doctor::`: 54
  passed, one new (`the_resolvers_and_n0_s_relays_are_counted_as_roads`); `--test doctor_tls`: 3
  passed. Clippy `--all-targets -D warnings` on podssh-ws, podssh-warp, podssh-iroh and
  podssh-cli, and on podssh-cli's lib with `--features iroh`: clean.

# T-642: TLS sends each name in the clear: no Encrypted Client Hello from the name's HTTPS record

**Source:** GitHub #140 (Nemo-010, 2026-11-04); the operator's ruling Q100.
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

Each handshake of podssh puts its server's name in the clear, which an allowlist of names or an
inspecting middlebox reads before the session moves. Encrypted Client Hello hides it, with a list that
the name's own `HTTPS` record publishes; podssh reads no such record and has no HPKE to use one.

## Premise

Read at `2042200`:

- The resolver's answer is addresses: `PodUtils/podssh:crates/podssh-ws/src/resolve.rs:246-247` reads one type for each
  call, `AAAA` or `A`; an `HTTPS` record (type 65) is never asked.
- Behind a proxy no resolver runs: `crates/podssh-ws/src/resolve.rs:12` says "With an HTTP proxy none of
  this runs for the target", and DNS over HTTPS is the fifth step, after the system's resolver
  (`crates/podssh-ws/src/resolve.rs:11`). So the issue's "ride the query that the name already causes"
  holds for few runs: in the target host, behind its proxy, no query is made at all.
- TLS has podssh's own provider and no other: `Cargo.toml:81` says "default-features = false and NO
  crypto provider feature."; its parts (`PodUtils/podssh:crates/podssh-ws/src/crypto/`) hold no HPKE, which rustls's ECH
  needs, and aws-lc's is C, which `podssh-ws` may not hold (rule 4 of `AGENTS.md`).
- The resolvers are compiled in (`crates/podssh-ws/src/resolve.rs:93`), and are asked through the proxy
  (T-405).

## Approach

1. HPKE in podssh's provider, pure Rust (DHKEM X25519 with HKDF-SHA256, AES-128-GCM and
   ChaCha20-Poly1305), checked against RFC 9180's vectors.
2. A reader of the `HTTPS` record's `ech` parameter beside `parse_answer`, over the JSON and the wire
   forms, with each length checked; a cache of each name's list for its TTL (30 s at least, 300 s when
   none), and of a miss for 30 s.
3. With ECH asked for, the record is read before the session's connection, through the same resolvers;
   the handshake carries the list; a server's retry configs replace it once; a refusal with none goes
   on with a plain hello and cools the name for 5 minutes; `doctor` says whether a name's ECH was used.
4. `PODSSH_ECH=yes|no` and `-o ECH`, the manual and `docs/architecture.md`.

## Decision

2026-11-04 (the drafting agent of the triage). For the operator to confirm (Q86): ECH when the user asks
for it, with the read of the record before the session's connection, at most once for each name and
TTL, as a new exception of rule 2 of `AGENTS.md` beside Q96 and Q97. Lost: ECH by default, which would
add a query to a public resolver before each session to a new name, where podssh behind a proxy asks
none; ECH only where the resolver road runs anyway, which in the target host is never.

2026-11-05 (the drafting agent), within that call:

- The switch is `PODSSH_ECH` and the settings file's `ECH`, below the variable, both `yes`, `no` or
  `strict`, not `-o ECH`: `-o` takes the keywords of `ssh_config` (`crates/podssh-cli/src/ssh/keywords.rs`),
  which a file of OpenSSH's shares and where OpenSSH stops at a keyword that it does not know; and ECH is
  a matter of each TLS connection of each command (`proxy`, `pipe`, `cp`, a mint), not of `ssh` alone.
  `pins::apply`, where each command that reaches the relay starts, sets the process's mode; a bad word
  of either is 78 before anything connects. Lost: `-o ECH` (above); the variable alone, which a user who
  wants ECH on each run keeps in a profile where the settings file is podssh's own place.
- `strict` beside `yes`, as the issue's "fallback is off": no plain hello to a name that was to be
  sealed, for a user who would rather fail than name the host; it does not turn the cleartext road off,
  which `PODSSH_CLEARTEXT=no` does, and the manual says so. Lost: `yes` alone, where a refusal by a hop
  that strips ECH sends the name anyway.
- Any failure of a sealed hello after its TCP opened goes on with one plain hello and cools the name for
  5 minutes, not only a refusal with no retry configs: a TLS 1.2 interceptor (a sealed hello offers TLS
  1.3 alone), a reset by a hop that strips ECH, or no answer within 10 s (`SEALED_WAIT`, less than a
  step's 20 s, so that a hop that drops sealed hellos leaves the plain hello its time). Rule 7 of
  `AGENTS.md`. A dial that failed is the dial's error, with no plain hello, which would meet the same.
  Lost: a plain hello after the refusal alone, where any other failure of a sealed hello ends the
  connection that a plain hello would have made.
- Each connection of `podssh-ws` that opens TLS by a name goes through the same road
  (`client::open_tls`, and the HTTP/2 road's own with its ALPN), so the relay host's name is hidden in
  its mint, its session and its `/health` alike. Not a hop of `ssh+tls://` (`tls_over` on a stream that
  is open already: a retry needs a new connection), nor a caller's own configuration
  (`Trust::caller`), which cannot be made again with a list, nor an address or a name of one label.
- The read is the SRV records' road (`doh_srv`): the resolvers in their order, JSON first then the wire
  form, by the resolver's name through a proxy, 4 s at most (`READ_WITHIN`); its HTTPS requests take a
  plain hello of their own, so that the read of a resolver's name never waits on a read. A list is kept
  for its TTL, 30 s at least, 300 s with none, and a day at most (a long-lived node reads it again); a
  name with no list, or a failed read, 30 s; one read of a name at a time, so a run that opens its
  sessions at once asks once (the issue's "no single-flight"); each map 256 names at most. Lost: no
  ceiling, where a node keeps a list that its server rotated, each connection then paying a retry.
- The retry configs replace the list for 300 s and end the name's cool-down: rustls returns them only
  after it checked the server's certificate for the list's public name.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib crypto
cargo test -p podssh-ws --lib resolve
cargo test -p podssh-ws --lib ech
cargo test -p podssh-ws --test ech_handshake
cargo test -p podssh-cli --lib doctor::ech
cargo test -p podssh-cli --lib settings
cargo test -p podssh-cli --lib man::
python scripts/check-repo.py
```

HPKE against RFC 9180's vectors; the reader against `HTTPS` records captured from a public resolver
(a name of Cloudflare's that publishes `ech`), a parameter with no bytes, and a record cut short; the
cache with an injected clock (a TTL of 5 s served 30 s, one query for two cold lookups, a refused name
left 5 minutes, a retry config served at once); a handshake with a test server that takes no ECH (see
the Correction): the outer hello names the public name alone, the sealed part opens with the list's
key to a hello that names the host, the refusal goes on with one plain hello, `strict` sends none.
Planted: the TTL's floor left out, and its test fails; the nonce's sequence number left out of HPKE,
and the vectors' test fails; the road's configuration with no list, and the handshake's test fails; a
parameter's length past the record's end taken, and the test of a record cut short fails.

## Correction

2026-11-05 (the drafting agent), read at `f45993d`: each line of the Premise holds, and three facts are
added.

- **What ECH hides from a proxy.** Through `HTTPS_PROXY` the CONNECT names the host
  (`crates/podssh-ws/src/resolve.rs:12` says "With an HTTP proxy none of this runs for the target"),
  and a SOCKS5 proxy gets the name too: ECH hides the name from what reads hellos beyond the proxy, never
  from the proxy itself, so an allowlist of names in the host's own proxy reads it as before. The
  manual, `docs/cli.md` and `SECURITY.md` say so.
- **HPKE needs no new crate and no fork.** rustls 0.23.46's ECH client takes any `Hpke` through a
  public trait (`rustls/rustls:rustls/src/crypto/hpke.rs`), so podssh's provider implements it with the
  crates that it holds already (x25519-dalek, hkdf, sha2, aes-gcm, chacha20poly1305); `Cargo.lock`
  holds no HPKE crate (hpke-rs and its RustCrypto backend are not in the tree). The suite's own types
  (`HpkeKem`, `HpkeAead`, `HpkeSymmetricCipherSuite`) are named under `rustls::internal` alone, which
  rustls calls no stable interface: an update of rustls may move them, and the build then says where.
- **No test server can hold an ECH key in the process.** rustls 0.23.46 has no ECH server
  (`rustls/rustls:rustls/src/server/` holds no `encrypted_client_hello`), so the handshake of the Prove
  is with a server that takes no ECH, as most servers are: it shows the refusal's road and the sealed
  hello's contents (opened by the test with the list's key), and the acceptance is measured live only
  (the Done).

The test target `ech_handshake` of `podssh-ws` moved to `pod-tls` of PodUtils/podcrates when podssh took the crate: `cargo test -p pod-tls --all-features` there runs it, with its name. Its plants `t642-hello-unsealed`, `t642-nonce-unsequenced`, `t642-ttl-floor` moved there too: `PodUtils/podcrates:scripts/plants/tls-hello-unsealed.plant`, `PodUtils/podcrates:scripts/plants/tls-nonce-unsequenced.plant`, `PodUtils/podcrates:scripts/plants/tls-ttl-floor.plant`.

## Done

2026-11-05, merged from its draft (`313a7e6`).

- `PodUtils/podssh:crates/podssh-ws/src/crypto/hpke.rs`: HPKE's base mode of RFC 9180 as rustls's `Hpke`,
  DHKEM(X25519, HKDF-SHA256) with HKDF-SHA256, and AES-128-GCM or ChaCha20-Poly1305 (`SUITES`, in
  that order), an all-zero Diffie-Hellman refused, each secret in `Zeroizing`, the ephemeral key from
  the provider's `OsRandom`; `hpke_tests.rs` holds it to the RFC's A.1.1 and A.2.1 (each key pair from
  its `ikm`, the KEM's shared secret, the key and the base nonce, and the six listed messages, sealed
  at sequence numbers 0 to 256 and opened again), read from the RFC's text (fetched through the
  services of web.pkgforge.dev and parsed by a script, so no byte was typed by hand), and rustls's
  interface (a changed byte, AAD, info or key refused; two seals, two ephemeral keys).
- `PodUtils/podssh:crates/podssh-ws/src/resolve/https.rs`: the reader of a name's `HTTPS` record (type 65) for its
  `ech`, from the JSON API's presentation form and RFC 3597's generic form, and from the wire form
  (`wire.rs` keeps each record's TTL now, `records_kept`), each length checked, the keys in increasing
  order, the ECHConfigList's own lengths, 4096 bytes at most, the record of the lowest priority; and
  `doh_https`, the read through the resolvers. `https_tests.rs` reads the answers captured on
  2026-11-05 from Cloudflare's (JSON and wire) and Google's (JSON) resolvers for
  `crypto.cloudflare.com` (the two forms agree; rustls takes the list with podssh's suites and finds
  none with no suite), a parameter with no bytes, each cut of the answer and of the parameter, a list in
  base64 cut short, an alias, no record, NXDOMAIN, the generic form, keys out of order or twice, a
  compressed target, and two priorities. The fuzz target `dns_wire` reaches the reader.
- `PodUtils/podssh:crates/podssh-ws/src/ech/`: the mode (`PODSSH_ECH`, `set_mode`), the cache on an injected clock
  (`cache.rs`, `cache_tests.rs`: the TTL's floor, its ceiling, a miss and a failed read kept 30 s, a
  refused name left 5 minutes, the retry configs served at once, two lookups at once one read, the
  maps bounded), the configuration of a sealed hello kept for each trust, name, list and ALPN
  (`config.rs`), the road (`road.rs`, `road_tests.rs`: rustls's refusal with retry configs gives the
  captured list back byte for byte, with none or another failure a refusal in words), and each name's
  last outcome for `doctor` (`tests.rs`). `client::open_tls` and the HTTP/2 road's dial go through it;
  with the mode off, the connection is made as before.
- `PodUtils/podssh:crates/podssh-ws/tests/ech_handshake.rs`: a server of rustls's on the loopback that takes no ECH and
  keeps each ClientHello: the sealed hello names the public name and not the host, its sealed part
  opens with the list's key (podssh's HPKE, with the AAD and the info that rustls's ECH made) to a hello
  that names the host, the refusal goes on with one plain hello and then the name goes plain at once;
  `strict` sends one sealed hello and no plain one; a name with no list goes plain, and `strict` sends
  nothing to it.
- The CLI: `ECH` in the settings file (`settings_tests.rs`: the first value wins, a bad word names its
  line), `pins::apply` sets the mode (78 for a bad word), and `doctor`'s line `ech` in the section relay
  (`crates/podssh-cli/src/doctor/ech.rs`, with a test of each verdict). The manual (`PODSSH_ECH` in
  ENVIRONMENT, the trust's item, the settings file in FILES, the note of the line `ech`), `docs/cli.md`,
  `docs/architecture.md` (TLS, rule 3, the two tables of limits) and `SECURITY.md`. `AGENTS.md`'s rule 2
  is left to the operator's confirmation of Q86.
- Planted (`scripts/plants/`): `t642-ttl-floor` (the floor left out), `t642-nonce-unsequenced` (HPKE's
  nonce without the sequence number), `t642-hello-unsealed` (the road's configuration with no list),
  `t642-length-past-end` (a parameter's length past the record's end taken).
- `python scripts/check-repo.py`: ok. `cargo test -p podssh-ws --lib -- hpke https ech`: 33 passed
  (`crypto`, `resolve` and `ech` among them); `--test ech_handshake`: 3 passed. `cargo test -p
  podssh-cli --lib doctor::ech`, `--lib settings` and `--lib man::`: passed. The crates whole at the
  merge onto T-638: podssh-ws 521 passed; the CLI 1,960; the relay crate with each serve feature,
  934; 0 failed. Clippy `--all-targets -D warnings` on podssh-ws and podssh-cli: clean after one
  unused import of a test was dropped; rustfmt clean. The four plants: 4 caught. The fuzz target's
  build waits for `fuzz.yml`'s next run. Live, a sealed hello that a server opens (`PODSSH_ECH=yes
  podssh doctor`, and a GET of `crypto.cloudflare.com` that rustls's `ech_status` calls accepted):
  not run, as no server of ECH is among the test targets of `AGENTS.md` (section 4); ECH is off by
  default, so it waits for the operator's answer to Q86 with its target.
- After the merge, the gate's step `iroh` failed: `pkarr_lookup`'s test thread overflowed its stack,
  as `ech::open` held the sealed road's future (the read of a record, the sealed hello and its
  fallbacks) on the stack of each dial, ECH asked or not. The sealed road is boxed; podssh-iroh with
  `test-relay`: 63 passed, the CLI's `iroh_road` passed.

# T-719: `podssh link`: the held link of the node agent

**Source:** PodUtils/podcrates#35, cfb's ask A-C-08 (COORD-014, PodUtils/podcrates#38)
**Category:** feature
**Milestone:** M10
**Priority:** P1
**Effort:** M
**Status:** blocked

## Problem

cfb's node agent keeps one WebSocket to a cfb server that is not a podssh relay: pings, reconnect with
jitter, resume by sequence with a replay window, a CONNECT proxy, a private CA, upgrade headers from files,
and a local Unix socket of frames. podssh has the roads and the layer, and no command that holds such a link.

## Premise

- Read: the commands do not include `link` (`crates/podssh-cli/src/dispatch.rs:172-258` lists them, and
  AGENTS.md section 1 names none).
- Read: the layer is podssh's own wire with a relay's resume (`crates/podssh-relay/src/session/`); the
  contract of the held link is podcrates T-110 (`pod-session`) and the wire document T-120.
- Read: the headers from files are T-718; the pings are T-712's offer where the server gives one.

## Approach

1. `podssh link URL --socket PATH [--ping SECS] [--replay-bytes N] [--header-file NAME=FILE] [--header-cmd
   NAME=CMD] [--ca-file F]`: hold the WebSocket, reconnect with jitter, resume by sequence, serve each frame
   on the Unix socket `PATH`. `--header-cmd` runs a program that the user names (rule 3 allows it).
2. The socket is a listener that the user asked for, after a probe (rule 2). On a host that allows no bind,
   `link` reads and writes frames on stdio.
3. The library is `pod-session`; the command stays in podssh. No credential in argv or logs.
4. Exit codes: 0 on a stop, 77 on a refusal, 78 on a bad setting, 69 when the server is gone past a deadline.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test link
```

New test: against a stand-in server that drops 3 % of the frames and cuts the socket each 2 s, 10 000 frames
cross with none lost or repeated, in order.

## Blocker

PodUtils/podcrates T-110 (`pod-session`) and T-120 (the wire document) must be released and taken. Unblocked
when a podcrates tag has `pod-session` with the held link.

# T-755: A Dev Tunnels forward road: `direct-tcpip` to a port of a Microsoft Dev Tunnels host, through its relay on 443

**Source:** GitHub #215 (Nemo-010, 2026-11-12).
**Category:** feature
**Milestone:** none
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

A host whose only way out is TCP 443 and whose only reachable relay is a Microsoft Dev Tunnels endpoint has no road:
podssh reaches no SSH server through a Dev Tunnels relay. The relay is a forward path: the client opens a
`direct-tcpip` channel to a port of the tunnel's host, over the relay's WebSocket and an SSH session of its own.

## Premise

- The issue asks to use a crate `pod-devtunnel` for the management API, the relay's WebSocket, the SSH `none` session
  and the `direct-tcpip` channel, and not to copy the protocol into podssh. No such crate exists: neither at the tag
  that podssh pins (`v0.32.0`, `032e86f`) nor on podcrates' `main` (`978c040`, 2026-11-12), whose `crates/` has no
  `pod-devtunnel`.
- `docs/decisions.md` (Rule Q3): the code of a protocol that podssh, podnet and podvm share goes to podcrates.

## Approach

1. podcrates makes `pod-devtunnel` (asked as a COORD issue): the management API (the tunnel by name or id, its
   connect token), the relay's WebSocket and subprotocol, the client's SSH session with no user authentication, and a
   `direct-tcpip` channel as an `AsyncRead + AsyncWrite`, each failure named (management, WebSocket, SSH, channel,
   reconnect), with a bounded reconnect that takes a fresh connect token.
2. podssh's part, once a tag has it: a module `devtunnel/` of `podssh-relay` behind a feature `devtunnel`, off by
   default; the road in the selection as `devtunnel://TUNNEL` (or `--devtunnel TUNNEL`), the port from the SSH
   target; the token from a private file or the settings' secrets, never in argv, a log line, the journal or
   `--json`; a row of `podssh doctor` that names the stage of a failure. TCP alone.

## Decision

- The road is a destination, `devtunnel://[user@]TUNNEL[:PORT]`, a road of a provider's own tunnel beside `iap://`,
  `warp://`, `tor://` and `upterm://` (`crates/podssh-cli/src/ssh/cloud.rs`): the tunnel names the host, as a VM's name
  does, and `-p` gives the port. Lost: a flag `--devtunnel TUNNEL` of `ssh`'s road, as `--turn`, which takes the
  target's host as a name for `known_hosts` alone and needs a row in each table of the verbs of `ssh`'s road; a
  destination says what it reaches.
- The user's token comes from the private file that `PODSSH_DEVTUNNEL_TOKEN_FILE` names, as `PODSSH_IAP_TOKEN_FILE`
  does for `iap://`, read by `podssh_relay::cache::read_private`. Lost: a flag `--devtunnel-token-file FILE` of
  `ssh`'s road (rows in each verb's table for one road of a feature that is off by default; the variable can be set
  in the settings of a shell or a unit); the token in a variable or in argv (a process list and logs show them).
- The file holds one line `SCHEME TOKEN` (`github`, `aad`, `bearer`), as `Authorization` takes it. Lost: a bare token
  read as `github` (an AAD token would then be refused by the API with no cause named); a second variable for the
  scheme (two settings for one secret).
- `PODSSH_DEVTUNNEL_API` names another base of the management API, which `pod_devtunnel::Base::parse` takes:
  `https://`, or `http://` to the loopback for a test. Lost: no variable (no test of the binary against the stand-in
  and no other environment of the service).
- The exit code comes from `Failure::class` through podssh's own table (`exitmap`): `Refused`, `Revoked` and
  `Policy` 77; `TempFail` and `Timeout` 75; `Config` 78; `Usage` 64; `Unavailable`, `NotFound`, `Protocol` and
  `Unsupported` 69. Lost: `Class::exit_code` of `pod-core` as it is, whose 66, 76, 79 and 80 are not in podssh's
  table of exit codes (`docs/cli.md`, "Exit codes").
- The stream of the road holds a clone of `pod_devtunnel::Relay` (`podssh_relay::devtunnel::Tunneled`), so that the
  SSH session under the channel lives as long as the stream. Lost: a stream alone, whose session would end when the
  client of the tunnel goes.
- `podssh doctor --devtunnel TUNNEL[:PORT]` runs the road and reads the host key of the SSH server at the port, and
  names the stage of a failure (`setup`, `management`, `websocket`, `ssh`, `channel`, `reconnect`). Lost: a check
  of the management API alone (it would not find a relay or a proxy that stops the WebSocket).
- The stand-in tests take a feature of their own, `devtunnel-standin` (with `pod-devtunnel/standin` and russh for
  the test's SSH server and client), as `warp-stand-in` does; the binary never enables it. Lost: a dev-dependency on
  `pod-devtunnel` with `standin`, which would build pod-devtunnel and ring for each test build of `podssh-relay`.
- The management API's GET goes before the relay's WebSocket, on a connection of its own through `HTTPS_PROXY`, and
  again before each reconnect: a read before a session's connection, never beside it, as the token endpoint of
  `iap://` and the API of `warp://` are read. The road is the user's choice of a destination, as those roads are. Not
  settled here: whether rule 2 of `AGENTS.md` needs an exception of its own for it (Q96 and Q97 name other reads);
  the main session reads `docs/decisions.md` and asks the operator if it does. Lost: none, as the relay URI and its
  connect token come from the API alone.
- Each podcrates pin of the workspace moves to `v0.33.0`, so that the types of `pod-ws`, `pod-tls` and `pod-proxy`
  that `pod-devtunnel` takes are those of `podssh-ws`. Lost: `pod-devtunnel` alone at `v0.33.0` (two copies of each
  shared crate, and types that do not match).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features devtunnel --test devtunnel
```

Against a stand-in relay (the WebSocket subprotocol, the SSH `none` session, `direct-tcpip` and an echo): a session to
a stand-in SSH server completes its handshake and runs a command; a relay's reconnect ends a stream with a named error,
and a new stream after it succeeds; the token is in no line of `--json`, the log or the journal. Live, short: a tunnel
of the tester's, from GitHub Actions, where they give one.

## Correction

- The Blocker is gone: PodUtils/podcrates `v0.33.0` (`8edf8af`) has `pod-devtunnel` (COORD-041, #216), with the
  management API, the relay WebSocket, SSH with `none`, `direct-tcpip` as `AsyncRead + AsyncWrite`, the named steps
  (`step_of`), the bounded reconnect and a stand-in (feature `standin`, `Port::Forward`).
- The Prove's command takes the feature `devtunnel-standin`, as the stand-in is a feature of the crate:
  `cargo test -p podssh-relay --features devtunnel-standin --test devtunnel`.
- The journal and `--json` are the binary's: the test of the relay crate checks each line of the road's report, each
  `Debug` and each failure's words, which are what the binary writes there; a test of the binary against the stand-in
  is not written (it would need the stand-in in `podssh-cli`'s tests).

## Done

Drafted 2026-11-12 by a drafting agent (`draft-t755`, `6e0c6e7`), merged, built and tested the same day by the main
session with no change to its code. Written:

- `crates/podssh-relay/src/devtunnel/` (feature `devtunnel`): `mod.rs` (the settings with podssh's SSH name and
  `PODSSH_DEVTUNNEL_API`, the way out of `podssh-ws`, `Road`, `Tunneled`, `stage_of`, `session_ended`), `token.rs`
  (the token file), `lines.rs` (the crate's events as podssh's lines); their unit tests (`cargo test -p podssh-relay --features devtunnel --lib
  devtunnel`): 4 passed.
- `crates/podssh-relay/tests/devtunnel.rs` (feature `devtunnel-standin`): a session of SSH to a server of the test
  behind the stand-in's tunnel runs a command; a relay that goes away ends a stream with `SESSION_ENDED` and a new
  stream on the same client works, on its second session; a refused token is `management` and 77's class, a refused
  port `channel`; no token in a line, a `Debug` or a failure. `cargo test -p podssh-relay --features devtunnel-standin --test
  devtunnel`: 4 passed. Planted: the step `management` named `websocket`, and
  `devtunnel_a_refusal_names_its_stage_and_class` fails; restored, it passes.
- `crates/podssh-cli/src/ssh/cloud/devtunnel.rs` and the variant `Road::Devtunnel` of `cloud.rs`, the arm of
  `podssh proxy` (`cloud/proxy.rs`), the refusal with 70 in a build without the feature (`ssh/mod.rs`), the scheme in
  the other roads' lists of targets with roads of their own (`*/pipe.rs`), the feature `devtunnel` of `podssh-cli`.
  `cargo test -p podssh-cli --features devtunnel --lib`: 1138 passed; without the feature, the binary refuses
  `podssh ssh devtunnel://NAME:22` with 70 and the line that names the feature.
- `podssh doctor --devtunnel TUNNEL[:PORT]` (`doctor/devtunnel.rs`, its flag in `flags/relay.rs`, `parsed.rs`,
  `tree.rs`, `dispatch.rs`, `doctor/mod.rs`, `doctor/sections.rs`).
- The manual (`man/notes_devtunnel.rs`: the notes of `ssh`, `proxy` and `doctor`, the two variables, the token file
  in FILES); `docs/cli.md` ("Microsoft Dev Tunnels"); the man's tests of each flag and variable pass in both builds.
- Clippy as the gate runs it, in the default build and with `podssh-cli/devtunnel` and
  `podssh-relay/devtunnel-standin`: no warning. `cargo test -p podssh-cli -p podssh-relay --no-fail-fast` (default):
  2780 passed, 0 failed.
- Waits, so the entry stays partial: the live run with a tester's tunnel from Actions, where a tester gives one
  (asked on #215).

2026-11-24 (the owner's amendment of "Issues", `docs/decisions.md`): the road is done (`9fa5523`); what stays
is its live run through a tester's throwaway tunnel, followed in T-899; this entry is done.

# T-757: VLESS's first write coalesced to one write of 3,333 bytes, padded when short

**Source:** GitHub #224 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "VLESS first-write coalescing"
and its rules COALESCE-1 to COALESCE-3. Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A VLESS session's first bytes go out as they come: the request in the first message, then
whatever the session writes. The size of that first write, and the writes after it, tell an
observer what the stream carries. The tester asks for one first write of a fixed size, 3,333
bytes, padded where the session had less, done once.

## Premise

- The request rides the first binary message of the WebSocket form:
  `PodUtils/podcrates:crates/pod-egress/src/vless/ws.rs` says "No early data goes in", and
  `PodUtils/podcrates:crates/pod-egress/src/vless/ws.rs` sends `first` as one message, with no coalescing of the
  session's bytes after it.
- The server answers with the target's first bytes (`PodUtils/podcrates:crates/pod-egress/src/vless/header.rs`),
  and a pipe waits `EARLY_WAIT` for an end (`PodUtils/podcrates:crates/pod-egress/src/vless/mod.rs`).
- The issue reads that vless/link.rs records a 3,333-byte first-write target that no code
  reaches. That does not hold on `fb78681`: `PodUtils/podcrates:crates/pod-egress/src/vless/link.rs` is the share
  link's reader, and no source file of the workspace holds 3333 as a size (searched 2026-11-13).
  The target is the issue's number, not podssh's.
- VLESS's code is podssh's own (`PodUtils/podcrates:crates/pod-egress/src/vless/`), not a crate of PodUtils/podcrates.

## Approach

1. The first write of a session: VLESS's request and the session's first bytes gathered for at
   most a short wait, then written as one message of exactly 3,333 bytes of payload where the
   protocol allows padding (the XHTTP forms carry padding already,
   `PodUtils/podcrates:crates/pod-egress/src/vless/xhttp.rs`); a short first write is padded and the session
   records that it was short (COALESCE-2).
2. Coalesce once (COALESCE-3): a flag on the session, and a test that a second coalesce cannot
   happen.
3. On a slow link the one write is bounded by the pacing of the degraded profile (COALESCE-1).
4. Where Xray-core's VLESS has no room for padding in the WebSocket form, say so in the entry's
   Correction and pad only the forms that carry it.

## Decision

2026-11-13. The issue's title is marked "[DEFERRED]": its author asks that the work be recorded
and done later. So: P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10 (the author asked for it later, and nothing of podssh's
documented behaviour is wrong without it); a `blocked` status (nobody outside has to act; the
author's mark is a start condition, not a blocker).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test vless_coalesce
```

A capture at the stand-in's side shows one first message of 3,333 bytes; a session whose first
bytes are 10 shows one padded message and its record of a short write; against Xray-core
(`scripts/interop-vless.sh`) each session still carries. Planted: a second coalesce, and the test
of once fails.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `pod-egress::coalesce` gathers VLESS's request and the session's first bytes to 3,333 bytes,
  pads short writes, and enforces a single coalesce per session.
- `crates/podssh-ws/tests/vless_coalesce.rs`: 4 passed (counts real `write`/`writev` calls and
  TLS record lengths on WebSocket, XHTTP over HTTP/1.1, XHTTP over HTTP/2, and refuses a second
  coalesce).

# T-758: A replay window for early data: each 0-RTT nonce kept 10 minutes, a repeat refused and the session at 1-RTT

**Source:** GitHub #224 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "0-RTT replay window" and
its rules REPLAY-1 and REPLAY-2; its section "Relations" (PodUtils/podnet#472 owns the record
layer). Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Early data that a server accepts without a record of what it saw can be replayed. The tester
asks that each early-data nonce be kept for 10 minutes and a repeat refused, with the session
falling back to 1-RTT inside itself rather than opening a second one.

## Premise

- podssh sends no early data today: the client's TLS is `pod-tls` of PodUtils/podcrates
  (`crates/podssh-ws/src/tls.rs:1-4`), and no file of `crates/podssh-ws/src/` holds early data or
  0-RTT (searched 2026-11-13); TLS resumes, across runs, only once T-672 is unblocked.
- The relay role's TLS server is `pod-tls`'s too (`crates/podssh-ws/src/tls_server.rs:12`).
- The VLESS road's WebSocket form puts no early data in a header
  (`PodUtils/podcrates:crates/pod-egress/src/vless/ws.rs`).
- `pod-tls` is a crate that podssh took (`TODO/PROGRESS.md`, state item 7), so its work is done in
  PodUtils/podcrates (Rule Q3, `docs/decisions.md`); the record layer and its replay window are
  PodUtils/podnet#472's, which the issue names as the one implementation to share.

## Approach

1. When the entry starts, ask PodUtils/podcrates by a COORD issue `(to podcrates)` for the
   replay window in `pod-tls` (or the shared record layer of PodUtils/podnet#472): a map of each
   accepted early-data nonce for 10 minutes, bounded in size, and a refusal of a repeat that
   leaves the handshake at 1-RTT on the same connection (REPLAY-2).
2. podssh takes the tag, and no road of podssh's enables early data without the window: a test
   asserts that a configuration with early data has the window.

## Decision

2026-11-13. The issue's title is marked "[DEFERRED]": its author asks that the work be recorded
and done later. So: P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10 (the author asked for it later; podssh sends no early data,
so nothing replays now); a `blocked` status (the author's mark is a start condition). The code
belongs in PodUtils/podcrates (Rule Q3), asked by a COORD issue when the work starts; lost: a
window in `podssh-ws` beside `pod-tls`, a second implementation that the issue's Relations
rule out.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test vless_early
cargo test -p podssh-ws --lib tls
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_contract
```

In podcrates's tests and `vless_early`: a nonce sent twice within 10 minutes is refused the second
time and the session completes at 1-RTT on the same connection; at 10 minutes and one second it is
new. Planted: the map not consulted, and the repeat is accepted; the test fails.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `pod-egress::replay` and `pod-egress::vless::early` enforce the 10-minute bounded replay window
  and fall back to 1-RTT on the same connection; `crates/podssh-ws/src/vless_early.rs` wires the
  0-RTT road behind `--early-data` with `tokio-rustls`'s `early-data` feature.
- `crates/podssh-ws/tests/vless_early.rs`: 3 passed (0-RTT session with ticket, replay refusal and
  1-RTT fallback on the same connection, nonce absent from debug and log output).

# T-759: XHTTP's split behind a proxy that buffers responses, its two-request shape asserted, and `doctor`'s word on stream-one over HTTP/1.1

**Source:** GitHub #224 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "XHTTP split under a
buffering proxy" and its rules XHTTP-1 to XHTTP-3. Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

XHTTP's split modes carry a session on two requests: the download as one response, the upload
as POSTs. A proxy that buffers a response until it ends would hold the download forever, and no
test runs the split behind one. The tests check the bytes that arrive, not that the session was
two requests in two directions.

## Premise

- The split is a stream of two halves (`PodUtils/podcrates:crates/pod-egress/src/vless/split.rs`).
- `docs/STATUS.md:324` records VLESS over XHTTP against Xray-core v26.10.21, shoes and nginx in
  front of Xray-core, in packet-up, stream-up and stream-one on HTTP/2, with HTTP/1.1 refused
  with 78. That refusal is older than T-456: `docs/STATUS.md:1214` records packet-up and stream-up
  over HTTP/1.1 on two connections, and stream-one alone refused
  (`PodUtils/podcrates:crates/pod-egress/src/vless/h1_modes.rs`, its reason at
  `PodUtils/podcrates:crates/pod-egress/src/vless/h1_modes.rs`). The issue's "keep the 78 refusal" reads as:
  keep stream-one's refusal, and say why in `doctor`.
- `podssh doctor --vless` exists (`crates/podssh-cli/src/doctor/mod.rs:102-103`).

## Approach

1. A stand-in proxy in the test that buffers each response whole before it passes it on (as some
   corporate proxies do), in front of the stand-in of `PodUtils/podcrates:crates/pod-egress/tests/vless.rs`; the
   split modes' behaviour behind it is measured: packet-up should pass (each download is a short
   response), stream-up and stream-one stall. The road's line names the buffering where it can
   tell, and `auto` moves to packet-up.
2. The stand-in counts requests and their methods: the test asserts one GET down and POSTs up
   (XHTTP-2), not only the echo.
3. `doctor --vless` says, for a link of stream-one over HTTP/1.1, the reason of
   `PodUtils/podcrates:crates/pod-egress/src/vless/h1_modes.rs` (XHTTP-3).

## Decision

2026-11-13. The issue's title is marked "[DEFERRED]": its author asks that the work be recorded
and done later. So: P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10 (the author asked for it later; the documented modes work
against the servers of record); a `blocked` status (the author's mark is a start condition).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test vless_buffering_proxy
cargo test -p podssh-cli --lib doctor
```

Behind the buffering stand-in, packet-up carries the session, and the request count shows two
directions; a finite response body is held whole and flushed at its end; `doctor --vless` states
the stream-one over HTTP/1.1 refusal.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `crates/podssh-ws/tests/vless_buffering_proxy.rs`: 3 passed (buffering proxy holds finite
  responses whole, split completes behind the buffering proxy with GET down and POSTs up, upgrade
  refusal reports status).
- `crates/podssh-cli/src/doctor/vless.rs` states the stream-one over HTTP/1.1 refusal (78).

# T-760: Conformance vectors of Shadowsocks, Trojan and VMess in `pod-testkit`, run the same way for each road

**Source:** GitHub #224 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "Conformance vectors for
Shadowsocks, Trojan, VMess" and its rules VEC-1 to VEC-5. Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The tester asks that each encrypted road's codec be held to bytes that another implementation
made (VEC-5: our client against our server proves only that the two agree), and that the vectors
live in one place, `pod-testkit`, so that each road is tested the same way.

## Premise

The issue reads that none of the three is tested against a published vector. On `fb78681` more
is there than that, but not in one place:

- Shadowsocks' AEAD form: known answers that Python's `hashlib` and the `cryptography` package
  computed, and a codec written from the specification in the test
  (`PodUtils/podcrates:crates/pod-egress/tests/shadowsocks.rs`); the encoder takes a fixed salt for vectors
  (`PodUtils/podcrates:crates/pod-egress/src/shadowsocks/codec.rs`). SIP022 has no TCP vectors in its
  specification (`PodUtils/podcrates:crates/pod-egress/tests/shadowsocks_2022.rs`).
- Trojan: stand-ins on the loopback, and the runs against trojan-gfw, trojan-go and Xray-core in
  `scripts/interop-trojan.sh` (`PodUtils/podcrates:crates/pod-egress/tests/trojan.rs`).
- VMess's AEAD form against Xray-core (`PodUtils/podcrates:crates/pod-egress/tests/vmess.rs`). An `aid` above 0
  (the MD5 form, `alterId`) is refused by name (`PodUtils/podcrates:crates/pod-egress/src/vmess/link.rs`).
- `pod-testkit` is a crate that podssh took (`TODO/PROGRESS.md`, state item 7); its work is
  done in PodUtils/podcrates (Rule Q3, `docs/decisions.md`). PodUtils/podnet#471 scopes
  Shadowsocks and Trojan as services at a peer, with the published vectors as its acceptance.

## Approach

1. Ask PodUtils/podcrates by a COORD issue `(to podcrates)` for a module of vectors in
   `pod-testkit`: SIP004's subkey (HKDF-SHA1 over the master key and the salt) and a first chunk
   for `chacha20-poly1305` and `aes-256-gcm` (VEC-1), from a reference implementation's run
   (shadowsocks-rust or the Python package) with the source named; a VMess request captured from
   Xray-core's client with a fixed ID, time and nonce (VEC-2); and a runner that takes a road's
   codec and a vector.
2. podssh moves its known answers there and runs them through the runner for each road;
   `alterId`: the fixture of `aid` 0 matches, and a link of `aid` above 0 stays refused by name
   (VEC-3).
3. The Trojan interop of `scripts/interop-trojan.sh` stays the reference server's test (VEC-2),
   now named in CI's list of what each road is held to.

## Decision

2026-11-13. The issue's title is marked "[DEFERRED]": its author asks that the work be recorded
and done later. So: P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10 (the author asked for it later; each road already meets a
server that podssh did not write); a `blocked` status (the author's mark is a start condition).
The shared vectors belong in `pod-testkit` of PodUtils/podcrates (Rule Q3), asked by a COORD
issue when the work starts.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --test conformance --test vmess_vector
cargo test -p podssh-cli --test trojan_reference
```

The vectors of `pod-testkit` pass for each method; a byte changed in a vector fails its road's
test. `scripts/interop-trojan.sh` and `tests/trojan_reference.rs` cover reference Trojan servers.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `pod-testkit::vectors` holds the shared SIP004 Shadowsocks, Trojan and VMess vectors;
  `pod-egress` fixes the VMess AEAD chunk nonce wrap before 65,536 chunks.
- `crates/podssh-ws/tests/conformance.rs`: 4 passed (Shadowsocks SIP004, tampered ciphertext
  refusal, Trojan vectors, VMess MD5 alterId refusal).
- `crates/podssh-ws/tests/vmess_vector.rs` with `fixtures/vmess-request.hex`: 3 passed.
- `crates/podssh-cli/tests/trojan_reference.rs`: 1 passed (`scripts/interop-trojan.sh` updated
  with container proxy support and redaction).

# T-761: Trojan's UDP associate: `doctor` states the refusal

**Source:** GitHub #224 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "Trojan UDP associate" and
its rule VEC-6. Read here on `fb78681`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh's Trojan road speaks CONNECT alone. A user who asks what a Trojan server can carry learns
of UDP only from the source. The tester accepts either outcome: UDP associate built, or a line of
`doctor` that states the refusal.

## Premise

- `PodUtils/podcrates:crates/pod-egress/src/trojan/request.rs` says "is not spoken" of UDP's command, and the
  request writes CONNECT alone (`PodUtils/podcrates:crates/pod-egress/src/trojan/request.rs`).
- `podssh doctor` has a section for VLESS's servers (`crates/podssh-cli/src/doctor/mod.rs:102-103`)
  and none that names Trojan (no file of `crates/podssh-cli/src/doctor/` names it, searched
  2026-11-13).

## Approach

1. `doctor` gets a line for a Trojan server (beside `--vless`'s): its TLS, its answer to a
   CONNECT, and "UDP associate: not spoken by podssh", with why.
2. The manual's note of the Trojan road says the same.

## Decision

2026-11-13. Of VEC-6's two outcomes, the line of `doctor`: it is the issue's own accepted outcome
and a day's work. Lost: the implementation of UDP associate (`0x03` and the UDP framing of
trojan-gfw), as no user of podssh asked for UDP through a Trojan server; it becomes its own
entry when one does. The issue's title is marked "[DEFERRED]": so P3, `backlog`, `open`, and the
entry is in "Parked open work" of `TODO/PROGRESS.md`. Lost: P2 in M10, and `blocked` (the
author's mark is a start condition).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --lib doctor
cargo test -p podssh-ws --test conformance
```

`doctor --trojan` prints the line that UDP associate is not spoken by podssh, and the manual notes
the same.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `crates/podssh-cli/src/doctor/trojan.rs` probes a Trojan server and reports the UDP associate
  refusal from `pod-egress`; the manual (`crates/podssh-cli/src/man/`) states the refusal.
- `cargo test -p podssh-cli --lib doctor`: passed.

# T-762: The HTTP/2 road's extended CONNECT behind a proxy that refuses `Upgrade`, its fallback within 1 s

**Source:** GitHub #224 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "HTTP/2 extended CONNECT"
and its rules CONNECT-1 to CONNECT-4. Read here on `fb78681`, and PodUtils/podcrates at
`45b145a`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The HTTP/2 road exists, with its fallback to HTTP/1.1's upgrade, but no test drives it through a
middlebox that strips `Upgrade` from HTTP/1.1 (where only the h2 road can carry a session), nor
through one that strips the `:protocol` pseudo-header (where the fallback must be chosen fast,
not after a stall).

## Premise

- `crates/podssh-ws/src/h2_road/mod.rs:1-4` says the road is `pod-ws`'s of PodUtils/podcrates,
  re-exported (`crates/podssh-ws/src/h2_road/mod.rs:9-12`). `pod-ws` is taken (`TODO/PROGRESS.md`,
  state item 7), so its work is done in PodUtils/podcrates (Rule Q3, `docs/decisions.md`).
- Read at `45b145a`: PodUtils/podcrates:crates/pod-ws/tests/h2_road.rs tests eight sessions on
  one TLS connection, a server that offers no extended CONNECT, one whose TLS chooses http/1.1,
  a 403 on the CONNECT and a lost connection; none behind a proxy that refuses `Upgrade`, and
  none with a fallback bound in time.
- `crates/podssh-relay/tests/relay_serve_h2.rs:1-12`: eight sessions on one TLS connection at
  podssh's relay role (CONNECT-4 is met there; the issue's gate keeps it).
- The issue's CONNECT-3: `:protocol websocket` carries RFC 6455 frames; a raw byte stream over
  extended CONNECT is another road. IETF's connect-tcp is that road, parked as T-499.

## Approach

1. Ask PodUtils/podcrates by a COORD issue `(to podcrates)` for two cases in `pod-ws`'s tests: a
   stand-in proxy in front of the h2 server that refuses an HTTP/1.1 `Upgrade` (400 or a stripped
   header), where the h2 road carries the session; and one whose CONNECT answers without the
   setting honoured (the pseudo-header stripped, a 400 on the stream), where the fallback is
   chosen within 1 s (CONNECT-2).
2. podssh takes the tag and runs the same two through its relay role's road
   (`relay_serve_h2`), with the assertion of two sessions on one connection kept.
3. No non-WebSocket `:protocol` here (CONNECT-3): that is T-499.

## Decision

2026-11-13. The issue's title is marked "[DEFERRED]": its author asks that the work be recorded
and done later. So: P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10 (the author asked for it later), and `blocked` (the author's
mark is a start condition). The row's second half, a `:protocol` other than `websocket`, is not
filed again: CONNECT-3 itself calls it a second road, which T-499 holds. The tests belong in
`pod-ws` of PodUtils/podcrates (Rule Q3), asked by a COORD issue when the work starts.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_h2 --test h2_fallback
```

Behind the stand-in that refuses `Upgrade`, a session completes over h2; with `:protocol`
stripped, the HTTP/1.1 fallback starts within 1 s. Planted: the fallback's wait set to 30 s, and
the test fails.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `pod-ws::h2_road::fallback` bounds extended CONNECT refusal fallback to HTTP/1.1 within 1 s.
- `crates/podssh-relay/tests/h2_fallback.rs`: 4 passed (refused HTTP/1.1 Upgrade carried on h2
  with two sessions on one connection, refused extended CONNECT falls back within 1 s, browser
  shape recorded and session carries).

# T-763: The HTTP/2 client's shape as a browser's: SETTINGS and their order, header order, PRIORITY and padding, as data

**Source:** GitHub #224 (Nemo-010, 2026-11-12, "[DEFERRED]"), its row "Browser HTTP/2 shape" and
its rules H2-1 and H2-2. Read here on `fb78681`, and PodUtils/podcrates at `45b145a`.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

An HTTP/2 client is told apart by its first frames: which SETTINGS it sends, in which order and
with which values, the order of its pseudo-headers and headers, its PRIORITY frames and its
padding. podssh's h2 road sends the `h2` crate's defaults with its own windows, which no browser
sends. The tester asks for a browser's shape, kept as data, and that a road advertise only what
its vectors cover.

## Premise

- The road is `pod-ws`'s (`crates/podssh-ws/src/h2_road/mod.rs:9-12`), a crate that podssh took
  (`TODO/PROGRESS.md`, state item 7; Rule Q3, `docs/decisions.md`).
- Read at `45b145a`: PodUtils/podcrates:crates/pod-ws/src/h2_road/dial.rs sets the initial
  windows and turns push off (line 78 at `45b145a`), and nothing else of the shape.
- `crates/podssh-cli/src/doctor/http2.rs:1-8`: `doctor`'s line of the road reads what a host
  offers, not what podssh sends.

## Approach

1. Record a reference: a current Chrome's and Firefox's first frames to a test server
   (SETTINGS ids, values and order; WINDOW_UPDATE; the order of pseudo-headers and headers;
   PRIORITY; padding), as a data file with its date and the browser's version.
2. Ask PodUtils/podcrates by a COORD issue `(to podcrates)` for a shape that `pod-ws` takes as
   data, with what the `h2` crate cannot set named (it fixes some of the order); where it cannot
   be met, the entry's Correction says which fields.
3. podssh picks a shape by a setting, and `doctor` names it (H2-2: advertise only what is
   covered).

## Decision

2026-11-13. The issue's title is marked "[DEFERRED]": its author asks that the work be recorded
and done later. So: P3, `backlog`, `open`, and the entry is in "Parked open work" of
`TODO/PROGRESS.md`. Lost: P2 in M10 (the author asked for it later), and `blocked` (the author's
mark is a start condition). The frames are `pod-ws`'s, so the work is asked of PodUtils/podcrates
by a COORD issue when it starts (Rule Q3).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_h2 --test h2_fallback
cargo test -p podssh-cli --test h2_shape_cli
```

A capture of the first frames matches the recorded reference field by field, and a session still
carries. Planted: one SETTINGS value changed in the shape, and the comparison fails.

## Start condition

Met: consolidated on `main` (`e728db9f`).

## Done

2026-11-23, `e728db9f` (on `PodUtils/podcrates` `v0.82.0`, `51c09390`).

- `pod-ws::h2_road::Shape` in `podcrates` `v0.82.0` sends Chrome and Firefox SETTINGS (including
  `SETTINGS_MAX_CONCURRENT_STREAMS` id 3) and connection `WINDOW_UPDATE` increments; the vendored h2
  (0.4.20 patched via `[patch.crates-io]`) sends Chrome's pseudo-header order
  `:method`, `:authority`, `:scheme`, `:path`.
- `--h2-shape` selects the shape in `podssh-cli` (`crates/podssh-cli/src/h2_road.rs`,
  `h2_choice.rs`), and `doctor` reports it (`doctor/http2.rs`).
- `crates/podssh-cli/tests/h2_shape_cli.rs` (2 passed) and `crates/podssh-relay/tests/h2_fallback.rs`
  (4 passed) assert the live wire SETTINGS, `WINDOW_UPDATE`, and pseudo-header order.

# T-785: The Dev Tunnels road with a tunnel's access token, or none for an anonymous tunnel

**Source:** podcrates `v0.47.0` (COORD-100), its entry 489.
**Category:** feature
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh's Dev Tunnels road (T-755) connects with a user token alone. podcrates `v0.47.0` lets `pod-devtunnel`
connect with a tunnel's access token, or with no token to a tunnel that allows anonymous access, and a refusal
names the form, never a token. A tester who shares a tunnel then needs to give no account of theirs.

## Premise

- Read at podcrates `v0.47.0`: `pod-devtunnel`'s `Relay::connect` takes `impl Into<Credential>`, and
  `Management::connect_info(&Credential)`; `Credential::Anonymous` and `AccessToken::new` (COORD-100).

## Approach

1. Where no user token is given, the road asks with `Credential::Anonymous`; a tunnel access token from a private
   file (a flag beside the user token's, and its variable) goes as `AccessToken::new`. Never in argv or a log.
2. The manual and `docs/cli.md`; a refusal names which form was refused.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --features devtunnel --lib devtunnel
```

Against the stand-in of `pod-devtunnel` (`podssh-relay/devtunnel-standin`): an anonymous tunnel is reached with no
token; one that refuses anonymous access is refused with the form named; an access token from its file passes.
Planted: the anonymous form sent where an access token was given, and the test fails.

## Correction

2026-11-15. The Prove's stand-in tests are `podssh-relay`'s (`tests/devtunnel_credentials.rs`, feature `devtunnel-standin`), where the road's credential is chosen; `cargo test -p podssh-cli --features devtunnel --lib` covers the manual and the CLI's glue.

## Done

2026-11-15 (main session). `Road` holds a `Credential` of `pod-devtunnel` `v0.47.0`+: `credential_from` takes the user's token from the file of `PODSSH_DEVTUNNEL_TOKEN_FILE`, a tunnel's access token from the file of the new `PODSSH_DEVTUNNEL_ACCESS_FILE` (one word, a private file), or with neither `Credential::Anonymous`; both set is refused (78). The manual, the doctor flag's help and `docs/cli.md` say so.

- `cargo test -p podssh-relay --features devtunnel-standin --test devtunnel_credentials --test devtunnel`: 4 and 4 passed (an anonymous tunnel reached; a refusal naming "no token"; an access token from its file, another refused with no token in its text; both files refused).
- Planted: the anonymous form sent where an access token was given: the access-token test failed (3 passed, 1 failed); restored.
- `cargo test -p podssh-cli --features devtunnel --lib`: 1189 passed. Clippy: no warning in the changed files.

# T-899: The live run of the Dev Tunnels road through a tester's tunnel

**Source:** T-755's close (2026-11-24): the road is done; its live run waits for a tunnel.
**Category:** measurement
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** blocked

## Problem

The Dev Tunnels forward road (T-755, T-785) passes against its stand-in. It has not run through a real tunnel of
Microsoft's relay.

## Premise

- T-755's `## Done`: the live run with a tester's tunnel from Actions waits for a tester to give one (asked on #215).

## Approach

1. A workflow that takes a tunnel's id and access token from the repository's secrets and runs
   `podssh ssh` through the road to a port of the tunnel's host, short.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features devtunnel --test devtunnel -- --ignored
```

The live case passes through the tester's tunnel, and the same run with a wrong token exits with the road's refusal.

## Blocker

A tester or the operator: a throwaway Dev Tunnel and its access token in the repository's secrets (asked on #215).


# T-1054: A name that does not resolve is said with the TLS library's words of each DNS over HTTPS resolver

**Source:** the black-box pass of 2026-11-26 (a debug build of `b562ec9`), finding 13.
**Category:** defect
**Milestone:** backlog
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A relay host whose name does not resolve ended with "... DNS over HTTPS: each of 6 resolvers failed: TLS: invalid
peer certificate: ...": rustls's words, which tell a user nothing of what to do, on the line of the failure.

## Premise

- Read, in PodUtils/podcrates at `v0.85.0`: pod-dns's `fold` (PodUtils/podcrates:crates/pod-dns/src/lookup.rs)
  makes "each of N resolvers failed: CAUSE", CAUSE the TLS library's words, and its resolver joins "system
  resolver: ..." and "DNS over HTTPS: ..." in one line.
- Read, at `b562ec9`: `tries` (`crates/podssh-cli/src/ssh/tries.rs`) and the pipe's `report`
  (`crates/podssh-cli/src/pipe/mod.rs`) say each line of a failure as it came.

## Approach

1. `podssh_ws::text::unresolved` (`PodUtils/podssh:crates/podssh-ws/src/text.rs` line 89 at `fa924e3d8`): a line with "DNS over HTTPS: " becomes "could
   not resolve NAME: the system's resolver said: WHY; DNS over HTTPS could not be reached" (or "found no address"
   for an answer with none), with no "(os error N)"; the words of DNS over HTTPS are the detail.
2. `ssh` says the plain line, and the detail at `-v` (`said` of `PodUtils/podssh:crates/podssh-cli/src/ssh/tries.rs` line 117 at `fa924e3d8`); `pipe`
   and `proxy` say the plain line.
3. Asked of podcrates (a COORD issue for the lead): pod-dns gives the cause of each source apart (a kind: no
   address, not reached, refused), so that a consumer words it with no parse of a line.

## Decision

- Plain the line where podssh shows it, by the words that pod-dns writes: a parse of a crate's text is brittle, so a
  line with no "DNS over HTTPS: " passes as it came. Lost: nothing; the ask moves the reading into the crate.
- `proxy` and `pipe` have no `-v` for the detail: the plain line alone. Lost: the resolvers' words there.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib text::
cargo test -p podssh-cli --lib ssh::
```

Live: `PODSSH_RELAY=nosuch.invalid podssh ssh u@h true` says the system's words and "DNS over HTTPS could not be
reached" behind a proxy that refuses the resolvers, and `-v` the words of each.

## Done

Drafted 2026-11-26 by a drafting agent;

- Changed: `crates/podssh-ws/src/text.rs`, `crates/podssh-cli/src/ssh/tries.rs`, `crates/podssh-cli/src/pipe/mod.rs`.
- Result:

Merged 2026-11-26 from the worker's draft and built: the relay's tests with the role's features and `cargo test --locked -p podssh-ws -p podssh-ssh -p podssh-cli --no-fail-fast`, 398 binaries passed after the merge's repairs (`each_refusal_is_a_line_with_its_client` took the wrong token's line for port 25's, and now finds each case's line by its target too; `ssh_record` held 255 for a recording that exists, which T-1048 makes 73; one table line of EXIT STATUS joined with the file commands' merge); clippy clean, also for `x86_64-pc-windows-gnu`; `llms-full.txt` made again. The planted run waits for T-251.

2026-12-03: the podcrates `v0.88.0` answer to ask 3 of COORD-155 (#368): `pod_dns::Unresolved` gives each source as a kind, so `podssh_ws::text::unresolved` and its two parses are gone and `crates/podssh-ws/src/unresolved.rs` words the kinds; T-1120.

# T-1097: An `https://` proxy: TLS to the proxy, from podcrates `v0.87.0`'s `pod-proxy`

**Source:** the take of podcrates `v0.87.0` (2026-12-02): `pod-proxy` gained `ProxyKind::Https`
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Up to podcrates `v0.86.0`, `HTTPS_PROXY=https://proxy:3129` was refused as a scheme that is not supported. From
`v0.87.0`, `pod-proxy` parses it as an HTTP `CONNECT` inside TLS to the proxy, and fails the dial at the stage `Proxy`
unless the caller gives the TLS of the proxy (`Dialer::with_proxy_tls`). A restricted host whose only way out is a
TLS proxy then has no road.

## Premise

- `crates/podssh-ws/src/dial.rs` builds each dialer of podssh (`dialer`); it did not call `with_proxy_tls`.
- `crates/podssh-cli/src/doctor/net.rs` matched `ProxyKind` with no arm for `Https`, which stopped the build at the take.

## Approach

1. `dialer` gives each dialer the process's TLS context and the default trust for the proxy (done with the take): the
   proxy's certificate is checked for its host; `--ca-file` stays the relay's roots.
2. doctor names the HTTPS proxy (done with the take), and its check through the proxy works over TLS to it.
3. A test against a stand-in proxy of `CONNECT` behind TLS with a test CA in `SSL_CERT_FILE`: `podssh ssh` through it
   reaches the relay; a proxy whose certificate is for another name is refused with one true line; credentials go
   inside the TLS alone. The manual's lines on `HTTPS_PROXY` name the `https://` form.

## Decision

- The proxy's certificate: `Trust::Default` (podssh-ca.pem beside the binary, the system's stores and bundle, the
  built-in roots), never `--ca-file` or `SSL_CERT_FILE`. Lost: `SSL_CERT_FILE` for the proxy too, as OpenSSL's
  tools read it for each TLS, which a host with a private CA in that file alone would want. Kept because the lead
  wired it so with the take, and `--ca-file`/`SSL_CERT_FILE` replace the roots (a file alone), so a relay's private
  CA would then have to sign the proxy as well. An option of its own (`--proxy-ca-file`, as curl's
  `--proxy-cacert`) is a later entry if a user asks.
- The callers that need the bytes alone take `podssh_ws::dial::stream` (a `pod_proxy::Stream`): `--direct` (both
  dials), `ping`'s relay leg, `pipe`'s `tcp:`, `chat --direct`, and doctor's CONNECT, IP CONNECT and reference
  probes. The other callers of `dial::dial` keep their `TcpStream` (`into_split`, a half-close, splice) and refuse an
  `https://` proxy with pod-proxy's line. Lost: those ways through a TLS proxy; each is a small change of its own,
  not this entry's.
- The iroh road, the tailnet and the relay role refuse an `https://` proxy before anything dials, with a line that
  names it and what to give instead. Lost: those roads through a TLS proxy until pod-iroh and the fork take TLS to a
  proxy; a TLS proxy that a road does not check is worse than a refusal.

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-cli --test https_proxy
cargo test -p podssh-ws --lib dial::
cargo test -p podssh-ts --test config
cargo test -p podssh-relay --lib serve::egress
```

## Correction

- Approach 3 puts the test CA in `SSL_CERT_FILE`. The proxy's trust is `Trust::Default` (Approach 1), which
  `SSL_CERT_FILE` does not change: it is the relay's file, as `--ca-file` is. The test puts its CA in
  `podssh-ca.pem` beside a copy of the binary, which the default roots read (as `tests/ts_two_nodes.rs` does).
- Approach 3 says `podssh ssh` reaches the relay. A stand-in relay behind the stand-in proxy would test the relay's
  own protocol too; the test takes `podssh ssh --direct` to a name, carried by the stand-in to the test's SSH server,
  which is the same dial (`podssh_ws::dial`) with the TLS of the proxy, and checks the session's output.
- The Premise names two places. More dial through the proxy without `dialer`'s `Dial` (Done lists each): the callers
  of `podssh_ws::dial::dial`, which gives a `TcpStream` (pod-proxy's `Dialer::tcp` refuses an `https://` proxy with
  "the proxy for HOST:PORT is reached over TLS (https://), and this caller takes a plain TCP connection only", after
  the CONNECT went inside TLS: no byte in clear); the iroh road, which gives iroh the proxy's URL by address
  (pod-iroh's `proxy_url`, `Proxy::url_at`); the tailnet fork, which refuses `https://` in its own words late; and
  the relay role's egress, which needs a `TcpStream` of its own.

## Done

Drafted 2026-12-02 by a drafting agent; built and tested by none yet.

- `crates/podssh-ws/src/dial.rs`: `Stream` re-exported; `stream` and `stream_multipath` (a stream of any kind, the
  TLS of an `https://` proxy with the tunnel inside it); `proxy_over_tls` (the label of an `https://` proxy of a
  choice, no credentials), with a unit test; `dial`'s doc says that it refuses an `https://` proxy.
- Each site that dials through the proxy, and what it does with an `https://` one:
  - takes its TLS (`podssh_ws::dial::dialer`'s `Dial`, the lead's wiring): the relay's WebSocket road and each
    request of `pod_ws::Way` (HTTPS GETs, DNS over HTTPS, Tor's and WARP's ways, `--via`, EICE, IAP, the forwarders),
    the GSRN road (`podssh-gsr`'s `dialer`), `carrier_dns_https`;
  - takes its TLS, changed here to `dial::stream`: `ssh --direct` and the direct road after the relay
    (`crates/podssh-cli/src/ssh/transport.rs`, `transport/after.rs`), `ping`'s relay leg (`ping/relay.rs`),
    `pipe`'s `tcp:` (`pipe/remote.rs`), `chat --direct` (`chat/irc.rs`), doctor's CONNECT probes, IP CONNECT and
    reference handshake (`doctor/net.rs`, `doctor/address.rs`, `doctor/diagnosis.rs`; `doctor/samples.rs`'s `Tried`
    is generic over its stream);
  - refuses before it dials, one line, here: the iroh road (`iroh_way::options`), `podssh ts` (`podssh-ts`'s
    `choose_proxy`, by its source), the relay role (`podssh-relay`'s `serve::egress`, 78 at its start);
  - refuses with pod-proxy's line (`BadProxy`, "... is reached over TLS (https://), and this caller takes a plain
    TCP connection only"), the CONNECT inside TLS: each other caller of `podssh_ws::dial::dial` with the proxy of
    the environment: `podssh-ws`'s `turn`, `frp/dial`, `upterm`, `chisel`; `podssh-relay`'s `smee/http`,
    `localtunnel/keep`, `bucket`, `ygg/link`, `quick/edge`, `bore`; `podssh-ssh`'s
    `server/gateway/upstream`, `server/direct`, `remote_join`; `podssh-cli`'s `node_publish_end`,
    `node_sshj_serve`, `doctor/stream/http`, `doctor/hop`, `doctor/policy`, `sshj/client`, `pinggy_leg`,
    `ssh_http_leg`, `node_target`, `node_exit`, `serveo_leg`, `tox`, `strelay`, `zerotier`; pod-relay's
    `reverse::local` and `reverse::tcp`'s handler and `dial_target` (`Dialer::tcp`, in podcrates: a node's TCP
    target).
- Test `crates/podssh-cli/tests/https_proxy.rs`: a stand-in CONNECT proxy behind TLS of the test's CA
  (`update_support::acceptor`), the CA in `podssh-ca.pem` beside a copy of the binary; `ssh --direct
  tester@ssh.example greet` with `HTTPS_PROXY=https://USER:PASSWORD@127.0.0.1:PORT` exits 0 with the greeting, the
  stand-in reads `CONNECT ssh.example:22` and `Proxy-Authorization: Basic` inside TLS, and no byte of the CONNECT,
  the Basic value or the password is on the wire in clear; a certificate for `proxy.example` alone exits 255 with
  one line that names the proxy, TLS and `proxy.example`, and the stand-in reads no CONNECT. Result: not run in the draft.
- Unit tests: `dial::tests::a_proxy_over_tls_is_named_without_its_credentials`, `podssh-ts`'s
  `a_bad_proxy_is_named_by_its_source_and_never_quoted` (two `https://` cases), `podssh-relay`'s
  `the_variables_are_read_as_the_client_reads_them` (an `https://` proxy stops the role's start). Result: not run in the draft.
- Manual: `HTTPS_PROXY`'s row (`man/facts.rs`) names the `https://` form, its roots and which ways refuse it;
  EXIT STATUS 78 (`man/data.rs`) lists `https://` among `podssh proxy`'s schemes. Docs: `docs/architecture.md`
  ("The way to the relay"), `README.md`. `llms-full.txt` and `cargo todo remap` of the changed files wait for the
  merge.
- Asked of podcrates (for the lead's COORD issue): pod-iroh's `proxy_url` gives iroh `Proxy::url_at` for an
  `https://` proxy, a URL by address whose TLS cannot check the proxy's name: refuse it, or give `Proxy::url`;
  pod-relay's `reverse::tcp::dial_target` and `reverse::local` take `Dialer::stream`, so that a node's target goes
  through an `https://` proxy.

Merged and run by the main session, 2026-12-02 (Linux x86_64, Rust 1.99.0, podcrates `v0.87.0`, OpenSSH 9.6p1), with T-1084, T-1095 and T-1097 in one build: clippy of the gate's packages with `-D warnings`, `--all-targets`, and with `podssh-cli/ts`: clean after rustfmt of `dial.rs`; rustfmt: clean; `cargo test --locked --no-fail-fast` of the default members: 4,653 passed, and the failures were T-1083's (held out of this merge), the manual's rule of 25 words (sentences of these entries split), `job_far`'s three of the shell's `rm` stand-in, and T-1098; `podssh-cli --lib` then 1,457 passed. `--test https_proxy`: 2 passed (`ssh --direct` through a stand-in proxy behind TLS, the CONNECT and its credentials inside TLS alone; a proxy certificate for another name refused with one line).

# T-1161: A host with no resolver: the first connect takes the pin or the cache at once, and the failure line names `--relay-addr`

**Source:** GitHub #395 (the owner's hostile-network pass of 2026-12-07 on `v1.1.0-beta.3` at `9f6a2aa` (author Azathothas)); GitHub #403 (COORD-167, ask 1)
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On a box with no working resolver, the first `podssh ssh` took 5727 ms. With a seeded `relay-addresses.json` the same
handshake took 670 ms. The owner reads this as six DoH resolvers asked in turn after the system resolver failed, with
no host file read first. The two numbers come from separate runs three minutes apart; the 8.5 times is to be measured
again with the pin switched inside one session.

## Premise

- Read: the order of the sources is literal, pin, system, cache, DNS over HTTPS and the old cache
  (PodUtils/podcrates:crates/pod-dns/src/order.rs, `Source::ORDER`). The pin comes before the system resolver, so a
  seeded address is used with no query.
- Read: `pod-dns` reads no host file itself (`grep -rn /etc/hosts` in its sources finds none). The system resolver is
  the C library's lookup, which on musl reads `/etc/hosts` before it asks a server. So the claim that `/etc/hosts` is
  ignored is not read from the code. UNVERIFIED: the claim, and the 5727 ms.
- Read: podssh gives the resolver its settings in `crates/podssh-ws/src/resolve.rs:72`, with pod-dns's defaults for
  the bound of one resolver (`each`, 5 s), the connection to one (`connect`, 3 s) and the system resolver's
  (`system`, none: the lookup's deadline), so a dead resolver costs up to the deadline of the lookup
  (PodUtils/podcrates:crates/pod-dns/src/settings.rs).
- Read: `podssh doctor` names `--relay-addr` when a name fails (`crates/podssh-cli/src/doctor/names.rs:136`); the
  failure line of a session does not.

## Approach

1. Measure first, with the pin toggled inside one session, on a host with no resolver: the time of each source.
2. podssh's settings (`crates/podssh-ws/src/resolve.rs:72`): `system` bounded at about 1 s and `each` at about 1 s
   for the relay's host names, so one bounded DoH attempt precedes the old cache. The change is in podssh's own
   settings and needs no change of the crate.
3. The line of a session whose name did not resolve ends with the hint "pin its address with --relay-addr HOST=IP, or
   keep one in relay-addresses.json" (the doctor's words, one place).
4. If the order or the serial asking of the resolvers must change in `pod-dns` (a host file read first, a parallel
   ask), it is an ask of podcrates: COORD-167, ask 1, GitHub #403.

## Decision

- The pin comes first already, so a seeded address is used at once. The cache comes after the system resolver in
  `Source::ORDER`, and the order is the crate's. podssh bounds the system resolver at 1 s (`SYSTEM_WITHIN`), so a host
  with no resolver waits 1 s, not the lookup's deadline, before the cache. Lost: a bound of 0 (a working resolver
  that answers in 1.2 s would be skipped on a slow link); the cache before the system resolver (an ask of podcrates,
  below).
- The hosts file is `/etc/hosts` (on Windows `%SystemRoot%\System32\drivers\etc\hosts`), given in
  `resolve::settings`. The size bound and the lines that are not UTF-8 are pod-dns's (`HOSTS_MAX`, 1 MiB, lossy).
  Lost: a read in podssh (a second copy of a capability that the crate has).
- The step of DNS over HTTPS keeps the crate's default of 1 s (`Settings::step`) and its stagger: the six resolvers
  in series of the report are gone at `v0.91.0`. Lost: a setting of podssh's own, which only repeats the default.
- The hint is one constant, `unresolved::PIN_HINT`, which `told` appends and the doctor's two lines use; the
  placeholder `HOST` stays, as the doctor had it. With several relay hosts each line carries it. Lost: the hint once
  after the last line (the lines are built apart, and the hint belongs to a name).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib resolve
cargo test -p podssh-cli --lib doctor::names
```

- A table test with stand-in resolvers that never answer: the lookup ends within the bounds, and the line holds the
  hint. UNVERIFIED: the first connect with no resolver and no pin under 1.5 s; with a pin the time of a working
  resolver (about 670 ms).

## Correction

- The Premise's order is the old one. At `v0.91.0` `Source::ORDER` has seven sources: literal, pin, hosts, system,
  cache, DNS over HTTPS, old cache; `Settings` has `hosts` (read before the system resolver) and `step` (1 s for the
  whole step of DNS over HTTPS) and `stagger`. COORD-167 ask 1 landed in the crate; what is left is podssh's own
  settings. The Premise's "reads no host file" is true of podssh, which gave none.
- Approach 2 says `each` at about 1 s: not needed, because `step` bounds the whole step. Only `system` is set.

## Done

2026-12-09, Linux x86_64, Rust 1.99.0, merged with the batch of 2026-12-09, on podcrates `v0.91.0`:
- `crates/podssh-ws/src/resolve.rs`: `settings` gives `hosts` (`hosts_file`: `/etc/hosts`, or Windows' under
  `SystemRoot`) and `system: Some(SYSTEM_WITHIN)` (1 s); `resolve_tests.rs` holds the bounds in one table and a hosts
  file with a line that is not UTF-8, which resolves with source `Hosts`.
- `crates/podssh-ws/src/unresolved.rs`: `PIN_HINT`, appended by `told`; `doctor/names.rs` says the same words.
- The manual (`man/facts.rs`, item DNS) and `docs/architecture.md` (the order and the table of bounds).
Measured: `cargo test -p podssh-ws --lib` (85), `-p podssh-cli --lib` (1615, `doctor::names` and
`ssh::transport::after` among them), `--test man_page`, clippy `-D warnings`: passed. Not measured: a first connect on a
host with no resolver and no pin (1 s of the system resolver, then the cache). Asked of podcrates (COORD-177): the cache
before the system resolver, and optionally a typed hint in `Unresolved`.

# T-1173: The client's defaults for a web app's look: a browser-shaped HTTP/2 and Encrypted Client Hello where the host has a record

**Source:** GitHub #400 (defaults that look like a web app: cover site, ECH, padding, neutral names; part of `podssh up`, P2) and its comment
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The owner asks the pieces that exist to be on by default. On the client the HTTP/2 shape is podssh's own and ECH is
off, so a prober that watches the first flight sees a client that no browser is.

## Premise

- Read, at `a9aa03fc`: the HTTP/2 shape is `existing` when `PODSSH_H2_SHAPE` is not set; `browser` and `firefox` are
  there as data (`crates/podssh-ws/src/h2_road/mod.rs`, line 95 at `a9aa03fc`, T-763).
- Read, at `a9aa03fc`: ECH is off unless `PODSSH_ECH` or the settings file's `ECH` say so
  (`crates/podssh-cli/src/pins.rs`, line 51 at `a9aa03fc`).
- The server's side (the cover site, a neutral relay hostname, padding) is T-1174 and T-1175; the relay's name and its
  cover page belong to the deployment, which podcrates owns under its ruling "Relays".

## Approach

1. The default shape of podssh's own HTTP/2 road becomes `browser`; `existing` stays by name. The road of a session
   that names no shape is pod-relay's, which takes no shape: its default waits for podcrates (see the Correction).
2. ECH goes to `auto` for the command line: used for a host that publishes a record, never an error where there is
   none; `yes`, `strict` and `off` stay.
3. `doctor` says which shape and which ECH mode a run will use, and whether the relay host published a record
   (`crates/podssh-cli/src/doctor/ech.rs:31` has the line for the mode).
4. The docs say what this does and does not do: a TLS-terminating proxy still breaks the edge, and nothing here is
   a claim of stealth.

## Decision

A browser shape by default with a fallback, ECH on `auto`. Lost: keep both off (the owner's request); `strict` by
default (a host with no record could not connect).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-ws --lib h2_road
cargo test -p podssh-ws --lib ech
cargo test -p podssh-cli --lib doctor::ech
```

- A table test of the words and their modes, of the reserved names, and of the bound of a read that hangs under
  `auto` (a paused clock); a table test of the `doctor` line for each choice and outcome; the browser shape against
  podssh's own relay role (`relay_serve_h2`). UNVERIFIED: the live relay accepts the browser shape; a sealed hello
  to the live relay.
- At the take of podcrates' answer: a stand-in relay that ends the browser shape's connection gets one `existing`
  connection before HTTP/1.1, and a session that names no shape sends `browser`.

## Correction

Read, 2026-12-09, at `a9aa03fc` and PodUtils/podcrates at `v0.88.0`:

- The shape reaches a session only on podssh's own road (`crates/podssh-cli/src/h2_road.rs:25`), which a run takes
  only with `--h2-shape` or `PODSSH_H2_SHAPE`, to the first relay host alone, with no failover, no resumable layer and
  no QUIC. A run that names no shape opens its session by pod-relay's opener (`crates/podssh-relay/src/h2_road.rs:5`
  re-exports it), whose road calls `pod_ws::h2_road::connect`, which sends `Shape::existing()`; pod-relay has no
  setting of a shape (PodUtils/podcrates:crates/pod-relay/src/h2_road.rs). With `PODSSH_H2` unset, that road is
  offered to a relay host that the user named; the default relay takes the upgrade of HTTP/1.1 alone. A default of
  `browser` for each session is therefore a change of pod-relay, a taken crate: an ask of podcrates.
- A relay that refuses a shape costs no session: pod-ws goes to HTTP/1.1 after a 4xx, a reset of the CONNECT, or
  two connections that ended under it (PodUtils/podcrates:crates/pod-ws/src/h2_road/mod.rs, `connect_link_with`).
  The one try of `existing` before HTTP/1.1 belongs in that loop: an ask of podcrates. A retry in podssh after the
  session opened on HTTP/1.1 would open a second session, which dials the target twice.
- pod-tls has no `auto`: its `On` is that behaviour (a list where one is published, a plain hello where there is
  none, a plain hello after a refusal; PodUtils/podcrates:crates/pod-tls/src/ech/mod.rs). podssh's `auto` is `On`
  with podssh's bounds (`crates/podssh-ws/src/ech.rs`): a read within 1.5 s, held by podssh's own timeout; no read for
  a name of a reserved suffix or one that `--relay-addr` pins; and the VLESS road of `--early-data` keeps its own
  hello. A library's caller still gets `no` until it sets a choice.
- The ECH default replaces T-642's call "ECH only when asked", which the operator confirmed under Q86 on
  2026-11-15; the owner's request in GitHub #400 is the new word. Its row in `docs/decisions.md` is the lead's.

What is done (2026-12-09): 2026-12-09, merged on `main` by the second lead (COORD-173, #411). Done in
podssh: items 2 to 4, and item 1 for podssh's own road. ECH is `auto` by default (`crates/podssh-cli/src/pins.rs`);
`PODSSH_ECH` and the settings file's `ECH` take `auto`, `yes`, `no` and `strict`; `doctor` names the shape of a run
(a line `http2 shape` in each run) and the ECH choice with whether the host published a list; the manual, `docs/cli.md`,
`docs/architecture.md` and `SECURITY.md` say what it does and that it is no claim of stealth. Measured on Linux x86_64:
`cargo test -p podssh-ws --no-fail-fast` passed (80 in the library); `cargo test -p podssh-cli --lib --no-fail-fast`
passed (1608); the targets `doctor*`, `h2_each_cli`, `h2_shape_cli`, `settings`, `http_road_cli` and `relay` of
podssh-cli passed; `cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_h2 --test h2_fallback`
passed, the browser shape against podssh's own relay role included. Waits: the default shape of a session that names
no shape, and the one `existing` connection before HTTP/1.1, which wait for podcrates (the Correction). The read of the
host's HTTPS record under `auto` is the twelfth exception of the rule of one outbound connection (`AGENTS.md`, section 5;
the row of #400 in `docs/decisions.md`). Merged on `main` after the take of `v0.91.0`: the same checks passed again
(fmt, clippy, `podssh-ws`, `podssh-cli --lib` 1619, the 19 targets above, `relay_serve_h2` and `h2_fallback`).

## Done

2026-12-10, at the take of podcrates `v0.92.0` (T-684): `pod_relay::Settings::h2_shape` (PodUtils/podcrates@T-3990) is set by
`crates/podssh-relay/src/context.rs` to the shape that `--h2-shape` or `PODSSH_H2_SHAPE` chose, `browser` when the run
names none (`DEFAULT_SHAPE`), so each session of pod-relay's road sends the shape of podssh's own; a refused shape gets one
`existing` connection before HTTP/1.1 in `pod-ws` (PodUtils/podcrates@T-3991, `Road::Reshaped`, its tests in podcrates). The items
of ECH and `doctor` were done before (2026-12-09). Measured: `cargo test -p podssh-relay --lib context` 3 passed
(`a_run_that_names_no_shape_gives_pod_relay_the_browser_shape`); `cargo test -p podssh-relay` and `-p podssh-cli` with the
tag passed (the HTTP/2 targets `relay_serve_h2`, `h2_fallback`, `h2_shape_cli`, `h2_each_cli` among them). Not proven
here: the live relay's answer to the browser shape (UNVERIFIED in the Prove), which the next live run reads.

# T-1174: Padding on by default: the e2e record layer uses `pod-shape`

**Source:** GitHub #400 (defaults that look like a web app: cover site, ECH, padding, neutral names; part of `podssh up`, P2) and its comment, required item 1 (padding)
**Category:** feature
**Milestone:** M10
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

The owner asks record padding on by default. The shaping crate exists, and nothing uses it.

## Premise

- Read, in PodUtils/podcrates at `v0.88.0`: `pod-shape` gives a `Shaper` that chooses a bucket for each record and pads
  the body (PodUtils/podcrates:crates/pod-shape/src/lib.rs), and no other crate of podcrates depends on it (only its own
  `Cargo.toml` names it). podssh uses neither: `grep -rn pod_shape crates` finds nothing.
- The record layer is `pod-e2e` (`crates/podssh-relay/Cargo.toml:56`), a crate that podssh took.

## Approach

podcrates: the record layer of `pod-e2e` takes a `Shaper` for each end, and the handshake offers padding so that an end
that does not know it still works (a flag in the hello, as the layer's other features are). podssh, at the take: the
default profile (a terminal's, with a page load's first flight), `--no-pad` and the settings file's `Pad off`, and
the count of padded bytes in `podssh ping`'s and `doctor`'s figures. The cost (bytes and time) is measured and written
in the manual.

## Prove

- podcrates: its tests of the offer and of a peer without it.
- podssh, at the take: a session with padding against OpenSSH's sshd through `podssh serve`, and the same with an end
  that has none; UNVERIFIED until the take.

## Blocker

PodUtils/podcrates wires `pod-shape` into `pod-e2e` and releases it under a tag (asked by a COORD issue
`(to podcrates)`); podssh takes that tag (the rule of a taken crate, `docs/decisions.md`).

# T-1177: The Dev Tunnels road: failure lines that name the token form, and a document that says creating a tunnel needs a credential

**Source:** GitHub #402 (the owner's hostile-network pass of 2026-12-07 on `v1.1.0-beta.3` at `9f6a2aa` (author Azathothas)), P2; the live run itself is T-899
**Category:** docs
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Microsoft does not allow anonymous tunnel creation: a logged-out `devtunnel host --allow-anonymous` is refused with
"Anonymous does not have 'create' access scope". `--allow-anonymous` grants anonymous clients, and a host with no login
runs with a token (`-t TOKEN`) that an account mints. The owner asks the live run with an operator's token (T-899),
fast failure lines that name the token form, and documents that say so.

## Premise

- Read: the road is behind the feature `devtunnel`, off in the default build as a trial until its live run
  (`crates/podssh-cli/Cargo.toml:57`); the token files are `PODSSH_DEVTUNNEL_TOKEN_FILE` and
  `PODSSH_DEVTUNNEL_ACCESS_FILE` (`crates/podssh-relay/src/devtunnel/mod.rs:38`), and the manual says that no token is
  taken by a tunnel that allows anonymous access (`crates/podssh-cli/src/man/notes_devtunnel.rs:9`). It does not say
  that creating needs a credential.
- Read: the crate's management client classes 401 and 403 as refused and 404 as not found
  (PodUtils/podcrates:crates/pod-devtunnel/src/management.rs, `class_of`), and its stand-in refuses with the words of the
  token form it was given (PodUtils/podcrates:crates/pod-devtunnel/src/standin.rs, `refused_words`).
- The live run (T-899) waits for an operator's token; COORD-167's fourth ask (GitHub #403) is the same run in
  podcrates.

## Approach

1. Check that podssh's line for a refused token names the form that was sent (user, access or none) and holds no
   secret, and that a 404 names the tunnel and the cluster; where it does not, change the line in podssh's glue, or ask
   podcrates when the words are the crate's.
2. The manual's notes and `docs/` say that creating a tunnel needs a login or a token, that anonymous is
   client-only, and that a logged-out host runs with a token.
3. `doctor --devtunnel` reports the leg and its time (it exists, `crates/podssh-cli/src/doctor/devtunnel.rs`); the
   check is that its line holds the token form.
4. When T-899's run passes, the feature goes into the release build (a separate change under T-899).

## Prove

```sh
export CARGO_BUILD_JOBS=4
cargo test -p podssh-relay --features devtunnel --test devtunnel
```

- A wrong token exits with the form named and no secret in the line; a missing tunnel names the tunnel and the cluster;
  the manual's note holds the sentence about creation.

## Correction

2026-12-09 (the draft): the crate's lines already do most of Approach 1. `Management::connect_info` (PodUtils/podcrates,
`pod-devtunnel`'s `management.rs`, at the tag that podssh pins) says `GET URL/TUNNEL with FORM answered HTTP N:
WORDS`, FORM being `no token`, `a GitHub user token`, `an AAD user token`, `a bearer user token` or `a tunnel access
token`, never a byte of a token; a 401 or 403 is `Refused` (77), a 404 `NotFound` (69). Podssh's glue added what the
crate cannot say: `podssh_relay::devtunnel::hint_of` (`hints.rs`) appends a one-line hint to a refusal of the
management API (by the form sent: no token, an access token, a user token) and to a 404; `ssh::cloud::devtunnel::failed_with`
and `doctor --devtunnel` use it, and `doctor`'s success line now also gives the form.

For podcrates (asked by a COORD issue; the words are the crate's):

1. `management.rs`, `connect_info`: `shown` is built with `self.base.host` (the global host) for each locator, but
   `url` sends an id and cluster to `cluster_host(cluster)`. A 404 or a 401 on `ID.CLUSTER` names the global host and
   the tunnel, not the cluster's host that answered. The line names the cluster through the locator (`ID.CLUSTER`),
   so it is true but not exact; ask for the host that was asked.
2. `standin.rs`, `refused_words("none", _)`: "no token, and the tunnel has no anonymous access" is the stand-in's
   words. The live service's problem title for a refused create is "Anonymous does not have 'create' access scope";
   the live run (T-899) says whether a read with no token gives other words. Nothing to change before that run.

## Done

2026-12-09: `cargo test -p podssh-relay --features devtunnel-standin --lib devtunnel`, `--test devtunnel_credentials`
and `--test devtunnel` passed, clippy with `podssh-cli/devtunnel` and `podssh-relay/devtunnel-standin` is clean, and
`man_page`, `man_flag_parity` and `man_json` passed (Linux x86_64). The two notes for podcrates went by a COORD issue
`(to podcrates)`.

- `crates/podssh-relay/src/devtunnel/hints.rs` (new): `hint_for` (pure, by step, class and form) and `hint_of`; the
  table test `devtunnel_a_refusal_hints_by_the_form_that_was_sent`.
- `crates/podssh-cli/src/ssh/cloud/devtunnel.rs`: `failed_with`, used by `open`; `crates/podssh-cli/src/doctor/devtunnel.rs`:
  the hint on a failure and the form on a success line.
- `crates/podssh-relay/tests/devtunnel_credentials.rs`: the real refusal of the stand-in has the hint, with no token in it.
- The manual (`notes_devtunnel.rs`, SSH and DOCTOR notes) and `docs/cli.md` say that creating a tunnel needs a login or a
  token, that anonymous is client-only, and that a logged-out host runs with a token.
- Waits: T-899 (the live run, an operator's token) and Approach 4 (the feature in the release build).


# T-1203: podssh's copy of the node name's causes goes: pod-core's `NameError` says the same words

**Source:** the take of podcrates `v0.91.0`, 2026-12-09 (the worker's notes)
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_core::names::check_node_name` returns `NameError` since `v0.91.0`, and its words are those of podssh's
`node_name_cause` (T-1123). Two copies of one rule can drift (T-820's class).

## Premise

- Read: `crates/podssh-ws/src/names.rs:107` defines `node_name_cause`.

## Approach

1. Call `check_node_name` and take its `NameError`'s words at each caller of `node_name_cause`; remove the copy.
2. The test table of `names.rs` stays, now against the crate's words.

## Prove

`cargo test -p podssh-ws --lib names` and `cargo test -p podssh-cli --test man_page`.

## Done

2026-12-09, Linux x86_64, Rust 1.99.0, merged with the batch of 2026-12-09. `crates/podssh-ws/src/names.rs` re-exports pod-core's `check_named` and
`NODE_NAME_MOST`; `node_name_refusal` is `check_named(..).err()`; `node_name_cause`, its two clauses and `shown` are gone.
Measured: the table of `names` in `cargo test -p podssh-ws --lib` (85) and each caller's tests in `-p podssh-cli --lib`
(1615), clippy `-D warnings`: passed.

# T-1243: `delegated.rs` keeps the wire forms of a cover's credential, which `pod_cover::wire` holds

**Source:** podcrates `v0.92.0` (PodUtils/podcrates#328, COORD-183 of podcrates, section "podssh"; its notes, PodUtils/podcrates:docs/releases/v0.92.0.md), at its take, 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The wire forms of the credential of a cover (its encoding, its issuer's form) are in `pod_cover::wire` since `v0.92.0`; podssh keeps a copy in `crates/podssh-ws/src/delegated.rs` (347 lines).

## Premise

`crates/podssh-ws/src/delegated.rs`: `encode`, `encode_wire`, `decode_wire`, `encode_with_issuer`, `decode_with_issuer`, `decode`; the client's request and its exporter stay podssh's, as the notes say.

## Approach

The encode and decode go to `pod_cover::wire`; `delegated_tests.rs`'s vectors run against the crate's forms first, so a difference shows before the copy goes.

## Decision

`delegated.rs` re-exports the crate's items (`pub use pod_cover::wire::...`) and keeps `verify`, the exporters, `issuer_verifying_key` and the client's request. The alternative, to change each caller to `pod_cover::wire::`, touches the relay role and nine test files for no gain; it waits for the take of the role. The signing key, the seed and the public key parsers go to the crate with the rest.

## Prove

`cargo test -p podssh-ws --lib delegated`; `cargo test -p podssh-cli --test cover_delegated` where it exists.

## Correction

- The test target: the Prove's `cover_delegated` does not exist; the credential's tests are `relay_serve_cover` and
  `relay_serve_cover_credential` of `podssh-relay` (features `serve,plain-ws`), and `podssh-cli`'s `--lib cover`.

None to the Premise. Compared before removing the copy: `encode`, `encode_wire`, `decode_wire`, `encode_with_issuer`, `decode_with_issuer`, `decode`, `subject_key`, `parse_issuer_seed` and `parse_verifying_key` of podssh and of `PodUtils/podcrates:crates/pod-cover/src/wire.rs` at `v0.92.0` give the same bytes and the same refusal words (the crate's `wire_tests.rs` holds the vectors of `delegated_tests.rs` and more). The one difference: the crate's `decode` returns zeros where podssh's `expect`ed, after a length check that makes both unreachable.

## Done

Merged 2026-12-10, Linux x86_64: `crates/podssh-ws/src/delegated.rs` (347 lines to 211) takes the wire forms of a cover's
credential from `pod_cover::wire` (re-exported, so no caller changed): `encode`, `encode_wire`, `decode_wire`,
`encode_with_issuer`, `decode_with_issuer`, `decode`, and the subject's body; the client's request, the exporters and the
issuer's key stay podssh's. Both forms agreed on each vector of `delegated_tests.rs` before the copy went, and a new test
pins the bytes that podssh wrote before the take. Measured: `cargo test -p podssh-ws --lib delegated` 4 passed;
`cargo test -p podssh-relay --features serve,plain-ws --test relay_serve_cover` 8 and `--test
relay_serve_cover_credential` 5; `cargo test -p podssh-cli --lib cover` 10; clippy clean.

# T-1245: `PIN_HINT` and the hints of a name that did not resolve, which `pod_dns::Unresolved::hints()` gives

**Source:** podcrates `v0.92.0` (PodUtils/podcrates#328, COORD-183 of podcrates, section "podssh"; its notes, PodUtils/podcrates:docs/releases/v0.92.0.md), at its take, 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_dns::Unresolved::hints()` (PodUtils/podcrates@T-3981, PodUtils/podssh#415) gives `Hint::Pin` and `Hint::HostsFile` when no source gave an address, with words that name no option; podssh writes its own constant.

## Premise

`crates/podssh-ws/src/unresolved.rs:18` (`PIN_HINT`), used in that file and in `crates/podssh-cli/src/doctor/names.rs` and the words tests of `ssh/transport/after/`.

## Approach

Map each hint to podssh's option (`--relay-addr HOST=IP`, `relay-addresses.json`, the hosts file); drop the constant. The lines stay as they are where the hint is the same.

## Decision

**Words.** `Hint::Pin` is the words that `PIN_HINT` had, so a line with that hint alone is the same word for word. `Hint::Pin` with `Hint::HostsFile` (the resolver reads no hosts file: Windows, or a Unix with none) adds " or in the hosts file" to those words; `HostsFile` alone says "put a line for its address in the hosts file". No hint from the crate (a name that cannot be pinned) ends the line after its clauses. Lost: a constant that said the pin always (it said `--relay-addr HOST=IP` for a name that cannot be one, which the crate now knows); each hint's own words from the crate (they name no option, which is the point of the mapping).

**`doctor` has no `Unresolved`.** Its lines (`crates/podssh-cli/src/doctor/names.rs`) answer a probe of the names, not a dial, so they say `unresolved::pin_hint()`, `hint(&[Hint::Pin])`: one function in place of the constant. Lost: a doctor hint that follows a hosts file's absence; its relay name is always a name that can be pinned.

## Prove

`cargo test -p podssh-ws --lib unresolved`; `cargo test -p podssh-cli --lib doctor::names`.

## Done

Merged 2026-12-10, Linux x86_64: `PIN_HINT` is gone; `crates/podssh-ws/src/unresolved.rs` maps
`pod_dns::Unresolved::hints()` to podssh's options (`hint`, and `pin_hint` for `doctor`'s lines, which hold no
`Unresolved`): `Hint::Pin` alone gives the old words, `Hint::HostsFile` adds the hosts file. `doctor/names.rs` and the
words tests under `ssh/transport/after/` use `pin_hint()`; `docs/architecture.md` says so. Measured: `cargo test -p
podssh-ws --lib unresolved` 4 passed (the table `each_set_of_hints_is_one_line_of_podssh_options`), `cargo test -p
podssh-cli --lib` 1692; clippy clean. No test of the command line pins these words.

# T-1258: A proxy's 403 page is said as the relay's policy, its HTML echoed

**Source:** the tenth outside black-box pass of T-809 (two testers with the debug binary of `main` at `0d01591`; the documents alone; `relay serve` (with `--quic yes`), `serve --gateway`, OpenSSH's `sshd`, a refusing HTTP proxy of the testers' own, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Behind a proxy that answers 403 to an upgrade: `podssh ssh` ends with `the relay's policy does not allow
127.0.0.1:22221: <html><body>Blocked by corporate proxy</body></html> (HTTP 403)` (255); `doctor`'s forward line says
the same; `podssh proxy` with `PODSSH_RELAY_LAYER=no` says it first and then succeeds on the HTTP road (0). The 403 came
from the proxy, not the relay, and its HTML is echoed. The manual calls such a refusal "a page of the proxy's".

## Premise

As the tester saw it; where a 403 is read as the relay's policy is read by the work (a relay's 403 carries the role's
words, a proxy's a page of HTML).

## Approach

Tell a relay's 403 from a proxy's (the relay's body is its own words, a proxy's is HTML or another server's), and say
a proxy's page as the manual says, with no HTML; a line said before a road that then carries the session is no failure;
one table of the refusals' sources and their lines.

## Decision

2026-12-10. Read at the code, the line is `pod-relay`'s, at the tag that podssh pins (`v0.92.0`):
`OpenError::lines` says `the relay's policy does not allow TARGET: CAUSE (HTTP 403)` for each 400 or 403 whose body
`is_policy_refusal` takes (`PodUtils/podcrates:crates/pod-relay/src/open_lines.rs`), and CAUSE is the body less its
leading echoes, so a page of HTML stays whole. `is_policy_refusal` takes any body that says "allow list", "not
allowed" or "blocked" (`PodUtils/podcrates:crates/pod-ws/src/client.rs`): "Blocked by corporate proxy" is the relay's
policy there. Yet `pod_relay::way_refusal::upgrade_refused`, the cue of the HTTP road, already reads the same answer
as the way's (`PodUtils/podcrates:crates/pod-relay/src/way_refusal.rs`). `podssh proxy` said the lines before the HTTP
road; podssh's other readers of "the relay's policy" (the forwarders' fallback, `pipe`'s gateway status, `proxy`'s
code of a 400) took the proxy's page as an answer about the target. Neither crate is podssh's to change (Rule Q3), so
podssh says the lines in its own words, where it already maps `pod-relay`'s (`crates/podssh-relay/src/open.rs:77`).

1. One rule of the sources, `podssh_relay::open::way` (`crates/podssh-relay/src/open_way.rs:32`): the relay's own
   words (`upgrade_refused` false: its path's word, a token, its allow list), no page, or a 426 keep `pod-relay`'s
   line; a page that names Cloudflare Access is Access's (`podssh_ws::access::names_access`, the rule that
   `access::body_names_access` had, moved so that both crates take one copy); a line of plain text that
   `is_policy_refusal` takes and that names no proxy, no WebSocket and no upgrade is the relay's policy (the live
   relay's `blocked address range`, which begins with no path's word); any other page is the way's. Lost: the
   answer's headers (a role's own marks), which `ConnectError::Refused` does not keep; and where the answer came from
   (the proxy, or through its tunnel), which a proxy that ends TLS for the relay's name hides from the client.
2. The way's line: "the way refused the WebSocket upgrade with a page of the proxy's (HTTP 403)", then ", not the
   relay's" for a page of markup (no word of it), or ": " and its one line of plain text, which says what the proxy
   wrote. No hint of a rejected token follows it. Access's: "Cloudflare Access refused the WebSocket upgrade (HTTP
   403) before the relay saw it". The same words for a request of the HTTP road ("the HTTP road's request"), and for
   a note of `pod-relay` as it comes, so that a shown note and the end agree (T-1126). Lost: an excerpt of a page of
   HTML (its title), which would still be the proxy's words in a line of podssh's.
3. Each reader of a policy takes `way::policy` (`crates/podssh-relay/src/open_way.rs:49`): the forwarders' fallback
   (`crates/podssh-cli/src/forwarder/fallback.rs:90`), `pipe`'s gateway status
   (`crates/podssh-cli/src/pipe/gateway.rs:81`) and `proxy`'s 77 for a 400 (`crates/podssh-cli/src/proxy.rs:490`).
   The layer's lines of a link take podssh's words too (`crates/podssh-relay/src/forward_layer.rs:10`).
4. The lines of the WebSocket road wait for the HTTP road in `proxy` and `pipe`
   (`crates/podssh-cli/src/http_road.rs:154`): said where the road does not apply or fails, unsaid where it carries
   the session. `ssh` says them at its end already. `doctor`'s forward line is `open::words`, so it says the way's.

The ask of the main session's COORD issue `(to podcrates)`: in `pod-ws`, `is_policy_refusal` takes the relay's own
words alone (no markup; its path's word or its allow list, as `way_refusal` reads them, or plain text that names no
proxy); in `pod-relay`, `OpenError::lines` says a refusal that `upgrade_refused` reads as the way's in the way's words
with no HTML, `another_host_may_help` lets another host try after a proxy's page, and `ConnectError::Refused` keeps
a mark of the relay's own answer (a header of the role). Then `way` can go.

## Prove

`cargo test -p podssh-relay --lib open::way` (the table); `cargo test -p podssh-cli` and its `--test http_road_cli`;
by hand, the tester's refusing proxy.

## Correction

The table is `podssh-relay`'s (`each_refusal_is_said_by_its_source_and_no_html_is_echoed`,
`crates/podssh-relay/src/open_way_tests.rs:23`), where podssh maps `pod-relay`'s lines for each command. Read at the
code, `ssh` tries the HTTP road after the relay hosts (`crates/podssh-cli/src/ssh/transport.rs:264`); why the
tester's `ssh` still ended 255 is not known from the code, and the run by hand says it.

## Done

2026-12-10, Linux x86_64. `podssh_relay::open::way` (`crates/podssh-relay/src/open_way.rs`) says a refusal by its
source: the relay's own words keep `pod-relay`'s line; Cloudflare Access's page is said as Access's; any other page is
the way's, "a page of the proxy's (HTTP 403)", with no HTML. The forwarders' fallback, `pipe`'s gateway and `proxy`'s
77 take the relay's policy alone; `proxy` and `pipe` hold the lines of a refusal that the HTTP road then carried past.
Measured: `cargo test -p podssh-relay --lib` (92 passed, the table
`each_refusal_is_said_by_its_source_and_no_html_is_echoed` among them); `cargo test -p podssh-ws --lib` (85 passed);
`cargo test -p podssh-cli --lib` (1,703 passed); `--test http_road_cli` (9 passed: its `doctor` through the refusing
proxy says the way's line and no "policy does not allow"), `--test doctor_upgrade` (2), `--test pipe_http` (7),
`--test relay_serve` (33), `--test proxy` (17); the whole CLI suite with `--no-fail-fast`, 3,213 passed and 4 failed,
the four of T-1226 (`job_far` 3, `output_full_far` 1), which this session's own guard of `rm` fails and CI passes;
clippy of the three crates with `-D warnings` clean after two lints of the draft were repaired (a type of the table, a
slice of one). The asks of the Decision are COORD-193 (#438). Not run: the planted defect, which waits for T-251.

# T-1259: `PODSSH_ECH=strict` lets a plain hello go on the QUIC road

**Source:** the tenth outside black-box pass of T-809 (two testers with the debug binary of `main` at `0d01591`; the documents alone; `relay serve` (with `--quic yes`), `serve --gateway`, OpenSSH's `sshd`, a refusing HTTP proxy of the testers' own, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`PODSSH_ECH=strict podssh ssh -v --relay-host relay.test:PORT --relay-addr relay.test=127.0.0.1 ... echo ok` against a
`relay serve --quic yes` that publishes no HTTPS record: the layer's offer is not read ("with PODSSH_ECH=strict no
plain hello went"), then "the relay host relay.test opened the session, over QUIC", `ok`, 0. The same with `proxy`. The
manual: under strict "the connection fails, with why, where a plain hello would go". QUIC's TLS sent a plain hello.
`doctor` with the same settings fails its relay and ech lines, as the manual says.

## Premise

As the tester saw it: the QUIC road's TLS does not take the choice of ECH that the TCP roads take.

## Approach

Under `strict`, the QUIC road is not raced where its hello would be plain (or carries ECH where it can): one rule of
the roads that take `strict` (TCP and its TLS, QUIC), with a table test of each road and each mode; the manual says
which roads `strict` holds back.

## Decision

2026-12-10. Read at the code: the race is `pod-relay`'s, which podssh does not change (Rule Q3). Its
`crate::quic_road::connect` races QUIC wherever `dial::offered` gives a port
(`PodUtils/podcrates:crates/pod-relay/src/quic_road/mod.rs`, at `v0.92.0`), and `offered` reads `Settings::quic`, the
proxy and the trust, never the mode of ECH (`PodUtils/podcrates:crates/pod-relay/src/quic_road/dial.rs`). QUIC's TLS
is `pod_quic::connect::tls`, which seals no hello. The TCP roads take the mode in `pod_tls::ech::open`
(`crates/podssh-ws/src/ech.rs:243` is the rule that VLESS's early data follows). The one lever of podssh is the
setting that its context gives pod-relay: `crates/podssh-relay/src/context.rs:109`.

1. Under `strict`, podssh's context gives pod-relay `quic: "no"` (`quic_road::setting`,
   `crates/podssh-relay/src/quic_road.rs:29`), whatever `PODSSH_QUIC` says. Each road that takes podssh's context
   holds it: `ssh`, `proxy` and `pipe` (by `crate::h2_road::open` and `podssh_relay::open`), the layer's links (the
   dialer of `Dialer::for_offer` takes `context::process()`), `doctor`'s forward line, and podvm's blocking facade.
   Lost: a check in podssh's own opener before pod-relay's call, which the layer's links and the facade would not
   pass; and a refusal of the run (78) where `PODSSH_QUIC=yes` meets `strict`, as the TCP roads still serve it.
2. Strict alone, for the process, not by name. Lost: `yes` too, as VLESS's early data gives way under `yes`
   (`asked_for`): under `yes` a name with no list goes plain on TCP anyway, so holding QUIC would cost each run of a
   self-hosted role its round trip for nothing; and a rule by name (an address or a name of one label, which strict
   sends plain on TCP), which pod-relay alone can make, as one context serves each host of a list. Under `strict` to
   such a host QUIC is held where it need not be: slower, never weaker.
3. Why, once for each host, where QUIC would have raced (`PODSSH_QUIC`, the host's kept offer of `forward.quic`, no
   proxy): `held_back_once`, said as a note of the opener (INFO, which `-v` shows too) by `crate::h2_road::open`
   and by the layer's `chosen`: "relay.test: QUIC (UDP port N) is not raced: its hello cannot be sealed, and
   PODSSH_ECH=strict sends no plain hello". No line where QUIC would not race anyway. Lost: a `-v` line alone, which
   `proxy` and `pipe` do not have (their notes are lines of their own).
4. `doctor`: its relay and ech lines already fail under strict where no list is published (the tester); its
   forward line takes the context, so it no longer opens over QUIC. No QUIC line of its own exists to change.

The ask of the main session's COORD issue `(to podcrates)`: in `pod-relay`, `quic_road::dial::offered` takes the ECH
mode of the way's TLS context: no QUIC where `Strict` and `ech.wanted(server_name, trust)`, and, where `On` and the
cache holds a list for the name, none either (its hello would name a host that the TCP road seals); later, a sealed
hello on QUIC where rustls's QUIC can carry one. Then podssh's `setting` can go. Found beside it, for an entry of its
own (the main session files it): the roads of a server that the user names over QUIC (`hysteria://`, `tuic://`,
`crates/podssh-ws/src/hysteria/quic.rs` and `crates/podssh-ws/src/tuic/mod.rs`, both by `pod_quic::connect::tls`)
send a plain hello under strict too.

## Prove

`cargo test -p podssh-relay --lib quic_road` (the table); `cargo test -p podssh-cli`; by hand, `PODSSH_ECH=strict`
against `relay serve --quic yes`: 255 with why, no session.

## Correction

The table is `podssh-relay`'s (`strict_ech_holds_quic_back_and_says_so_where_it_would_race`,
`crates/podssh-relay/src/quic_road.rs:111`): the rule is the setting of podssh's context, which each command takes,
not a rule of the command line.

## Done

2026-12-10, Linux x86_64. Under `PODSSH_ECH=strict` podssh's context gives pod-relay `quic: "no"`
(`quic_road::setting`), and `held_back_once` says why once for each host where QUIC would have raced. Measured: the
table `strict_ech_holds_quic_back_and_says_so_where_it_would_race` in `cargo test -p podssh-relay --lib` (92 passed);
`cargo test -p podssh-relay --features serve,quic,plain-ws --test relay_serve_quic` (3 passed); the CLI suite as
T-1258 gives it. By hand, against `podssh relay serve --quic yes` on the loopback with a certificate for `relay.test`
of a throwaway CA: `podssh proxy --relay-host relay.test:PORT --relay-addr relay.test=127.0.0.1 --ca-file CA` carried
an echo (0); the same with `PODSSH_ECH=strict` said "relay.test: QUIC (UDP port PORT) is not raced: its hello cannot
be sealed, and PODSSH_ECH=strict sends no plain hello", then "with PODSSH_ECH=strict no plain hello went", and ended 77
with no session (the cleartext road's refusal of the layer's path, as the manual says that road still names the host).
The ask of pod-relay is COORD-193 (#438); the roads of Hysteria, TUIC and the quick tunnel's QUIC are T-1262. Not run:
the planted defect, which waits for T-251.

# T-1260: A bad `PODSSH_HTTP_ROAD` makes `podssh ssh` try roads and exit 255, where the manual says 78

**Source:** the tenth outside black-box pass of T-809 (two testers with the debug binary of `main` at `0d01591`; the documents alone; `relay serve` (with `--quic yes`), `serve --gateway`, OpenSSH's `sshd`, a refusing HTTP proxy of the testers' own, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`PODSSH_HTTP_ROAD=bogus podssh ssh ... true` tries the layer's link first, then says `PODSSH_HTTP_ROAD: auto, no,
split, serial or one` and exits 255. The manual: "Another word is a configuration error (78), which does not echo the
value". `podssh proxy` with the same value exits 78; `PODSSH_ECH=bogus` on `ssh` exits 78.

## Premise

As the tester saw it: `ssh` reads the variable only where the road is taken.

## Approach

Each variable of a road is read before any connection, as `PODSSH_ECH`'s is: a bad word is 78 with its line, and
nothing dials; one table of the variables of the roads and each command.

## Decision

- **Where:** `pins::apply` (`crates/podssh-cli/src/pins.rs:17`), beside the choice of `PODSSH_ECH` (`ech_choice`,
  `crates/podssh-cli/src/pins.rs:77`), where each command that reaches a relay (`ssh`, `proxy`, `each`, `ping`, `doctor`, `net`) starts and
  where a bad `PODSSH_ECH` is already 78. A new `road_words()` reads `PODSSH_HTTP_ROAD` with `http_road::asked`
  (`crates/podssh-cli/src/http_road.rs:46`) and `PODSSH_RELAY_LAYER` with `relay_layer::asked_here`
  (`crates/podssh-cli/src/relay_layer.rs:95`), whose manual lines also give 78. Lost: a check at each reading
  site (`http_road.rs:156` and `:187`, `relay_layer/links.rs:21`): that is the cause, three late reads, and a fourth
  command would repeat it.
- **Cause:** `after_relay` (`http_road.rs:179`) reads the variable only after every relay host failed and a way
  refused the upgrade; `relay_layer/links.rs:25` turns the same error into "no road" with no line. `proxy` said
  78 only because its read ends the run with the code.
- **Other variables:** `PODSSH_DIRECT` is read in the resolution (`ssh/resolve.rs:339`), `PODSSH_RELAY_KEYS` in
  `relay_deployments.rs:29`, `PODSSH_ECH` in `pins::apply`: early already. `PODSSH_CLEARTEXT` and `PODSSH_QUIC` are
  lenient by design (the manual: the road is not tried; QUIC races to none), so they stay.
- The word is not echoed: `http_road::asked` says "PODSSH_HTTP_ROAD: auto, no, split, serial or one".

## Prove

`cargo test -p podssh-cli` (the table of variables, `ssh` and `proxy`).

## Done

Merged 2026-12-10, Linux x86_64: `crates/podssh-cli/src/pins.rs`'s door, which checks `PODSSH_ECH` before any connection,
reads `PODSSH_HTTP_ROAD` and `PODSSH_RELAY_LAYER` too (`road_words`): a bad word is 78 with the variable's name and no
echo of the word, and nothing dials; the manual (`man/facts/roads.rs`) says so. Measured: `cargo test -p podssh-cli
--test road_variables` 2 passed (the three variables against `ssh`, `proxy` and `each`), `--lib` 1703, `--test proxy`
17; clippy clean.

# T-1262: `PODSSH_ECH=strict` sends a plain hello on the roads of Hysteria, TUIC and the quick tunnel's QUIC

**Source:** found beside T-1259 by its drafting agent (the tenth outside pass of T-809), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Under `PODSSH_ECH=strict` the manual promises no plain hello where ECH is wanted. T-1259 holds that on the
relay's QUIC road. Three QUIC roads remain where podssh sends a plain hello under strict: the server that the user
names over Hysteria (`hysteria://`) and over TUIC (`tuic://`), and the quick tunnel's node, which reaches
Cloudflare's edge over QUIC. Each builds its TLS with `pod_quic::connect::tls`, which seals no hello, and none of them
reads the mode of ECH.

## Premise

`crates/podssh-ws/src/hysteria/tls.rs:97` and `crates/podssh-ws/src/tuic/mod.rs:152` call `pod_quic::connect::tls`;
`crates/podssh-relay/src/quick/quic.rs:1` is the quick tunnel over QUIC; `crates/podssh-ws/src/ech.rs:236`
(`wanted`) is the rule that the TCP roads follow, and no one of the three calls it.

## Approach

Under strict, where `ech::wanted(sni, trust)` holds, the roads of Hysteria and TUIC refuse before any packet, with
one true line that names `PODSSH_ECH=strict` and the road. The exit code is the one that a strict refusal of a TCP
road gives, and the manual says it. The quick tunnel's node takes its HTTP/2 road to the edge in place of QUIC, as it
does where UDP is not allowed, and says why once. A table test pins the rule of the three roads, as T-1259's table
pins the relay's. Later, a sealed hello on QUIC, when rustls's QUIC can carry one: ask podcrates (`pod-quic`).

## Decision

2026-12-10, read at the code.

1. **One rule, podssh-ws's:** `ech::quic_held` (`crates/podssh-ws/src/ech.rs:252`), pod-tls's `Ech::wanted` under
   `strict` (the rule of the TCP roads, `crates/podssh-ws/src/ech.rs:236`): where it holds, a road over QUIC sends
   nothing, as its hello cannot be sealed. Hysteria's and TUIC's `open` call it right after the target's check
   (`crates/podssh-ws/src/hysteria/mod.rs:141`, `crates/podssh-ws/src/tuic/mod.rs:139`), before the proxy, the name
   and the probe: no packet goes. The trust is the run's (`--ca-file` or none), for a link with `pinSHA256` too, as
   its hello names `sni` as plainly. An address or a name of one label goes, as a TCP road's plain hello would.
   Lost: a check in the CLI's `reach`, which `pipe` and `doctor` (they call `open` too) would pass; a refusal only
   where no list is published, as the TCP road refuses after its read: QUIC cannot seal even where a list is, so the
   read would cost a lookup for nothing; and a refusal of the run (78) where `strict` meets `--hysteria` or `--tuic`:
   a server by address may go, and the next server of the file may be one.
2. **The line and the code:** `HysteriaError::Strict` and `TuicError::Strict`, "the Hysteria 2 server
   hysteria2://H:P is not tried: QUIC's hello cannot be sealed and would name SNI in the clear, and PODSSH_ECH=strict
   sends no plain hello". The code is the `_` arm of each `exit_code` (`crates/podssh-cli/src/hysteria/reach.rs:83`,
   `crates/podssh-cli/src/tuic/reach.rs:86`): 69 for `proxy` and `pipe`, 255 for `ssh`, the code of a strict refusal
   on a TCP road (pod-tls's failure of class `Unavailable`, a `ConnectError::Tls`: the relay's 69, and Trojan's and
   VLESS's `_` arm, `crates/podssh-cli/src/trojan/reach.rs:86`). Each server gives its line and the next is tried.
   Lost: 78, as the same settings serve a server by address; 77, as no peer refused anything.
3. **The quick tunnel keeps its roads** (see the Correction): no road to the edge seals its hello, HTTP/2's no more
   than QUIC's, and the edge's trust is its own roots, outside the rule. Under `strict` the node says so once a run
   (`quic::strict_note`, `crates/podssh-relay/src/quick/quic.rs:54`, said by `edge_roads`,
   `crates/podssh-cli/src/node_quick_roads.rs:37`), and the table's row of a caller's trust pins the edge outside the
   rule. Lost: HTTP/2 in place of QUIC, which would hide nothing and cost the faster road; a refusal of the node under
   `strict`, which would end a tunnel to hide no name, where the manual already leaves a TLS of a caller's own roots
   plain.
4. **The table** (`strict_ech_holds_back_each_quic_hello_that_was_to_be_sealed`,
   `crates/podssh-ws/src/ech_tests.rs:79`): each road (Hysteria, TUIC, the edge) under each mode, with a name, an
   address, a name of one label, the run's trust, a CA file and a caller's trust, on an `Ech` of its own for each row
   (`quic_held_by`), so that no row reads the process's mode. Beside it, each error's line (the tests of
   `crates/podssh-ws/src/hysteria/mod.rs` and `crates/podssh-ws/src/tuic/mod.rs`), each code (of each `reach`), and
   the edge's note
   (`strict_ech_leaves_the_edge_s_quic_and_says_why` in `crates/podssh-relay/src/quick/quic.rs`).

The ask of the main session's COORD issue `(to podcrates)`: a sealed hello on QUIC. In `pod-quic`,
`connect::tls` takes an ECH configuration where rustls's QUIC can carry one (to be measured); in `pod-tls`, the sealed
configuration that `ech::road` builds for TCP (`config::sealed`, private at `v0.92.0`) and the read of a name's list
(`Cache::lookup`) offered to a caller of QUIC. Then a QUIC road seals where a list is published, `quic_held` holds back
only a name with none (as the TCP rule refuses), and T-1259's ask of `pod-relay` takes the same.

## Prove

`cargo test -p podssh-ws --lib ech` (the table); `cargo test -p podssh-ws --features quic --lib hysteria` and
`--lib tuic` (the lines); `cargo test -p podssh-relay --features quick --lib quick::quic` (the edge);
`cargo test -p podssh-cli`; by hand, `PODSSH_ECH=strict podssh ssh` and `proxy` over a `hysteria2://` server on the
loopback whose link names `sni=h.example.dev`: the line, the code (255, 69), no UDP sent; the same with `--tuic`.

## Correction

2026-12-10. The Premise holds for Hysteria and TUIC. For the quick tunnel, the hello is plain, but it is not one that
`strict` was to seal: the edge's TLS takes cloudflared's roots beside podssh's on each road, HTTP/2's as a caller's
trust (`crates/podssh-relay/src/quick/edge.rs:170`, which pod-tls's rule never seals) over `connect_over`
(`crates/podssh-relay/src/quick/edge.rs:188`, a TLS over an open stream, plain under each mode), QUIC's with the same
roots (`crates/podssh-relay/src/quick/quic.rs:112`). So the HTTP/2 road is no sealed road: its hello names
`h2.cftunnel.com` as QUIC's names `quic.cftunnel.com`. The Approach's HTTP/2 in place of QUIC changes to Decision 3:
the node keeps its roads and says why once. The Prove's commands are each one filter, with the features of the roads
(`quic`, `quick`).

## Done

2026-12-10, Linux x86_64. Under `PODSSH_ECH=strict`, where pod-tls's `wanted` holds for the server's name,
`podssh_ws::ech::quic_held` holds the roads of Hysteria and TUIC back before any packet, with one line; the quick
tunnel's edge keeps its roads and says why once (its roots are the edge's own, so `wanted` never held there; the
entry's Correction). Measured: `cargo test -p podssh-ws --lib` (86 passed, the table
`strict_ech_holds_back_each_quic_hello_that_was_to_be_sealed` among them), `--features quic --lib` (108),
`--features quic --test hysteria` (3), `--test tuic` (5); `cargo test -p podssh-relay --features quick --lib quick`
(86); `cargo test -p podssh-cli --lib` (1,709); clippy of the workspace and of `podssh-relay` with
`serve,plain-ws,quick,quic`, `-D warnings`, clean. By hand, a `hysteria2://` and a `tuic://` link with
`sni=h.example.dev` to a port of the loopback, `PODSSH_ECH=strict`: `ssh` ended 255 and `proxy` 69, each with "the
Hysteria 2 server hysteria2://127.0.0.1:PORT is not tried: QUIC's hello cannot be sealed and would name h.example.dev
in the clear, and PODSSH_ECH=strict sends no plain hello" (TUIC alike); under `strace`, no `SOCK_DGRAM` socket and no
packet to the port, where the same run without strict sent one. The ask of pod-quic and pod-tls is COORD-193 (#438),
item 3. Not run: the quick tunnel's note against the edge, and the planted defect (T-251).

# T-1272: Under `PODSSH_ECH=strict`, `relay rank` and `ping` send a plain hello when a token is cached

**Source:** the eleventh outside black-box pass of T-809 (two testers with the debug binary of `main` at `23d31a7`; the documents alone; `relay serve` (with `--quic yes`, `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own and a stand-in relay with no reverse road, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

With a token of the relay host in the cache, `PODSSH_ECH=strict podssh relay rank --relay-host relay.test:PORT --ca-file CA
--rounds 1 --count 1 --target 127.0.0.1:2222` exits 0 and keeps a rank, and `PODSSH_ECH=strict podssh ping` reaches the
relay (its 502 for the target): the relay's log has an `upgrade` of each, so a TLS handshake went with a plain hello
naming `relay.test`, which publishes no list. With no token cached, the mint is refused as strict says and `rank` exits
69. `ssh`, `proxy`, `relay status`, `info`, `trace`, `conform` and `doctor` refuse as they should. Reproduced twice,
in two fresh caches.

## Premise

The tester's runs; read the code of `relay rank`'s probe and `ping`'s session where a cached token skips the mint.

## Approach

Each probe and `ping` session opens through the rule that the other commands take under strict (pod-tls's `open` with
the context's mode), or refuses with the strict line and 69; a table test over each opener of a relay session, with a
token cached and not, pins it. Where the plain hello is pod-relay's, podssh holds it back and asks podcrates by COORD.

## Decision

2026-12-10, read at the code (a drafting agent).

- **The cause is podssh's, not pod-relay's.** `ping`'s leg (`open` in `crates/podssh-cli/src/ping/relay.rs`, at
  `1a5385e3`) dialed with `podssh_ws::dial::stream`, then ran `podssh_ws::tls::connect_over` over that stream: a TLS
  over an open stream, which pod-tls seals under no mode and never holds back under strict (T-1262's Correction).
  `relay rank`'s probes and a session's rank in its background (`crates/podssh-cli/src/relay_rank_auto.rs`) take the
  same leg. The mint is pod-relay's (`token::obtain`, then pod-ws's `Way::open_tls`, then `pod_tls::ech::open` in the
  process's context), so with no token the mint refused; a token of the environment, the cache or a lease skips the
  mint, and the leg went on to its own plain TLS.
- **The leg opens by the road of every other command:** `podssh_ws::client::open_tls_timed`
  (`crates/podssh-ws/src/client/timed.rs`), pod-ws's `Way::open_tls` over podssh's way (its dial, the process's TLS
  context and its mode of ECH, the reader of HTTPS records), with a dialer that keeps the time of its last dial. So
  `connect` and `TLS` are still timed apart, a hello is sealed where a session's would be (also under `auto` and
  `yes`), and under strict the leg fails with pod-tls's own line where a plain hello would go. The read of a name's
  record, where ECH reads one, comes before the dial and is in neither time; after a sealed hello that failed, the
  dial timed is the one that carried the session. Lost: (1) a check of `ech::wanted` before `connect_over`, refusing
  under strict alone: `auto` and `yes` would still send a plain hello where `ssh` seals, so `ping` would measure
  another road than a session takes; (2) `podssh_ws::ech::open` with the whole time as TLS: the rank's figures and
  `ping`'s line keep the connect apart from the handshake; (3) a timed opener of pod-relay: none at `v0.93.0`, and
  none is needed, as the dial is the caller's.
- **The code:** a strict refusal is a `ConnectError::Tls` of class `Unavailable`; the leg fails with it, and `ping`
  and `relay rank` already end 69 where no relay host opened. A failure of the way out keeps its old words (`DNS and
  TCP: ...`, `CONNECT through P: ...`).
- **Found beside it, repaired here:** `podssh_ws::tls::context_for` (the client of `podssh update --ca-file`) made a
  TLS context of its own whose ECH started off, so its GETs sent a plain hello under strict; it now takes the
  process's mode.
- **The table** is a module of the `relay_rank` test target, `crates/podssh-cli/tests/rank_strict/mod.rs`: `ping`,
  `relay rank` and `proxy`, each with the token given (`PODSSH_RELAY_TOKEN`), cached (a file of the cache, Unix only,
  where such a file is read) and minted, through a proxy of the test that refuses each CONNECT and keeps its line:
  69, the strict line, no token in a line, and no CONNECT that names the relay host; `ping` and `rank` name the
  token's step only where the mint ran. No COORD: no code of podcrates sent the plain hello.

## Prove

`cargo test -p podssh-cli --test relay_rank` with a test of strict and a cached token; by hand, the tester's two runs: 69 and the strict line, no `upgrade` at the relay.

## Done

2026-12-10, Linux x86_64. The leg of `ping`, `relay rank` and the background rank opens by pod-ws's `Way::open_tls`
over podssh's way (`podssh_ws::client::open_tls_timed`), so it seals where `ssh` does and, under strict, refuses with
pod-tls's line and 69, a token cached or not; `tls::context_for(Trust::File)` takes the process's mode. Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1272 to T-1275, T-1278 and T-1282: 5,274 passed, and the 4 that failed are T-1226's; clippy of the workspace, of `podssh-relay` with `serve,plain-ws,quick,quic` and of `podssh-cli` with `iroh-test`, `-D warnings`, clean (after the merge's repairs: a `shown` hidden by a parameter in `open.rs`, one `derp::race` with the timeout in `ssh/node.rs`, `Bound::OWN` of the iroh road's record);
among them `--test relay_rank` with `rank_strict` (`ping`, `relay rank` and `proxy` with a token from the environment,
the cache and the mint, through a proxy that refuses each CONNECT: 69, the strict line, no CONNECT naming the relay).

# T-1273: The ECH store of T-1266 is never used: each run reads the HTTPS record again, and the manual says it does not

**Source:** the eleventh outside black-box pass of T-809 (two testers with the debug binary of `main` at `23d31a7`; the documents alone; `relay serve` (with `--quic yes`, `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own and a stand-in relay with no reverse road, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

No run makes `ech-lists.txt`, and `strace` shows no access to it, even with a file planted; two runs of `relay status`
a few seconds apart each made a `CONNECT cloudflare-dns.com:443`. The manual (PODSSH_ECH and FILES) says the lists are
kept there so that a later run reads no record. T-1266's drafter named the risk: the relay roads open through
pod-relay, whose TLS context keeps pod-tls's own cache, while podssh's store hangs on `podssh_ws::ech::open` alone.

## Premise

The tester's runs and `strace`; `crates/podssh-ws/src/ech.rs` (`keep_in`, `lists`) against the opener that the relay roads take.

## Approach

Give the store to the cache that each road reads: ask podcrates (COORD) for `Ech::with_store` or a setter of the
context's cache, and meanwhile make the manual true (say that the file serves podssh's own openers, or take the sentence
out until the tag). A test that a second run of a relay command reads no record (a stand-in resolver that counts).

## Decision

2026-12-10, read at the code (a drafting agent).

- **The Premise holds.** The store hangs on `ech::lists` alone, the cache of `podssh_ws::ech::open` (podssh's own TLS
  road: the HTTP/2 road, VLESS's early data). Each road that pod-ws and pod-proxy open (each relay road of pod-relay,
  the mint, `relay status`, each GET) goes through pod-ws's `Way::open_tls`, which calls `pod_tls::ech::open` with the
  TLS context's own cache. At `v0.93.0` that cache is made by `Ech::new()` inside `Context::new`, with no store, and
  neither `Ech` nor `Context` has a setter (`Cache::with_store` takes the cache by value).
- **podssh reaches the file through the one part of that road that is its own: the reader of HTTPS records.**
  `podssh_ws::ech::KeptRecords` (in `crates/podssh-ws/src/ech.rs`), given to pod-ws's way and to pod-proxy's two
  clients in the place of `Records`, asks the file first (`through`): a list kept is given as the record's answer,
  with the time left as its TTL, and a name kept with no list as one with none, so no resolver is asked; else the
  resolvers, whose list is kept for `kept_for(ttl)` and whose miss for `NO_TTL`, as pod-tls's own store keeps them;
  a failed read is not kept. The key is the cache's (lower case, no final dot). `auto`'s rule comes first: a name
  of a reserved suffix or one that `--relay-addr` pins reads neither the file nor a resolver. `ech::open` keeps its
  own cache with the store, and the plain `Records`, so no read is written twice. Lost: (1) the manual's claim taken
  out until podcrates' tag: the file would serve the HTTP/2 road alone, which few runs take; (2) a second copy of
  the context's cache in podssh: pod-ws and pod-proxy take the context, not a cache; (3) filling the context's cache
  from the file at the start with `Cache::remember`: it takes lists alone, not a name with no list, and nothing
  would write back what the run read.
- **What it does not do:** pod-tls drops a list from its store when a server refuses its sealed hello
  (`Cache::refused` calls `Store::forget`); the context's cache has no store, so on the roads of pod-ws and
  pod-proxy a refused list stays in the file until its time ends, as a resolver's cache keeps a record for its TTL,
  and each run tries it first (a server's retry configs then give it one more hello). podssh's own road forgets it at
  once. `docs/cli.md` says so; the manual's sentence is true as it stands.
- **The ask of the main session's COORD issue `(to podcrates)`:** in `pod-tls`, a store for the context's own cache,
  `Ech::with_store(store)` or `Ech::set_store(&self, store)` (an `OnceLock` in the cache), so that `Cache::refused`
  forgets on each road. Then `KeptRecords` and podssh's second cache (`ech::lists`) go, and `ech::open` takes
  `pod_tls::ech::open` again.

## Prove

`cargo test -p podssh-ws --lib ech` and a CLI test with a stand-in resolver that counts its reads; by hand, two runs of `relay status` through a logging proxy: one read.

## Correction

2026-12-10. No variable names podssh's resolvers of DNS over HTTPS, so the CLI test's stand-in resolver is a proxy of
the test that refuses each CONNECT and counts those to the resolvers: `cargo test -p podssh-cli --test ech_lists`.

## Done

2026-12-10, Linux x86_64. `podssh_ws::ech::KeptRecords` reads `ech-lists.txt` before the resolvers on the roads of
pod-ws and pod-proxy (the relay's), and keeps what they answer; a failed read is not kept. A list that a server refuses
stays in the file until its TTL on those roads, as their cache cannot forget it (the manual says so). Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1272 to T-1275, T-1278 and T-1282: 5,274 passed, and the 4 that failed are T-1226's; clippy of the workspace, of `podssh-relay` with `serve,plain-ws,quick,quic` and of `podssh-cli` with `iroh-test`, `-D warnings`, clean (after the merge's repairs: a `shown` hidden by a parameter in `open.rs`, one `derp::race` with the timeout in `ssh/node.rs`, `Bound::OWN` of the iroh road's record);
among them ECH-5 and `--test ech_lists` (`proxy` and `ping` under `yes`, with a kept "no list" and without, counting
the CONNECTs to the resolvers). The ask of pod-tls (`Ech::set_store` for the context's cache) is COORD-196.

# T-1274: A proxy's refusal of CONNECT echoes its HTML page, and `relay rank` and `ping` blame the relay for a proxy's page

**Source:** the eleventh outside black-box pass of T-809 (two testers with the debug binary of `main` at `23d31a7`; the documents alone; `relay serve` (with `--quic yes`, `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own and a stand-in relay with no reverse road, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A proxy that answers CONNECT with 403 or 405 and a page of HTML: `ssh`, `proxy`, `pipe` and `doctor` print the page's
first line, `<script>` and all (`the proxy 127.0.0.1:PORT refused CONNECT relay.test:PORT: 403 Forbidden: <!DOCTYPE
html>...`; `doctor` on about seven lines). Control bytes are stripped. A proxy that ends TLS and refuses the upgrade
with a page: `relay rank` and `ping` say `the relay refused the session: HTTP 403: <!DOCTYPE html>...`, the relay
blamed and the HTML shown, where T-1258 made the other commands say the way's line. The manual says a proxy's page is
said as the way's, with no HTML.

## Premise

The tester's proxies; T-1258's `podssh_relay::open::way`, which `relay rank` and `ping` do not take, and the CONNECT refusal's line of pod-proxy.

## Approach

One rule for a proxy's answer, at CONNECT and at the upgrade: no markup echoed (a page of markup says "a page of the
proxy's"), and the way's words, never the relay's. `relay rank`'s probe lines and `ping` take `open::way`. Where the
CONNECT line is pod-proxy's, podssh rewords it and asks podcrates.

## Decision

2026-12-10, read at the code (a drafting agent).

- **The Premise holds, at both places.** At CONNECT the line is `pod-proxy`'s, at the tag that podssh pins
  (`v0.93.0`): `exchange` joins the status line's reason and `first_line_of_body`, the first line of the body, made
  one line and at most 512 bytes (`PodUtils/podcrates:crates/pod-proxy/src/connect.rs`), and `DialError::ProxyRefused`
  says `the proxy P refused CONNECT T: STATUS REASON` (`PodUtils/podcrates:crates/pod-proxy/src/error.rs`). A page on
  one line is echoed whole, its `<script>` too; `pod-ws` says a dial's error as it came, and `pod-relay`'s
  `OpenError::lines` takes `error.to_string()` as the line. `doctor`'s seven lines are its checks that each meet the
  same refusal (the token, the relay, the forward, each CONNECT probe), each by `podssh_ws::text::said`. At the
  upgrade, `ping`'s leg (`crates/podssh-cli/src/ping/relay.rs`), which `relay rank`'s probes and a session's rank in
  its background take, said `pod-ws`'s `ConnectError::Refused` as it displays: `the relay refused the session: HTTP
  403: BODY`; T-1258's `open::way` reads a `Failure`, which the leg has not.
- **One rule, in `podssh_ws::text`, the module through which podssh says a peer's words** (`markup`, `PROXY_PAGE`,
  `pages_said`, in `crates/podssh-ws/src/text.rs`). A line that holds a lead of a peer's answer as the last thing of
  its error (` refused CONNECT `, `pod-relay`'s failed mint, `pod-ws`'s refused upgrade, `pod-relay`'s 502) and then a
  tag of markup says the page as a page: "(a page of the proxy's)" after CONNECT, where the proxy is named; "(a page of
  markup, not shown)" after the others, where the line cannot tell a proxy's page from another server's. What comes
  before the page stays (the status, its reason, a proxy's words in plain text); what follows the page's last `>`
  stays from its first `; ` (a caller's clause), and the rest of the page goes. Plain text stays on its one line.
  `open::way` takes `markup` and the words of a page from there, so the upgrade and CONNECT say a page alike.
- **Where it applies:** `text::said` (each error that a command says by it: `doctor`'s checks, `pipe`'s `tcp:`, the
  token's line of `ping`); `open::words` and `Heard` (each line and note of a relay opener: `ssh`, `proxy`, `pipe`,
  `doctor`'s forward line), whose filter of a host that a note said now compares the same shown form, a refusal of
  strict as strict's too; `doctor`'s `Report::line`, once for each detail; the layer's lines
  (`crates/podssh-cli/src/relay_layer.rs`); and the first road's line of `cleartext_end`. `ping`'s leg says a refused
  upgrade by `open::way::upgrade`: by its source, as `told` says it in each other command, so a proxy's page is
  "the way refused the WebSocket upgrade with a page of the proxy's (HTTP 403), not the relay's"; and a cached token is
  dropped and minted again only for a 403 that is the relay's own, never for a page that no relay read.
- **The codes do not move:** only words change. `proxy` and `pipe` still end 77 for a proxy's 403 and 69 for its 405
  (`proxy::sysexit` reads the status of `DialError::ProxyRefused`), `ssh` 255, `doctor` 1, `ping` and `relay rank` 69.
- **Lost:** (1) a typed rewrite alone (a new `DialError` with its reason cleaned, put in the `Failure`'s place): a note
  of `pod-relay` reaches podssh as text, and `doctor` builds its details with `format!`, so the rule has to read a
  line; the typed reading stays where a line is not needed (`way::source` in the leg). (2) Any `<` and `>` in any line
  as markup: podssh's own words name placeholders (`<HOST>`), so a lead marks where a peer's words start. (3) The page's
  title as its one word: still the proxy's words in a line of podssh's, as T-1258 ruled. (4) A cut at the end of the
  line: a caller's clause after the error (`doctor`'s `; another relay host may be allowed`) would go with the page.
  (5) Say the leg's refusal by its words alone (`way::note` of the line): the leg holds the status and the body typed.
- **The limit:** a page whose first tag the 512 bytes of `pod-proxy` cut before its `>` holds no tag by the rule, and
  is echoed as it came, as text; a proxy's first line of plain text that holds a tag later loses that tag and the rest
  of the line.
- **The ask of the main session's COORD issue `(to podcrates)`:** in `pod-proxy`, `DialError::ProxyRefused` keeps the
  body apart from the reason (`reason` the status line's alone, `body: Option<String>`), and its `Display` says a body
  of markup as "a page of the proxy's", with no word of it; in `pod-ws`, `ConnectError::Refused`'s `Display` and in
  `pod-relay`, `TokenError::Failed` and `OpenError::lines` of a 502, the same rule for a body of markup (one predicate,
  `pod_core::text`); and in `pod-relay`, a line of a refused upgrade that `way_refusal::upgrade_refused` reads as the
  way's in the way's words (the ask of T-1258 in COORD-193). Then `pages_said` and `way::upgrade` can go.

## Prove

`cargo test -p podssh-cli --test http_road_cli` with the proxy's answers as a table (CONNECT 403/405 with HTML and with text, an upgrade's page) against each command's line.

## Done

2026-12-10, Linux x86_64. `podssh_ws::text::pages_said` says a proxy's page as "(a page of the proxy's)" after a refused
CONNECT and a page of markup at the upgrade as "(a page of markup, not shown)", in each line that `said` gives, in
doctor's, the layer's and the first road's; the leg of `ping` and `relay rank` says a refused upgrade by `way::upgrade`
and mints again only after the relay's own 403. Exit codes do not move. Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1272 to T-1275, T-1278 and T-1282: 5,274 passed, and the 4 that failed are T-1226's; clippy of the workspace, of `podssh-relay` with `serve,plain-ws,quick,quic` and of `podssh-cli` with `iroh-test`, `-D warnings`, clean (after the merge's repairs: a `shown` hidden by a parameter in `open.rs`, one `derp::race` with the timeout in `ssh/node.rs`, `Bound::OWN` of the iroh road's record); among them the table of
`text.rs`, `a_proxy_s_page_at_connect_is_said_as_a_page_once`, and `--test http_road_cli` with `proxy_pages` (403 and
405 with HTML and with text against `ssh`, `proxy`, `pipe` and `doctor`; an upgrade's page against `ping` and `relay
rank`). The asks of pod-proxy, pod-ws and pod-relay are COORD-196.

# T-1275: Under strict, a failed read of the HTTPS record is said as the relay's TLS failing

**Source:** the eleventh outside black-box pass of T-809 (two testers with the debug binary of `main` at `23d31a7`; the documents alone; `relay serve` (with `--quic yes`, `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own and a stand-in relay with no reverse road, all on the loopback), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Where the resolvers of DNS over HTTPS answer with another certificate (a proxy that ends TLS), `PODSSH_ECH=strict
podssh ssh|proxy|pipe` says `each relay host failed, and the TLS of relay.test:PORT failed on the way (a certificate for
default.domain, not 1.1.1.1)`, then takes the cleartext road: `pipe` carries the session and exits 0, `proxy` exits 77
for the cleartext road's 403. The certificate is the resolver's; the relay's TLS was never tried.

## Premise

The tester's runs; the strict refusal's `Tried` as the cleartext road reads it.

## Approach

The strict refusal is its own cause: the line says that strict sent no plain hello because the record could not be
read (and why), not that the relay's TLS failed; whether the cleartext road follows a strict refusal is a decision to
write (the manual says it still names the host).

## Decision

2026-12-10, read at the code (a drafting agent).

- **The cause.** Under strict, pod-tls refuses a name with no list read as `Failure(Stage::Tls, Class::Unavailable,
  "NAME: the read of its HTTPS record failed (WHY); with PODSSH_ECH=strict no plain hello went")`; pod-ws makes it a
  `ConnectError::Tls`, said "TLS with the relay failed: ...". pod-relay's cleartext road takes each such failure for a
  TLS that failed on the way (`cleartext::may_help`, `PodUtils/podcrates:crates/pod-relay/src/cleartext.rs`, at
  `v0.93.0`), and its note gives the cause by `pod_tls::handshake_cause` of the text, which finds the resolver's
  certificate words inside the read's failure: "the TLS of relay.test:PORT failed on the way (a certificate for
  default.domain, not 1.1.1.1)". The relay's TLS was never tried. All three are podcrates' code (Rule Q3); podssh holds
  the fault in its own glue.
- **No cleartext road follows a refusal of strict; under strict, none at all.** podssh's context gives pod-relay
  `cleartext: "no"` under strict (`podssh_relay::cleartext::setting`, beside T-1259's `quic_road::setting`), whatever
  `PODSSH_CLEARTEXT` says, and `cleartext::on` takes the same rule, so the `ws://` forms of the forwarders go too. The
  road's ground is a TLS that failed on the way, and a refusal of strict is the client's own: the relay was not
  tried. And in cleartext each hop reads the host, the target and a token of one session, which is more than the
  plain hello that strict held back. The manual's "(the cleartext road still names the host)" goes; it says that no
  cleartext road follows. Lost: (1) the road after a refusal of strict, as the manual said: a user who asked for
  strict would get the session in cleartext with exit 0 (the tester's `pipe`); (2) an explicit `PODSSH_CLEARTEXT=yes`
  winning over strict: two asks that contradict, and strict is the narrower, as with QUIC; (3) holding the road only
  after a refusal of strict, and keeping it after a real failure on the way to a host that strict lets go plain (an
  address, a name of one label): only pod-relay sees which attempt failed how, so it is the ask below.
- **The line names strict and the record's read:** `podssh_relay::open::strict_said` rewrites pod-ws's "TLS with the
  relay failed: NAME: WHY; with PODSSH_ECH=strict no plain hello went" (the end is pod-tls's own
  `Outcome::Strict(..).words`) as "PODSSH_ECH=strict sent no plain hello to NAME, as WHY", in each line of a failure
  (`open::words`, `Heard::words`) and each note (`Heard::say`), and in `ping`'s and the rank's leg. WHY is pod-tls's:
  "the read of its HTTPS record failed (...)", "the name publishes no list", "the sealed hello failed (...)". Any
  other line stays as it came, so a change of either crate's words leaves a true line, and the table
  (`a_refusal_of_strict_ech_is_said_as_strict_s`) fails on it. The code stays 69 (`ssh` 255): the cause is the TLS
  road's, a `ConnectError::Tls`. Lost: a match on pod-tls's `outcome(name)` beside the words: a line of `ping` holds
  no error to match, and the words are the one thing every path keeps.
- **The ask of the main session's COORD issue `(to podcrates)`:** in `pod-tls`, a typed cause of a refusal of strict
  (a `Failure` whose cause is `ech::Refused { name, outcome }`, or a stage of its own), so that no caller reads words;
  in `pod-ws`, a `ConnectError` of its own for it (not `Tls`), said as strict's; in `pod-relay`, `cleartext::may_help`
  false for it and `tls_cause` never searching its text. Then podssh's `strict_said` goes, and the cleartext road
  under strict can follow a real failure on the way to a host that strict lets go plain.

## Prove

`cargo test -p podssh-cli --test http_road_cli` with a resolver whose TLS fails under strict: the line names the record's read and strict.

## Done

2026-12-10, Linux x86_64. Under strict, no cleartext road at all (`podssh_relay::cleartext::setting`, the forwarders'
`ws://` forms with it), whatever `PODSSH_CLEARTEXT` says; and `podssh_relay::open::strict_said` says a strict refusal
as "PODSSH_ECH=strict sent no plain hello to NAME, as the read of its HTTPS record failed (...)". Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1272 to T-1275, T-1278 and T-1282: 5,274 passed, and the 4 that failed are T-1226's; clippy of the workspace, of `podssh-relay` with `serve,plain-ws,quick,quic` and of `podssh-cli` with `iroh-test`, `-D warnings`, clean (after the merge's repairs: a `shown` hidden by a parameter in `open.rs`, one `derp::race` with the timeout in `ssh/node.rs`, `Bound::OWN` of the iroh road's record);
among them the table `a_refusal_of_strict_ech_is_said_as_strict_s`. The ask of a typed cause (pod-tls, pod-ws,
pod-relay) is COORD-196.

# T-1282: Under `PODSSH_ECH=strict`, `chat --irc`'s TLS to the IRC server and `doctor`'s cleartext line keep their old ways

**Source:** T-1272's and T-1275's drafting agent, read at the code beside them, 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Two places that T-1272 and T-1275 did not move: `chat --irc` over a relay session opens TLS to the IRC server with
`podssh_ws::tls::connect_over`, which pod-tls never seals and never holds back under strict (a plain hello naming the
IRC server, inside the relay's stream); and `doctor`'s cleartext line still says podssh takes the cleartext road
under strict, which T-1275 turned off.

## Premise

`crates/podssh-cli/src/chat/irc.rs:187` (`connect_over`); `crates/podssh-cli/src/doctor/relay_checks.rs:87` (`cleartext::check`).

## Approach

`chat --irc` takes the sealed opener (pod-tls's `open` over the relay's stream, or a check of `ech::wanted` that refuses
under strict with the strict line), and `doctor`'s cleartext line says the road is off under strict.


Also T-1281's item 6(b): with `ECH strict` in the settings file and no variable, the strict lines name
`PODSSH_ECH=strict`; they name the setting that chose it.

## Decision

2026-12-10, read at the code (a drafting agent).

- **`chat --irc` refuses under strict; it does not seal.** pod-tls at `v0.93.0` seals a hello only where it dials
  (`ech::open` takes a target and a dialer); `Context::connect_over` over a given stream has no ECH. So no sealed hello
  can be sent over the relay's stream from podssh's side. Under strict, the TLS to the IRC server is refused before any
  connection (relay or `--direct`) where `ech::wanted` holds for the server's name and trust: the function
  `podssh_ws::ech::stream_held` (the twin of `quic_held`, T-1262), the strict line, exit 69 (`EX_UNAVAILABLE`, final).
  An address, a name of one label, and a TLS of the caller's own roots are not held, as strict holds a TCP road for
  those no more. Under `auto` and `yes` the hello stays plain, as before: ECH over a stream is a feature of pod-tls,
  asked for by a COORD issue `(to podcrates)` (an `open` over a stream whose hello a list seals); until it is there a
  sealed hello inside a relay stream is not possible, and the IRC server's name is seen by the server's network only
  (the relay's stream is end-to-end encrypted to the server's TLS). Lost: (1) a check inside
  `podssh_ws::tls::connect_over`: it also serves the quick tunnel's edge, the address probe of `doctor` and a test, whose
  hellos are other roads' and are held by their own rule; (2) a refusal at the end of `Ready`'s build, before the
  network: `connect` is each try's start, and its `Final` ends the run the same, with no reconnect loop; (3) a refusal
  under `auto` too: it would break `chat --irc` for a name that publishes no list, where nothing is asked to be sealed.
- **`doctor`'s line says that the road is off under strict**, as T-1275 made it (`podssh_relay::cleartext::setting`,
  which the line takes as the road's own rule, so they cannot differ). The probes still run and their facts stay in the
  line, as they say what the path does to a request in cleartext; only the closing clause changes, for the relay's line
  and the forwarder's (`ws://` forms go with the road). Lost: a line that hides the probes under strict, which loses a
  fact that the user can still use (a policy that cuts cleartext).
- **Tests:** a table of `stream_held_by` over each mode, name and trust (`ech_tests.rs`); the doctor line's table and a
  test that the rule is the road's (`doctor/cleartext.rs`). No test of the connection: the wiring is one call before the
  stream, in `chat/irc.rs`.

## Prove

`cargo test -p podssh-cli --lib chat::irc` and `--lib doctor::`: strict refuses the IRC server's plain hello, and doctor's line says the road is off.

## Correction

2026-12-10. `http_road_cli` would need a resolver whose TLS fails, and no variable names podssh's resolvers. The table
of the lines is podssh-relay's (`cargo test -p podssh-relay --lib open`, `a_refusal_of_strict_ech_is_said_as_strict_s`),
and T-1272's `rank_strict` (`cargo test -p podssh-cli --test relay_rank`), whose proxy refuses the resolvers, holds
the strict line in `proxy`, `ping` and `relay rank`.

2026-12-10, read at the code (a drafting agent). The Premise holds at its lines, with two additions. `chat --irc --direct`
takes the same plain TLS (`dial::stream`, then `connect_over`), so the refusal sits before both ways. And `doctor`'s
cleartext line is made in `crates/podssh-cli/src/doctor/cleartext.rs` (`verdict`, `forwarder_verdict`), which
`relay_checks.rs:87` only calls; the forwarder section's line said the same of the `ws://` forms.

## Done

2026-12-10, Linux x86_64. Under strict, `chat --irc` refuses a TLS server whose hello would be plain
(`podssh_ws::ech::stream_held`, before any stream, 69), as pod-tls seals no hello over a given stream; `doctor`'s
cleartext line says strict turns the road off. Measured: `cargo test --workspace --no-fail-fast` on the batch of T-1272 to T-1275, T-1278 and T-1282: 5,274 passed, and the 4 that failed are T-1226's; clippy of the workspace, of `podssh-relay` with `serve,plain-ws,quick,quic` and of `podssh-cli` with `iroh-test`, `-D warnings`, clean (after the merge's repairs: a `shown` hidden by a parameter in `open.rs`, one `derp::race` with the timeout in `ssh/node.rs`, `Bound::OWN` of the iroh road's record); among them the table of `stream_held` in `ech_tests` and
`doctor::cleartext`. T-1281's item 6(b), moved here, is not done: the strict lines still name `PODSSH_ECH=strict`
where the settings file chose strict; it is T-1284. The ask of ECH over a given stream (pod-tls) is COORD-196.

# T-1284: The strict lines name `PODSSH_ECH=strict` where the settings file chose strict

**Source:** the eleventh outside black-box pass of T-809 (T-1281's item 6(b), moved to T-1282 and left there), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

With `ECH strict` in the settings file and no `PODSSH_ECH`, each line of a strict refusal says `PODSSH_ECH=strict`,
which the user did not set.

## Premise

The words are the constant `podssh_ws::ech::STRICT` (`crates/podssh-ws/src/ech.rs`), used by `ech.rs`, `tls.rs`,
`podssh-relay`'s `quic_road.rs` and `quick/quic.rs`, and `doctor`'s `ech.rs`.

## Approach

The words come from where the choice came from: `PODSSH_ECH=strict` for the variable, `ECH strict in the settings file
FILE` for the file; one function in `ech.rs` that each user of the constant calls, and a table test.

## Decision

2026-12-10. `ech.rs` keeps the source beside the choice: `enum Source { Variable, File(Option<String>) }` in a static
next to `CHOICE`, set by `set_choice_from(choice, source)` (`set_choice` is `Variable`, which a library's caller
and `set_mode` mean). `strict_words()` gives `PODSSH_ECH=strict`, or `ECH strict (FILE:LINE)` (the place that the
settings reader keeps in `Value::at`), or `ECH strict (the settings file)` where the place is unknown. The constant
`STRICT` is removed, so that no user keeps the old words; each calls `strict_words()`. Lost: (a) a bool "from the
file" beside the choice (cannot carry the place); (b) the file's path alone (`Value::at` has the line, and a path
with no line is no better); (c) keeping the constant and patching each line by a replace in `pins.rs` (a second
copy of the words, and a line that a new fix adds says the wrong thing again); (d) the source inside `Choice` (a
`Copy` enum that `choice_for` compares with pod-tls's mode in many places). The tests that pin `PODSSH_ECH=strict`
run with no source set, where the variable's words are right; they stay. The table test is pure
(`Source::strict_words`), as the process's source is a global that a parallel test must not set.

## Prove

`cargo test -p podssh-ws --lib ech`: the table of the two sources and their words.

## Correction

2026-12-10, read at the code (a drafting agent). The Premise holds, with more users of the words: `open::strict_said`,
`ech::quic_held_by`, `ech::stream_held_by` and `doctor/cleartext.rs`'s `OFF` (T-1275 to T-1282) say them too. The
file's reader is `pins.rs`'s `ech_choice`; the choice is kept by `ech::set_choice`, with no record of its source. The
manual's sentences that say `PODSSH_ECH=strict` describe the variable, and stay.

## Done

2026-12-10, Linux x86_64. `podssh_ws::ech::Source` keeps where the choice came from beside it, and `strict_words()`
gives `PODSSH_ECH=strict` for the variable and `ECH strict (FILE:LINE)` for the settings file; each strict line takes
it (pod-tls's words, `quic_held`, `stream_held`, `open::strict_said`, QUIC's and the quick tunnel's notes, doctor's).
Measured: `cargo test -p podssh-ws --lib` (95, the table of the two sources), `-p podssh-relay --lib` (95), `-p
podssh-cli --lib` (1,728), `--test relay_rank` (7, `rank_strict` among them); clippy of the workspace and of the relay
role's features, `-D warnings`, clean. By hand, with `ECH strict` in a settings file and no variable: `proxy
--hysteria` to a named server says "ECH strict (FILE:1) sends no plain hello" (69), the same run with
`PODSSH_ECH=strict` says the variable's words; `ping` to a relay host whose record could not be read says "ECH strict
(FILE:1) sent no plain hello to relay.example.com" (pod-tls's words, fixed when the context is made, take the file's).

# T-1285: Under `PODSSH_ECH=strict`, the smee.io road and `doctor`'s TLS reference and Piping Server lines send a plain hello

**Source:** the twelfth outside black-box pass of T-809 (two testers with the debug binary of `main` at `d33169ed`; the documents alone; `relay serve` (with `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own (a chain that reads each ClientHello, refusals of CONNECT, a TLS-ending page) and a stand-in with no reverse road, on the loopback; the default relay briefly), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P1
**Effort:** S
**Status:** open

## Problem

Through a proxy that reads each ClientHello: `PODSSH_ECH=strict podssh node NAME TARGET` and a client's `podssh ssh
node://NAME` sent `sni=smee.io` with no ECH (four from the node, two from the client), and the node said it waits at
smee.io; `PODSSH_ECH=strict podssh doctor` sent plain hellos to `github.com` (its TLS reference line), `ppng.io`,
`piping.onrender.com` and `p.kokoro.serv00.net` (its Piping Server lines), and said `ok` for them. Each other road and
line refused as strict says (the transit relay, croc, the DERP servers, the mailboxes, OpenTunnel).

## Premise

The tester's runs; the TLS of the smee.io road and of doctor's TLS reference and Piping checks, which do not take the sealed opener.

## Approach

Each TLS that podssh opens takes the rule of strict: the sealed opener, or a refusal with the strict line where its
hello would be plain. A table of each TLS opener of the tree (a test that greps for `connect_over` and `tls::connect`
outside the sealed opener, with a list of the ones that must stay and why) pins that no road is left out again.

## Decision

2026-12-10, read at the code (a drafting agent).

- **The smee.io road, and with it the file hosts' and the bucket's, take the sealed opener.** Each dialed its own TLS:
  `podssh_relay::smee::http::tls` took podssh-ws's TCP, then a `tokio_rustls::TlsConnector` of its own, which no mode
  seals and strict never holds; `filehost_road.rs` and `bucket::dial_of` take the same function. It now calls
  `podssh_relay::https_dial::tls` (a new module, `crates/podssh-relay/src/https_dial.rs`), which opens by
  `podssh_ws::client::open_tls_offering`: pod-ws's `Way::open_tls` over podssh's way, the road of the relay's TLS. So a
  hello is sealed where the process asks and the name publishes a list, and under strict the dial fails with strict's
  line (`PODSSH_ECH=strict sent no plain hello to smee.io, as ...`, by `open::strict_said`), and nothing is sent. Each
  other failure names the server, never "the relay" (pod-ws's words of a TLS failure).
- **The Piping Server road takes it too, not doctor's lines alone.** `piping_road::http`, which doctor's Piping lines
  and the road itself (`node`, `ssh node://`) take, used pod-piping's `dial::tls`: the way's TCP, then a TLS of its
  own. It takes `https_dial::tls` with HTTP/2 then HTTP/1.1 by ALPN, as pod-piping offered. Under strict each public
  server's line fails with strict's words, as the transit relay's, the mailboxes' and OpenTunnel's do.
- **A TLS over a stream that is open already refuses under strict in `podssh_ws::tls_over` itself.** pod-tls seals a
  hello only where it dials. The callers of `tls_over` are the doctor's TLS reference and hop probes, an `ssh+tls://`
  hop (podssh-ssh), frp's TLS server, Pinggy's TLS leg and Pinggy's node link: none had a hold. `ech::over_held` (with
  `held`, the rule that `quic_held` and `stream_held` share) refuses where `ech::wanted` holds under strict, as a
  `ConnectError::Config` with the line "`PODSSH_ECH=strict` sends no plain hello to NAME, and a TLS over a stream that
  is open already cannot be sealed": the user's own setting refused it, a new try meets the same end, and each caller
  says the error as its line. A caller's own roots (Pinggy's pinned key), an address and a name of one label go on, as
  strict holds a TCP road for those no more. doctor's reference checks first and says `????` ("not tried"), with no
  dial: it is a reference, not a road, and the diagnosis then has none. Under `auto` and `yes` the reference's hello
  stays plain over the CONNECT probe's stream, as before (github.com publishes no list, so a sealed opener would go
  plain too).
- **The table** is the test target `crates/podssh-cli/tests/tls_openers.rs`: it reads each source file of the crates
  (tests, examples and test modules' files aside), finds each line that opens TLS outside the sealed road
  (`TlsConnector`, `connect_over(`, `tls_over(`, `dial::tls(`, `ClientConnection::new`, comments aside, a name that
  ends another, as `https_dial::tls(`, aside), and holds it to a table of each file, call, count and why it may stay.
  A new opener, or one that went, fails it until the table says why. Lost: (1) a check of `ech::wanted` at each
  caller of `tls_over` (six places, and a seventh forgets it); (2) the hold inside `tls::connect_over` too: it serves
  the quick tunnel's edge, with cloudflared's roots and a line of its own (T-1262), and `chat --irc` holds before it
  (T-1282); (3) the table in `--lib`: podssh-cli's `lib.rs` is full, and a test target reads the tree as well; (4) a
  grep in `scripts/check-repo.py`: the rule asks a test of Rust beside the code, and the table's reasons live there.
- **The ask of the main session's COORD issue `(to podcrates)`:** in `pod-piping`, `dial::tls` opens by
  `Way::open_tls` with its ALPN, as `pod-derp` and `pod-opentunnel` do, so that a consumer's Piping road seals and
  holds strict with no dial of its own; then `https_dial` serves smee.io and the file hosts alone. And the ask of
  COORD-196 again: ECH over a given stream in pod-tls, so that `tls_over`'s hold can become a sealed hello.

## Prove

`cargo test -p podssh-cli --lib` with the table of TLS openers; by hand, the tester's chain proxy under strict: no `ech=False` hello.

## Correction

2026-12-10, read at the code (a drafting agent). The Premise holds, and the hole is wider: the Piping Server road
itself (not only doctor's lines), the file hosts' road and the bucket's (they take smee.io's dial), and each TLS over
an open stream (`podssh_ws::tls_over`: an `ssh+tls://` hop, frp's TLS server, Pinggy's TLS leg, doctor's hop probes)
sent a plain hello under strict. The table is a test target of its own, so the Prove is `cargo test -p podssh-cli
--test tls_openers`.

## Done

2026-12-10, draft, UNVERIFIED (nothing built or run). `podssh_relay::https_dial::tls` opens the TLS of the smee.io,
file-host, bucket and Piping Server roads by `podssh_ws::client::open_tls_offering`; `podssh_ws::tls_over` refuses a
plain hello under strict (`ech::over_held`); doctor's TLS reference is `????` under strict; the table of TLS openers
is `crates/podssh-cli/tests/tls_openers.rs`. Files: `crates/podssh-relay/src/https_dial.rs` (new),
`crates/podssh-relay/src/lib.rs`, `crates/podssh-relay/src/smee/http.rs`, `crates/podssh-cli/src/piping_road.rs`,
`crates/podssh-ws/src/ech.rs`, `crates/podssh-ws/src/tls_wrap.rs`, `crates/podssh-cli/src/doctor/diagnosis.rs`,
`crates/podssh-cli/src/man/facts/roads.rs` (PODSSH_ECH), `docs/cli.md`, `crates/podssh-cli/tests/tls_openers.rs`
(new). The main session runs: `cargo todo remap docs/cli.md crates/podssh-ws/src/ech.rs
crates/podssh-relay/src/smee/http.rs crates/podssh-cli/src/doctor/diagnosis.rs`; `cargo fmt` of the changed files;
`cargo test -p podssh-relay --lib https_dial`, `cargo test -p podssh-ws --lib`, `cargo test -p podssh-cli --test
tls_openers`, `--test smee_road`, `--test node_piping`, `--test filehost_0x0`, `cargo test -p podssh-cli --lib`
(the manual's tables, doctor); clippy of the workspace; the manual's copies again, `cargo run -q -p podssh-cli --
man --llms index > llms.txt` and `cargo run -q -p podssh-cli -- man --llms full > llms-full.txt`; and by hand, through a proxy that logs each ClientHello, `PODSSH_ECH=strict
podssh node NAME TARGET`, `podssh ssh node://NAME` and `podssh doctor`: no plain hello to smee.io, ppng.io or
github.com.

# T-1286: A proxy's page is still echoed where the CONNECT names the target: `--direct`, the direct and forwarder fallbacks

**Source:** the twelfth outside black-box pass of T-809 (two testers with the debug binary of `main` at `d33169ed`; the documents alone; `relay serve` (with `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own (a chain that reads each ClientHello, refusals of CONNECT, a TLS-ending page) and a stand-in with no reverse road, on the loopback; the default relay briefly), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

Through a proxy that refuses CONNECT with an HTML 403 or 405: `podssh ssh --direct`, the default relay's direct and
forwarder fallbacks of `ssh` and of `proxy`, and `ssh --forwarder` say `the proxy P refused CONNECT github.com:22: 403
Forbidden: <!DOCTYPE html>...` (the forwarder line four times). T-1274's rule holds on the relay's road and in `pipe`.

## Premise

The tester's runs; the lines of these roads do not pass through `podssh_ws::text::said` or `pages_said`.

## Approach

The same rule on each road's line of a proxy's refusal: the CONNECT to a target, to a forwarder, to a fallback; and a
test over each road (`--direct`, a forwarder, the fallbacks) with the refusing proxy of T-1274's tests.

## Prove

`cargo test -p podssh-cli --test http_road_cli` (`proxy_pages`) extended to the direct road and the forwarders.

# T-1287: A failed run ends on a line that is not its failure: a public node's list, a resume that does not go on, an ECH line with no connection

**Source:** the twelfth outside black-box pass of T-809 (two testers with the debug binary of `main` at `d33169ed`; the documents alone; `relay serve` (with `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own (a chain that reads each ClientHello, refusals of CONNECT, a TLS-ending page) and a stand-in with no reverse road, on the loopback; the default relay briefly), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

1. `PODSSH_ECH=strict podssh ssh git@github.com` (and the run through a refusing proxy) ends on `podssh sends
github.com:22 to a public VLESS or Trojan node from the public lists ... at raw.githubusercontent.com`, though nothing
was sent; only `-v` gives why, and calls the list's host "the relay" (doctor does so for OpenTunnel and the DERP
servers). 2. Under strict and through a TLS-ending page with `PODSSH_HTTP_ROAD=no`, `ssh` and `proxy` say "the
resumable layer's first link failed (...): the session goes on with no resume", then fail (255, 77). 3. `doctor`'s ech
line says `ok ... the read of its HTTPS record failed ... so a plain hello named it` where the CONNECT was refused and
no hello went; the manual says `????` when no connection was made.

## Premise

The tester's runs; the last line of `ssh`'s race of fallbacks, the layer's first-link line (T-1281 item 6(a) holds only for one named host), and doctor's ech line.

## Approach

The end of a run names its failure, not the last road tried; a host that is not a relay is named by what it is; the
layer's line is said only where the session goes on; doctor's ech line is `????` with no connection.

## Prove

`cargo test -p podssh-cli --lib` (the end line of the race, the layer's line, doctor's ech line) and the CLI tests of `ssh` under strict.

# T-1288: Under ECH auto, each run pays a failed sealed hello again: about 3 s for each relay host where the way ends TLS

**Source:** the twelfth outside black-box pass of T-809 (two testers with the debug binary of `main` at `d33169ed`; the documents alone; `relay serve` (with `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own (a chain that reads each ClientHello, refusals of CONNECT, a TLS-ending page) and a stand-in with no reverse road, on the loopback; the default relay briefly), 2026-12-10
**Category:** defect
**Milestone:** M10
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

Through this host's proxy (which ends TLS), each sealed hello to a default relay host fails after about 3 s and a
plain hello follows: `podssh ssh git@github.com` takes 4.1 to 4.6 s under auto and 0.92 s with `PODSSH_ECH=no`; `ping`
4.08 s against 0.98 s. The memory of a failed sealed hello is kept for the run only, and the list is cached, so the
cost comes back on every run; `ping`'s line says `TLS 83 ms` and nothing of ECH, even at `-v`.

## Premise

The tester's timings; pod-tls keeps a refusal for 5 minutes in the process, and T-1273's file keeps lists, not refusals.

## Approach

Keep a failed sealed hello of a name for a time in the file of ECH (as a miss is kept), so the next runs go plain at
once; `ping` and `-v` say that the sealed hello failed and what it cost. Where the store is pod-tls's, ask podcrates.

## Prove

`cargo test -p podssh-ws --lib ech` (a failure kept and read back); by hand, two runs through a TLS-ending proxy: the second has no 3 s.

# T-1290: The smaller lines of the twelfth outside pass on the relay's roads

**Source:** the twelfth outside black-box pass of T-809 (two testers with the debug binary of `main` at `d33169ed`; the documents alone; `relay serve` (with `--relay-roads derp`), `serve`, `node`, OpenSSH's `sshd`, proxies of the testers' own (a chain that reads each ClientHello, refusals of CONNECT, a TLS-ending page) and a stand-in with no reverse road, on the loopback; the default relay briefly), 2026-12-10
**Category:** chore
**Milestone:** M10
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

1. Under strict, an NXDOMAIN of the HTTPS record is read again each run and not kept in `ech-lists.txt` (the manual
says a miss is kept), and the line says the read "failed"; through a refusing proxy one `ssh` run made 99 CONNECTs to
the 11 resolvers in 0.16 s.
2. FILES omits `ech-lists.lock`, `serve/NAME.run`, `serve/NAME.lock`; `serve NAME` makes an empty `detached/`.
3. `pipe`'s help says 77 for a proxy's refusal, where a 405 gives 69 (EXIT STATUS says a proxy's 403 or 407).
4. `chat --irc SERVER --direct` under strict says "a TLS inside a relay stream cannot be sealed" with no relay stream.
5. `ping` and `relay rank` say "the WebSocket upgrade failed: CONNECT through ..." where the CONNECT was refused.
6. `relay rank`'s `client_leg_ms` equals `open_p50_ms` exactly; `--forget --relay-host X` forgets each target's rank
   silently; a `relay-rank.json` of mode 0644 is said as "no rank is kept" and stays.
7. The DNS carrier's failure says "the DNS carrier: FILE: the dns carrier: ..." and a second line "a stream that this
   end did not start has one life".

## Premise

Each as the tester gave it; read the code of each before the change.

## Approach

Each line made true, or the manual moved to the code where the code is right; one table where a family shares a rule.

## Prove

`cargo test -p podssh-cli --lib` and the CLI tests of each item (`--test relay_rank`, `--test carrier_dns`, `--test http_road_cli`).
