#!/bin/sh
# scripts/interop-h2ws-apache.sh - the HTTP/2 road (T-321), a WebSocket over
# extended CONNECT (RFC 8441), against Apache httpd's mod_http2 with
# `H2WebSockets on` (2.4.58 and later), software that podssh did not write,
# in front of podssh's relay role (T-898).
#
#   sh scripts/interop-h2ws-apache.sh PODSSH_BINARY
#
# Apache serves relay.podssh.test over TLS of a CA of the run on the
# loopback, offers h2 by ALPN, and with `H2WebSockets on` turns each
# extended CONNECT into an upgrade of HTTP/1.1, which mod_proxy_http
# (`ProxyPass ... upgrade=websocket`) carries over TLS to `podssh relay
# serve`; the role offers no h2 itself (`--http2 no`), so that the only
# HTTP/2 of the path is Apache's. podssh dials Apache by --relay-addr, with
# no proxy, and trusts the run's CA alone. A Python echo on the loopback is
# the target; OpenSSH's sshd, where this host has one, is the target of
# `podssh ssh -v`.
#
# The checks, each a line of scripts/interop-lib.sh: Apache chose h2 by ALPN
# and its first SETTINGS offer ENABLE_CONNECT_PROTOCOL (read by a client in
# Python, not podssh's); `podssh proxy` carries a stream to the echo, with
# equal SHA-256; Apache's access log has that session as a request of
# HTTP/2.0; the role's events have its upgrade; `podssh ssh -v` says that the
# relay host opened the session over HTTP/2 (RFC 8441), and `cat` gives back
# what went (env where no sshd runs here); and with `H2WebSockets off` the
# SETTINGS lack the setting, podssh sends no extended CONNECT and takes the
# upgrade of HTTP/1.1 on a new connection, which the log has as HTTP/1.1.
# The exit code is 0 when each passed, else 1, and 71 when the host lacks
# what the run needs.
#
# Needs Apache httpd 2.4.58 or later (apache2, else httpd) with mod_ssl,
# mod_http2, mod_proxy and mod_proxy_http (Ubuntu: the package apache2);
# openssl, python3 and timeout; sshd for one check; the ports
# PODSSH_H2WS_PORT (18520) and PODSSH_H2WS_PORT+1 of the loopback free.
# Run as root, Apache's children are PODSSH_APACHE_USER (www-data, else
# apache, else nobody), so its directory is made under TMPDIR, outside the
# repository; the rest is under .work/. Each is removed at the end. H2WS_MIB
# (24) is the size of the stream each way.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/.." && pwd)
# shellcheck source=scripts/interop-lib.sh
. "$HERE/interop-lib.sh"

