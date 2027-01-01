# The far side of `podssh job` (T-193, T-197). podssh sends this POSIX sh
# script with each call and keeps it as ~/.podssh/jobs/v2.jobs.sh, where tmux
# runs it for each job and for the runner of the queue: nothing of podssh
# runs on the host but this file, under sh, with tmux and the tools that it
# probes. Each job is a directory beside it, named MILLIS-ID (the time of
# its start or its submit in milliseconds, then 8 hex digits), so that the
# names sort in that order: its command (cmd), its state (state: queued,
# running, done), its output and its errors (out), and its exit status
# (status) once it ended. The file slots holds the number of jobs that the
# runner lets run at once. A job with no tmux (T-481) is far_notmux.sh's,
# which comes before this file in the script.
#
# sh v2.jobs.sh MARKER ACTION ARG...: MARKER on a line, then the answer, which
# crates/podssh-cli/src/job/far.rs reads. A MARKER of - prints none: tmux
# runs `v2.jobs.sh - job NAME` for a job, and `v2.jobs.sh - runner` for the queue;
# nohup runs `v2.jobs.sh - plain NAME lead|alone` and `v2.jobs.sh - runner plain`.

m=$1
a=$2
shift 2 || exit 64
case $0 in
*/*) cd "${0%/*}" || exit 1 ;;
esac
q=$PWD
[ "$m" = - ] || printf '%s\n' "$m"

say() {
    printf '%s\n' "$*"
}

# Each tool that the call needs; else the first one missing is said.
need() {
    for t in "$@"; do
        command -v "$t" >/dev/null 2>&1 || {
            say "missing $t"
            exit 0
        }
    done
}

# Whether this directory can go in single quotes to tmux's shell, which is
# the login's: a ' or a ! cannot.
quotable() {
    case $q in
    *\'* | *!*) return 1 ;;
    esac
    return 0
}

# The tmux session of the job of directory $1.
sess() {
    printf 'podssh-job-%s' "${1#*-}"
}

# The directory of the job whose ID is $1; a status of 1 when there is none.
dir_of() {
    for d in *-"$1"; do
        [ -d "$d" ] && {
            printf '%s' "$d"
            return 0
        }
    done
    return 1
}

# The names of tmux's sessions, one a line, in $live: none without tmux or
# without its server.
sessions() {
    live=$(tmux list-sessions -F '#{session_name}' 2>/dev/null)
}

# Whether the session named $1 is in $live: its exact name, never a part.
alive() {
    case "
$live
" in
    *"
$1
"*) return 0 ;;
    esac
    return 1
}

# The state of the job of directory $1: done (its status is there), queued,
# running (its session is, or with no tmux its runner), or lost (none of
# these: the host or tmux's server stopped). The status is looked for again
# after runs: the runner writes it and ends while this reads, and a slow
# fork (macOS) widens that window, so a job that just ended is not lost.
state_of() {
    if [ -f "$1/status" ]; then
        printf done
    elif [ "$(cat "$1/state" 2>/dev/null)" = queued ]; then
        printf queued
    elif runs "$1"; then
        printf running
    elif [ -f "$1/status" ]; then
        printf done
    else
        printf lost
    fi
}

# What the directory $1 of a lost job holds, for the client's line: the
# names of its files, and the word of its file state, with no tool but sh.
seen() {
    sn=
    for f in "$1"/* "$1"/.[!.]*; do
        [ -e "$f" ] && sn="$sn ${f##*/}"
    done
    sn="$sn state=$(cat "$1/state" 2>/dev/null)"
    printf '%s' "${sn# }"
}

# Whether the last OSC 7501 (the Program Status Protocol) in the last 4 KiB
# of the output of the job of directory $1 says state=blocked (T-1171). ESC
# and BEL become line ends, so that a sequence is one line that starts with
# ]7501; and the last such line wins. Asked by `state ID osc` alone: no other
# call reads the output for a sequence.
blocked_osc() {
    [ -f "$1/out" ] || return 1
    osc_last=
    while IFS= read -r osc_l; do
        case $osc_l in
        ']7501;'*) osc_last=$osc_l ;;
        esac
    done <<EOF
