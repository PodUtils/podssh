# Only bounded jobs use pipes. head must leave the next byte for the
# next invocation. Some implementations read ahead even on a pipe.
rotation_tools() {
    need mkfifo head tail wc
    check=$(printf ab | { head -c 1 && head -c 1; } 2>/dev/null)
    slow_head=no
    if [ "$check" != ab ]; then
        need dd
        slow_head=yes
    fi
}

prepare_launch() {
    if [ -n "$2" ]; then printf '%s\n' "$2" >"$1/mark" || return 1; fi
    case $script in
    escaped:*) printf '%b\n' "${script#escaped:}" >"$1/launch" || return 1 ;;
    ?*) printf '%s\n' "$script" >"$1/launch" || return 1 ;;
    esac
    streams=out
    if [ "$layout" = split ]; then
        streams="stdout stderr"
        : >"$1/stdout" && : >"$1/stderr" || return 1
    fi
    if [ -n "$cap" ]; then
        printf '%s\n' "$cap" >"$1/cap" || return 1
        if [ "$slow_head" = yes ]; then : >"$1/exact" || return 1; fi
        for stream in $streams; do
            mkfifo "$1/$stream.pipe" || return 1
            : >"$1/$stream.part.0" || return 1
        done
    fi
    return 0
}

run_child() {
    export PODSSH_JOB=$mark
    if [ -f "$d/launch" ]; then
        # The client quotes each word. exec replaces this child of the
        # runner, so the recorded PID is the program's.
        . "$d/launch"
        exit 127
    fi
    exec sh -c "$c"
}

prepare_output() {
    output=$d/out
    errors=
    if [ -f "$d/stdout" ]; then output=$d/stdout; errors=$d/stderr; fi
    [ -f "$d/cap" ] || return 0
    IFS= read -r cap <"$d/cap" || exit 1
    rotate "$output" <"$output.pipe" &
    writer=$!
    output=$output.pipe
    if [ -n "$errors" ]; then
        rotate "$errors" <"$errors.pipe" &
        other=$!
        errors=$errors.pipe
    fi
}

finish_logs() {
    [ -f "$d/cap" ] || return 0
    wait "$writer" || : >"$d/write_error"
    if [ -n "$errors" ]; then wait "$other" || : >"$d/write_error"; fi
    rm -f "$d"/*.pipe
}

# The first byte of the next part decides whether to evict anything.
# EOF exactly on a boundary therefore costs no history.
take_bytes() {
    if [ -f "$d/exact" ]; then
        dd bs=1 count="$1" 2>/dev/null
    else
        head -c "$1"
    fi
}

rotate() {
    trap '' TERM
    at=0
    previous=
    current=
    while :; do
        take_bytes 1 >"$1.next" || return 1
        [ -s "$1.next" ] || { rm -f "$1.next"; return; }
        length=$((cap / 2 + (at % cap == 0) * (cap % 2)))
        if [ -n "$previous" ]; then rm -f "$previous" || return 1; fi
        previous=$current
        current=$1.part.$at
        mv -f "$1.next" "$current" || return 1
        take_bytes "$((length - 1))" >>"$current" || return 1
        at=$((at + length))
    done
}

# Two parts at most. Names carry absolute offsets, independent of removal.
parts() {
    set -- "$1".part.*
    first=$1
    last=${2:-}
    [ -f "$first" ] || return 1
    if [ -n "$last" ] && [ "${last##*.}" -lt "${first##*.}" ]; then
        tmp=$first
        first=$last
        last=$tmp
    fi
    base=${first##*.}
}

snapshot() {
    source=$1
    file=$d/read.$$.$2
    attempts=0
    while [ "$attempts" -lt 5 ]; do
        if parts "$source" && {
            if [ -n "$last" ]; then cat "$first" "$last"; else cat "$first"; fi
        } >"$file" 2>/dev/null; then
            return
        fi
        attempts=$((attempts + 1))
    done
    say "failed log changed during read"
    exit 0
}