BIN=${1:-}
[ -n "$BIN" ] && [ -x "$BIN" ] || { echo "usage: sh scripts/interop-h2ws-apache.sh PODSSH_BINARY" >&2; exit 64; }
case $BIN in /*) ;; *) BIN=$PWD/$BIN ;; esac
PORT=${PODSSH_H2WS_PORT:-18520}
APACHE_PORT=$PORT
ROLE_PORT=$((PORT + 1))
NAME=relay.podssh.test
MIB=${H2WS_MIB:-24}
LIMIT=300
WAIT=30

die() {
    echo "interop-h2ws-apache: $*" >&2
    exit 71
}

HTTPD=${PODSSH_APACHE:-}
if [ -z "$HTTPD" ]; then
    for h in apache2 httpd; do command -v "$h" >/dev/null 2>&1 && { HTTPD=$h; break; }; done
fi
[ -n "$HTTPD" ] || die "no Apache httpd here (Ubuntu: apt-get install -y apache2; PODSSH_APACHE names one)"
for tool in openssl python3 timeout; do
    command -v "$tool" >/dev/null 2>&1 || die "$tool is missing"
done
case $MIB in '' | *[!0-9]*) die "H2WS_MIB is a number of MiB" ;; esac
# H2WebSockets came in 2.4.58.
VERSION=$(timeout 30 "$HTTPD" -v 2>/dev/null | sed -n 's|^Server version: Apache/\([0-9][0-9.]*\).*|\1|p')
[ -n "$VERSION" ] || die "$HTTPD -v names no version of Apache"
# shellcheck disable=SC2046  # the version's three numbers
set -- $(echo "$VERSION" | tr . ' ')
if [ "${1:-0}" -lt 2 ] || { [ "$1" = 2 ] && [ "${2:-0}" -lt 4 ]; } ||
    { [ "$1" = 2 ] && [ "${2:-0}" = 4 ] && [ "${3:-0}" -lt 58 ]; }; then
    die "Apache $VERSION is older than 2.4.58, which has no H2WebSockets"
fi
MODS=${PODSSH_APACHE_MODULES:-}
if [ -z "$MODS" ]; then
    for d in /usr/lib/apache2/modules /usr/lib64/httpd/modules /usr/lib/httpd/modules /usr/local/apache2/modules; do
        [ -f "$d/mod_http2.so" ] && { MODS=$d; break; }
    done
fi
[ -n "$MODS" ] || die "no directory of Apache's modules with mod_http2.so (PODSSH_APACHE_MODULES names one)"
for m in ssl http2 proxy proxy_http; do
    [ -f "$MODS/mod_$m.so" ] || die "$MODS has no mod_$m.so"
done

mkdir -p "$REPO/.work" || die "no .work directory"
W=$(mktemp -d "$REPO/.work/interop-h2ws-apache.XXXXXX") || die "no directory for the run"
AP=
APACHE=
ROLE=
ECHO=
SSHD=
stop() {
    for _p in "$@"; do
        [ -n "$_p" ] || continue
        kill "$_p" 2>/dev/null
        wait "$_p" 2>/dev/null
    done
}
cleanup() {
    stop "$APACHE" "$SSHD" "$ROLE" "$ECHO"
    rm -rf "$W"
    [ -n "$AP" ] && [ "$AP" != "$W/apache" ] && rm -rf "$AP"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

APUSER=
if [ "$(id -u)" = 0 ]; then
    APUSER=${PODSSH_APACHE_USER:-}
    if [ -z "$APUSER" ]; then
        for u in www-data apache nobody; do id "$u" >/dev/null 2>&1 && { APUSER=$u; break; }; done
    fi
    [ -n "$APUSER" ] || die "no user for Apache's children (PODSSH_APACHE_USER names one)"
    AP=$(mktemp -d "${TMPDIR:-/tmp}/podssh-apache.XXXXXX") || die "no directory for Apache"
    chmod 755 "$AP"
else
    AP=$W/apache
    mkdir -p "$AP"
fi
mkdir -p "$AP/run"

# The run's CA, and one leaf for relay.podssh.test and 127.0.0.1: Apache's
# front and the role behind it (scripts/interop-faults-certs.sh).
FK=$W/certs
SAN="DNS:$NAME,IP:127.0.0.1"
mkdir -p "$FK"
. "$HERE/interop-faults-certs.sh"
[ "$FAULT_CERTS" = made ] || die "openssl could not make the certificates: $(tail -3 "$FK/openssl.log")"
chmod 600 "$FK/relay.key"
cp "$FK/relay.pem" "$AP/front.pem"
cp "$FK/relay.key" "$AP/front.key"
cp "$FK/ca.pem" "$AP/role-ca.pem"
chmod 600 "$AP/front.key"

# apache_conf on|off: the server's configuration with H2WebSockets so.
apache_conf() {
    {
        echo "ServerRoot \"$AP\""
        echo "ServerName $NAME"
        echo "Listen 127.0.0.1:$APACHE_PORT https"
        echo "PidFile \"$AP/httpd.pid\""
        echo "DefaultRuntimeDir \"$AP/run\""
        echo "Mutex file:$AP/run default"
        echo "ErrorLog \"$AP/error.log\""
        echo "LogLevel warn http2:info proxy:info"
        # The method, the path, the protocol and the status: never a header,
        # so never the token.
        echo "LogFormat \"%m %U %H %>s\" road"
        echo "CustomLog \"$AP/access.log\" road"
        echo "Timeout 120"
        for m in mpm_event authz_core socache_shmcb ssl http2 proxy proxy_http proxy_wstunnel; do
            [ -f "$MODS/mod_$m.so" ] && echo "LoadModule ${m}_module \"$MODS/mod_$m.so\""
        done
        if [ -n "$APUSER" ]; then
            echo "User $APUSER"
            echo "Group $(id -gn "$APUSER")"
        fi
        [ -f "$MODS/mod_socache_shmcb.so" ] && echo "SSLSessionCache \"shmcb:$AP/run/ssl_scache(512000)\""
        echo "<VirtualHost 127.0.0.1:$APACHE_PORT>"
        echo "    ServerName $NAME"
        echo "    SSLEngine on"
        echo "    SSLCertificateFile \"$AP/front.pem\""
        echo "    SSLCertificateKeyFile \"$AP/front.key\""
        echo "    Protocols h2 http/1.1"
        echo "    H2WebSockets $1"
        echo "    SSLProxyEngine on"
        echo "    SSLProxyVerify require"
        echo "    SSLProxyCACertificateFile \"$AP/role-ca.pem\""
        # The role by its address, whose leaf names it; the chain is checked.
        echo "    SSLProxyCheckPeerName off"
        echo "    SSLProxyCheckPeerCN off"
        echo "    ProxyRequests off"
        echo "    ProxyTimeout 120"
        echo "    ProxyPass \"/\" \"https://127.0.0.1:$ROLE_PORT/\" upgrade=websocket"
        echo "</VirtualHost>"
    } >"$AP/httpd.conf"
    timeout 60 "$HTTPD" -t -f "$AP/httpd.conf" >"$W/configtest.log" 2>&1 ||
        die "Apache does not take its configuration: $(tail -3 "$W/configtest.log")"
}

listening() {
    python3 -I -c 'import socket, sys; socket.create_connection(("127.0.0.1", int(sys.argv[1])), 1).close()' "$1" \
        >/dev/null 2>&1
}
up() {
    _t=0
    until listening "$2"; do
        kill -0 "$1" 2>/dev/null || return 1
        _t=$((_t + 1))
        [ "$_t" -le $((WAIT * 5)) ] || return 1
        sleep 0.2
    done
}
start_apache() {
    apache_conf "$1"
    if [ -n "$APUSER" ]; then chown -R "$APUSER" "$AP/run" || return 1; fi
    : >"$AP/access.log"
    "$HTTPD" -f "$AP/httpd.conf" -DFOREGROUND </dev/null >>"$W/apache.out" 2>&1 &
    APACHE=$!
    up "$APACHE" "$APACHE_PORT"
}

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
# The server's first SETTINGS, read by a client of HTTP/2 of its own: the
# protocol that ALPN chose, then whether ENABLE_CONNECT_PROTOCOL (8) is 1.
cat >"$W/settings.py" <<'PY'
import socket, ssl, sys
name, port, ca = sys.argv[1], int(sys.argv[2]), sys.argv[3]
ctx = ssl.create_default_context(cafile=ca)
ctx.set_alpn_protocols(["h2"])
def exact(s, n):
    b = b""
    while len(b) < n:
        part = s.recv(n - len(b))
        if not part:
            raise SystemExit(f"the server closed after {len(b)} of {n} bytes")
        b += part
    return b
with socket.create_connection(("127.0.0.1", port), 10) as raw, ctx.wrap_socket(raw, server_hostname=name) as s:
    s.settimeout(10)
    if s.selected_alpn_protocol() != "h2":
        print(f"ALPN chose {s.selected_alpn_protocol()!r}, not h2")
        sys.exit(1)
    s.sendall(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n" + bytes([0, 0, 0, 4, 0, 0, 0, 0, 0]))
    head = exact(s, 9)
    length, kind, flags = int.from_bytes(head[:3], "big"), head[3], head[4]
    if kind != 4 or flags & 1:
        print(f"the first frame is of type {kind}, flags {flags}, not SETTINGS")
        sys.exit(1)
    body = exact(s, length)
    got = {int.from_bytes(body[i:i + 2], "big"): int.from_bytes(body[i + 2:i + 6], "big") for i in range(0, length, 6)}
    said = ", ".join(f"{k}={v}" for k, v in sorted(got.items()))
    if got.get(8) == 1:
        print(f"h2, SETTINGS {said}: ENABLE_CONNECT_PROTOCOL=1")
        sys.exit(0)
    print(f"h2, SETTINGS {said}: no ENABLE_CONNECT_PROTOCOL")
    sys.exit(2)
PY
# A file of SIZE bytes made from a counter, and its SHA-256 beside it.
cat >"$W/make.py" <<'PY'
import hashlib, sys
size, path = int(sys.argv[1]), sys.argv[2]
h = hashlib.sha256()
with open(path, "wb") as f:
    i = 0
    while i * 65536 < size:
        head = b"%016x\n" % i
        chunk = (head + hashlib.sha256(head).digest() * 2048)[:65536]
        f.write(chunk)
        h.update(chunk)
        i += 1
with open(path + ".sha", "w") as f:
    f.write(h.hexdigest() + "\n")
PY
sha_of() {
    python3 -I -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$1"
}
same() {
    [ -s "$1.sha" ] && [ -f "$2" ] && [ "$(sha_of "$2")" = "$(tr -d '\n' <"$1.sha")" ]
}
size() {
    if [ -f "$1" ]; then wc -c <"$1" | tr -d ' '; else echo 0; fi
}

timeout $((LIMIT * 4)) python3 -I "$W/echo.py" "$W/echo.port" >"$W/echo.log" 2>&1 &
ECHO=$!
i=0
while [ ! -s "$W/echo.port" ]; do
    i=$((i + 1))
    [ "$i" -le $((WAIT * 5)) ] || die "the echo did not start: $(tail -3 "$W/echo.log")"
    sleep 0.2
done
ECHO_PORT=$(cat "$W/echo.port")
python3 -I "$W/make.py" $((MIB * 1048576)) "$W/bulk.in" || die "no file of the stream"
python3 -I "$W/make.py" $((8 * 1048576)) "$W/ssh.in" || die "no file of the session"
python3 -I "$W/make.py" $((4 * 1048576)) "$W/h1.in" || die "no file of the fallback"

mkdir -p "$W/role-home"
env -u HTTPS_PROXY -u https_proxy -u HTTP_PROXY -u http_proxy -u ALL_PROXY -u all_proxy HOME="$W/role-home" \
    XDG_CACHE_HOME="$W/role-home/cache" "$BIN" relay serve --listen "127.0.0.1:$ROLE_PORT" --cert "$FK/relay.pem" \
    --key "$FK/relay.key" --mint anyone --routes 127.0.0.1 --max-session-mib unlimited --http2 no </dev/null \
    >"$W/role.events" 2>"$W/role.log" &
ROLE=$!
up "$ROLE" "$ROLE_PORT" || die "the role did not listen on $ROLE_PORT: $(tail -3 "$W/role.log")"
start_apache on || die "Apache did not listen on $APACHE_PORT: $(tail -5 "$AP/error.log" 2>/dev/null)"

# podssh_run TAG IN COMMAND...: podssh to Apache by --relay-addr, no proxy,
# the run's CA alone, no layer (its links keep their own upgrade), the road's
# own choice (PODSSH_H2 unset: a relay that the user named), no last roads;
# stdin IN, stdout and stderr in TAG.out and TAG.err; its exit code.
# The role's resumable layer is on for proxy (LAYER unset): its END is the
# end of proxy's stdin, which the echo waits for. With PODSSH_RELAY_LAYER=no
# the end of stdin stops sending and keeps receiving, as the manual says, and
# the echo never closes. ssh, whose SSH ends both ways at once, runs with the
# layer off (LAYER=no), so that -v names the road of the plain WebSocket.
podssh_run() {
    _tag=$1
    _in=$2
    _cmd=$3
    shift 3
    mkdir -p "$W/home-$_tag"
    env -u HTTPS_PROXY -u https_proxy -u HTTP_PROXY -u http_proxy -u ALL_PROXY -u all_proxy -u NO_PROXY -u no_proxy \
        -u PODSSH_RELAY -u PODSSH_RELAY_TOKEN -u SSL_CERT_FILE -u PODSSH_H2 -u PODSSH_HTTP_ROAD -u PODSSH_OFFLINE \
        -u PODSSH_TIMEOUT -u SSH_AUTH_SOCK HOME="$W/home-$_tag" XDG_CACHE_HOME="$W/home-$_tag/cache" \
        PODSSH_SSH_CONFIG=none PODSSH_RELAY_LAYER="${LAYER:-yes}" PODSSH_TRANSIT=no PODSSH_CROC=no PODSSH_LOCALHOST_RUN=no \
        PODSSH_SANDHOLE=no PODSSH_SRV_US=no PODSSH_TUNNL_GG=no PODSSH_LOCALTUNNEL=no PODSSH_HOSTC=no \
        PODSSH_SMEE=no PODSSH_BORE=no PODSSH_DIRECT=no PODSSH_CLEARTEXT=no PODSSH_FORWARDER_FALLBACK=no \
        PODSSH_LAST_RESORT=no PODSSH_PROXY_LISTS=no PODSSH_HTTP_ROAD=no \
        timeout "$LIMIT" "$BIN" "$_cmd" --relay-host "$NAME:$APACHE_PORT" --relay-addr "$NAME=127.0.0.1" \
        --ca-file "$FK/ca.pem" "$@" <"$_in" >"$W/$_tag.out" 2>"$W/$_tag.err"
}

echo
echo "== the HTTP/2 road through Apache's H2WebSockets (T-321, T-898)"

said=$(timeout 60 python3 -I "$W/settings.py" "$NAME" "$APACHE_PORT" "$FK/ca.pem" 2>&1)
rc=$?
[ "$rc" = 0 ] && ok h2ws-apache.settings "Apache $VERSION: $said" ||
    bad h2ws-apache.settings "Apache $VERSION: $said (exit $rc)" "$AP/error.log"

# The control: the same stream straight to the role, so that a failure
# below is Apache's path where this one passes.
_through=$APACHE_PORT
APACHE_PORT=$ROLE_PORT
podssh_run control "$W/bulk.in" proxy 127.0.0.1 "$ECHO_PORT"
rc=$?
APACHE_PORT=$_through
[ "$rc" = 0 ] && same "$W/bulk.in" "$W/control.out" &&
    ok h2ws-apache.control "podssh proxy straight to the role: $MIB MiB each way, equal SHA-256 (exit 0)" ||
    bad h2ws-apache.control "podssh proxy straight to the role: exit $rc, $(size "$W/control.out") bytes" "$W/control.err"

podssh_run bulk "$W/bulk.in" proxy 127.0.0.1 "$ECHO_PORT"
rc=$?
[ "$rc" = 0 ] && same "$W/bulk.in" "$W/bulk.out" &&
    ok h2ws-apache.bulk "podssh proxy through Apache: $MIB MiB each way, equal SHA-256 (exit 0)" ||
    bad h2ws-apache.bulk "podssh proxy: exit $rc, $(size "$W/bulk.out") bytes" "$W/bulk.err"

# The access log holds the session as Apache's request of HTTP/2.0, whatever
# the method that mod_http2 made of the CONNECT.
grep -qE " /(connect|v1/layer)/127.0.0.1/$ECHO_PORT HTTP/2" "$AP/access.log" &&
    ok h2ws-apache.log "Apache's log has the session as a request of HTTP/2: $(grep -E " /(connect|v1/layer)/127.0.0.1/$ECHO_PORT " "$AP/access.log" | head -1)" ||
    bad h2ws-apache.log "no request of HTTP/2 for /connect/ in Apache's log" "$AP/access.log"

grep -q 'upgrade' "$W/role.events" &&
    ok h2ws-apache.role "the role took Apache's upgrade of HTTP/1.1 for the session" ||
    bad h2ws-apache.role "the role's events have no upgrade" "$W/role.log"

# podssh ssh -v to OpenSSH's sshd, the target of the role: its words name the
# road; `cat` gives back 8 MiB.
SSHD_BIN=$(command -v sshd 2>/dev/null || true)
[ -n "$SSHD_BIN" ] || { [ -x /usr/sbin/sshd ] && SSHD_BIN=/usr/sbin/sshd; }
SSHD_PORT=
if [ -n "$SSHD_BIN" ]; then
    SSHD_PORT=$((PORT + 2))
    timeout 60 "$BIN" keygen -q -t ed25519 -N "" -f "$W/host_key" </dev/null >/dev/null 2>&1 &&
        timeout 60 "$BIN" keygen -q -t ed25519 -N "" -f "$W/user_key" </dev/null >/dev/null 2>&1 ||
        die "podssh keygen made no throwaway key"
    cp "$W/user_key.pub" "$W/authorized_keys"
    printf '%s\n' "ListenAddress 127.0.0.1" "Port $SSHD_PORT" "HostKey $W/host_key" \
        "AuthorizedKeysFile $W/authorized_keys" "StrictModes no" "UsePAM no" "PasswordAuthentication no" \
        "KbdInteractiveAuthentication no" "PidFile none" >"$W/sshd_config"
    "$SSHD_BIN" -D -e -f "$W/sshd_config" </dev/null >/dev/null 2>"$W/sshd.log" &
    SSHD=$!
    up "$SSHD" "$SSHD_PORT" || { stop "$SSHD"; SSHD=; SSHD_PORT=; }
fi
if [ -z "$SSHD_PORT" ]; then
    unmet h2ws-apache.ssh "no sshd runs here: $(tail -1 "$W/sshd.log" 2>/dev/null)"
else
    LAYER=no podssh_run ssh "$W/ssh.in" ssh -v -o BatchMode=yes -o StrictHostKeyChecking=accept-new \
        -o "UserKnownHostsFile=$W/known_hosts" -i "$W/user_key" -p "$SSHD_PORT" "$(id -un)@127.0.0.1" cat
    rc=$?
    [ "$rc" = 0 ] && same "$W/ssh.in" "$W/ssh.out" && grep -q 'over HTTP/2 (RFC 8441)' "$W/ssh.err" &&
        ok h2ws-apache.ssh "podssh ssh -v: $(grep -o 'opened the session, over HTTP/2 (RFC 8441)[^.]*' "$W/ssh.err" | head -1); 8 MiB through cat, equal SHA-256" ||
        bad h2ws-apache.ssh "podssh ssh: exit $rc, or no road of HTTP/2 named" "$W/ssh.err"
fi

# H2WebSockets off: Apache's SETTINGS lack the setting, so podssh sends no
# extended CONNECT, and takes the upgrade of HTTP/1.1 on a new connection.
stop "$APACHE"
APACHE=
start_apache off || die "Apache did not start again with H2WebSockets off: $(tail -5 "$AP/error.log" 2>/dev/null)"
said=$(timeout 60 python3 -I "$W/settings.py" "$NAME" "$APACHE_PORT" "$FK/ca.pem" 2>&1)
src=$?
podssh_run h1 "$W/h1.in" proxy 127.0.0.1 "$ECHO_PORT"
rc=$?
[ "$src" = 2 ] && [ "$rc" = 0 ] && same "$W/h1.in" "$W/h1.out" &&
    grep -qE " /(connect|v1/layer)/127.0.0.1/$ECHO_PORT HTTP/1.1" "$AP/access.log" &&
    ! grep -qE " /(connect|v1/layer)/127.0.0.1/$ECHO_PORT HTTP/2" "$AP/access.log" &&
    ok h2ws-apache.fallback "H2WebSockets off ($said): the upgrade of HTTP/1.1 carried 4 MiB each way" ||
    bad h2ws-apache.fallback "H2WebSockets off: settings $src ($said), exit $rc" "$W/h1.err"

leaked=$(grep -l -e 'BEGIN PRIVATE KEY' -e 'BEGIN EC PRIVATE KEY' -e 'BEGIN OPENSSH PRIVATE KEY' "$W"/*.err \
    "$W"/role.log "$W"/role.events "$AP"/*.log 2>/dev/null | wc -l)
[ "$leaked" = 0 ] || bad h2ws-apache.bulk "$leaked outputs hold a private key"

echo "interop-h2ws-apache: $pass passed, $fail failed, $unmet without what they need"
[ "$fail" = 0 ] || exit 1
exit 0