$(tail -c 4096 "$1/out" 2>/dev/null | tr -d '\000' | tr '\033\007' '\n\n')
EOF
    case $osc_last in
    *state=blocked*) return 0 ;;
    esac
    return 1
}

# Start the job of directory $1 in tmux. Its command runs in sh, in the home
# directory.
intmux() {
    if ! quotable || ! command -v tmux >/dev/null 2>&1; then
        return 1
    fi
    printf 'running\n' >"$1/state" &&
        tmux new-session -d -s "$(sess "$1")" "exec sh '$q/v2.jobs.sh' - job '$1'" </dev/null
}

# Start the job of directory $1 as its kind asks: in tmux, or with no tmux.
launch() {
    if [ "${2:-$(kind_of "$1")}" = plain ]; then
        loose "$1"
    else
        intmux "$1"
    fi
}

# A job of the queue that did not start ends at once with 255.
unstarted() {
    if [ "$(kind_of "$1")" = plain ]; then
        printf 'podssh: the runner of this job did not start\n' >"$1/out"
    else
        printf 'podssh: tmux did not start this job\n' >"$1/out"
    fi
    printf '255\n' >"$1/status"
    printf 'done\n' >"$1/state"
}

# The runner of the queue, unless one runs, of either kind: in tmux, whose
# session's name is its lock, so a second one does not start; or with no
# tmux ($1 is plain), whose lock is runner.lock.
runner_up() {
    sessions
    alive podssh-runner && return 0
    held && return 0
    if [ "$1" = plain ]; then
        away "$(command -v setsid 2>/dev/null)" sh "$q/v2.jobs.sh" - runner plain
    else
        quotable && command -v tmux >/dev/null 2>&1 &&
            tmux new-session -d -s podssh-runner "exec sh '$q/v2.jobs.sh' - runner" </dev/null 2>/dev/null
    fi
    return 0
}

# The oldest queued job in $next, the jobs that run in $busy, and in $k the
# slots: the number of the file slots, else 1.
scan() {
    sessions
    k=$(cat slots 2>/dev/null)
    case $k in
    '' | *[!0-9]* | 0*) k=1 ;;
    esac
    busy=0
    next=
    for d in *-*; do
        [ -f "$d/cmd" ] && [ ! -f "$d/status" ] || continue
        case $(cat "$d/state" 2>/dev/null) in
        queued) [ -n "$next" ] || next=$d ;;
        running) runs "$d" && busy=$((busy + 1)) ;;
        esac
    done
}

# The size of the file $1 in bytes, 0 when it cannot be read: some wc pad
# their count with blanks.
size() {
    # shellcheck disable=SC2046 # the count, out of its blanks
    set -- $(wc -c 2>/dev/null <"$1")
    case $1 in
    '' | *[!0-9]*) printf 0 ;;
    *) printf '%s' "$1" ;;
    esac
}

case $a in
start | submit)
    # $4: plain for a job with no tmux (T-481), which the user asked for;
    # else tmux runs it, and its lack is said with what can install it.
    kind=${4:-tmux}
    if [ "$kind" = plain ]; then
        need mkdir cat mv rm nohup sleep
    else
        need mkdir cat mv rm sleep
        command -v tmux >/dev/null 2>&1 || {
            say "missing tmux $(hint)"
            exit 0
        }
        quotable || {
            say "odd-path $q"
            exit 0
        }
    fi
    layout=${6:-combined}
    script=${8:-}
    cap=${9:-}
    [ -z "$cap" ] || rotation_tools
    reserve_start "$1" "$2" "$3" "$kind" "${5:-once}"
    mkdir "$1" || {
        say "failed to make $q/$1"
        exit 0
    }
    prepare_launch "$1" "$7" || { say "failed to prepare launch"; exit 0; }
    printf '%s\n' "$3" >"$1/cmd" || {
        rm -rf "$1"
        say "failed to write $q/$1/cmd"
        exit 0
    }
    [ "$kind" = tmux ] || printf 'plain\n' >"$1/kind"
    if [ "$a" = submit ]; then
        printf 'queued\n' >"$1/state"
        [ "$2" = - ] || printf '%s\n' "$2" >slots
        runner_up "$kind"
        say "queued ${1#*-}"
    elif launch "$1" "$kind"; then
        if [ "${5:-}" = reserve ] && ! put "$receipt" accepted yes; then
            say "uncertain ${1#*-}"
            exit 0
        fi
        say "started ${1#*-}"
    elif [ "$kind" = plain ]; then
        rm -rf "$1"
        say "failed the runner of the job did not start"
    else
        rm -rf "$1"
        say "failed tmux did not start the job"
    fi
    ;;
