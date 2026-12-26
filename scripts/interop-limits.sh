# The memory of a session whose output nobody reads (T-201): the server
# writes 400 MB, and the reader takes nothing for 30 s. The largest memory of
# podssh's own (RssAnon of /proc/PID/status, looked at each 0.05 s) must stay
# under a ceiling of the SSH window, 16 MiB at most (DIRECT_CAP in
# crates/podssh-ssh/src/pace/road.rs), and 8 MiB for all else: what waits in
# russh's queue of a channel counts against the window. A podssh that held the
# output, or a window more than once, passes the ceiling: one that did had
# 54 MB, where 20 MB is due (2026-12-26, T-1341). The pages of the
# program's file are not counted: the kernel drops them when it needs room.
# Sourced by scripts/interop.sh once its servers run; uses ok, bad, $W,
# $BIN, $KH, $K and $T.

echo
echo "== the memory of a session whose output nobody reads"

LM="$W/limits"
mkdir -p "$LM"
LM_BYTES=400000000
# In KiB.
LM_CEILING=24576

# lm_peak PID: the largest RssAnon, in KiB, that /proc showed while PID ran.
# It runs in a subshell, which cannot reap PID: an ended PID stays a zombie,
# which `kill -0` still finds, so the end is its state Z.
lm_peak() {
    _peak=0
    while [ -r "/proc/$1/status" ] && ! grep -q '^State:[[:space:]]*Z' "/proc/$1/status" 2>/dev/null; do
        _now=$(sed -n 's/^RssAnon:[[:space:]]*\([0-9]*\) kB$/\1/p' "/proc/$1/status" 2>/dev/null)
        [ -n "$_now" ] && [ "$_now" -gt "$_peak" ] && _peak=$_now
        sleep 0.05
    done
    echo "$_peak"
}

# A reader that takes each byte: podssh's own process, as env execs it, so
# that $! is its PID.
# shellcheck disable=SC2086
env -u SSH_AUTH_SOCK HOME="$W" "$BIN" ssh --direct -p 2201 -o UserKnownHostsFile="$KH" \
    -o StrictHostKeyChecking=accept-new -o IdentityAgent=none -o IdentitiesOnly=yes $K -o BatchMode=yes \
    "$T" "head -c $LM_BYTES /dev/zero" >"$LM/fast.out" 2>"$LM/fast.err" </dev/null &
lm_pid=$!
fast_peak=$(lm_peak "$lm_pid")
wait "$lm_pid"
fast_rc=$?
fast_got=$(wc -c <"$LM/fast.out")
rm -f "$LM/fast.out"
[ "$fast_rc" = 0 ] && [ "$fast_got" = "$LM_BYTES" ] && [ "$fast_peak" -gt 0 ] && [ "$fast_peak" -le "$LM_CEILING" ] \
    && ok limits.fast_reader "a reader that takes each byte: $fast_got bytes, podssh's peak ${fast_peak} KiB" \
    || bad limits.fast_reader \
        "a fast reader: exit $fast_rc, $fast_got bytes, peak ${fast_peak} KiB of ${LM_CEILING} at most" "$LM/fast.err"

# The slow reader opens the pipe at once, so that podssh starts, and reads
# nothing for 30 s.
mkfifo "$LM/out"
(
    exec 3<"$LM/out"
    sleep 30
    wc -c <&3 >"$LM/slow.count"
) &
lm_reader=$!
# shellcheck disable=SC2086
env -u SSH_AUTH_SOCK HOME="$W" "$BIN" ssh --direct -p 2201 -o UserKnownHostsFile="$KH" \
    -o StrictHostKeyChecking=accept-new -o IdentityAgent=none -o IdentitiesOnly=yes $K -o BatchMode=yes \
    "$T" "head -c $LM_BYTES /dev/zero" >"$LM/out" 2>"$LM/slow.err" </dev/null &
lm_pid=$!
slow_peak=$(lm_peak "$lm_pid")
wait "$lm_pid"
slow_rc=$?
wait "$lm_reader"
slow_got=$(cat "$LM/slow.count" 2>/dev/null)
[ "$slow_rc" = 0 ] && [ "$slow_got" = "$LM_BYTES" ] && [ "$slow_peak" -gt 0 ] && [ "$slow_peak" -le "$LM_CEILING" ] \
    && ok limits.slow_reader \
        "a reader that takes nothing for 30 s: podssh's peak ${slow_peak} KiB, against ${fast_peak} with a fast one" \
    || bad limits.slow_reader \
        "a slow reader: exit $slow_rc, ${slow_got:-0} bytes, peak ${slow_peak} KiB of ${LM_CEILING} at most" \
        "$LM/slow.err"
