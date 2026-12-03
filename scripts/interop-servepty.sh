# Sourced by interop.sh (INTEROP_ONLY=servepty): podssh serve's pty (T-110),
# driven by scripts/interop-servepty.py, which starts serve on the loopback
# and logs in to it with OpenSSH's ssh -tt and podssh's own client, from a
# local pty and through pipes. Its ok and FAIL lines are counted with
# interop.sh's; a driver that exits nonzero with no FAIL line is one failure.
echo
echo "== podssh serve's pty (scripts/interop-servepty.py: OpenSSH's ssh -tt and podssh ssh -t)"
# Within SERVEPTY_LIMIT seconds (T-796): each wait of the driver has its own limit.
# shellcheck disable=SC2086  # $BOUND_CMD is a command and its words
${BOUND_CMD:+timeout "${SERVEPTY_LIMIT:-600}"} env -u SSH_AUTH_SOCK python3 "$HERE/interop-servepty.py" \
    "$BIN" "$W/id_ed25519" "$W/servepty" >"$W/servepty.log" 2>&1
servepty_rc=$?
cat "$W/servepty.log"
pass=$((pass + $(grep -c '^ok ' "$W/servepty.log")))
servepty_fail=$(grep -c '^FAIL' "$W/servepty.log")
fail=$((fail + servepty_fail))
if [ "$servepty_rc" -ne 0 ] && [ "$servepty_fail" -eq 0 ]; then
    echo "interop: scripts/interop-servepty.py exited $servepty_rc with no FAIL line"
    fail=$((fail + 1))
fi
