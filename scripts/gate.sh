#!/bin/sh
# The podssh build gate, as the build image (rust:1-alpine) runs it.
#
# `sh scripts/dev.sh check` runs this in a container on a developer machine and
# CI runs it in the same image; neither re-implements any of it. Plain POSIX sh,
# the tree at /work, PODSSH_TARGET read if set.
#
# With no argument, each step runs, in order. Given the names of steps, the
# gate runs those, in the order given. CI runs each step in a job of its own,
# at the same time, from the names that `--list` prints
# (.github/workflows/build.yml): so CI and a developer run the same steps.
#
# Every exit code is read from the process that produced it, never through a
# pipe (a pipe reports the last command's status, so a failed build reads as
# success).

set -u

# The steps, in the order of a full run. A step that is not in this list runs
# nowhere: not here, and not in CI.
STEPS="lint libs record ssh mux relay ts iroh tor gsr m6 release"

if [ "$#" -eq 1 ] && [ "$1" = --list ]; then
    for _s in $STEPS; do
        echo "$_s"
    done
    exit 0
fi
for _s in "$@"; do
    case " $STEPS " in
        *" $_s "*) ;;
        *)
            echo "gate.sh: no step '$_s'; the steps are: $STEPS (or --list)" >&2
            exit 64
            ;;
    esac
done
if [ "$#" -eq 0 ]; then
    # shellcheck disable=SC2086  # $STEPS is a list of names
    set -- $STEPS
fi

cd /work || exit 71

TARGET=${PODSSH_TARGET:-x86_64-unknown-linux-musl}
failed=0

# Cap parallelism. Cargo defaults to one job per CPU, and on 2026-10-07 three
# uncapped builds at once nearly exhausted a 64 GB developer machine through
# an uncapped WSL VM. Allow one job per 3 GiB of available memory, between 1
# and 8, unless the caller chose a value.
if [ -z "${CARGO_BUILD_JOBS:-}" ]; then
    mem_kb=$(awk '/^MemAvailable:/ { print $2 }' /proc/meminfo 2>/dev/null)
    jobs=$(( ${mem_kb:-0} / 3145728 ))
    [ "$jobs" -lt 1 ] && jobs=1
    [ "$jobs" -gt 8 ] && jobs=8
    CARGO_BUILD_JOBS=$jobs
fi
export CARGO_BUILD_JOBS
export CARGO_INCREMENTAL=0

# run <label> <command...>: run it, report its own exit code. A failing step
# prints its whole log; a passing one prints its last lines.
run() {
    _label=$1
    shift
    printf '\n== %s\n' "$_label"
    "$@" >/tmp/podssh-step.out 2>&1
    _rc=$?
    if [ "$_rc" -ne 0 ]; then
        cat /tmp/podssh-step.out
        failed=1
    else
        tail -3 /tmp/podssh-step.out
    fi
    printf 'exit=%s\n' "$_rc"
    return $_rc
}

# retry3 COMMAND...: a download, tried three times, 10 s and then 20 s apart:
# one failed DNS lookup on a runner failed a whole run (CI at 0d3d13a,
# rustup's channel file).
retry3() {
    _try=1
    until "$@"; do
        if [ "$_try" -ge 3 ]; then
            return 1
        fi
        echo "podssh: try $_try of 3 failed: $*; again in $((_try * 10)) s"
        sleep $((_try * 10))
        _try=$((_try + 1))
    done
}

# The scratch of the tests (T-272): a run of the tests must leave no entry
# podssh-* in the temporary directory, or the disk of a developer machine
# fills, run after run. podssh-step.out is the log of run().
scratch_list() {
    find "${TMPDIR:-/tmp}" -maxdepth 1 -name 'podssh-*' ! -name 'podssh-step.out' 2>/dev/null | sort
}

