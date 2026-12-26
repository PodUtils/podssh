# vendor/ — carried third-party source

Dependabot moves none of these copies, and cargo-deny passes over their
advisories, as each is a path package. Two watches stand in (T-341;
`docs/development.md`, "Updates"): `scripts/check-vendored.py`, each week,
fails when an upstream released what the line "Upstream read" of its section
does not name; `scripts/check-vendored-advisories.py`, on each push and each
day, fails on an advisory of advisory-db that names a copy's version. Read the
release or the advisory, judge it, then move the copy, or the line "Upstream
read" (or `deny.toml`'s ignores) with the day and the reason.

## tailscale-rs

- **Upstream**: <https://github.com/tailscale/tailscale-rs>
- **Commit**: `f4781c480e8d1376aed89f737beefe7425e8b866` (2026-09-29)
- **Upstream read**: `v0.7.1` on 2026-11-16 (T-799), and held: v0.7.0 moves
  each crate under `crates/` (38b80f3), so each patch would need a rebase,
  and b44db0d (an auth key refused as an error) changes the control runner
  and `src/lib.rs` that 0011 to 0028 patch; its fixes (half-closed accepts,
  cancel on drop) reach no path of podssh's, #439's unwraps and the
  WebSocket are still absent, and v0.7.1 only turns off cubic. Before it,
  `v0.6.1` on 2026-10-31, which the commit above is past. Its head moves each day; its releases are what the
  watch reads (T-341).
- **Vendored**: 2026-10-05, from the clone `.tmp/tailscale-rs`
  (MEASURED 2026-10-05: `git log -1 --format='%H %cd'` in that clone printed
  the sha above). The **import** is byte-identical to that clone except
  `.git/`, which was dropped; the **shipped tree** is that import plus the
  patch set below and `LOCAL-PATCHES.md`. The patch set applied to an export
  of the pristine commit gives the shipped tree, and `diff -r` then names
  `LOCAL-PATCHES.md` alone (measured on 2026-11-01 with the 29 patches,
  T-384).
- **License**: BSD-3-Clause, with the patent grant (`LICENSE`, `PATENTS`
  retained). CI files and the upstream `AGENTS.md` are retained for fidelity.
- **Local patch set**: `patches/*.patch`, described patch by patch in
  [`tailscale-rs/LOCAL-PATCHES.md`](tailscale-rs/LOCAL-PATCHES.md).

### Why vendored

