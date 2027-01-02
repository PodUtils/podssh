# Whether the environment $1 has the entry $2: 0, 1, or 2 where it cannot be
# read. Never print an environment. A whole entry is matched, also where the
# value of another variable contains a newline. The grep of busybox has no -z:
# there each newline is replaced, and then each end of an entry is one.
has_entry() {
    if [ "$entries" = z ]; then
        grep -zFxq "$2" "$1" 2>/dev/null
        return
    fi
    { read_all=$(tr '\n\000' '\001\n' <"$1") || return 2; } 2>/dev/null
    printf '%s\n' "$read_all" | grep -Fxq "$2"
    set -- $?
    read_all=
    return "$1"
}

owner() {
    [ -r "$1/status" ] || return 2
    while read -r label real effective rest; do
        if [ "$label" = Uid: ]; then
            [ "$real" = "$uid" ] && [ "$effective" = "$uid" ]
            return
        fi
    done <"$1/status"
    return 2
}

scan_marks() {
    live_marks=
    [ "$coverage" = proc ] || return
    for proc in /proc/[0-9]*; do
        pid=${proc##*/}
        [ "$pid" != "$$" ] || continue
        owner "$proc" 2>/dev/null || {
            if [ "$?" = 2 ] && [ -d "$proc" ]; then remember_unread; fi
            continue
        }
        read_birth "$pid" 2>/dev/null || {
            [ ! -d "$proc" ] || remember_unread
            continue
        }
        [ "$phase" != Z ] || continue
        ticks=$birth_ticks
        has_entry "$proc/environ" "PODSSH_JOB=$mark"
        case $? in
        0)
            read_birth "$pid" 2>/dev/null && [ "$ticks" = "$birth_ticks" ] && [ "$phase" != Z ] || continue
            pair=$pid:$ticks
            live_marks="$live_marks $pair"
            case " $found " in *" $pair "*) ;; *) found="$found $pair" ;; esac ;;
        1) ;;
        *) [ ! -d "$proc" ] || remember_unread ;;
        esac
    done
}

remember_unread() {
    case " $unread " in *" $pid "*) ;; *) unread="$unread $pid" ;; esac
}

inspect_marks() {
    coverage=unknown
    unread=
    found=
    live_marks=
    [ -f "$d/mark" ] && IFS= read -r mark <"$d/mark" || return 0
    case $mark in ''|*[!0-9a-f]*) return 0 ;; esac
    [ "${#mark}" = 32 ] && [ -r /proc/self/environ ] || return 0
    # /proc from another PID namespace would give kill the wrong numbers.
    read -r self rest </proc/self/stat && [ "$self" = "$$" ] || return 0
    command -v grep >/dev/null && command -v id >/dev/null || return 0
    if printf 'x\000y\000' | grep -zFxq y 2>/dev/null; then
        entries=z
    elif printf 'x\000y\000' | tr '\n\000' '\001\n' 2>/dev/null | grep -Fxq y 2>/dev/null; then
        entries=lines
    else
        return 0
    fi
    uid=$(id -u) || return 0
    coverage=proc
    scan_marks
}

signal_marks() {
    for pair in $live_marks; do
        pid=${pair%:*}
        read_birth "$pid" 2>/dev/null && [ "$phase" != Z ] && [ "$birth_ticks" = "${pair#*:}" ] &&
            kill "-$1" "$pid" 2>/dev/null
    done
}

# The runner may have ended before an orphan. Look again after each
# signal, including for children forked by a termination handler.
stop_marks() {
    scan_marks
    [ -n "$live_marks" ] || return 0
    signal_marks TERM
    round=0
    while [ "$round" -lt 12 ]; do
        scan_marks
        [ -n "$live_marks" ] || return 0
        if [ "$round" -ge 10 ]; then signal_marks KILL; fi
        sleep 1
        round=$((round + 1))
    done
    scan_marks
    [ -z "$live_marks" ]
}

marks_row() {
    ended_marks=
    for pair in $found; do
        pid=${pair%:*}
        if [ ! -d "/proc/$pid" ] || { read_birth "$pid" 2>/dev/null &&
            { [ "$phase" = Z ] || [ "$birth_ticks" != "${pair#*:}" ]; }; }; then
            ended_marks="$ended_marks $pid"
        fi
    done
    printf '\t%s\t%s\t%s\t%s\n' "$coverage" "$found" "$ended_marks" "$unread"
}

intmux() {
    quotable && command -v tmux >/dev/null 2>&1 || return 1
    name=$(sess "$1")
    printf 'running\n' >"$1/state" || return 1
    # The environment belongs to this session even when its name is reused.
    token=$(cat "$1/mark" 2>/dev/null)
    tmux new-session -d -e "PODSSH_SESSION_MARK=$token" -s "$name" "exec sh '$q/v2.jobs.sh' - job '$1'" </dev/null
}

stop_tmux() {
    name=$(sess "$d")
    token=$(cat "$d/mark" 2>/dev/null)
    case $token in ''|*[!0-9a-f]*) token= ;; esac
    # A legacy session has no token. Keep its record if ownership is unknown.
    if [ "${#token}" != 32 ]; then
        say "failed cannot verify the tmux session of this job"
        exit 0
    fi
    result=$(tmux if-shell -F -t "=$name:" "#{==:#{PODSSH_SESSION_MARK},$token}" \
        "kill-session -t =$name" "display-message -p mismatch") || {
        say "failed could not stop the tmux session"
        exit 0
    }
    if [ "$result" = mismatch ]; then
        say "failed tmux session ownership differs; kept job record"
        exit 0
    fi
    w=stopped
}
