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
  the release 0.67.1 of crates.io, whose `.cargo_vcs_info.json` names the
  commit `44cdd087752f990b02e32ed6558c39050d3bc715`.
- **Upstream read**: 0.67.1 on 2026-12-25 (T-1318), the copy's own release and
  the newest of crates.io (0.67.0 is yanked). What it fixed is in "The
  advisories of 0.66 and 0.67" below. What it changed beside them: a channel's
  window opens as its reader takes the data, and data that waits unread takes
  one slot of the channel's queue however many messages it came in (e009f43);
  each group of algorithms is a feature (a2490e5: the root `Cargo.toml` names
  what 0.65 built with none); the client's own list of key exchanges has groups
  15 to 18 no more (a17b29b: podssh's client states its list,
  `crates/podssh-ssh/src/algorithms/names.rs`, as serve did); a connection has
  1024 channels at most (d780b2a: podssh's client takes OpenSSH's 16384, serve
  4096); `ssh-key` 0.7 in the place of a release candidate. New and turned on:
  `kex-sntrup`, for podssh's client alone (`sntrup-kem` of RustCrypto/KEMs, by
  its constant-time scalar code with no `unsafe`, which russh asks for): OpenSSH
  9.0 to 9.8 names it first. New and not turned on: `key-mldsa` and
  `kex-mlkem-nistp`.
- **Vendored**: 2026-11-02 (T-460) at 0.65.0, carried to 0.65.2 on
  2026-11-16 (T-799), to 0.65.4 on 2026-11-23 (T-863), and to 0.67.1 on
  2026-12-25 (T-1318), from the crate of crates.io whose SHA-256 is the
  index's checksum (`40833aaf...`). The import is the published crate byte for
  byte, but `.cargo-ok`, a mark of cargo's own; the shipped tree is the import
  plus the twenty-eight patches of `patches/russh/`, in the order of their
  numbers, and nothing else (MEASURED 2026-12-26: the patches applied to the
  unpacked crate, then `diff -r`, no difference). Each was written again as the
  diff of the tree before it. The numbers 0003 and 0020 are free: 0.66.0 does
  what they did (`Handle::authenticate_publickey_direct` sends the same one
  request, its signature in it; the agent refuses an empty password).
- **License**: Apache-2.0, as its `Cargo.toml` says.
- **How podssh uses it**: the root `Cargo.toml` puts it in the place of the
  release with `[patch.crates-io]`, and excludes it from the workspace, so
  its tests, examples and benches are not podssh's; `fuzz/Cargo.toml` does
  the same. The workspace requires 0.67.1 with its features, and the
  lock files' `russh` entries have no source and no checksum, as a path
  package has none. `scripts/check-repo.py` fails when a lock leaves the
  patch unused, as it would after an update of russh that did not move it.
- **`vendor/russh-0.65`** is no copy: a package `russh` 0.65.99 of one line,
  which gives the names of `vendor/russh` to a crate that asks for russh 0.65.
  pod-devtunnel of PodUtils/podcrates does (the feature `devtunnel`), up to
  its `v0.96.0`; with a published 0.65 beside 0.67 the lock would not resolve,
  as the two ask for two versions of ssh-key 0.7. Take it out, with its line of
  `[patch.crates-io]`, once podssh takes a podcrates that asks for russh 0.67.

### The advisories of 0.66 and 0.67

