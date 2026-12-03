#!/bin/sh
# scripts/interop-split-squid.sh - the split HTTP road (T-319) through a real
# proxy that refuses the WebSocket upgrade, squid, with cuts of its
# connections in the middle of a stream (T-898): #55's invariant 5, each
# batch kept until it is acknowledged and none lost across a reconnect.
#
#   sh scripts/interop-split-squid.sh PODSSH_BINARY
#
# squid ends TLS (ssl-bump: it peeks at the client's hello, stares at the
# role's certificate and mimics it with a CA of the run, the only CA that
# podssh trusts here), as the proxy of a cloud container does for the names
# that it intercepts (T-311); it drops the Upgrade header, its default
# (http_upgrade_request_protocols), so that the role answers podssh's
# upgrade 426, which podssh reads as the way's refusal. podssh's relay role
# (`podssh relay serve`, its own CA and certificate for relay.podssh.test)
# is the origin; squid's hosts_file gives that name the loopback. A Python
# echo on the loopback is the target. `podssh proxy` carries a stream of
# numbered chunks of 64 KiB, paced, through squid; in its middle squid is
# killed and started again, and then (where `ss -K` closes sockets here) the
# connections between squid and the role are closed under it. What comes
# back must be each chunk once, in order, with the SHA-256 of what went.
#
# The checks, each a line of scripts/interop-lib.sh: the upgrade through
# squid is refused, with the road off; the HTTP road is announced and takes
# the split form; the restart of squid in the stream, and the requests that
# went on through the new squid; the close of squid's connections to the role
# by `ss -K` (env where the host cannot); the bytes (exit 0, equal SHA-256);
# their order (each chunk once, in order); the serial form across a restart;
# and squid answering the upgrade itself with its own 403 page, where the
# default form takes the road. The exit code is 0 when each passed, else 1,
# and 71 when the host lacks what the run needs.
#
# Needs squid built with OpenSSL (its security_file_certgen; Ubuntu's package
# squid-openssl), openssl, python3 and timeout; ss of iproute2 for the second
# cut; the ports PODSSH_SPLIT_PORT (18510) and PODSSH_SPLIT_PORT+1 of the
# loopback free. Run as root, squid drops to PODSSH_SQUID_USER (proxy, else
# nobody), so its directory is made under TMPDIR, outside the repository,
# where that user can reach it; the rest is under .work/. Each is removed at
# the end. SPLIT_MIB (24) is the size each way, SPLIT_RATE_MIB (2) its pace in
# MiB/s.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/.." && pwd)
# shellcheck source=scripts/interop-lib.sh
. "$HERE/interop-lib.sh"