# tests <label> <command...>: run(), how many tests ran and which said that
# they did not (a passing run prints no more of its log, T-1373), and a
# failure when the run left scratch.
tests() {
    scratch_list >/tmp/gate-scratch.before
    run "$@"
    _trc=$?
    awk '/^test result:/ { n++; p += $4; f += $6; i += $8 }
        END { printf "tests: %d programs, %d passed, %d failed, %d ignored\n", n, p, f, i }' /tmp/podssh-step.out
    grep 'DID NOT RUN' /tmp/podssh-step.out | sort | uniq -c >/tmp/gate-notrun
    cat /tmp/gate-notrun
    scratch_list >/tmp/gate-scratch.after
    _left=$(comm -13 /tmp/gate-scratch.before /tmp/gate-scratch.after)
    if [ -n "$_left" ]; then
        printf 'FAIL  the tests left in the temporary directory:\n%s\n' "$_left"
        failed=1
        return 1
    fi
    return $_trc
}

echo "== toolchain"
rustc --version
cargo --version
echo "CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS"
echo "steps: $*"

# Each package of the workspace, by name: `cargo fmt --all` would also format
# the fork in vendor/, which keeps its own format and its patches.
PKGS="-p podssh-cli -p podssh-ssh -p podssh-relay -p podssh-ws -p podssh-core -p podssh-probe -p podssh-ts -p podssh-todo -p podssh-warp -p podssh-zerotier"

# The library crates. Each crate may use C, zig and the newest stable Rust;
# the one rule of the build is a statically compiled binary (the operator,
# 2026-11-05), which the step release checks (scripts/check-static.sh).
LIBS="-p podssh-ws -p podssh-relay -p podssh-core -p podssh-probe"

# Clippy's lints that the gate does not deny: `collapsible_if` asks, in edition
# 2024, for a chain of `let` in about 140 places that read as well nested, some
# of them in the modules that wait for the crates of podcrates (T-685).
LINTS_ALLOWED="-A clippy::collapsible_if"

# The format of the code (rustfmt.toml) and clippy's lints: the format needs
# no build. The image has the minimal profile of rustup, so the two
# components are added at each run.
step_lint() {
    run "rustfmt and clippy: the components" retry3 rustup component add rustfmt clippy
    # ZeroTier's core is C++ (T-733), which the image's compiler of C alone
    # does not build: Alpine's g++, statically linked as each release is,
    # and the kernel's headers that its OS layer includes (linux/if_addr.h).
    run "a C++ compiler, for ZeroTier's core" retry3 apk add --no-cache g++ linux-headers
    # shellcheck disable=SC2086  # $PKGS is a list of flags
    run "the format of the code" cargo fmt $PKGS -- --check
    # shellcheck disable=SC2086
    run "clippy: no warning in any target" cargo clippy --locked --all-targets $PKGS -- -D warnings $LINTS_ALLOWED
    run "clippy: no warning with the Tailscale feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-ts --features podssh-cli/ts -- -D warnings $LINTS_ALLOWED
    # `iroh-test` is the feature `iroh` with the test relay: each target of
    # the road, its end-to-end test included.
    run "clippy: no warning with the iroh feature" \
        cargo clippy --locked --all-targets -p podssh-cli --features podssh-cli/iroh-test -- -D warnings $LINTS_ALLOWED
    # WARP's road (T-352): the CLI's road with its feature, over pod-warp
    # through podssh-warp; the quick tunnel's edge inside it (T-374).
    run "clippy: no warning with the WARP feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-warp -p podssh-relay \
            --features podssh-cli/warp,podssh-relay/warp -- -D warnings $LINTS_ALLOWED
    # The relay role's tests on plain ws:// (T-427), which no other feature
    # set builds, and behind a quick tunnel (T-428).
    run "clippy: no warning in the relay role's tests" \
        cargo clippy --locked --all-targets -p podssh-relay --features serve,plain-ws,quick,quic -- -D warnings $LINTS_ALLOWED
    # The Tor road (T-353): the crate and the CLI's road with its feature.
    run "clippy: no warning with the Tor feature" \
        cargo clippy --locked --all-targets -p podssh-cli --features podssh-cli/tor -- -D warnings $LINTS_ALLOWED
    # ZeroTier's road (T-733): the CLI's road with its stand-in.
    run "clippy: no warning with the ZeroTier feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-zerotier --features podssh-cli/zerotier-test -- -D warnings $LINTS_ALLOWED
    # Tox's relay road (T-734): the protocol and the CLI's road with its feature.
    run "clippy: no warning with the Tox feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-relay --features podssh-cli/tox -- -D warnings $LINTS_ALLOWED
    # Yggdrasil's road (T-735): the link, the handshake, Ironwood's router and
    # the CLI's road with its feature.
    run "clippy: no warning with the Yggdrasil feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-relay --features podssh-cli/yggdrasil -- -D warnings $LINTS_ALLOWED
    # HyperDHT's road where UDP passes (T-736): the library and the CLI's road.
    run "clippy: no warning with the HyperDHT feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-relay --features podssh-cli/hyperdht -- -D warnings $LINTS_ALLOWED
    # Syncthing's relays as a last road (T-571): the library and the CLI's road.
    run "clippy: no warning with the Syncthing relay feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-relay --features podssh-cli/strelay -- -D warnings $LINTS_ALLOWED
    # The file hosts' road (T-738): the module is in each build; the CLI's
    # switch turns the road on.
    run "clippy: no warning with the file hosts' feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-relay --features podssh-cli/filehost -- -D warnings $LINTS_ALLOWED
    # The Dev Tunnels road (T-755): the glue over pod-devtunnel with the
    # crate's stand-in, and the CLI's road with its feature.
    run "clippy: no warning with the Dev Tunnels feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-relay \
            --features podssh-cli/devtunnel,podssh-relay/devtunnel-standin -- -D warnings $LINTS_ALLOWED
    # The slim build of a bootstrap host (T-1086), as release.yml's job
    # linux-slim builds it: it must compile, so that it cannot rot.
    run "clippy: no warning in the slim build (feature slim-serve)" \
        cargo clippy --locked --all-targets -p podssh-cli --no-default-features --features slim-serve \
            -- -D warnings $LINTS_ALLOWED
}

