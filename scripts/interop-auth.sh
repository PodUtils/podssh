# The lines of a login that fails (T-1237), beside OpenSSH's own client:
# "Permission denied, please try again." before each question after a
# refused password, the server's methods in the last line also when it ends
# the connection after too many failures, a refused passphrase named as the
# cause, and NumberOfPasswordPrompts=0 asking nothing. Sourced by
# scripts/interop.sh after its checks of authentication; uses ok, bad,
# p, p_ref (its OpenSSH stderr in $W/ref.err), sshd_conf, wait_port, $W,
# $BIN, $KH and $T. Its own sshd, with MaxAuthTries 2, is on port 2215 and
# stops after the block.

echo
echo "== the lines of a login that fails (T-1237)"
printf '#!/bin/sh\necho asked >>"%s"\necho "not the password"\n' "$W/asked" >"$W/askpass-count"
chmod 700 "$W/askpass-count"
# Three wrong passwords: OpenSSH says "please try again" before the second
# and the third question, and podssh as often; its last line names the
# server's methods and the passwords refused.
SSH_ASKPASS="$W/askpass-wrong" SSH_ASKPASS_REQUIRE=force \
    p_ref 2201 -o PubkeyAuthentication=no -o NumberOfPasswordPrompts=3 "$T" true </dev/null >"$W/out" 2>"$W/err"
rc=$?
stock_rc= # read here, not recorded by an expect_rc
ours=$(grep -c "Permission denied, please try again." "$W/err")
theirs=$(grep -c "Permission denied, please try again." "$W/ref.err")
[ "$rc" = 255 ] && [ "$ours" = 2 ] && [ "$ours" = "$theirs" ] \
    && grep -q "Permission denied (publickey,password)" "$W/err" && grep -q "none of the 3 passwords typed" "$W/err" \
    && ok auth.wrong_passwords "three wrong passwords: two lines of try again, as OpenSSH, and the methods last" \
    || bad auth.wrong_passwords "three wrong passwords: exit $rc; try again $ours times, OpenSSH $theirs" "$W/err"
# A wrong passphrase, then a wrong password: the key is named with its
# cause, not as a key that no agent offered.
SSH_ASKPASS="$W/askpass-wrong" SSH_ASKPASS_REQUIRE=force \
    p 2201 -i "$W/id_enc" -o NumberOfPasswordPrompts=1 "$T" true </dev/null >"$W/out" 2>"$W/err"
rc=$?
[ "$rc" = 255 ] && grep -q "the passphrase given does not open it" "$W/err" \
    && ! grep -q "none of these could be used:.*id_enc" "$W/err" \
    && grep -q "Permission denied (publickey,password)" "$W/err" \
    && ok auth.wrong_passphrase "a wrong passphrase is the key's named cause, and the methods are the server's" \
    || bad auth.wrong_passphrase "a wrong passphrase: exit $rc" "$W/err"
# NumberOfPasswordPrompts=0 asks nothing, as OpenSSH: no passphrase and no
# password (the askpass program counts each question in $W/asked).
rm -f "$W/asked"
SSH_ASKPASS="$W/askpass-count" SSH_ASKPASS_REQUIRE=force \
    p_ref 2201 -i "$W/id_enc" -o NumberOfPasswordPrompts=0 "$T" true </dev/null >"$W/out" 2>"$W/err"
rc=$?
stock_rc=
[ "$rc" = 255 ] && [ ! -e "$W/asked" ] && grep -q "NumberOfPasswordPrompts is 0" "$W/err" \
    && ok auth.no_prompts "NumberOfPasswordPrompts=0: no question from either client, and the cause said" \
    || bad auth.no_prompts "NumberOfPasswordPrompts=0: exit $rc; questions: $(wc -l <"$W/asked" 2>/dev/null)" "$W/err"
# A server that ends the connection after too many failures: the last line
# still names its methods, and its own words follow.
sshd_conf 2215 "KbdInteractiveAuthentication no" "MaxAuthTries 2"
/usr/sbin/sshd -f "$W/sshd-2215.conf" -E "$W/sshd-2215.log" || cat "$W/sshd-2215.log"
wait_port 2215
SSH_ASKPASS="$W/askpass-wrong" SSH_ASKPASS_REQUIRE=force \
    p 2215 -o PubkeyAuthentication=no -o NumberOfPasswordPrompts=3 "$T" true </dev/null >"$W/out" 2>"$W/err"
rc=$?
[ "$rc" = 255 ] && grep -q "Permission denied (publickey,password)" "$W/err" \
    && grep -q "the server ended the connection: Too many authentication failures" "$W/err" \
    && ok auth.too_many "too many failures: the server's methods, then its own words" \
    || bad auth.too_many "too many failures: exit $rc" "$W/err"
kill "$(cat "$W/sshd-2215.pid")" 2>/dev/null
