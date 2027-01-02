#!/bin/sh
# The test programs of the relay gate. The arguments are programs that
# another step runs explicitly with their tools. mux_home_kit itself
# includes live_harness/sshd.rs by path.
set -eu
covered=" $* "
found=false
for file in crates/podssh-cli/tests/*.rs; do
    if grep -qE 'mod (throughput_harness|live_harness|mux_home_kit);|#\[path = "live_harness/' "$file"; then
        name=${file##*/}
        name=${name%.rs}
        case "$covered" in *" $name "*) continue ;; esac
        echo "$name"
        found=true
    else
        [ "$?" = 1 ] || exit 1
    fi
done
"$found"