# The feature `blocking` of podssh-relay (the facade for podvm, T-081) brings
# `pair` and the runners of the reverse road.
step_libs() {
    # shellcheck disable=SC2086  # $LIBS is a list of flags
    # The quick tunnel's QUIC too (T-301): noq with no ring and no aws-lc;
    # and QUIC to the relay role on the same noq (T-667).
    # DERP too (T-349): crypto_box and its curve in pure Rust; Piping too (T-437),
    # and OpenTunnel (T-530).
    # WARP's road too (T-352).
    # The pairing by a short code too (T-086): SPAKE2 and SecretBox.
    run "library crates build" \
        cargo build --locked $LIBS -p podssh-warp \
            --features podssh-relay/blocking,podssh-relay/quick,podssh-relay/quic,podssh-relay/derp,podssh-relay/piping,podssh-relay/opentunnel,podssh-relay/code,podssh-relay/warp

    # The terminal oracle's model against tmux (T-200); named, so that a missing
    # one fails. The TLS 1.2 checks against OpenSSL's s_server are pod-tls's.
    run "tmux, for the terminal oracle" retry3 apk add --no-cache tmux
    # shellcheck disable=SC2086
    tests "library crates: tests" \
        env PODSSH_TEST_TMUX=/usr/bin/tmux \
        cargo test --locked --no-fail-fast $LIBS -p podssh-warp \
            --features podssh-relay/blocking,podssh-relay/quick,podssh-relay/quic,podssh-relay/derp,podssh-relay/piping,podssh-relay/opentunnel,podssh-relay/code,podssh-relay/warp

    # The plain ws:// to the loopback (T-068) is behind the feature `plain-ws`,
    # which the binary must never enable; its own test went to pod-ws with the
    # code (T-684), and the tests of podssh-ws's glue run with the feature.
    tests "podssh-ws with plain ws:// to the loopback: tests (feature plain-ws)" \
        cargo test --locked --no-fail-fast -p podssh-ws --features plain-ws
    # The road of a Cloudflare tunnel against a stand-in (T-264) went to
    # pod-egress with the code (its T-035), and runs there.
    # The relay role (T-169, T-427): its routes, and its reverse road against
    # raw sockets and against podssh's node and operator on plain ws://, also
    # across a planned stop and the role's return (T-255); its forward road
    # through a stand-in of the host's proxy (T-457), its bound on a slow
    # reader (T-336), its IPv6 targets (T-253), and its forward road in the
    # resumable layer across cuts of the client's link (T-173), against
    # OpenSSH's sshd where the image has it; SSH on its port (T-644); and a
    # name published to a node by its ClientHello (T-649).
    tests "the relay role's routes (feature serve)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features serve --lib serve::
    tests "the relay role's reverse road (features serve, plain-ws)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features serve,plain-ws \
            --test relay_serve_contract --test relay_serve_reverse --test relay_serve_backpressure \
            --test relay_serve_ipv6 --test reverse_restart --test session_relay_resume --test relay_serve_sshd \
            --test relay_serve_publish --test relay_serve_half_close
    # The wire vectors of docs/wire.md through the codecs (T-723).
    tests "the wire vectors (features pair, serve, grant)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features pair,serve,grant --test wire_vectors
    # The cleartext road at the role's listener and from the client (T-326),
    # through a stand-in proxy that intercepts TLS.
    tests "the relay role's cleartext road (feature serve)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features serve \
            --test relay_serve_cleartext
    # The meeting points at the role's listener (T-720): the probes, DERP's
    # hub of three keys and iroh's route, then clients of n0's own
    # iroh-relay that meet through the role.
    tests "the relay role's meeting points (features serve, derp, iroh-serve)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features serve,derp,iroh-serve \
            --lib -- serve::meet serve::derp
    tests "iroh's relay protocol at the relay role (features serve, iroh-serve)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features serve,iroh-serve --test relay_meet
    # The relay role behind a quick tunnel (T-428): through the stand-in edge
    # and its front over HTTP/2, and as the origin of a QUIC stream on pipes.
    tests "the relay role behind a quick tunnel (features quick, serve, plain-ws)" \
        cargo test --locked --no-fail-fast -p podssh-relay \
            --features quick,serve,plain-ws --test quick_relay --test quick_relay_quic
    # The relay role's QUIC on the loopback, and the client's race of QUIC
    # and TCP to it, where UDP passes and where it is refused or dropped
    # (T-667).
    tests "the relay role's QUIC (features serve, quic)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features serve,quic \
            --lib serve::quic
    tests "the race of QUIC and TCP to the relay role (features serve, quic, plain-ws)" \
        cargo test --locked --no-fail-fast -p podssh-relay \
            --features serve,quic,plain-ws --test relay_serve_quic
    # The pairing by a short code (T-086) through the role's mailbox; the
    # runs against magic-wormhole's own server and library are pair-code.yml's.
    tests "the pairing by a short code at the relay role's mailbox (features pair, code, serve)" \
        cargo test --locked --no-fail-fast -p podssh-relay \
            --features pair,code,serve --test pair_code
    tests "the relay role as a quick tunnel's origin (features quick, serve)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features quick,serve \
            --lib serve::behind
    # The Dev Tunnels road (T-755) against pod-devtunnel's stand-in.
    tests "the Dev Tunnels road against its stand-in (feature devtunnel-standin)" \
        cargo test --locked --no-fail-fast -p podssh-relay --features devtunnel-standin \
            --test devtunnel --lib devtunnel
    run "the binary does not enable plain-ws" sh scripts/no-plain-ws.sh
}