job)
    # In tmux: the command, then its status, under a new name first so that
    # a reader never sees half of it.
    d=$q/$1
    c=$(cat "$d/cmd") || exit 1
    cd || exit 1
    start_command
    wait "$kid"
    s=$?
    finish_logs
    record_time ended
    printf '%s\n' "$s" >"$d/status.part" && mv -f "$d/status.part" "$d/status"
    printf 'done\n' >"$d/state"
    ;;
plain)
    # Under nohup, with no tmux (T-481): far_notmux.sh's runner.
    runplain "$1" "$2"
    ;;
runner)
    # In tmux, or with no tmux ($1 is plain) as a process of its own whose
    # lock is runner.lock: start the oldest queued job while fewer jobs run
    # than the slots; end when nothing is queued and nothing runs.
    r=${1:-tmux}
    [ "$r" = tmux ] || lock || exit 0
    while :; do
        scan
        if [ -n "$next" ] && [ "$busy" -lt "$k" ]; then
            launch "$next" || unstarted "$next"
            continue
        fi
        if [ -z "$next" ] && [ "$busy" -eq 0 ]; then
            # Give the lock up first, so that a submit from now on starts a
            # runner of its own; then look once more, and take it back.
            release "$r" || exit 0
            scan
            [ -n "$next" ] || exit 0
            retake "$r" || exit 0
            continue
        fi
        sleep 1
    done
    ;;
list | details)
    sessions
    waits=
    for d in *-*; do
        [ -f "$d/cmd" ] || continue
        [ -z "${1:-}" ] || [ "${d#*-}" = "$1" ] || continue
        [ "$a" != details ] || detail_row
        s=-
        [ -f "$d/status" ] && s=$(cat "$d/status")
        st=$(state_of "$d")
        [ "$st" = queued ] && [ -z "$waits" ] && waits=$(kind_of "$d")
        printf 'job\t%s\t%s\t%s\t%s\n' "$d" "$st" "$s" "$(cat "$d/cmd")"
    done
    # A queue with no runner, after a restart of tmux's server or of the
    # host, gets one, of the kind of its oldest job.
    [ -z "$waits" ] || runner_up "$waits"
    say end
    ;;
state)
    d=$(dir_of "$1") || {
        say "no-job $1"
        exit 0
    }
    sessions
    st=$(state_of "$d")
    s=-
    [ -f "$d/status" ] && s=$(cat "$d/status")
    [ "$st" = queued ] && runner_up "$(kind_of "$d")"
    # With `osc`, a running job whose last status sequence says blocked is
    # blocked (T-1171).
    [ "$st" = running ] && [ "${2:-}" = osc ] && blocked_osc "$d" && st=blocked
    # A lost job says what its directory holds, after the three words that
    # each client reads (T-1230).
    if [ "$st" = lost ]; then
        say "state $st $s saw $(seen "$d")"
    else
        say "state $st $s"
    fi
    ;;
page | log)
    d=$(dir_of "$1") || {
        say "no-job $1"
        exit 0
    }
    select_log "${2:-out}"
    if [ "$a" = page ]; then
        need tail wc
        check_offset "$3"
        if [ -n "${4:-}" ]; then
            need head
            say "out $offset"
            [ ! -f "$file" ] || tail -c "+$((offset - base + 1))" "$file" | head -c "$4"
            exit $?
        fi
        say "out $offset"
        [ ! -f "$file" ] || tail -c "+$((offset - base + 1))" "$file"
        exit $?
    fi
    if [ -f "$file" ]; then
        say out
        cat "$file"
    else
        sessions
        say "no-out $(state_of "$d")"
    fi
    ;;