BIN=${1:-}
[ -n "$BIN" ] && [ -x "$BIN" ] || { echo "usage: sh scripts/interop-split-squid.sh PODSSH_BINARY" >&2; exit 64; }
case $BIN in /*) ;; *) BIN=$PWD/$BIN ;; esac
PORT=${PODSSH_SPLIT_PORT:-18510}
SQUID_PORT=$PORT
ROLE_PORT=$((PORT + 1))
NAME=relay.podssh.test
# 24 MiB each way: under the 60 MiB of a session that a client keeps at a
# relay whose own cap it did not adopt (T-1084), so that no budget ends it.
MIB=${SPLIT_MIB:-24}
RATE=${SPLIT_RATE_MIB:-2}
CERTGEN=${PODSSH_SQUID_CERTGEN:-/usr/lib/squid/security_file_certgen}
# The bound of each run of podssh, and of each wait of the setup.
LIMIT=300
WAIT=30

die() {
    echo "interop-split-squid: $*" >&2
    exit 71
}

for tool in squid openssl python3 timeout; do
    command -v "$tool" >/dev/null 2>&1 || die "$tool is missing (Ubuntu: apt-get install -y squid-openssl openssl python3)"
done
[ -x "$CERTGEN" ] ||
    die "$CERTGEN is missing: this squid has no ssl-bump (Ubuntu: apt-get install -y squid-openssl; PODSSH_SQUID_CERTGEN names another)"
case $MIB in '' | *[!0-9]*) die "SPLIT_MIB is a number of MiB" ;; esac
case $RATE in '' | *[!0-9]*) die "SPLIT_RATE_MIB is a number of MiB a second" ;; esac

mkdir -p "$REPO/.work" || die "no .work directory"
W=$(mktemp -d "$REPO/.work/interop-split-squid.XXXXXX") || die "no directory for the run"
SQ=
SQUID=
ROLE=
ECHO=
RUN=
PACE=
stop() {
    for _p in "$@"; do
        [ -n "$_p" ] || continue
        kill "$_p" 2>/dev/null
        wait "$_p" 2>/dev/null
    done
}
cleanup() {
    stop "$RUN" "$PACE" "$SQUID" "$ROLE" "$ECHO"
    rm -rf "$W"
    [ -n "$SQ" ] && [ "$SQ" != "$W/squid" ] && rm -rf "$SQ"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# squid's directory: its own user must read and write it.
SQUSER=
if [ "$(id -u)" = 0 ]; then
    SQUSER=${PODSSH_SQUID_USER:-}
    if [ -z "$SQUSER" ]; then
        for u in proxy nobody; do id "$u" >/dev/null 2>&1 && { SQUSER=$u; break; }; done
    fi
    [ -n "$SQUSER" ] || die "no user for squid to run as (PODSSH_SQUID_USER names one)"
    SQ=$(mktemp -d "${TMPDIR:-/tmp}/podssh-squid.XXXXXX") || die "no directory for squid"
    chmod 755 "$SQ"
else
    SQ=$W/squid
    mkdir -p "$SQ"
fi

# The run's CA and the role's leaf for $NAME (scripts/interop-faults-certs.sh),
# then squid's own CA, which signs what it mimics.
FK=$W/certs
SAN="DNS:$NAME,IP:127.0.0.1"
mkdir -p "$FK"
. "$HERE/interop-faults-certs.sh"
[ "$FAULT_CERTS" = made ] || die "openssl could not make the role's certificates: $(tail -3 "$FK/openssl.log")"
chmod 600 "$FK/relay.key"
openssl req -config "$FK/req.cnf" -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 2 \
    -subj /CN=podssh-test-squid-ca -addext basicConstraints=critical,CA:TRUE \
    -addext keyUsage=critical,keyCertSign,cRLSign -keyout "$SQ/ca.key" -out "$SQ/ca.pem" >"$W/squid-ca.log" 2>&1 ||
    die "openssl could not make squid's CA: $(tail -3 "$W/squid-ca.log")"
cp "$SQ/ca.pem" "$W/squid-ca.pem"
cp "$FK/ca.pem" "$SQ/role-ca.pem"
printf '127.0.0.1 %s\n' "$NAME" >"$SQ/hosts"
"$CERTGEN" -c -s "$SQ/ssl_db" -M 4MB >"$W/certgen.log" 2>&1 || die "security_file_certgen -c failed: $(tail -3 "$W/certgen.log")"

# squid_conf MODE: strip drops the Upgrade header (squid's default, said
# here); deny answers each request that asks for an upgrade with squid's 403.
squid_conf() {
    {
        echo "http_port 127.0.0.1:$SQUID_PORT ssl-bump tls-cert=$SQ/ca.pem tls-key=$SQ/ca.key generate-host-certificates=on dynamic_cert_mem_cache_size=4MB"
        echo "sslcrtd_program $CERTGEN -s $SQ/ssl_db -M 4MB"
        echo "sslcrtd_children 4 startup=1 idle=1"
        echo "tls_outgoing_options cafile=$SQ/role-ca.pem"
        echo "acl step1 at_step SslBump1"
        echo "acl step2 at_step SslBump2"
        echo "ssl_bump peek step1"
        echo "ssl_bump stare step2"
        echo "ssl_bump bump all"
        echo "acl lo src 127.0.0.1/32"
        echo "acl role_name dstdomain $NAME"
        echo "acl role_port port $ROLE_PORT"
        if [ "$1" = deny ]; then
            echo "acl upgrade req_header Upgrade -i websocket"
            echo "http_access deny upgrade"
        else
            echo "http_upgrade_request_protocols OTHER deny all"
        fi
        echo "http_access allow lo role_name role_port"
        echo "http_access deny all"
        echo "hosts_file $SQ/hosts"
        echo "cache deny all"
        echo "cache_mem 8 MB"
        echo "access_log stdio:$SQ/access.log"
        echo "cache_log $SQ/cache.log"
        echo "pid_filename $SQ/squid.pid"
        echo "coredump_dir $SQ"
        echo "netdb_filename none"
        echo "pinger_enable off"
        echo "shutdown_lifetime 1 seconds"
        echo "logfile_rotate 0"
        # The road's offsets and numbers in the log, for its checks; the
        # token and the session's key are headers, which it never logs.
        echo "strip_query_terms off"
        echo "visible_hostname podssh-split-squid"
        if [ -n "$SQUSER" ]; then echo "cache_effective_user $SQUSER"; fi
    } >"$SQ/squid.conf"
    timeout 60 squid -k parse -f "$SQ/squid.conf" >"$W/parse.log" 2>&1 ||
        die "squid does not take its configuration: $(grep -i -e fatal -e error -e bungled -e unrecognized "$W/parse.log" | head -3 | tr '\n' ' ')$(tail -2 "$W/parse.log" | tr '\n' ' ')"
}

# listening PORT: something accepts on the loopback's PORT.
listening() {
    python3 -I -c 'import socket, sys; socket.create_connection(("127.0.0.1", int(sys.argv[1])), 1).close()' "$1" \
        >/dev/null 2>&1
}
# up PID PORT: PID listens on PORT within $WAIT s, while it runs.
up() {
    _t=0
    until listening "$2"; do
        kill -0 "$1" 2>/dev/null || return 1
        _t=$((_t + 1))
        [ "$_t" -le $((WAIT * 5)) ] || return 1
        sleep 0.2
    done
}
start_squid() {
    rm -f "$SQ/squid.pid"
    # What root made here (the parse's log too) is squid's user's.
    if [ -n "$SQUSER" ]; then chown -R "$SQUSER" "$SQ" || return 1; fi
    squid -N -f "$SQ/squid.conf" </dev/null >>"$W/squid.out" 2>&1 &
    SQUID=$!
    up "$SQUID" "$SQUID_PORT"
}
# kill_squid: at once, as a crash or a lost machine would: each connection
# through it ends with no answer.
kill_squid() {
    kill -KILL "$SQUID" 2>/dev/null
    wait "$SQUID" 2>/dev/null
    SQUID=
}

# The target: an echo, each connection to its end, then a close of its side.
cat >"$W/echo.py" <<'PY'
import os, socket, sys, threading
srv = socket.socket()
srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(("127.0.0.1", 0))
srv.listen(16)
with open(sys.argv[1] + ".tmp", "w") as f:
    f.write(str(srv.getsockname()[1]))
os.replace(sys.argv[1] + ".tmp", sys.argv[1])
def serve(c):
    try:
        while True:
            b = c.recv(65536)
            if not b:
                break
            c.sendall(b)
        c.shutdown(socket.SHUT_WR)
    except OSError:
        pass
    finally:
        c.close()
while True:
    c, _ = srv.accept()
    threading.Thread(target=serve, args=(c,), daemon=True).start()
PY
# The source: SIZE bytes in chunks of 64 KiB, each its number in 16 hex
# digits and a newline, then bytes made from that number; at RATE bytes a
# second (0: at once); the SHA-256 of what it wrote into DIGEST.
cat >"$W/pace.py" <<'PY'
import hashlib, sys, time
size, rate, digest = int(sys.argv[1]), float(sys.argv[2]), sys.argv[3]
CH = 65536
h = hashlib.sha256()
out = sys.stdout.buffer
start, sent, i = time.monotonic(), 0, 0
while sent < size:
    head = b"%016x\n" % i
    chunk = (head + (hashlib.sha256(head).digest() * (CH // 32 + 1)))[:CH]
    out.write(chunk)
    h.update(chunk)
    sent, i = sent + CH, i + 1
    if rate > 0:
        ahead = sent / rate - (time.monotonic() - start)
        if ahead > 0:
            out.flush()
            time.sleep(ahead)
out.flush()
with open(digest, "w") as f:
    f.write(h.hexdigest() + "\n")
PY
# The check of what came back: each chunk once, in order, then its length.
cat >"$W/order.py" <<'PY'
import hashlib, sys
path, size = sys.argv[1], int(sys.argv[2])
CH = 65536
data = open(path, "rb").read()
for i in range(min(len(data), size) // CH):
    c = data[i * CH:(i + 1) * CH]
    try:
        n = int(c[:16], 16)
    except ValueError:
        print(f"chunk {i}: no number at byte {i * CH}")
        sys.exit(1)
    if n != i:
        print(f"chunk {i}: chunk {n} came in its place ({'a repeat' if n < i else 'a gap'})")
        sys.exit(1)
    if c != (c[:17] + (hashlib.sha256(c[:17]).digest() * (CH // 32 + 1)))[:CH]:
        print(f"chunk {i}: its bytes differ")
        sys.exit(1)
if len(data) != size:
    print(f"{len(data)} bytes came of {size}")
    sys.exit(1)
print(f"each of {size // CH} chunks came once, in order")
PY

timeout $((LIMIT * 4)) python3 -I "$W/echo.py" "$W/echo.port" >"$W/echo.log" 2>&1 &
ECHO=$!
i=0
while [ ! -s "$W/echo.port" ]; do
    i=$((i + 1))
    [ "$i" -le $((WAIT * 5)) ] || die "the echo did not start: $(tail -3 "$W/echo.log")"
    sleep 0.2
done
ECHO_PORT=$(cat "$W/echo.port")

# The role: TLS of the run's CA, HTTP/1.1 alone (squid speaks no h2 to an
# origin it bumps), no cap on a session's bytes, the loopback's targets.
mkdir -p "$W/role-home"
env -u HTTPS_PROXY -u https_proxy -u HTTP_PROXY -u http_proxy -u ALL_PROXY -u all_proxy HOME="$W/role-home" \
    XDG_CACHE_HOME="$W/role-home/cache" "$BIN" relay serve --listen "127.0.0.1:$ROLE_PORT" --cert "$FK/relay.pem" \
    --key "$FK/relay.key" --mint anyone --routes 127.0.0.1 --max-session-mib unlimited --http2 no </dev/null \
    >"$W/role.events" 2>"$W/role.log" &
ROLE=$!
up "$ROLE" "$ROLE_PORT" || die "the role did not listen on $ROLE_PORT: $(tail -3 "$W/role.log")"

squid_conf strip
start_squid || die "squid did not listen on $SQUID_PORT: $(tail -5 "$SQ/cache.log" 2>/dev/null)"

# podssh_to TAG [VAR=VALUE...]: `podssh proxy` through squid to the echo,
# its stdin from $W/TAG.in, in the background ($RUN), with only squid's CA,
# no layer, no HTTP/2 (squid bumps HTTP/1.1) and no last roads.
podssh_to() {
    _tag=$1
    shift
    mkdir -p "$W/home-$_tag"
    env -u ALL_PROXY -u all_proxy -u NO_PROXY -u no_proxy -u PODSSH_RELAY -u PODSSH_RELAY_TOKEN -u SSL_CERT_FILE \
        -u PODSSH_HTTP_ROAD -u PODSSH_OFFLINE -u PODSSH_TIMEOUT -u SSH_AUTH_SOCK \
        HTTPS_PROXY="http://127.0.0.1:$SQUID_PORT" https_proxy="http://127.0.0.1:$SQUID_PORT" \
        HTTP_PROXY="http://127.0.0.1:$SQUID_PORT" http_proxy="http://127.0.0.1:$SQUID_PORT" \
        HOME="$W/home-$_tag" XDG_CACHE_HOME="$W/home-$_tag/cache" PODSSH_SSH_CONFIG=none \
        PODSSH_RELAY_LAYER=no PODSSH_H2=no PODSSH_TRANSIT=no PODSSH_CROC=no PODSSH_LOCALHOST_RUN=no \
        PODSSH_SANDHOLE=no PODSSH_SRV_US=no PODSSH_TUNNL_GG=no PODSSH_LOCALTUNNEL=no PODSSH_HOSTC=no \
        PODSSH_SMEE=no PODSSH_BORE=no PODSSH_DIRECT=no PODSSH_CLEARTEXT=no PODSSH_FORWARDER_FALLBACK=no \
        PODSSH_LAST_RESORT=no PODSSH_PROXY_LISTS=no "$@" timeout "$LIMIT" "$BIN" proxy --relay-host "$NAME:$ROLE_PORT" \
        --ca-file "$W/squid-ca.pem" 127.0.0.1 "$ECHO_PORT" <"$W/$_tag.in" >"$W/$_tag.out" 2>"$W/$_tag.err" &
    RUN=$!
}
# size FILE: its bytes, 0 when it is not there yet.
size() {
    if [ -f "$1" ]; then wc -c <"$1" | tr -d ' '; else echo 0; fi
}
# finish: the exit code of $RUN, read from wait.
finish() {
    wait "$RUN"
    _rc=$?
    RUN=
    return "$_rc"
}
# feed TAG MIB RATE: the source into the FIFO $W/TAG.in, in the background.
feed() {
    mkfifo "$W/$1.in" || die "no FIFO here"
    timeout "$LIMIT" python3 -I "$W/pace.py" $(($2 * 1048576)) $(($3 * 1048576)) "$W/$1.sha" >"$W/$1.in" \
        2>"$W/$1.pace.log" &
    PACE=$!
}
sha_of() {
    python3 -I -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$1"
}
# same TAG: what came back is what went, by its SHA-256.
same() {
    [ -s "$W/$1.sha" ] && [ "$(sha_of "$W/$1.out")" = "$(tr -d '\n' <"$W/$1.sha")" ]
}
# wait_for TAG BYTES: until TAG.out holds BYTES, while the run goes on; false
# when it ended first or after $LIMIT s.
wait_for() {
    _t=0
    while [ "$(size "$W/$1.out")" -lt "$2" ]; do
        kill -0 "$RUN" 2>/dev/null || return 1
        _t=$((_t + 1))
        [ "$_t" -le $((LIMIT * 5)) ] || return 1
        sleep 0.2
    done
    kill -0 "$RUN" 2>/dev/null
}
# restart_cut TAG BYTES: once TAG.out holds BYTES, squid killed and started
# again; the access log's length at the cut in $W/TAG.mark.
restart_cut() {
    wait_for "$1" "$2" || return 1
    if [ -f "$SQ/access.log" ]; then wc -l <"$SQ/access.log" | tr -d ' '; else echo 0; fi >"$W/$1.mark"
    _at=$(size "$W/$1.out")
    kill_squid
    sleep 1
    start_squid || return 1
    echo "$_at" >"$W/$1.at"
}
# after_mark TAG: the road's requests that the new squid carried.
after_mark() {
    _m=$(cat "$W/$1.mark" 2>/dev/null || echo 0)
    tail -n +$((_m + 1)) "$SQ/access.log" 2>/dev/null | grep -c '/v1/http/s/'
}

echo
echo "== the split HTTP road through squid (T-319, T-898)"

# The WebSocket's upgrade through squid, with the road off: the role gets it
# with no Upgrade header and answers 426, the way's refusal.
: >"$W/refused.in"
podssh_to refused PODSSH_HTTP_ROAD=no
finish
rc=$?
[ "$rc" != 0 ] && [ "$rc" != 124 ] && grep -q '426' "$W/refused.err" && grep -q "/connect/127.0.0.1/$ECHO_PORT" "$SQ/access.log" &&
    ok split-squid.refused "squid took the Upgrade header off, and the role's 426 ended the WebSocket road (exit $rc)" ||
    bad split-squid.refused "the upgrade through squid: exit $rc, no 426 named" "$W/refused.err"

# The stream: SPLIT_MIB each way, paced; a restart of squid at a quarter of
# what comes back, then the close of its connections to the role at a half.
TOTAL=$((MIB * 1048576))
feed split "$MIB" "$RATE"
podssh_to split PODSSH_HTTP_ROAD=split
restart_cut split $((TOTAL / 4))
cut_rc=$?
KILLED=none
if [ -n "$RUN" ] && command -v ss >/dev/null 2>&1 && ss -h 2>&1 | grep -q -- '--kill'; then
    if wait_for split $((TOTAL / 2)); then
        # Only squid's side of its connections to the role's port.
        for _try in 1 2 3; do
            n=$(ss -K -Htn state established dst "127.0.0.1:$ROLE_PORT" 2>"$W/ss.err" | grep -c .)
            [ "$n" -gt 0 ] && { KILLED=$n; break; }
            sleep 0.3
        done
        [ "$KILLED" = none ] && KILLED=closed-none
    else
        KILLED=ended
    fi
fi
finish
rc=$?
grep -q 'podssh tries its HTTP road there' "$W/split.err" && grep -q '/v1/http/s/.*/up?' "$SQ/access.log" &&
    grep -q '/v1/http/s/.*/down?' "$SQ/access.log" &&
    ok split-squid.road "the road was announced, and squid carried its batches up and its answers down" ||
    bad split-squid.road "no announced road, or no /up and /down through squid" "$W/split.err"
