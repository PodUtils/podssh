# Extra fields only for machine-readable inspection. Missing facts of an
# older record stay unknown. File sizes can change while a job is writing.
record_time() {
    if command -v date >/dev/null; then
        date +%s >"$d/$1" 2>/dev/null || :
    fi
}

detail_row() {
    printf 'meta'
    for key in child.pid child.birth ended; do
        IFS= read -r value 2>/dev/null <"$d/$key" || value=-
        printf '\t%s' "$value"
    done
    for key in out stdout stderr; do
        value=-
        if [ -f "$d/$key" ] && command -v wc >/dev/null; then
            value=$(wc -c <"$d/$key") || value=-
        fi
        printf '\t%s' "$value"
    done
    IFS= read -r value 2>/dev/null <"$d/started" || value=-
    printf '\t%s' "$value"
    inspect_marks
    marks_row
}

# A receipt lives beyond stop. mkdir selects one sender, including when
# two connections arrive before the first has published its job record.
reserve_start() {
    rid=${1#*-}
    receipt=.requests/$rid
    [ -d .requests ] || mkdir -p .requests || { say "failed to open request history"; exit 0; }
    if mkdir "$receipt" 2>/dev/null; then
        if dir_of "$rid" >/dev/null; then
            say "failed job ID already in use"
            exit 0
        fi
        if [ "$5" != reserve ]; then
            printf "yes\n" >"$receipt/once" || { say "failed to reserve job ID"; exit 0; }
        fi
        # Only the winner writes these files. Acceptance publishes the result.
        printf '%s\n' "$layout" >"$receipt/layout" && printf '%s\n' "$3" >"$receipt/command" &&
            printf '%s\n' "$4" >"$receipt/kind" || {
            say "failed to record request"
            exit 0
        }
    elif [ "$5" != reserve ] || [ -f "$receipt/once" ]; then
        say "failed job ID already in use"
        exit 0
    elif [ -f "$receipt/kind" ] && {
        [ "$(cat "$receipt/layout" 2>/dev/null || printf combined)" != "$layout" ] ||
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

check_offset() {
    length=0
    [ ! -f "$file" ] || length=$(size "$file")
    [ "$1" -le "$length" ] || { say "failed offset exceeds log size"; exit 0; }
}

select_log() {
    case $1 in
    out)
        if [ -f "$d/stdout" ] && [ ! -f "$d/out" ]; then
            [ "$a" = log ] || { say "failed choose --stdout or --stderr for a split cursor"; exit 0; }
            say out
            say stdout
            cat "$d/stdout"
            printf '\nstderr\n'
            cat "$d/stderr"
            exit $?
        fi ;;
    stdout|stderr)
        [ -f "$d/$1" ] || { say "failed the job has no separate $1 log"; exit 0; } ;;
    *) say "failed unknown log stream"; exit 0 ;;
    esac
    file=$d/$1
}