cargo-deny passes over a path package, so this table is the record (T-1318,
GitHub #451). Each is fixed by the move; the last column says what podssh
0.65.4 was open to before it.

| Advisory | What | Before the move, in podssh |
| --- | --- | --- |
| GHSA-x27v-4rm5-89m6 | a host certificate taken for a user's login, and a user certificate for a server's host key | Not reachable. Serve refused a certificate that is no user's (`crates/podssh-ssh/src/server/user_cert.rs`); the client refused one of a CA that `known_hosts` names when it is no host's (`crates/podssh-ssh/src/hostcert.rs`), and checked any other as its plain key, as OpenSSH does. Now russh ends the connection before either check, and podssh says why |
| GHSA-c6fw-gjqj-hgrh | `accept()` with no descriptor left ends the server | Not by russh: `Server::run_on_socket` is not used. Serve's own loop (`crates/podssh-cli/src/serve_listen.rs`, `accept_each`) waits 100 ms after a failure and tries again, and the caps of `crates/podssh-ssh/src/server/listen.rs` hold the connections far under the limit of descriptors, so that a client alone does not use them up. But ten failures in a row, about a second, end the listener for good: a host that is out of descriptors for that long for another reason stops serve |
| GHSA-h769-3ghw-f874 | key exchanges with no bound before the login | **Open** in `podssh serve` and its gateway: the bound of connections that did not log in and the time of a login limited how many and how long, not the work of each. A KEXINIT before the login is now answered with UNIMPLEMENTED |
| GHSA-p6g7-g6hw-gpm6 | a key exchange of a finite-field group costs up to 0.7 s of CPU | **Open** in serve, which offers groups 14 to 18 and the group exchange, and still does, so that no client is lost: the exponent is 512 bits at most now, as OpenSSH's, and one exchange for each connection is all that a client gets before its login |
| GHSA-hh72-x7wx-rm77 | a flood of CHANNEL_OPEN in a rekey of the server holds 0.6 GB | **Open** to a client that logged in: serve's bounds of 64 sessions and 256 forwards count what its handler takes, and the answers waited unbounded. 4096 channels at most now, those not answered among them |
| GHSA-m769-ww2m-fh88 | the client's default handler accepts each channel that a server opens | Not reachable for `podssh ssh`, whose handler refuses each that it did not ask for (`crates/podssh-ssh/src/handler.rs`, `unasked`). **Open** in the clients that take russh's defaults for some or each kind of channel: the probes, the legs to chisel, Pinggy and ssh-j.com, and the gateway's to its upstream |
| GHSA-m368-c43x-645j | GSSAPI replies with no bound | Not reachable: podssh asks for no GSSAPI login, and the replies counted only in one |
| GHSA-3fp6-2rcf-ph5j | no limit of open channels | Covered for what a client opens, by serve's 64 sessions and 256 forwards; 4096 for all now |
| GHSA-2g9f-8rqf-xc75 | the host key is not checked again in a rekey | **Open** in each client. russh now ends a connection whose key changed, and podssh says so |
| GHSA-x28r-6p66-v6mv | the agent's LOCK with an empty password says SUCCESS | Covered by patch 0020, now dropped; a wrong UNLOCK waits longer each time too |
| GHSA-q782-5534-g9rm | russh-config's `ProxyCommand` | Not reachable: podssh does not take russh-config |

### The patches

| Patch | Files | Why |
| --- | --- | --- |
| `patches/russh/0001-reply-data.patch` | `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/reply_data.rs` (new) | podssh T-460, GitHub #83 and #85: russh's client ended the whole connection when a reply to a global request held data after its type: `ensure_end` on each failure, before it looked at which request the reply answers, and on a success of a keepalive, a ping, `no-more-sessions@openssh.com` or a cancel; and it read a success of `tcpip-forward` with more than a port as a refusal. RFC 4254, section 4, lets a success carry "response specific data", and Go's x/crypto/ssh sends data in a failure too (`Request.Reply(false, payload)`): its servers answer a keepalive that they do not know with one, so each quiet session on them died at the first keepalive, and `-R` that they refuse as a lost connection. OpenSSH's client reads none of such data. The patch drops the data that a request needs none of, with a debug line, and reads the port of a success of `tcpip-forward` before the rest. Proven by the tests of `src/client/reply_data.rs`, in russh's own way of crafted packets, and in podssh by `scripts/interop-go-ssh.sh` against a server of x/crypto/ssh. |
| `patches/russh/0002-window-target.patch` | `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/window.rs` (new), `src/client/window_target.rs` (new), `src/session.rs` | podssh T-661: russh's client adjusts each channel's window to its configured window alone; the target that its handler's `adjust_window` returns is kept in the session and never read, so no client can hold a bulk channel's window while the user types. The patch adds `Handler::window_target(channel, window) -> u32`, asked each time before russh may adjust a channel's window: as its reader takes the data, and what still waits unread counts against the target (russh's own rule since 0.67), or as the data arrives where the reader is gone. Its answer is that channel's target; the default, `window`, keeps russh's behaviour, as 0 does. A window already granted is never taken back (RFC 4254, section 5.2): a smaller target withholds the next adjusts. `Handler::window_granted(channel, bytes)` hears each adjust with its bytes, from which podssh times a round trip: since the unread bytes count, an adjust no longer brings the window to the target. Proven by the tests of `src/client/window_target.rs`, in the way of crafted packets of `reply_data.rs`, and in podssh by `crates/podssh-ssh/src/pace/wire_tests.rs` against russh's server in the same process. |
| `patches/russh/0004-window-low.patch` | `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/window.rs`, `src/client/window_target.rs`, `src/server/encrypted.rs`, `src/server/session.rs`, `src/session.rs` | podssh T-670: how much of a window is used before russh adjusts it decides what a window that bounds the flow lets through each round trip, and so the rate that podssh measures from it. The patch adds `Handler::window_low(channel, target) -> u32`, the room under which russh adjusts a channel's window to its target (what the server may still send, and what waits unread), asked after `window_target`. The default, 0, is russh's own: a sixteenth under the target of a channel that is read, half the target of one that nobody reads; a room over the target is the target, so no adjust takes a window back. podssh gives three quarters, which its targets are made for (`crates/podssh-ssh/src/pace/target.rs`), and a quarter of the adjusts of russh's own rule. `Encrypted::data_read`, `data_received` and `adjust_window_size` take the room; the server gives 0. Proven by the tests of `src/client/window_target.rs` (a room of a quarter used, one over the target, one of 0, stderr's, and a channel that is read), and in podssh by `crates/podssh-ssh/src/pace/sim_tests.rs`. |
| `patches/russh/0005-channel-open-raw.patch` | `src/client/mod.rs`, `src/client/session.rs` | podssh T-490: russh's client opened only the channels of its own types (session, x11, direct-tcpip, direct-streamlocal), each with the data of its type; chisel's client opens a channel `chisel` whose data is the target `HOST:PORT` with no length before it, as Go's `ssh.Conn.OpenChannel(name, data)` sends a channel's data verbatim. The patch adds `Handle::channel_open_raw(kind, extra)` and `Session::channel_open_raw`, through russh's own `channel_open_generic`, so the channel's window, its packet size and its confirmation are those of each other channel; `Msg::ChannelOpenRaw` carries it to the session. Proven in podssh by `scripts/interop-chisel.sh` against chisel's own server; russh's server refuses a channel of a type that it does not know, so no test of russh's own covers it. |
| `patches/russh/0006-chisel-ssh-id.patch` | `src/ssh_read.rs` | podssh T-490: russh read an identification line only when it began `SSH-2.0-` or `SSH-1.99-`; chisel's client and server name their protocol in the place of the version (`SSH-chisel-v3-client`, `SSH-chisel-v3-server`), which Go's SSH takes, so russh waited for another line and ended the connection. The patch takes a line that begins `SSH-chisel-` too, and nothing else that it refused. Proven by russh's `test_ssh_id_chisel`, and in podssh by `crates/podssh-cli/tests/chisel.rs`, whose stand-in is russh's own server with chisel's line, and `scripts/interop-chisel.sh` against chisel's own server. |
| `patches/russh/0007-auth-behind-service-request.patch` | `src/auth.rs`, `src/client/encrypted.rs` | podssh T-680: russh's client wrote its first `USERAUTH_REQUEST` only once the server's `SERVICE_ACCEPT` of `ssh-userauth` came, a round trip of its own on each login; RFC 4253, section 10, names no wait, and a server reads its packets in order, so the request can follow the service request at once. The patch writes it so, marks the auth request `service_accept_due`, and takes that one `SERVICE_ACCEPT` in the auth's state; any other answer there is still an error. Proven in podssh by `crates/podssh-ssh/tests/cold_connect.rs` (`the_auth_request_follows_the_service_request_with_no_wait`: a link whose server's bytes come 400 ms late, three waits where russh's own way takes four), and against OpenSSH 9.6p1's sshd and Dropbear 2022.83 on a link of 120 ms. |
| `patches/russh/0008-kex-guess.patch` | `src/client/kex.rs`, `src/client/mod.rs`, `src/msg.rs`, `src/negotiation.rs`, `src/sshbuffer.rs` | podssh T-752: russh's client sent its KEXINIT only once the server's identification came, and its first key exchange packet only once the server's KEXINIT came; RFC 4253, section 7, lets a client send its KEXINIT at once with `first_kex_packet_follows` and the first packet of the key exchange that it guesses behind it, which a server whose first key exchange and host key algorithm are the client's answers at once, a round trip sooner, and another ignores. The patch adds `Config::first_kex_follows` (the identification, the KEXINIT and the guessed packet in one write; a group exchange is not guessed), `Names::peer_first` (the peer's first names, which podssh keeps for the next login, `crates/podssh-ssh/src/kex_first.rs`) and keeps the guessed exchange where the guess is right. russh's server took the ignored packet of a wrong guess for a violation of strict kex: its order now takes one guessed packet, as OpenSSH does. Proven by `crates/podssh-ssh/tests/kex_guess.rs` (a right guess an answer sooner, a wrong one none later; planted, each half undone, it fails), and against OpenSSH 9.6p1's sshd (right with curve25519 first: 662 to 535 ms on a link of 120 ms; wrong with sntrup761 first: 662 ms, as without) and Dropbear 2022.83 (596 to 525 ms). |
| `patches/russh/0009-server-window-on-read.patch` | `src/server/encrypted.rs`, `src/server/mod.rs`, `src/server/session.rs`, `src/session.rs` | podssh T-118 and T-1083: russh's server opens a channel's window as the `Channel`'s messages are taken (since 0.67; before, as they arrived), to one target for each channel. `podssh serve` takes them at once into a queue of its own, bounded by the window, and its reader is the child or the target of a forward, so that the window must open as those take the bytes; and it grows a window with the path. The patch adds `server::Handler::window_on_read(channel) -> bool`, asked at each data message and each read of a channel: true counts the data against the window, drops what is past it, and adjusts nothing; the default, false, keeps russh's rule. `Handle::grant_window(channel, bytes)` opens the window by the bytes that the caller says, as a `CHANNEL_WINDOW_ADJUST` of that amount (never past u32::MAX); it goes on the session's queue of its own replies (`priority_sender`), which neither a full queue of data nor a peer's closed window holds back. `Encrypted::take_window` and `Encrypted::grant_window` keep the count. Proven in podssh by `crates/podssh-ssh/tests/serve_pressure.rs` (a child that reads none of 32 MiB holds no other channel of its connection; the plant `t118-window-on-arrival`, the default answer), and by the tests of `podssh serve` against OpenSSH's client (`crates/podssh-cli/tests/serve_openssh.rs`: 5,000,000 bytes each way). |
| `patches/russh/0010-sk-flags.patch` | `src/server/encrypted.rs`, `src/server/mod.rs` | podssh T-774: a security key's signature (`sk-ssh-ed25519@openssh.com`, `sk-ecdsa-sha2-nistp256@openssh.com`, OpenSSH's PROTOCOL.u2f) carries a flags byte that the key signs: bit 0 says that the user touched the key, bit 2 that the key verified the user. russh's server verified the signature over the flags (ssh-key's `make_sk_signed_data`) and checked none of them, and gave its handler no way to read them, so a server could not refuse a signature made with no touch, as sshd does by default. The patch adds `VerifiedPublicKey::sk_flags`, the flags byte of the verified signature (None for any other algorithm), read from the bytes that ssh-key keeps (the flags, then the counter, at the end); the struct is `#[non_exhaustive]` and only russh builds it, so no caller changes. podssh serve refuses a signature with no touch unless the key's line says `no-touch-required`, and one with no verified user where it says `verify-required` (`crates/podssh-ssh/src/server/rules.rs`). Proven in podssh by `crates/podssh-ssh/tests/serve_options.rs` (`-- touch`: a key in software that signs with chosen flags; the plant `t774-touch-unchecked`, the check skipped, fails it). |
| `patches/russh/0011-write-beside-read.patch` | `src/sshbuffer.rs`, `src/lib_inner.rs`, `src/server/session.rs`, `src/client/mod.rs` | podssh T-772: each session loop, the server's and the client's, wrote its whole batch to the stream after each step and read nothing while it waited, so two russh loops over a pipe smaller than their batches (`tokio::io::duplex(1 << 16)`, a carrier with a small buffer) each waited in a write for the other's read, and stopped: 1 MB through `cat` stopped at 80 KiB each time. The patch writes what the stream takes at once (`PacketWriter::write_now`, a poll that waits for nothing), keeps the rest with an offset into the buffer, and writes it in the loop's `select!` beside the read (`write_some`, one cancel-safe write, then the stream's flush, which a TLS or WebSocket stream needs to send). The loop takes no more of its application's messages while 1 MiB waits (`OUTPUT_ROOM`), and stops reading too past 16 MiB (`OUTPUT_MOST`), so a peer that reads nothing holds a bounded memory; the last write before the shutdown has 10 s (`FINAL_WRITE`), and `flush_or_timeout` is gone. Proven in podssh by `crates/podssh-ssh/tests/serve_exec.rs` over a pipe of 64 KiB (`four_mib_each_way_at_once_over_a_pipe_of_64_kib`; the plant `t772-whole-write`, the whole write again, fails it). |
| `patches/russh/0012-agent-comment.patch` | `src/keys/agent/client.rs`, `src/keys/agent/server.rs` | podssh T-818: russh's agent client added each key with an empty comment, and its server dropped the comment that a key came with and listed none, so `ssh-add -l` against `podssh agent`, and `podssh agent list` against any agent, could not tell two keys by name. The patch sends the key's own comment, as `ssh-add` does, and keeps and lists each key's, as ssh-agent does. Proven in podssh by `crates/podssh-cli/tests/agent_cli.rs`. |
| `patches/russh/0013-loop-step.patch` | `src/client/mod.rs`, `src/client/encrypted.rs` | podssh T-780: a resumable session hung at random in the gate with podssh's pump ready for the channel's messages and russh's client loop reading nothing of its stream and writing nothing, so the loop awaited inside a step of its own, which nothing said. The patch keeps the step that the loop awaits in, and since when (`client::Step` and `StepNow`: a reply to which message, the queue of a channel with its data and the channel's number, the handler's data; none in the loop's select), and `Handle::step` gives it to the application, which can say a step that holds. It changes no behaviour. Proven in podssh by `crates/podssh-ssh/tests/loop_step.rs` (a server of the process floods a channel that nobody reads: the step names the channel's queue; planted, the queue's mark taken out, it fails). |
| `patches/russh/0014-unimplemented.patch` | `src/msg.rs`, `src/session.rs`, `src/server/mod.rs`, `src/server/encrypted.rs`, `src/server/session.rs`, `src/server/unimplemented.rs` (new), `src/client/mod.rs`, `src/client/encrypted.rs`, `src/client/unimplemented.rs` (new) | podssh T-854: RFC 4253, section 11.4, asks an end to answer each message that it does not recognize with `SSH_MSG_UNIMPLEMENTED` and the packet's sequence number; russh's server passed over such a message in silence, before the login and after it, and its client after the login, so a peer that probes a feature waited for its own timeout. The patch keeps the sequence number of the packet that the loop reads (`CommonSession::read_seqn`, set in each loop's `reply` from the count that read() incremented), and answers a number that russh names no message of (`msg::is_known`, the numbers of `msg.rs`) with UNIMPLEMENTED (`session::write_unimplemented`): the server in its dispatch before the login and in its dispatch after it, the client after it. A named message out of its place is passed over as before (a USERAUTH_REQUEST after the login, which RFC 4252, section 5.1, asks to ignore, among them), and the client still ends the connection on an unknown message before its login, as it did. Proven by the tests of `src/server/unimplemented.rs` (russh's server over the crafted packets of `tests::raw_no_crypto`: each number of a table, before and after the login, answered with its sequence number or passed over) and of `src/client/unimplemented.rs` (the client's `reply` on a crafted packet, the count's wrap too); in podssh, the row `UNIMPLEMENTED` of the table of replies of `podssh serve` (`docs/cli.md`). |
| `patches/russh/0015-host-key-signer.patch` | `src/server/mod.rs`, `src/server/kex.rs`, `src/server/host_key_signer.rs` (new) | podssh T-856: russh's server signed the exchange hash with its host key through `helpers::sign_with_hash_alg`, which signs an RSA key through ssh-key's signer over the `rsa` crate, whose private operation is not constant-time (RUSTSEC-2023-0071, the Marvin attack), for each client that connects; T-257 had kept that crate from each signature of podssh's client. The patch adds `server::HostKeySigner` and `Config::host_key_signer`: a signer of the server's own, asked first for each exchange with the key, the negotiated hash of an RSA key and the hash; its signature (the algorithm's name and the signature, each a string) is the one that goes, `None` leaves the key to russh, and an error ends the exchange. The default, none, keeps russh's behaviour. podssh serve's signer (`crates/podssh-ssh/src/server/host_sign.rs`) signs an RSA key through aws-lc-rs with SHA-2 and never leaves one to russh; Ed25519 and ECDSA stay russh's. Proven by the test of `src/server/host_key_signer.rs` (russh's client against russh's server: the signer's own signature is taken, `None` is russh's, a refusal and another key's signature end the exchange; the signer asked once each), and in podssh by `crates/podssh-ssh/tests/serve_algorithms.rs` (`an_rsa_host_key_is_never_signed_by_russh`: a key of 1024 bits, which aws-lc-rs refuses and `rsa` would sign, ends the exchange, where the same config without the signer is let in). |

| `patches/russh/0016-agent-certificates.patch` | `src/keys/agent/server.rs`, `src/keys/agent/client.rs` | podssh T-963 and T-964, a black-box pass of 2026-11-25: russh's agent server read an `ADD_IDENTITY` of a key with its certificate (the certificate's type, the certificate, then the key's private fields, as `ssh-add KEY` sends it with `KEY-cert.pub`, draft-miller-ssh-agent 4.2.3) as an opaque key of an unknown algorithm, and listed a blob that wrapped the certificate in a second string, so `ssh-add -l` failed with "incomplete message" and `podssh agent list` with "length invalid" until `ssh-add -D`. The patch reads such a request as OpenSSH's agent does: the plain key from the certificate's public key and the private fields (Ed25519's repeat its public key; RSA's encoding has n before e), refused when the private key is not the certificate's; it is kept under the certificate's blob, which the identities answer lists, a sign request names and a remove removes. Its client took a FAILURE to `REQUEST_IDENTITIES` (a locked russh agent's answer) for a list of no keys: it is `Error::AgentFailure` now; and `remove_all_identities` went with a frame length of 0 and four stray bytes, which no agent read: it sends the one byte of the request. Proven in podssh, as russh's own tests do not build here (their dev-dependencies are not vendored): `crates/podssh-cli/tests/agent_cli.rs` adds a key with its certificate by OpenSSH's `ssh-add` (ECDSA and Ed25519), lists it by `ssh-add -l` and `podssh agent list`, and signs by `ssh-add -T`; with russh's server before the patch it fails with "error fetching identities: incomplete message". A locked agent's list and `remove --all` give 69 there too. |
| `patches/russh/0017-certificate-auth.patch` | `src/server/mod.rs`, `src/server/encrypted.rs` | podssh T-1078, GitHub #372: russh's server gave its handler the plain key of an offered user certificate (`PublicKeyOffer`), so a server that trusts a CA, and lists no key, refused each certificate before the client signed; it gave `auth_openssh_certificate` the certificate alone, with no algorithm and no flags of a security key's signature; and it refused a certificate outside its validity times itself, with a `warn!` alone, so a server could neither allow a clock's skew nor say why. The patch adds `PublicKeyOffer::certificate` (the offered certificate, None for a plain key; the struct is `#[non_exhaustive]` and only russh builds it); `VerifiedCertificate` (the certificate, the signature's algorithm and `sk_flags`, as `VerifiedPublicKey`) and `Handler::auth_certificate`, whose default asks `auth_openssh_certificate` as before; and `Handler::checks_certificate_times`, false by default (russh's check as before), true where the handler checks the times itself. russh 0.67 refuses a host certificate before the handler too: `Handler::not_a_user_certificate`, empty by default, tells the handler, so that serve's line and audit log keep the refusal (T-1318). russh still verifies the CA's signature over the certificate and the request's signature by its key. podssh serve trusts a CA by `--trusted-user-ca-keys` or a `cert-authority` line, checks the principals, the times with 60 s of skew at the start, the critical options and the revoked keys, and says each refusal (`crates/podssh-ssh/src/server/user_cert.rs`, `handler/auth_cert.rs`). Proven in podssh by `crates/podssh-cli/tests/serve_certificates.rs` (russh's client against serve over a pipe: a table of certificates, among them one inside the skew, which russh's own check refused, and one whose CA no key line lists, which the offer of the plain key refused) and `serve_certificates_openssh.rs` (OpenSSH's ssh and ssh-keygen). |
| `patches/russh/0018-pending-banner.patch` | `src/server/mod.rs`, `src/server/encrypted.rs` | podssh T-1098: OpenSSH 9.6p1 (Ubuntu 24.04's) shows the instruction of a keyboard-interactive step at `-v` alone, so a client with no key that `podssh serve --gateway approve:URL` asked to approve never saw the URL; russh sent a banner once, at the first request, before the gateway knew it. The patch adds `Handler::pending_banner`, None by default, which russh asks after each keyboard-interactive step and sends as `SSH_MSG_USERAUTH_BANNER` before the step's answer (RFC 4252 allows a banner at any time before the success). The approval gateway gives the words of a pending login, and of a refusal, that way too (`crates/podssh-ssh/src/server/gateway/handler_approve.rs`). Proven in podssh by `crates/podssh-cli/tests/serve_gateway_approve.rs` (OpenSSH's ssh at `LogLevel=INFO`: the URL is shown). |
| `patches/russh/0019-open-failure-text.patch` | `src/channels/mod.rs`, `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/open_failure_text.rs` (new) | podssh T-1111: RFC 4254, section 5.1, sends a refused channel's code and a text, and `podssh serve` says why in the text; russh's client sent the opener's waiter the code alone (`ChannelMsg::OpenFailure`) and gave the text to the handler only after the waiter woke, with no channel id that the opener knows, so podssh's client said "administratively prohibited" where serve had named the flag. `Error::ChannelOpenFailure` keeps its one field, as pod-devtunnel and podssh match on it. The patch sends the waiter `ChannelMsg::OpenRefused { reason, description }` (the enum is `#[non_exhaustive]`), and adds `client::with_open_failure_text(open)`: an open run inside it gets, beside its output, the text of the refusal that it met, kept by the waiter in the scope of the future being polled (a thread-local swapped in and out around each poll, as a task-local would be, with no need of tokio's `rt`, which wasm32 lacks). An open outside such a scope behaves as before. Proven by the test of `src/client/open_failure_text.rs` (a text across a pending poll, none without a refusal, none outside a scope, a scope inside another), and in podssh by `crates/podssh-cli/tests/jump_vsock.rs` (`serve_s_words_of_a_refusal_reach_podssh_s_client`: podssh's client against serve, a guest of `-J` and `-W` refused with serve's words after the code). |
| `patches/russh/0021-agent-key-order.patch` | `src/keys/agent/server.rs` | podssh T-1213, the fifth outside pass of T-809: russh's agent server kept its keys in a `HashMap`, so `REQUEST_IDENTITIES` listed them in any order, and `podssh agent list` gave a key and its certificate either way round, where OpenSSH's agent lists them in the order of their addition. The patch keeps them in `Keys`, a list in that order with the few methods of a map that the server uses; a key added again keeps its place, with its new constraints, as in OpenSSH's agent. Proven by the test of `src/keys/agent/server.rs` (`keys_keep_the_order_of_their_addition`), and in podssh by `crates/podssh-cli/tests/agent_cli.rs` (`agent_list_keeps_the_order_of_addition`). |
| `patches/russh/0022-server-debug.patch` | `src/client/mod.rs` | podssh T-1234: russh dropped each SSH_MSG_DEBUG, and a refused request (`-R`) carries no text of its own, so a server that says why in a debug message (`podssh serve`) was not heard. The patch gives the client's `Handler` a `server_debug(always_display, message)` with an empty default, called for each debug message. UNVERIFIED: the test of `crates/podssh-ssh` (`a_refused_forward_says_the_servers_reason`) and `crates/podssh-cli/tests/serve_options_openssh.rs`. |
| `patches/russh/0023-client-window-on-read.patch` | `src/channels/read_window.rs` (new), `src/channels/mod.rs`, `src/client/mod.rs`, `src/client/window_target.rs`, `src/lib_inner.rs`, `src/server/session.rs` | podssh #459: russh opens a client's channel's window as the application takes the data out of the channel (since 0.67; before, as it arrived). A reader that takes it into a buffer of its own while what it writes to stands still (an `ssh` of a mux whose output nobody reads) would get a window for each byte that it only keeps, and its buffer would grow for as long as the far side writes. The patch adds `Channel::window_on_read()` of a client's channel, which gives a `WindowReader`: the channel then reports no read of its own, and the bytes that the reader has not told `WindowReader::took` of count as unread. The handler's `window_target` and `window_low` rule as before, so a reader that keeps up has the window that it had, growth included. A channel that is not marked keeps russh's rule. It is marked before its first message is read. The server's twin is 0009. Proven by `client::window_target::a_reader_that_stops_gets_no_window_until_it_reads` and `client::window_target::a_reader_that_keeps_up_has_the_window_of_one_that_is_not_marked`, and in podssh by `crates/podssh-ssh/tests/window_on_read.rs` against a stock sshd. |
| `patches/russh/0024-end-of-a-closed-channel.patch` | `src/client/closed.rs` (new), `src/client/encrypted.rs`, `src/client/mod.rs`, `src/server/encrypted.rs` | podssh #459: a channel that this side closed left the count of the session at once, so the peer's CHANNEL_CLOSE in answer was passed over: the channel's queue stayed in the session for as long as the connection, and a task that read the channel never heard its end. A connection that stays for days kept a queue for each command whose client left first. The patch drops the queue at the peer's answer, so the reader's `wait` gives `None`; the client's handler hears `channel_close` then too, as of each other channel (podssh's `pace` forgets the channel by it). A close for an open that waits for its answer is passed over as before (GHSA-7qgr-cjxw-6vjf). Proven by `client::closed::the_reader_of_a_channel_that_this_side_closed_hears_its_end`, at both sides. russh 0.67.1 still keeps the entry (T-1318): of 10,000 channels that this side closed first it kept 10,000, and none with the patch (`client::closed::nothing_stays_of_ten_thousand_channels_that_this_side_closed_first`). |
| `patches/russh/0025-server-answers-close.patch` | `src/client/closed.rs`, `src/server/encrypted.rs`, `src/server/mod.rs`, `src/session.rs` | podssh #459: russh's server answers a client's CHANNEL_CLOSE at once and forgets the channel, so an exit status that comes later is lost. OpenSSH's client of a shared connection (`ssh -S`) closes a session as soon as each side sent its EOF, and an sshd sends the status when the program ended, which can be after that; so about one command in ten through a relay of channels ended with 255 and no line. The patch adds `server::Handler::answers_close(channel) -> bool`: true leaves the channel in place until the handler closes it, so a status goes first; the default, false, keeps russh's rule. Data that waits for the window of the client that closed is dropped. Proven in podssh by `crates/podssh-ssh/tests/warm_openssh.rs` (`the_place_of_a_session_comes_back_however_it_ends`: a command that closes its output, waits and exits 7, by stock `ssh -S`), and the channel's end by `client::closed`. |
| `patches/russh/0026-break.patch` | `src/channels/mod.rs`, `src/client/mod.rs`, `src/client/session.rs`, `src/server/encrypted.rs`, `src/server/mod.rs` | podssh #459: russh knew no `break` request (RFC 4335), which OpenSSH's client sends for `~B`: its server refused it as an unknown one, and its client could not send it, so a relay of channels lost it. The patch adds `ChannelMsg::Break`, `send_break` of a client's channel, and `server::Handler::break_request`, whose default refuses as before. Proven in podssh by `crates/podssh-ssh/tests/warm_openssh.rs`: `~B` of stock ssh reaches a stock sshd through the endpoint. |
| `patches/russh/0027-packet-size-now.patch` | `src/client/mod.rs`, `src/client/session.rs`, `src/client/encrypted.rs` | podssh #456: russh's client asks each channel for messages of one size, `Config::maximum_packet_size`, set before the connection knows its path. The patch adds `Config::packet_size_now`, a shared number that the owner may change while the connection lives: a channel that opens takes it, or the configured size where it is not given or 0, and keeps it to its end. `Handle::packet_size()` gives the present one, so that a channel opened ahead can be told from one that would open now. What each adjust allowed, 0002's `window_granted` says. podssh asks for 4 KiB on a slow path, where a key's echo waits behind each message, and 32 KiB on a fast one. Proven by `pace::wire_tests::a_channel_opens_with_the_size_of_now` of `crates/podssh-ssh`. |
| `patches/russh/0028-output-buffer-rest.patch` | `src/sshbuffer.rs`, `src/session.rs` | A home of `podssh mux`: the output buffer grew to a whole window, about 4 MiB after an upload, and stayed so for the life of the connection, 190 MiB for 40 machines. A room of more than 64 KiB that was not used for a second goes back with the next small packet, such as a keepalive; a busy connection keeps it |
| `patches/russh/0029-config-fields.patch` | `src/client/mod.rs`, `src/server/mod.rs` | podssh T-1318: 0.67 made `client::Config` and `server::Config` `#[non_exhaustive]`, so that another crate cannot name the fields it sets and take the rest from `default()`; pod-devtunnel of PodUtils/podcrates, whose source podssh takes at a tag, and podssh's own configurations and tests are written so. The patch takes the attribute off. It changes no behaviour, and can go once podcrates asks for russh 0.67. |
| `patches/russh/0030-session-with-login.patch` | `src/client/early_session.rs` (new), `src/client/encrypted.rs`, `src/client/mod.rs`, `src/client/session.rs` | podssh T-1318: a session channel was asked for once the login's answer came, a round trip of its own before the first command. RFC 4253, section 10, and RFC 4252 name no wait: a server reads its packets in order, and is logged in when it reads the open. With `Config::session_with_login`, false by default, `Handle::authenticate_publickey_direct` sends CHANNEL_OPEN right behind its signed request, and the first `Handle::channel_open_session` gets that channel, or opens one as always where none went. It goes only to a server that goes on after an open before a login, should the login be refused: OpenSSH's, which answers it with UNIMPLEMENTED (passed over by the client), podssh's and russh's; not to Dropbear, Go's x/crypto/ssh or one that is not known, which end the connection. And not with a compression, which starts at the login's success. A refused login forgets the channel. Proven by `client::early_session::tests::the_open_goes_behind_the_signed_request_where_the_server_goes_on`, and in podssh by `crates/podssh-ssh/tests/session_with_login.rs` against a stock sshd (one burst of the client's fewer; a refused key, UNIMPLEMENTED, and the login with the next key on the same connection). |
| `patches/russh/0032-reserve-requests.patch` | `src/channels/mod.rs`, `src/client/mod.rs` | Reserve a writer slot before checking a mux session or global request for admission. |
| `patches/russh/0033-reserve-opens.patch` | `src/client/mod.rs` | Separate admission of a direct channel open from the wait for its SSH confirmation. |
| `patches/russh/0034-first-exchange.patch` | `src/channels/mod.rs`, `src/client/mod.rs`, `src/server/session.rs` | podssh T-1451: how long the server may take for a reply is measured by the first key exchange of the connection, and a channel did not know its connection's. The patch gives `Channel::first_exchange`. |

No podssh build runs the crate's own tests. Run its tests of the patches
with its manifest, in a target directory of their own (it fetches the
crate's dev-dependencies, and uses the crate's own `Cargo.lock`):
`cargo test --manifest-path vendor/russh/Cargo.toml --target-dir
.work/russh-target --lib client::reply_data`, `... --lib
client::window_target`, `... --lib client::closed`, `... --lib
client::early_session`, `... --lib
client::encrypted::tests::direct_publickey_auth`, `... --lib
server::unimplemented`, `... --lib client::unimplemented`, `... --lib
server::host_key_signer`, `... --lib keys::agent::server::cert_tests`, `... --lib
keys::agent::client::tests::a_refused_list`, `... --lib
client::open_failure_text` and `... --lib
keys::agent::server::tests::keys_keep_the_order_of_their_addition`; or all of
them with russh's own, `... --lib`.

The patches are for russh upstream too: sending them is the operator's, as
no session changes another repository. Drop a patch when a release of russh
does what it does (reads such replies; adjusts a window to the handler's
target; answers an unknown message with UNIMPLEMENTED; lets a server sign with
its host key), and this tree with the last one.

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
needs the patches moved onto it, and their tests run again. A git repository
with the old release, its patches as commits and the new release as another
root commit moves each with `git cherry-pick`, which names the conflicts. Read
the release's features too: a group of algorithms that became a feature is
lost with `default-features = false`, and no test of russh says so
(`crates/podssh-ssh/src/algorithms/tests.rs` does).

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

podssh carries no copy since 2026-12-25 (T-1318): russh 0.67 takes ssh-key 0.7
of crates.io, whose `ecdsa.rs` reads a private scalar of 24 bytes or more and
pads it (RustCrypto/SSH pull request 623), which was all that podssh's patch
did (T-609: OpenSSH's `ssh-keygen` writes one P-256 key of 512 with a scalar of
31 bytes or fewer). A shorter scalar than 24 bytes has a chance of 2^-64. The
test `key_file::tests::an_ecdsa_key_whose_scalar_openssh_writes_short_is_read`
of podssh-ssh holds it. Dependabot and cargo-deny watch it as any crate.