# The work record (TODO/): the checker's own tests, where each planted
# disagreement must be found, then the record of this tree. A count, a status
# or a cited line that disagrees fails the gate.
step_record() {
    tests "the work record: the checker's tests (plants included)" \
        cargo test --locked --no-fail-fast -p podssh-todo
    # The record's checker reads AGENTS.md for the ids it names, and would pass
    # with the file missing: a copy of the tree without it fails here first.
    run "the tree has AGENTS.md" test -f AGENTS.md
    run "the work record: TODO/ agrees with itself" \
        cargo run --locked -q -p podssh-todo -- check
}

# The SFTP client's tests (T-133) run OpenSSH's sftp-server over its pipes:
# installed with apk into this throwaway container, and named, so that a
# missing server fails rather than skips.
step_ssh() {
    run "OpenSSH's sftp-server, for the SFTP client's tests" retry3 apk add --no-cache openssh-sftp-server
    run "setfacl, for the mode of a new file under a default ACL" retry3 apk add --no-cache acl
    # stunnel in front of the test's SSH server, for ssh+tls:// (T-372), and
    # openssl for its certificates; named, so that a missing one fails.
    run "stunnel and openssl, for the tests of ssh+tls://" retry3 apk add --no-cache stunnel openssl
    # ssserver and sslocal of shadowsocks-rust, Alpine's community packages,
    # for the tests of --shadowsocks (T-373); named, so that a missing one
    # fails.
    run "ssserver and sslocal, for the tests of --shadowsocks" \
        retry3 apk add --no-cache shadowsocks-rust-ssserver shadowsocks-rust-sslocal
    tests "the SSH client and the CLI (need cc): tests" \
        env PODSSH_TEST_SFTP_SERVER=/usr/lib/ssh/sftp-server PODSSH_TEST_STUNNEL=/usr/bin/stunnel \
        PODSSH_TEST_SSSERVER=/usr/bin/ssserver PODSSH_TEST_SSLOCAL=/usr/bin/sslocal \
        cargo test --locked --no-fail-fast -p podssh-ssh -p podssh-cli
    run "each test of cp -r, and of a new file's mode, ran" sh -c '! grep -E "cp_tree|cp_new_mode" /tmp/gate-notrun'
    # After the tests: with Python there, those of the stand-in relay run too,
    # which have a step of their own (relay).
    run "Python, for the stand-in relay" retry3 apk add --no-cache python3
    run "relay pairing leaves its private TMPDIR empty" python3 crates/podssh-cli/tests/relay_code_role_cleanup.py
}

