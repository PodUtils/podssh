# Extra fields only for machine-readable inspection. Missing facts of an
# older record stay unknown. File sizes can change while a job is writing.
record_end() {
    if command -v date >/dev/null; then
        ended=$(date +%s) && put "$d" ended "$ended"
    fi
}

detail_row() {
    printf 'meta'
    for key in child.pid child.birth ended; do
        value=$(cat "$d/$key" 2>/dev/null) || value=-
        printf '\t%s' "$value"
    done
    for key in out stdout stderr; do
        value=-
        if [ -f "$d/$key" ] && command -v wc >/dev/null; then
            value=$(wc -c <"$d/$key") || value=-
        fi
        printf '\t%s' "$value"
    done
    printf '\n'
}

# A receipt lives beyond stop. mkdir selects one sender, including when
# two connections arrive before the first has published its job record.
reserve_start() {
    rid=${1#*-}
    receipt=.requests/$rid
    mkdir -p .requests || { say "failed to open request history"; exit 0; }
    if mkdir "$receipt" 2>/dev/null; then
        if dir_of "$rid" >/dev/null; then
            say "failed job ID already in use"
            exit 0
        fi
        put "$receipt" command "$3" && put "$receipt" kind "$4" || {
            say "failed to record request"
            exit 0
        }
    elif [ -f "$receipt/kind" ] && {
        [ "$(cat "$receipt/command")" != "$3" ] || [ "$(cat "$receipt/kind")" != "$4" ];
    }; then
        say "failed request ID already used for another command or runner"
        exit 0
    elif [ -f "$receipt/accepted" ]; then
        say "accepted $rid"
        exit 0
    else
        say "uncertain $rid"
        exit 0
    fi
}