follow)
    # The output from the byte $2, or from its end now ($2 is end) (T-485):
    # `out N`, N the offset where the bytes start, then each byte that
    # comes, read each second with tail into a file of the job's directory
    # and counted with wc, so that each byte goes once. The call ends once
    # the status is there and nothing more came, once the job is lost, or
    # after 20 s, so that the client's wait for each piece of an answer
    # never ends a call on a link that lives.
    d=$(dir_of "$1") || {
        say "no-job $1"
        exit 0
    }
    select_log "${3:-out}"
    need tail wc sleep cat rm
    n=$2
    if [ "$n" = end ]; then
        n=0
        [ -f "$file" ] && n=$((base + $(size "$file")))
    fi
    case $n in
    '' | *[!0-9]*)
        say "unknown follow $2"
        exit 0
        ;;
    esac
    check_offset "$n"
    say "out $offset"
    n=$((offset - base))
    if [ -f "$d/cap" ]; then
        tail -c "+$((n + 1))" "$file" || exit 1
        [ -f "$d/status" ] || sleep 1
        exit 0
    fi
    p=$d/follow.$$
    t=0
    while [ "$t" -lt "${4:-20}" ]; do
        ended=
        [ -f "$d/status" ] && ended=yes
        g=0
        if [ -f "$file" ]; then
            tail -c "+$((n + 1))" "$file" >"$p" 2>/dev/null
            g=$(size "$p")
            [ "$g" -eq 0 ] || cat "$p"
            n=$((n + g))
        fi
        if [ "$g" -gt 0 ]; then
            # The output is whole once the status is there: read on at once.
            [ -z "$ended" ] || continue
        else
            [ -z "$ended" ] || break
            sessions
            [ "$(state_of "$d")" != lost ] || break
        fi
        t=$((t + 1))
        sleep 1
    done
    rm -f "$p"
    ;;
files)
    # The job's directory and state, then each file that the pattern $2
    # names in the home directory: a word of it with no match stays as it
    # is, and is no file.
    d=$(dir_of "$1") || {
        say "no-job $1"
        exit 0
    }
    sessions
    say "dir $d $(state_of "$d")"
    if [ "$2" != - ] && cd; then
        # shellcheck disable=SC2086 # the pattern's words and globs
        for f in $2; do
            [ -f "$f" ] && say "file $f"
        done
    fi
    say end
    ;;
stop)
    d=$(dir_of "$1") || {
        say "no-job $1"
        exit 0
    }
    # The session of this job only: = asks tmux for that exact name, where
    # a bare name would also match a longer one. What the job was before
    # the stop is said: one that had ended gives its status (T-978).
    inspect_marks
    was=$(state_of "$d")
    st=$(cat "$d/status" 2>/dev/null)
    w=removed
    if [ "$(kind_of "$d")" = plain ]; then
        # With no tmux (T-481), the file stop asks the runner to signal
        # its command before we check for survivors. The status is waited
        # for. A job that still runs then keeps its directory.
        if [ ! -f "$d/status" ]; then
            : >"$d/stop"
            if [ "$(cat "$d/state" 2>/dev/null)" != queued ]; then
                halt "$d" || {
                    say "stuck $1"
                    marks_row
                    exit 0
                }
                w=lost
                [ -f "$d/status" ] && w=stopped
            fi
        fi
    elif command -v tmux >/dev/null 2>&1 && tmux kill-session -t "=$(sess "$d")" 2>/dev/null; then
        w=stopped
    fi
    stop_marks || { say "stuck $1"; marks_row; exit 0; }
    # A session that a job which ended left is no job that was stopped.
    if [ "$was" = done ]; then
        w=ended
    elif [ "$w" = removed ] && [ "$was" = lost ]; then
        w=gone
    fi
    rm -rf "$d" || {
        say "failed to remove $q/$d"
        exit 0
    }
    if [ "$w" = ended ]; then
        say "ended $1 $st"
    else
        say "$w $1"
    fi
    marks_row
    ;;
*)
    say "unknown $a"
    ;;
esac