# The warm SSH against OpenSSH: its server, client, scp and sftp, and git and
# rsync. The other steps have no sshd, so these tests say there that they did
# not run; here a missing one fails (PODSSH_TEST_SSHD).
step_mux() {
    run "OpenSSH, git, rsync and python, for the tests of the warm SSH" retry3 apk add --no-cache \
        openssh-server openssh-keygen openssh-sftp-server openssh-client-default git rsync python3 procps-ng iproute2-ss
    tests "the warm SSH and a home of machines, against OpenSSH: tests" \
        env PODSSH_TEST_SSHD=need cargo test --locked --no-fail-fast -p podssh-cli --test fault --test known_hosts_command \
        --test proxy_consent --test mux_autostart \
        --test mux_end --test mux_engine --test mux_faults --test mux_home --test mux_home_many --test mux_home_owner --test mux_home_refusals \
        --test mux_home_use --test mux_link --test mux_lock --test mux_no_start --test mux_openssh \
        --test mux_terminal --test mux_takeover --test mux_tunnels --test mux_tunnels_held -- --test-threads=1
    tests "the parts of the mux, its link against OpenSSH among them: tests" \
        env PODSSH_TEST_SSHD=need cargo test --locked -p podssh-cli --lib mux
    # The stand-in relay is Python with a certificate of openssl's; most
    # steps leave them out.
    run "openssl, for the stand-in relay" retry3 apk add --no-cache openssl
    tests "a removed member's credentials at a node of the net: test" \
        env PODSSH_TEST_SSHD=need cargo test --locked -p podssh-cli --test net_issuer
}