went_on=$(after_mark split)
[ "$cut_rc" = 0 ] && [ "${went_on:-0}" -gt 0 ] &&
    ok split-squid.cut-restart "squid was killed at $(cat "$W/split.at") bytes and started again; $went_on requests of the road went on through it" ||
    bad split-squid.cut-restart "the cut: the stream ended before it, or no request came after it ($cut_rc, ${went_on:-0})" "$SQ/cache.log"
case $KILLED in
    none) unmet split-squid.cut-kill "no ss with -K here" ;;
    closed-none) unmet split-squid.cut-kill "ss -K closed none of squid's connections to the role (no SOCK_DESTROY, or no right to it)" ;;
    ended) bad split-squid.cut-kill "the stream ended before half of it came back" "$W/split.err" ;;
    *) ok split-squid.cut-kill "ss -K closed $KILLED of squid's connections to the role in the stream" ;;
esac
[ "$rc" = 0 ] && same split &&
    ok split-squid.bytes "$MIB MiB each way across the cuts, with equal SHA-256 (exit 0)" ||
    bad split-squid.bytes "exit $rc, $(size "$W/split.out") of $TOTAL bytes, or the digests differ" "$W/split.err"
said=$(python3 -I "$W/order.py" "$W/split.out" "$TOTAL")
case $said in
    each*) ok split-squid.order "$said" ;;
    *) bad split-squid.order "$said" "$W/split.err" ;;