- podssh needs DERP-over-WebSocket, which upstream does not implement
  (`ts_derp` dials TCP + `Upgrade: DERP` only), plus two reachable `unwrap()`
  panics fixed (upstream issue #439). Upstream declines external PRs (#291),
  so the changes are carried as a patch set over a pinned commit.
- A git or `[patch.crates-io]` dependency would add an external moving target
  to every build and would not carry the patches. A vendored subtree is
  reproducible and inspectable, and it keeps the third-party code out of
  podssh's workspace: the vendored tree has its own `[workspace]`, so its
  crates are not podssh workspace members. (The 500-line rule and the
  `CC=/nonexistent` gate scan `crates/` only; this tree is outside both.)
- podssh reaches the vendored crates later by path dependency from the adapter
  crate. To check the smoke property: `cargo metadata` in the podssh root must
  show only podssh's members.

### How to re-vendor

```sh
# 1. Fresh upstream checkout at the pinned commit (read-only scratch).
git clone https://github.com/tailscale/tailscale-rs .tmp/tailscale-rs-new
git -C .tmp/tailscale-rs-new checkout f4781c480e8d1376aed89f737beefe7425e8b866

# 2. Replace the tree, drop the clone's .git, keep everything else.
#    LOCAL-PATCHES.md is podssh-authored bookkeeping: keep the old copy.
cp vendor/tailscale-rs/LOCAL-PATCHES.md .tmp/LOCAL-PATCHES.md.keep
rm -rf vendor/tailscale-rs
cp -a .tmp/tailscale-rs-new vendor/tailscale-rs
rm -rf vendor/tailscale-rs/.git
cp .tmp/LOCAL-PATCHES.md.keep vendor/tailscale-rs/LOCAL-PATCHES.md

# 3. Re-apply the local patch set (each must exit 0).
for p in vendor/patches/*.patch; do
    patch -p1 -d vendor/tailscale-rs < "$p" || exit 1
done
```

When re-pinning to a newer commit, expect the patch set to need a rebase; the
patch files are the artifact to carry, and `git apply --check` against the new
pristine tree is the cheap way to detect drift. `Cargo.lock` is patched by
`0008`; regenerate it with `cargo update -p ts_derp` in the vendored tree after
a re-pin, and the diff should show only dependency-resolution changes.

### What this tree provides

`tailscale-rs/LOCAL-PATCHES.md` describes each patch, with its proof. In
short: DERP over a WebSocket to a pinned relay (`ts_derp::ws`), with the
ClientInfo JSON that the relay's parser expects; one HTTP CONNECT or SOCKS5
proxy for each connection of the node, to the control server and to DERP,
over the WebSocket too, by host name, with a `no_proxy` list and a bound on
each dial;
the runtime options that gate UDP off and pin the relay; the tailnet auth key
in memory that is cleared; a logout; and a test's CA beside the roots, from
`PODSSH_TS_TEST_CA_FILE`, for the stand-in control server of
`scripts/ts-headscale.sh` (0027, T-334).

Not done here: the home-region override, and connecting again after a drop
(T-104).

## russh

- **Upstream**: <https://github.com/warp-tech/russh> (once Eugeny/russh),
  the release 0.65.4 of crates.io, whose `.cargo_vcs_info.json` names the
  commit `4977b1afba8802137ac93f3e2c8bf916c35f437c`.
- **Upstream read**: 0.65.4 on 2026-11-23 (T-863), the copy's own release and
  the newest of crates.io; it and 0.65.3 fix seven advisories, six of them on
  paths of podssh's: its client took a host key and a signature of another
  algorithm than the negotiated one, `ssh-rsa` (SHA-1) among them
  (GHSA-66vf-xq4p-pg7q), grew its queue of replies on each USERAUTH_FAILURE
  that answered no request (GHSA-ppq4-8rhp-9xrq), and took an open's
  confirmation or failure for a channel that waited for none
  (GHSA-7qgr-cjxw-6vjf); its server still called the handler for a channel
  that the peer had closed with output queued (GHSA-m6v5-wqxv-mffh); its
  agent server, which `podssh agent` serves, leaked a timer task on each key
  added with a lifetime (GHSA-vfx7-2c3m-7fq5) and signed after a lock that
  came during `confirm_request` (GHSA-v3vc-7662-5hv7); the seventh,
  GHSA-xm3f-jwj9-3x8m, is russh-config's, which podssh does not take. Beside
  them: the client answers no global request that wants no reply (ee04c3b),
  a second LOCK of the agent no longer adds to its password, the server
  sends its banner at the first USERAUTH_REQUEST (b6219a7), and the MACs
  drop generic-array (f71a1b7). It still pins ssh-key 0.7.0-rc.12. Before
  it, 0.65.2 on 2026-11-16 (T-799): 0.65.1 fixed GHSA-736f-c93q-9fwx and
  GHSA-9264-jvgf-6w2f, the agent client's lock, unlock and remove that took
  a FAILURE for success (43a46d6), and padded ECDSA signatures, and took in
  0008's strict-kex order of a wrong guess for its server (7c59594); 0.65.2
  took rsa 0.10 and pinned ssh-key 0.7.0-rc.12.
- **Vendored**: 2026-11-02 (T-460) at 0.65.0, carried to 0.65.2 on
  2026-11-16 (T-799), and to 0.65.4 on 2026-11-23 (T-863), from the crate of
  crates.io whose SHA-256 is the index's checksum (`569d8c45...`). Two
  patches moved onto it: 0007's field `service_accept_due` beside upstream's
  new `banner_sent` of `AuthRequest`, and its auth request written behind the
  service request counted in upstream's `pending_auth_requests`, as each
  other request is (else the server's USERAUTH_FAILURE to it would be read
  as one that answers no request); 0013's field `step` and its `Step` beside
  upstream's new `pending_auth_requests` of the client's `Session`. Each
  other patch applied as it was, and each of the fifteen was written again
  as the diff of the tree before it, so each applies with no offset. The import is the published crate byte for byte, but
  `.cargo-ok`, a mark of cargo's own; the shipped tree is the import plus
  the patches of `patches/russh/`, in the order of their numbers
  (`0001-reply-data.patch`, `0002-window-target.patch` of T-661,
  `0003-publickey-signed-at-once.patch` of T-664, `0004-window-low.patch` of
  T-670, and `0005-channel-open-raw.patch` and `0006-chisel-ssh-id.patch` of T-490,
  `0007-auth-behind-service-request.patch` of T-680, `0008-kex-guess.patch` of T-752,
  `0009-server-window-on-read.patch` of T-118, `0010-sk-flags.patch` of T-774, `0011-write-beside-read.patch` of T-772,
  `0012-agent-comment.patch` of T-818, `0013-loop-step.patch` of T-780,
  `0014-unimplemented.patch` of T-854, `0015-host-key-signer.patch` of
  T-856, `0016-agent-certificates.patch` of T-963 and T-964, written on
  2026-11-25 on the tree of the fifteen, `0017-certificate-auth.patch`
  of T-1078, written on 2026-12-02 on the tree of the sixteen,
  `0018-pending-banner.patch` of T-1098, written on 2026-12-03 on the tree of
  the seventeen, `0019-open-failure-text.patch` of T-1111, written on
  2026-12-03 on the tree of the eighteen, `0020-agent-empty-lock.patch` of
  T-1209, written on 2026-12-09 on the tree of the nineteen, `0021-agent-key-order.patch` of T-1213, written on
  2026-12-09 on the tree of the twenty, `0022-server-debug.patch` of T-1234, written on
  2026-12-09 on the tree of the twenty-one, `0023-client-window-on-read.patch` of GitHub #459,
  written on 2026-12-25 on the tree of the twenty-two, `0024-end-of-a-closed-channel.patch` of
  GitHub #459, written on 2026-12-25 on the tree of the twenty-three, `0025-server-answers-close.patch`
  of GitHub #459, written on 2026-12-25 on the tree of the twenty-four, `0026-break.patch` of
  GitHub #459, written on 2026-12-25 on the tree of the twenty-five, `0027-packet-size-now.patch` of
  GitHub #456, written on 2026-12-26 on the tree of the twenty-six, and `0028-output-buffer-rest.patch` for a
  home of `podssh mux`, of 2026-12-26 on the tree of the twenty-seven), and nothing else.
- **License**: Apache-2.0, as its `Cargo.toml` says.
- **How podssh uses it**: the root `Cargo.toml` puts it in the place of the
  release with `[patch.crates-io]`, and excludes it from the workspace, so
  its tests, examples and benches are not podssh's; `fuzz/Cargo.toml` does
  the same. The crates require 0.65.4 (T-863), and the
  lock files' `russh` entries have no source and no checksum, as a path
  package has none. `scripts/check-repo.py` fails when a lock leaves the
  patch unused, as it would after an update of russh that did not move it.

### The patches

| Patch | Files | Why |
| --- | --- | --- |
| `patches/russh/0003-publickey-signed-at-once.patch` | `src/auth.rs`, `src/client/encrypted.rs`, `src/client/mod.rs` | podssh T-664: russh's client sends each public key as a query first (`USERAUTH_REQUEST` with FALSE), and signs only after the server's `USERAUTH_PK_OK`: a round trip that RFC 4252, section 7, lets a client leave out for a key that the server takes. The patch adds `auth::Method::PublicKeySigned` and `Handle::authenticate_publickey_signed`, whose first request carries the signature, built by the code that answers a `USERAUTH_PK_OK` (`client_send_key_signature`), so its bytes are those of the second request of a query; a server that does not take the key answers with a failure, as to a query. OpenSSH's client sends such a request for a key file with no `.pub` beside it. podssh sends it for the key that a host took last (`crates/podssh-ssh/src/accepted.rs`). Proven by the test `client::encrypted::tests::a_key_signed_at_once_is_one_request_with_its_signature` (the request's bytes, and its signature checked as a server checks it), and in podssh by `crates/podssh-ssh/tests/cold_connect.rs` against russh's server. Since this patch, podssh calls a method that the published crate lacks, so T-460's plant `t460-published-russh` takes 0001 out of the copy in place of the published crate. |
| `patches/russh/0001-reply-data.patch` | `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/reply_data.rs` (new) | podssh T-460, GitHub #83 and #85: russh's client ended the whole connection when a reply to a global request held data after its type: `ensure_end` on each failure, before it looked at which request the reply answers, and on a success of a keepalive, a ping, `no-more-sessions@openssh.com` or a cancel; and it read a success of `tcpip-forward` with more than a port as a refusal. RFC 4254, section 4, lets a success carry "response specific data", and Go's x/crypto/ssh sends data in a failure too (`Request.Reply(false, payload)`): its servers answer a keepalive that they do not know with one, so each quiet session on them died at the first keepalive, and `-R` that they refuse as a lost connection. OpenSSH's client reads none of such data. The patch drops the data that a request needs none of, with a debug line, and reads the port of a success of `tcpip-forward` before the rest. Proven by the tests of `src/client/reply_data.rs`, in russh's own way of crafted packets, and in podssh by `scripts/interop-go-ssh.sh` against a server of x/crypto/ssh. |
| `patches/russh/0002-window-target.patch` | `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/window_target.rs` (new) | podssh T-661: russh's client adjusted each channel's window to its configured window alone; the target that its handler's `adjust_window` returned was kept in the session and never read, so no client could hold a bulk channel's window while the user types. The patch adds `Handler::window_target(channel, window) -> u32`, asked at each data message of a channel before russh decides whether to adjust its window: its answer is that channel's target, and the default, `window`, keeps russh's behaviour, as 0 does. A window already granted is never taken back (RFC 4254, section 5.2): a smaller target withholds the next adjusts. `adjust_window` still hears each adjust that went out. Proven by the tests of `src/client/window_target.rs`, in the way of crafted packets of `reply_data.rs`, and in podssh by `crates/podssh-ssh/src/pace/wire_tests.rs` against russh's server in the same process. |
| `patches/russh/0004-window-low.patch` | `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/window_target.rs`, `src/session.rs` | podssh T-670: russh adjusted a window to its target only once less than half of it was left, so a window that bounds the flow let about half of itself through each round trip: the rate that podssh measured from it gave back the same window, which never grew while the user typed on a long path. The patch adds `Handler::window_low(channel, target) -> u32`, the room left under which russh adjusts a channel's window to its target, asked after `window_target` at each data message; the default, half the target, keeps russh's behaviour, as 0 does, and a room over the target is the target, so no adjust takes a window back. `Encrypted::adjust_window_size_below` takes the room; `adjust_window_size`, which russh's server calls, keeps the half. Proven by the tests of `src/client/window_target.rs` (a room of a quarter used, one over the target, one of 0, and stderr's), and in podssh by `crates/podssh-ssh/src/pace/sim_tests.rs`. |
| `patches/russh/0005-channel-open-raw.patch` | `src/client/mod.rs`, `src/client/session.rs` | podssh T-490: russh's client opened only the channels of its own types (session, x11, direct-tcpip, direct-streamlocal), each with the data of its type; chisel's client opens a channel `chisel` whose data is the target `HOST:PORT` with no length before it, as Go's `ssh.Conn.OpenChannel(name, data)` sends a channel's data verbatim. The patch adds `Handle::channel_open_raw(kind, extra)` and `Session::channel_open_raw`, through russh's own `channel_open_generic`, so the channel's window, its packet size and its confirmation are those of each other channel; `Msg::ChannelOpenRaw` carries it to the session. Proven in podssh by `scripts/interop-chisel.sh` against chisel's own server; russh's server refuses a channel of a type that it does not know, so no test of russh's own covers it. |
| `patches/russh/0006-chisel-ssh-id.patch` | `src/ssh_read.rs` | podssh T-490: russh read an identification line only when it began `SSH-2.0-` or `SSH-1.99-`; chisel's client and server name their protocol in the place of the version (`SSH-chisel-v3-client`, `SSH-chisel-v3-server`), which Go's SSH takes, so russh waited for another line and ended the connection. The patch takes a line that begins `SSH-chisel-` too, and nothing else that it refused. Proven by russh's `test_ssh_id_chisel`, and in podssh by `crates/podssh-cli/tests/chisel.rs`, whose stand-in is russh's own server with chisel's line, and `scripts/interop-chisel.sh` against chisel's own server. |
| `patches/russh/0007-auth-behind-service-request.patch` | `src/auth.rs`, `src/client/encrypted.rs` | podssh T-680: russh's client wrote its first `USERAUTH_REQUEST` only once the server's `SERVICE_ACCEPT` of `ssh-userauth` came, a round trip of its own on each login; RFC 4253, section 10, names no wait, and a server reads its packets in order, so the request can follow the service request at once. The patch writes it so, marks the auth request `service_accept_due`, and takes that one `SERVICE_ACCEPT` in the auth's state; any other answer there is still an error. Proven in podssh by `crates/podssh-ssh/tests/cold_connect.rs` (`the_auth_request_follows_the_service_request_with_no_wait`: a link whose server's bytes come 400 ms late, three waits where russh's own way takes four), and against OpenSSH 9.6p1's sshd and Dropbear 2022.83 on a link of 120 ms. |
| `patches/russh/0008-kex-guess.patch` | `src/client/kex.rs`, `src/client/mod.rs`, `src/msg.rs`, `src/negotiation.rs`, `src/sshbuffer.rs` | podssh T-752: russh's client sent its KEXINIT only once the server's identification came, and its first key exchange packet only once the server's KEXINIT came; RFC 4253, section 7, lets a client send its KEXINIT at once with `first_kex_packet_follows` and the first packet of the key exchange that it guesses behind it, which a server whose first key exchange and host key algorithm are the client's answers at once, a round trip sooner, and another ignores. The patch adds `Config::first_kex_follows` (the identification, the KEXINIT and the guessed packet in one write; a group exchange is not guessed), `Names::peer_first` (the peer's first names, which podssh keeps for the next login, `crates/podssh-ssh/src/kex_first.rs`) and keeps the guessed exchange where the guess is right. russh's server took the ignored packet of a wrong guess for a violation of strict kex: its order now takes one guessed packet, as OpenSSH does. Proven by `crates/podssh-ssh/tests/kex_guess.rs` (a right guess an answer sooner, a wrong one none later; planted, each half undone, it fails), and against OpenSSH 9.6p1's sshd (right with curve25519 first: 662 to 535 ms on a link of 120 ms; wrong with sntrup761 first: 662 ms, as without) and Dropbear 2022.83 (596 to 525 ms). |
| `patches/russh/0009-server-window-on-read.patch` | `src/server/encrypted.rs`, `src/server/mod.rs`, `src/server/session.rs`, `src/session.rs` | podssh T-118: russh's server opened a channel's window again as the data arrived, whether or not anything read it, so a reader slower than the client (a child that reads nothing of its stdin, a target that reads slowly) was held only by the channel's queue of 100 messages, and past it the session loop waited in its send to that queue and served no other channel of the connection. The patch adds `server::Handler::window_on_read(channel) -> bool`, asked at each data message of a channel: true counts the data against the window and adjusts nothing; the default, false, keeps russh's rule. `Handle::grant_window(channel, bytes)` opens the window by the bytes that the reader took, as a `CHANNEL_WINDOW_ADJUST` of that amount (never past u32::MAX); it goes on the session's queue of its own replies (`priority_sender`), which neither a full queue of data nor a peer's closed window holds back. `Encrypted::take_window` and `Encrypted::grant_window` keep the count. Proven in podssh by `crates/podssh-ssh/tests/serve_pressure.rs` (a child that reads none of 32 MiB holds no other channel of its connection; the plant `t118-window-on-arrival`, the default answer, fails it), and by the tests of `podssh serve` against OpenSSH's client (`crates/podssh-cli/tests/serve_openssh.rs`: 5,000,000 bytes each way). |
| `patches/russh/0010-sk-flags.patch` | `src/server/encrypted.rs`, `src/server/mod.rs` | podssh T-774: a security key's signature (`sk-ssh-ed25519@openssh.com`, `sk-ecdsa-sha2-nistp256@openssh.com`, OpenSSH's PROTOCOL.u2f) carries a flags byte that the key signs: bit 0 says that the user touched the key, bit 2 that the key verified the user. russh's server verified the signature over the flags (ssh-key's `make_sk_signed_data`) and checked none of them, and gave its handler no way to read them, so a server could not refuse a signature made with no touch, as sshd does by default. The patch adds `VerifiedPublicKey::sk_flags`, the flags byte of the verified signature (None for any other algorithm), read from the bytes that ssh-key keeps (the flags, then the counter, at the end); the struct is `#[non_exhaustive]` and only russh builds it, so no caller changes. podssh serve refuses a signature with no touch unless the key's line says `no-touch-required`, and one with no verified user where it says `verify-required` (`crates/podssh-ssh/src/server/rules.rs`). Proven in podssh by `crates/podssh-ssh/tests/serve_options.rs` (`-- touch`: a key in software that signs with chosen flags; the plant `t774-touch-unchecked`, the check skipped, fails it). |
| `patches/russh/0011-write-beside-read.patch` | `src/sshbuffer.rs`, `src/lib_inner.rs`, `src/server/session.rs`, `src/client/mod.rs` | podssh T-772: each session loop, the server's and the client's, wrote its whole batch to the stream after each step and read nothing while it waited, so two russh loops over a pipe smaller than their batches (`tokio::io::duplex(1 << 16)`, a carrier with a small buffer) each waited in a write for the other's read, and stopped: 1 MB through `cat` stopped at 80 KiB each time. The patch writes what the stream takes at once (`PacketWriter::write_now`, a poll that waits for nothing), keeps the rest with an offset into the buffer, and writes it in the loop's `select!` beside the read (`write_some`, one cancel-safe write, then the stream's flush, which a TLS or WebSocket stream needs to send). The loop takes no more of its application's messages while 1 MiB waits (`OUTPUT_ROOM`), and stops reading too past 16 MiB (`OUTPUT_MOST`), so a peer that reads nothing holds a bounded memory; the last write before the shutdown has 10 s (`FINAL_WRITE`), and `flush_or_timeout` is gone. Proven in podssh by `crates/podssh-ssh/tests/serve_exec.rs` over a pipe of 64 KiB (`four_mib_each_way_at_once_over_a_pipe_of_64_kib`; the plant `t772-whole-write`, the whole write again, fails it). |
| `patches/russh/0013-loop-step.patch` | `src/client/mod.rs`, `src/client/encrypted.rs` | podssh T-780: a resumable session hung at random in the gate with podssh's pump ready for the channel's messages and russh's client loop reading nothing of its stream and writing nothing, so the loop awaited inside a step of its own, which nothing said. The patch keeps the step that the loop awaits in, and since when (`client::Step` and `StepNow`: a reply to which message, the queue of a channel with its data and the channel's number, the handler's data; none in the loop's select), and `Handle::step` gives it to the application, which can say a step that holds. It changes no behaviour. Proven in podssh by `crates/podssh-ssh/tests/loop_step.rs` (a server of the process floods a channel that nobody reads: the step names the channel's queue; planted, the queue's mark taken out, it fails). |
| `patches/russh/0014-unimplemented.patch` | `src/msg.rs`, `src/session.rs`, `src/server/mod.rs`, `src/server/encrypted.rs`, `src/server/session.rs`, `src/server/unimplemented.rs` (new), `src/client/mod.rs`, `src/client/encrypted.rs`, `src/client/unimplemented.rs` (new) | podssh T-854: RFC 4253, section 11.4, asks an end to answer each message that it does not recognize with `SSH_MSG_UNIMPLEMENTED` and the packet's sequence number; russh's server passed over such a message in silence, before the login and after it, and its client after the login, so a peer that probes a feature waited for its own timeout. The patch keeps the sequence number of the packet that the loop reads (`CommonSession::read_seqn`, set in each loop's `reply` from the count that read() incremented), and answers a number that russh names no message of (`msg::is_known`, the numbers of `msg.rs`) with UNIMPLEMENTED (`session::write_unimplemented`): the server in its dispatch before the login and in its dispatch after it, the client after it. A named message out of its place is passed over as before (a USERAUTH_REQUEST after the login, which RFC 4252, section 5.1, asks to ignore, among them), and the client still ends the connection on an unknown message before its login, as it did. Proven by the tests of `src/server/unimplemented.rs` (russh's server over the crafted packets of `tests::raw_no_crypto`: each number of a table, before and after the login, answered with its sequence number or passed over) and of `src/client/unimplemented.rs` (the client's `reply` on a crafted packet, the count's wrap too); in podssh, the row `UNIMPLEMENTED` of the table of replies of `podssh serve` (`docs/cli.md`). |
| `patches/russh/0015-host-key-signer.patch` | `src/server/mod.rs`, `src/server/kex.rs`, `src/server/host_key_signer.rs` (new) | podssh T-856: russh's server signed the exchange hash with its host key through `helpers::sign_with_hash_alg`, which signs an RSA key through ssh-key's signer over the `rsa` crate, whose private operation is not constant-time (RUSTSEC-2023-0071, the Marvin attack), for each client that connects; T-257 had kept that crate from each signature of podssh's client. The patch adds `server::HostKeySigner` and `Config::host_key_signer`: a signer of the server's own, asked first for each exchange with the key, the negotiated hash of an RSA key and the hash; its signature (the algorithm's name and the signature, each a string) is the one that goes, `None` leaves the key to russh, and an error ends the exchange. The default, none, keeps russh's behaviour. podssh serve's signer (`crates/podssh-ssh/src/server/host_sign.rs`) signs an RSA key through aws-lc-rs with SHA-2 and never leaves one to russh; Ed25519 and ECDSA stay russh's. Proven by the test of `src/server/host_key_signer.rs` (russh's client against russh's server: the signer's own signature is taken, `None` is russh's, a refusal and another key's signature end the exchange; the signer asked once each), and in podssh by `crates/podssh-ssh/tests/serve_algorithms.rs` (`an_rsa_host_key_is_never_signed_by_russh`: a key of 1024 bits, which aws-lc-rs refuses and `rsa` would sign, ends the exchange, where the same config without the signer is let in). |

| `patches/russh/0016-agent-certificates.patch` | `src/keys/agent/server.rs`, `src/keys/agent/client.rs` | podssh T-963 and T-964, a black-box pass of 2026-11-25: russh's agent server read an `ADD_IDENTITY` of a key with its certificate (the certificate's type, the certificate, then the key's private fields, as `ssh-add KEY` sends it with `KEY-cert.pub`, draft-miller-ssh-agent 4.2.3) as an opaque key of an unknown algorithm, and listed a blob that wrapped the certificate in a second string, so `ssh-add -l` failed with "incomplete message" and `podssh agent list` with "length invalid" until `ssh-add -D`. The patch reads such a request as OpenSSH's agent does: the plain key from the certificate's public key and the private fields (Ed25519's repeat its public key; RSA's encoding has n before e), refused when the private key is not the certificate's; it is kept under the certificate's blob, which the identities answer lists, a sign request names and a remove removes. Its client took a FAILURE to `REQUEST_IDENTITIES` (a locked russh agent's answer) for a list of no keys: it is `Error::AgentFailure` now; and `remove_all_identities` went with a frame length of 0 and four stray bytes, which no agent read: it sends the one byte of the request. Proven in podssh, as russh's own tests do not build here (their dev-dependencies are not vendored): `crates/podssh-cli/tests/agent_cli.rs` adds a key with its certificate by OpenSSH's `ssh-add` (ECDSA and Ed25519), lists it by `ssh-add -l` and `podssh agent list`, and signs by `ssh-add -T`; with russh's server before the patch it fails with "error fetching identities: incomplete message". A locked agent's list and `remove --all` give 69 there too. |
| `patches/russh/0017-certificate-auth.patch` | `src/server/mod.rs`, `src/server/encrypted.rs` | podssh T-1078, GitHub #372: russh's server gave its handler the plain key of an offered user certificate (`PublicKeyOffer`), so a server that trusts a CA, and lists no key, refused each certificate before the client signed; it gave `auth_openssh_certificate` the certificate alone, with no algorithm and no flags of a security key's signature; and it refused a certificate outside its validity times itself, with a `warn!` alone, so a server could neither allow a clock's skew nor say why. The patch adds `PublicKeyOffer::certificate` (the offered certificate, None for a plain key; the struct is `#[non_exhaustive]` and only russh builds it); `VerifiedCertificate` (the certificate, the signature's algorithm and `sk_flags`, as `VerifiedPublicKey`) and `Handler::auth_certificate`, whose default asks `auth_openssh_certificate` as before; and `Handler::checks_certificate_times`, false by default (russh's check as before), true where the handler checks the times itself. russh still verifies the CA's signature over the certificate and the request's signature by its key. podssh serve trusts a CA by `--trusted-user-ca-keys` or a `cert-authority` line, checks the principals, the times with 60 s of skew at the start, the critical options and the revoked keys, and says each refusal (`crates/podssh-ssh/src/server/user_cert.rs`, `handler/auth_cert.rs`). Proven in podssh by `crates/podssh-cli/tests/serve_certificates.rs` (russh's client against serve over a pipe: a table of certificates, among them one inside the skew, which russh's own check refused, and one whose CA no key line lists, which the offer of the plain key refused) and `serve_certificates_openssh.rs` (OpenSSH's ssh and ssh-keygen). |
| `patches/russh/0018-pending-banner.patch` | `src/server/mod.rs`, `src/server/encrypted.rs` | podssh T-1098: OpenSSH 9.6p1 (Ubuntu 24.04's) shows the instruction of a keyboard-interactive step at `-v` alone, so a client with no key that `podssh serve --gateway approve:URL` asked to approve never saw the URL; russh sent a banner once, at the first request, before the gateway knew it. The patch adds `Handler::pending_banner`, None by default, which russh asks after each keyboard-interactive step and sends as `SSH_MSG_USERAUTH_BANNER` before the step's answer (RFC 4252 allows a banner at any time before the success). The approval gateway gives the words of a pending login, and of a refusal, that way too (`crates/podssh-ssh/src/server/gateway/handler_approve.rs`). Proven in podssh by `crates/podssh-cli/tests/serve_gateway_approve.rs` (OpenSSH's ssh at `LogLevel=INFO`: the URL is shown). |
| `patches/russh/0019-open-failure-text.patch` | `src/channels/mod.rs`, `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/open_failure_text.rs` (new) | podssh T-1111: RFC 4254, section 5.1, sends a refused channel's code and a text, and `podssh serve` says why in the text; russh's client sent the opener's waiter the code alone (`ChannelMsg::OpenFailure`) and gave the text to the handler only after the waiter woke, with no channel id that the opener knows, so podssh's client said "administratively prohibited" where serve had named the flag. `Error::ChannelOpenFailure` keeps its one field, as pod-devtunnel and podssh match on it. The patch sends the waiter `ChannelMsg::OpenRefused { reason, description }` (the enum is `#[non_exhaustive]`), and adds `client::with_open_failure_text(open)`: an open run inside it gets, beside its output, the text of the refusal that it met, kept by the waiter in the scope of the future being polled (a thread-local swapped in and out around each poll, as a task-local would be, with no need of tokio's `rt`, which wasm32 lacks). An open outside such a scope behaves as before. Proven by the test of `src/client/open_failure_text.rs` (a text across a pending poll, none without a refusal, none outside a scope, a scope inside another), and in podssh by `crates/podssh-cli/tests/jump_vsock.rs` (`serve_s_words_of_a_refusal_reach_podssh_s_client`: podssh's client against serve, a guest of `-J` and `-W` refused with serve's words after the code). |
| `patches/russh/0020-agent-empty-lock.patch` | `src/keys/agent/server.rs` | podssh T-1209: the agent is locked while a password is stored, so a LOCK with an empty password stored nothing and the server answered SUCCESS: `podssh agent lock` said "Agent locked." of an agent that still signed. The patch answers FAILURE to an empty password, as OpenSSH's agent does. Proven by the test of `src/keys/agent/server.rs` (`an_empty_lock_password_is_refused`), and in podssh by `crates/podssh-cli/tests/agent_cli.rs` (the client refuses it first, exit 65). |
| `patches/russh/0021-agent-key-order.patch` | `src/keys/agent/server.rs` | podssh T-1213, the fifth outside pass of T-809: russh's agent server kept its keys in a `HashMap`, so `REQUEST_IDENTITIES` listed them in any order, and `podssh agent list` gave a key and its certificate either way round, where OpenSSH's agent lists them in the order of their addition. The patch keeps them in `Keys`, a list in that order with the few methods of a map that the server uses; a key added again keeps its place, with its new constraints, as in OpenSSH's agent. Proven by the test of `src/keys/agent/server.rs` (`keys_keep_the_order_of_their_addition`), and in podssh by `crates/podssh-cli/tests/agent_cli.rs` (`agent_list_keeps_the_order_of_addition`). |
| `patches/russh/0022-server-debug.patch` | `src/client/mod.rs` | podssh T-1234: russh dropped each SSH_MSG_DEBUG, and a refused request (`-R`) carries no text of its own, so a server that says why in a debug message (`podssh serve`) was not heard. The patch gives the client's `Handler` a `server_debug(always_display, message)` with an empty default, called for each debug message. UNVERIFIED: the test of `crates/podssh-ssh` (`a_refused_forward_says_the_servers_reason`) and `crates/podssh-cli/tests/serve_options_openssh.rs`. |
| `patches/russh/0023-client-window-on-read.patch` | `src/channels/read_window.rs` (new), `src/channels/mod.rs`, `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/window_target.rs`, `src/lib_inner.rs` | podssh #459: russh's client opened a channel's window again as the data arrived, read or not, so a reader that stopped (an `ssh` of a mux whose output nobody reads) was held by the channel's queue of 100 messages alone, and past it the session loop waited, and with it each other channel of the connection. The patch adds `Channel::window_on_read()` of a client's channel, which gives a `WindowReader`: the bytes that came and that the reader has not told `WindowReader::took` of count as still in the window. The handler's `window_target` and `window_low` rule as before, so a reader that keeps up has the window that it had, growth included; an adjust that unread bytes held back goes out once enough of them were taken, for which the reader wakes the loop once. A channel that is not marked keeps russh's rule. Every byte is counted from the open, so a channel can be marked while its first bytes come. The reader must still empty the queue, into a buffer that holds a window (`io::beside` of podssh-ssh). The server's twin is 0009. Proven by `client::window_target::a_reader_that_stops_gets_no_window_until_it_reads` and `client::window_target::a_reader_that_keeps_up_has_the_window_of_one_that_is_not_marked`, and in podssh by `crates/podssh-ssh/tests/window_on_read.rs` against a stock sshd (with the mark taken out, `true` beside a stopped `yes` hangs). |
| `patches/russh/0024-end-of-a-closed-channel.patch` | `src/client/closed.rs` (new), `src/client/encrypted.rs`, `src/client/mod.rs`, `src/server/encrypted.rs` | podssh #459: a channel that this side closed left the count of the session at once, so the peer's CHANNEL_CLOSE in answer was passed over: the channel's queue stayed in the session for as long as the connection, and a task that read the channel never heard its end. A connection that stays for days kept a queue for each command whose client left first. The patch drops the queue at the peer's answer, so the reader's `wait` gives `None`; the client's handler hears `channel_close` then too, as of each other channel (podssh's `pace` forgets the channel by it). A close for an open that waits for its answer is passed over as before (GHSA-7qgr-cjxw-6vjf). Proven by `client::closed::the_reader_of_a_channel_that_this_side_closed_hears_its_end`, at both sides. |
| `patches/russh/0025-server-answers-close.patch` | `src/client/closed.rs`, `src/server/encrypted.rs`, `src/server/mod.rs`, `src/session.rs` | podssh #459: russh's server answers a client's CHANNEL_CLOSE at once and forgets the channel, so an exit status that comes later is lost. OpenSSH's client of a shared connection (`ssh -S`) closes a session as soon as each side sent its EOF, and an sshd sends the status when the program ended, which can be after that; so about one command in ten through a relay of channels ended with 255 and no line. The patch adds `server::Handler::answers_close(channel) -> bool`: true leaves the channel in place until the handler closes it, so a status goes first; the default, false, keeps russh's rule. Data that waits for the window of the client that closed is dropped. Proven in podssh by `crates/podssh-ssh/tests/warm_openssh.rs` (`the_place_of_a_session_comes_back_however_it_ends`: a command that closes its output, waits and exits 7, by stock `ssh -S`), and the channel's end by `client::closed`. |
| `patches/russh/0026-break.patch` | `src/channels/mod.rs`, `src/client/mod.rs`, `src/client/session.rs`, `src/server/encrypted.rs`, `src/server/mod.rs` | podssh #459: russh knew no `break` request (RFC 4335), which OpenSSH's client sends for `~B`: its server refused it as an unknown one, and its client could not send it, so a relay of channels lost it. The patch adds `ChannelMsg::Break`, `send_break` of a client's channel, and `server::Handler::break_request`, whose default refuses as before. Proven in podssh by `crates/podssh-ssh/tests/warm_openssh.rs`: `~B` of stock ssh reaches a stock sshd through the endpoint. |
| `patches/russh/0027-packet-size-now.patch` | `src/client/mod.rs`, `src/client/session.rs`, `src/client/encrypted.rs`, `src/client/window_target.rs` | podssh #456: russh's client asks each channel for messages of one size, `Config::maximum_packet_size`, set before the connection knows its path. The patch adds `Config::packet_size_now`, a shared number that the owner may change while the connection lives: a channel that opens takes it, or the configured size where it is not given or 0, and keeps it to its end. `Handle::packet_size()` gives the present one, so that a channel opened ahead can be told from one that would open now. And the handler's `window_granted(channel, more)` hears how many bytes each adjust allowed: since 0023 one can go out between two messages, and a handler that took the target of the next message for it timed a round trip of 400 ms as one of 2. podssh asks for 4 KiB on a slow path, where a key's echo waits behind each message, and 32 KiB on a fast one. Proven by `client::window_target::the_handler_hears_what_each_adjust_granted`, and by `pace::wire_tests::a_channel_opens_with_the_size_of_now` of `crates/podssh-ssh`. |
| `patches/russh/0028-output-buffer-rest.patch` | `src/sshbuffer.rs`, `src/session.rs` | A home of `podssh mux`: the output buffer grew to a whole window, about 4 MiB after an upload, and stayed so for the life of the connection, 190 MiB for 40 machines. A room of more than 64 KiB that was not used for a second goes back with the next small packet, such as a keepalive; a busy connection keeps it |

No podssh build runs the crate's own tests. Run its tests of the patches
with its manifest, in a target directory of their own (it fetches the
crate's dev-dependencies, and uses the crate's own `Cargo.lock`):
`cargo test --manifest-path vendor/russh/Cargo.toml --target-dir
.work/russh-target --lib client::reply_data`, `... --lib
client::window_target`, `... --lib client::closed`, `... --lib
client::encrypted::tests::a_key_signed_at_once`, `... --lib
server::unimplemented`, `... --lib client::unimplemented`, `... --lib
server::host_key_signer`, `... --lib keys::agent::server::cert_tests`, `... --lib
keys::agent::client::tests::a_refused_list`, `... --lib
client::open_failure_text`, `... --lib
keys::agent::server::tests::an_empty_lock_password_is_refused` and `... --lib
keys::agent::server::tests::keys_keep_the_order_of_their_addition`.

The patches are for russh upstream too: sending them is the operator's, as
no session changes another repository. Drop a patch when a release of russh
does what it does (reads such replies; adjusts a window to the handler's
target; sends a signed request with no query first; answers an unknown
message with UNIMPLEMENTED; lets a server sign with its host key), and this
tree with the last one.

### How to carry it to another version

```sh
# 1. The published crate, from cargo's copy (after a build that fetched it),
#    or downloaded from crates.io and checked against Cargo.lock's checksum.
rm -rf vendor/russh
cp -r ~/.cargo/registry/src/index.crates.io-*/russh-NEW/. vendor/russh/
rm -f vendor/russh/.cargo-ok

# 2. The patches in their order (each must exit 0), then the version of the
#    crates' requirement of russh, and the lock files, follow.
for p in vendor/patches/russh/*.patch; do
    git apply --directory=vendor/russh "$p" || exit 1
done
```

Each patch is a unified diff of the tree before it (`a/`: the published
crate for 0001, the crate with the patches before for each later one)
against the tree after it (`b/`); `patch -p1 -d vendor/russh` takes them
too. A release whose reading of a reply, adjust of a window or authentication changed
needs the patches moved onto it, and their tests run again.

## iroh-relay

The fork of iroh-relay with the patch of T-280 (its relay dial through a
SOCKS5 proxy) is `vendor/iroh-relay` of PodUtils/podcrates, beside the crate
`pod-iroh` that builds the iroh road. Its upstream, its patches, its watch
and its tests are podcrates' (`crates/pod-iroh/README.md`, "The fork of
iroh-relay"). A `[patch]` of podcrates does not reach podssh, so the root
`Cargo.toml` names the fork at the tag of the other crates of podcrates:
`iroh-relay = { git = "https://github.com/PodUtils/podcrates", tag = ... }`.
Move that tag with the others.

## ssh-key

- **Upstream**: <https://github.com/RustCrypto/SSH> (its directory
  `ssh-key`), the release 0.7.0-rc.12 of crates.io, whose
  `.cargo_vcs_info.json` names the commit
  `9a7a73baf33d83dd3d8b8b862c417a04c1e613eb`.
- **Upstream read**: 0.7.0-rc.12 on 2026-11-16 (T-799), the copy's own
  release, which russh 0.65.4 still pins (as 0.65.2 did); it refuses a certificate whose CA key is
  a certificate (8eac39f) and takes rsa 0.10 and the curves' 0.14; its
  `ecdsa.rs` is rc.11's, so 0001 stays. The watch reads the newest version
  of all for a copy of a prerelease.
- **Vendored**: 2026-11-03 (T-609) at 0.7.0-rc.11, and carried to rc.12 on
  2026-11-16 (T-799), from the crate of crates.io whose SHA-256 is the
  index's checksum (`0701b552...`). The import is the published crate byte for byte, but
  `.cargo-ok`, a mark of cargo's own, and two of its test keys,
  `tests/examples/id_ed25519` and `tests/examples/id_ed25519.64cols`, which
  GitHub's push protection refuses as SSH private keys (they log in nowhere,
  and only the crate's own tests, which podssh never runs, read them); the
  shipped tree is the import plus the one patch
  `patches/ssh-key/0001-ecdsa-short-scalar.patch`, and nothing else.
- **License**: Apache-2.0 OR MIT, as its `Cargo.toml` says (`LICENSE-APACHE`,
  `LICENSE-MIT` retained).
- **How podssh uses it**: russh reads every private key through it (OpenSSH's
  format, plain and encrypted, and PuTTY's). The root `Cargo.toml` and
  `fuzz/Cargo.toml` put it in the place of the release with
  `[patch.crates-io]`, and the root excludes it from the workspace, so its
  tests, examples and benches are not podssh's. russh 0.65.4 requires
  0.7.0-rc.12 exactly, and the lock files' `ssh-key`
  entries have no source and no checksum.
- **Its test keys**: `tests/examples/` and its doc comments hold the
  crate's own throwaway keys, which log in nowhere; the secrets scan reads
  them as unverified findings, and `.github/secrets-allow.txt` names any
  that it could not verify.

### The patch

| Patch | Files | Why |
| --- | --- | --- |
| `patches/ssh-key/0001-ecdsa-short-scalar.patch` | `src/private/ecdsa.rs` | podssh T-609: an ECDSA private key's scalar is an `mpint`, which has no leading zero bytes, so OpenSSH's `ssh-keygen` writes a P-256 scalar whose first byte is zero (and whose next byte has no high bit) in 31 bytes or fewer, one key of 512. The release refused each scalar under 32 bytes ("length invalid"), so podssh could not use such a key, and the gate's interop test, whose `id_ecdsa` `ssh-keygen` makes anew each run, failed at random (run 41647533798). The patch takes any length from 1 to the field's size, as the code below it already pads. Proven in podssh by `key_file::tests::an_ecdsa_key_whose_scalar_openssh_writes_short_is_read`, a key built as OpenSSH writes it, and by a key of OpenSSH 9.6's `ssh-keygen` with a scalar of 31 bytes (`podssh keygen -y` gave its public key). |

The patch is for ssh-key upstream too: sending it is the operator's, as no
session changes another repository. Drop the patch, and this tree, when a
release of ssh-key reads such keys.

### How to carry it to another version

```sh
# 1. The published crate, from cargo's copy (after a build that fetched it).
rm -rf vendor/ssh-key
cp -a ~/.cargo/registry/src/*/ssh-key-NEW vendor/ssh-key
rm -f vendor/ssh-key/.cargo-ok
# The two test keys that GitHub's push protection refuses.
rm -f vendor/ssh-key/tests/examples/id_ed25519 vendor/ssh-key/tests/examples/id_ed25519.64cols
# 2. The patch, then the version in Cargo.lock and fuzz/Cargo.lock.
patch -d vendor/ssh-key -p1 < vendor/patches/ssh-key/0001-ecdsa-short-scalar.patch
cargo update -p ssh-key --offline
(cd fuzz && cargo update -p ssh-key --offline)
```