# The programs of the tests that start podssh's relay role or its stand-in, a
# Python program with a certificate of openssl's (nodes, nets, the reverse
# road, doctor at a relay), or an sshd that the step mux does not need.
# Without these tools each says that it did not run, and passes; here a
# missing one fails (PODSSH_TEST_RELAY, PODSSH_TEST_SSHD, T-1453).
step_relay() {
    run "Python, openssl and OpenSSH, for the relay role and its stand-in" retry3 apk add --no-cache \
        bash coreutils python3 openssl openssh-server openssh-keygen openssh-sftp-server openssh-client-default procps-ng iproute2-ss
    # Each program of these two harnesses that no step names.
    _names=$(grep -lE 'throughput_harness|live_harness' crates/podssh-cli/tests/*.rs | sed 's#.*/##; s#\.rs$##' |
        while read -r _n; do grep -qE -- "--test $_n( |\$)" scripts/gate.sh || echo "$_n"; done)
    # shellcheck disable=SC2046,SC2086  # a list of names
    tests "nodes, nets and sessions through the relay role, its stand-in or an sshd: tests" \
        env PODSSH_TEST_RELAY=need PODSSH_TEST_SSHD=need cargo test --locked --no-fail-fast -p podssh-cli \
        $(printf -- '--test %s ' $_names)
}

# The Tailscale adapter (feature `ts`) links the vendored tailscale-rs fork,
# which needs cc and cmake (aws-lc-sys). Built and tested on its own.
step_ts() {
    tests "Tailscale adapter (feature ts, needs cc): tests" \
        cargo test --locked --no-fail-fast -p podssh-ts -p podssh-cli --features podssh-cli/ts
}

step_iroh() {
    # With the test relay, so that the command line's test from end to end
    # (`tests/iroh_road.rs`) runs too. The tests of the road's crate,
    # pod-iroh, are podcrates'.
    tests "the iroh road (feature iroh, needs cc): tests" \
        cargo test --locked --no-fail-fast -p podssh-cli --features podssh-cli/iroh-test
}

# The Tor road (T-353): the CLI's own tests with the feature; the tests of
# the road are pod-tor's, in podcrates. Arti's SQLite is C, as the Tailscale
# and iroh features' C is.
# The CLI's library with each road of its own feature. WARP's and Dev
# Tunnels' left the step ssh, which passed its job's limit with them.
step_tor() {
    tests "podssh-cli with the feature tor: its library's tests" \
        cargo test --locked --no-fail-fast -p podssh-cli --features tor --lib
    # The road of warp:// in the CLI, with its feature (T-352): its own tests
    # and those of the manual, whose variables the feature's crate joins.
    tests "the CLI with WARP's road (feature warp): tests" \
        cargo test --locked --no-fail-fast -p podssh-cli --features warp --lib
    # The road of devtunnel:// in the CLI, with its feature (T-755).
    tests "the CLI with the Dev Tunnels road (feature devtunnel): tests" \
        cargo test --locked --no-fail-fast -p podssh-cli --features devtunnel --lib devtunnel
    # The slim build (T-1086): its files of a release, and the refusal of a
    # road of the full binary that names that binary.
    tests "the CLI's slim build (feature slim-serve): tests" \
        cargo test --locked --no-fail-fast -p podssh-cli --no-default-features --features slim-serve --lib -- slim:: update::tests::
}

# The GSRN road (T-707): pod-gsr links OpenSSL, which openssl-src builds from
# source with perl and make, so its format, clippy and tests run here, apart
# from the steps of the crates with no C: podssh-gsr against a stand-in of the
# relay on the loopback, and the CLI's own with the feature.
step_gsr() {
    run "perl and make, for OpenSSL from source" retry3 apk add --no-cache perl make
    run "rustfmt and clippy: the components" retry3 rustup component add rustfmt clippy
    run "the format of the GSRN road" cargo fmt -p podssh-gsr -- --check
    run "clippy: no warning with the GSRN feature" \
        cargo clippy --locked --all-targets -p podssh-cli -p podssh-gsr --features podssh-cli/gsr -- -D warnings $LINTS_ALLOWED
    tests "podssh-gsr: its tests" cargo test --locked --no-fail-fast -p podssh-gsr
    tests "podssh-cli with the feature gsr: its library's tests" \
        cargo test --locked --no-fail-fast -p podssh-cli --features gsr --lib
}