esac
stop "$PACE"
PACE=

# The serial form, one connection, across a restart of squid.
feed serial 8 1
podssh_to serial PODSSH_HTTP_ROAD=serial
restart_cut serial $((8 * 1048576 / 3))
cut_rc=$?
finish
rc=$?
[ "$cut_rc" = 0 ] && [ "$rc" = 0 ] && same serial && grep -q '/v1/http/s/.*/x?' "$SQ/access.log" &&
    ok split-squid.serial "the serial form carried 8 MiB each way across a restart of squid, equal SHA-256" ||
    bad split-squid.serial "the serial form: cut $cut_rc, exit $rc, $(size "$W/serial.out") bytes" "$W/serial.err"
stop "$PACE"
PACE=

# squid's own refusal: a 403 page for each request that asks for an upgrade;
# the default form takes the road.
stop "$SQUID"
SQUID=
squid_conf deny
start_squid || die "squid did not start again in its deny form: $(tail -5 "$SQ/cache.log" 2>/dev/null)"
feed deny 4 0
podssh_to deny
finish
rc=$?
[ "$rc" = 0 ] && same deny && grep -q 'podssh tries its HTTP road there' "$W/deny.err" &&
    grep -q 'TCP_DENIED/403' "$SQ/access.log" &&
    ok split-squid.deny "squid's 403 page refused the upgrade, and the road carried 4 MiB each way, equal SHA-256" ||
    bad split-squid.deny "the deny form: exit $rc, $(size "$W/deny.out") bytes" "$W/deny.err"

leaked=$(grep -l -e 'BEGIN PRIVATE KEY' -e 'BEGIN EC PRIVATE KEY' "$W"/*.err "$W"/role.log "$W"/role.events \
    "$SQ"/access.log 2>/dev/null | wc -l)
[ "$leaked" = 0 ] || bad split-squid.bytes "$leaked outputs hold a private key"

echo "interop-split-squid: $pass passed, $fail failed, $unmet without what they need"
[ "$fail" = 0 ] || exit 1
exit 0
