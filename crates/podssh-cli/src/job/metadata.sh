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