# The exit of M6 (T-156): a session survives a stopped relay host, a new
# address of its client and a stall of 3 minutes, on the resumable layer over
# the reverse road and on the iroh road, through the stand-in relay and
# proxies; the same faults end a session of the forward road. About 10
# minutes, most of them the two stalls.
step_m6() {
    run "Python and openssl, for the stand-ins" retry3 apk add --no-cache python3 openssl
    tests "the exit of M6 (feature iroh, needs cc)" \
        cargo test --locked -p podssh-cli --features podssh-cli/iroh-test --test m6_exit -- --ignored --test-threads 1
    grep -E '^test |^test result' /tmp/podssh-step.out
}

# The shipped artefact, a static musl binary; then the binary against real
# servers, and its man page.
step_release() {
    # The binary that ships: the features of the release's builds
    # (.github/workflows/release.yml, RELEASE_FEATURES; T-348).
    features=${RELEASE_FEATURES:-iroh,warp,zerotier}
    run "a C++ compiler, for ZeroTier's core" retry3 apk add --no-cache g++ linux-headers
    run "static musl release (features: $features)" \
        env RUSTFLAGS=-Ctarget-feature=+crt-static \
            cargo build --locked --release --target "$TARGET" -p podssh-cli --features "$features"

    echo
    echo "== the artefact"
    B="target/$TARGET/release/podssh"
    if [ ! -f "$B" ]; then
        echo "ARTEFACT MISSING: $B"
        failed=1
    else
        ls -la "$B"
        # The one rule of the build: a statically compiled binary (T-685).
        run "the binary is static" sh scripts/check-static.sh "$B"
        readelf -h "$B" | grep -E 'Type:'
    fi

    # The binary against real OpenSSH and Dropbear servers (installed with apk
    # into this throwaway container), then the man page against groff and
    # mandoc. Each result line is shown, and each id is scored against
    # scripts/interop-baseline.txt (T-199): a check that is gone, failed,
    # skipped or new fails the step.
    if [ -f "$B" ]; then
        mkdir -p /tmp/gate-interop
        # A bound of its own, under the job's 45 min: run shows a step's lines
        # only when it ends, so a hang cut by the job's limit left none (CI at
        # d13ab01). Here it ends as a failure, with each check said so far.
        run "interop: OpenSSH and Dropbear" timeout 1500 sh scripts/interop.sh "$B"
        cp /tmp/podssh-step.out /tmp/gate-interop/interop.log
        grep -E '^(ok|FAIL|skip|env) |^interop:' /tmp/gate-interop/interop.log
        run "man page: groff and mandoc" sh scripts/interop-man.sh "$B"
        cp /tmp/podssh-step.out /tmp/gate-interop/man.log
        grep -E '^(ok|FAIL|skip|env) ' /tmp/gate-interop/man.log
        run "interop: each id against its baseline" cargo run --locked -q -p podssh-todo -- \
            interop --logs /tmp/gate-interop/interop.log /tmp/gate-interop/man.log
        grep -E '^score ' /tmp/podssh-step.out
        # The exec proxy uses nc's TCP half-close. Run the loop as the
        # unprivileged account that the OpenSSH harness prepared.
        run "netcat for the local SSH byte relay" retry3 apk add --no-cache netcat-openbsd
        run "the pinned exec road and warm mux against OpenSSH" su -s /bin/sh podtest -c \
            "cd /home/podtest && python3 /work/scripts/interop-exec-proxy.py '/work/$B' --samples 2"
    fi
}

for _s in "$@"; do
    printf '\n=== step %s\n' "$_s"
    "step_$_s"
done

echo
if [ "$failed" -eq 0 ]; then
    echo "podssh: gate green ($*)."
else
    echo "podssh: gate FAILED ($*)."
fi
exit $failed
