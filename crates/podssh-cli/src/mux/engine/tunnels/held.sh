# podssh runs this on a machine of a mux, as `exec sh -s MODE ...` with this
# text on stdin: plain sh, no root, no other program than those of any system.
#
# mark                               who the sshd session of this connection is
# look PORTS [PORTS@PID:START:BOOT]  end each of those processes that has one
#                                    of its own PORTS (with a comma between),
#                                    then tell who holds each port

me=$(id -u)
boot=
{ read -r boot </proc/sys/kernel/random/boot_id; } 2>/dev/null

# Field $2 of the state of process $1, counted after its name: 2 is its parent.
field() {
	line= at=$2
	{ read -r line <"/proc/$1/stat"; } 2>/dev/null
	set -- ${line##*) }
	[ $# -ge "$at" ] || return
	shift $((at - 1))
	echo "$1"
}

# When process $1 started, in ticks since the boot. A later process with the
# same pid has another start, so pid, start and boot name one process for ever.
start() {
	field "$1" 20
}

# The user of process $1, where its real and its effective one are the same.
user() {
	{
		while read -r key real effective rest; do
			if [ "$key" = Uid: ]; then
				[ "$real" = "$effective" ] && echo "$real"
				return
			fi
		done <"/proc/$1/status"
	} 2>/dev/null
}

# Whether $1 is PID:START:BOOT of a process of this user that still runs.
runs() {
	pid=${1%%:*} rest=${1#*:}
	[ -n "$boot" ] && [ "${rest#*:}" = "$boot" ] && [ "$(user "$pid")" = "$me" ] && [ "$(start "$pid")" = "${rest%%:*}" ]
}

# The name of process $1 and its command line, in name and title.
named() {
	name= title=
	{ read -r name <"/proc/$1/comm"; title=$(tr '\0' ' ' <"/proc/$1/cmdline"); } 2>/dev/null
}

# Whether name and title are those of a session of sshd: not of the server
# itself, nor of the part of a session that root keeps.
session() {
	case $name in
	sshd | sshd-session) ;;
	*) return 1 ;;
	esac
	case $title in
	*"[listener]"* | *"[priv]"* | *"[net]"* | *"[accepted]"*) return 1 ;;
	"$name: "*@*) return 0 ;;
	esac
	return 1
}

# Whether name and title are those of a helper that a mux started.
helper() {
	case "$name $title" in
	"podssh "*" mux helper "* | "python3 "*b64decode*) return 0 ;;
	esac
	return 1
}

mark() {
	named "$PPID"
	session || { echo "none ${name:-unknown}"; return; }
	began=$(start "$PPID")
	if [ -n "$began" ] && [ -n "$boot" ] && [ "$(user "$PPID")" = "$me" ]; then
		echo "mark $PPID:$began:$boot"
	else
		echo "none $name"
	fi
}

# UID:INODE of what listens on port $1. cat reads the table in large steps: in
# the small ones of a shell's read a row is passed over as other sockets go.
holders() {
	hex=$(printf %04X "$1")
	for table in /proc/net/tcp /proc/net/tcp6; do
		[ -r "$table" ] || continue
		cat "$table" 2>/dev/null | while read -r n here there state queues timer again uid timeout inode rest; do
			case $here in
			*:"$hex") [ "$state" = 0A ] && echo "$uid:$inode" ;;
			esac
		done
	done
}

# The pid that has socket $1 open, where this user may see it.
owner() {
	ls -l /proc/[0-9]*/fd 2>/dev/null | while read -r line; do
		case $line in
		/proc/*) pid=${line#/proc/} pid=${pid%%/*} ;;
		*"socket:[$1]") echo "$pid"; break ;;
		esac
	done
}

# Whether the process of the mark $2 has one of the ports $1.
has() {
	runs "$2" || return 1
	sockets= looks=0
	# A row can be missing from one reading of the table, so three times.
	while [ -z "$sockets" ] && [ $looks -lt 3 ]; do
		looks=$((looks + 1))
		for port in $(echo "$1" | tr , ' '); do
			for one in $(holders "$port"); do
				[ "${one%%:*}" = "$me" ] && sockets="$sockets ${one#*:}"
			done
		done
	done
	[ -n "$sockets" ] || return 1
	named "$pid"
	session || helper || return 1
	if [ -r "/proc/$pid/fd" ]; then
		files=$(ls -l "/proc/$pid/fd" 2>/dev/null)
		for one in $sockets; do
			case $files in *"socket:[$one]"*) return 0 ;; esac
		done
		# Container root may list fd even when procfs hides all its links.
		# Following exe needs the same permission as following an fd link.
		[ -e "/proc/$pid/exe" ] && return 1
	fi
	# Its files are hidden, as each session's of a server that root runs: a
	# socket that nobody else shows is one of a session.
	session || return 1
	for one in $sockets; do
		[ -n "$(owner "$one")" ] || return 0
	done
	return 1
}

look() {
	ports=$(echo "$1" | tr , ' ')
	shift
	# Who has a port, and the parent: the session that a helper runs in.
	having=' '
	for given; do
		has "${given%%@*}" "${given#*@}" && having="$having$pid $(field "$pid" 2) "
	done
	ended=
	for given; do
		one=${given#*@}
		if ! runs "$one"; then
			echo "gone $one"
			continue
		fi
		case $having in *" $pid "*) ;; *) continue ;; esac
		named "$pid"
		session || helper || continue
		runs "$one" && kill -TERM "${one%%:*}" 2>/dev/null
		tries=0
		while runs "$one" && [ $tries -lt 20 ]; do
			sleep 0.1 2>/dev/null || sleep 1
			tries=$((tries + 1))
		done
		runs "$one" && kill -KILL "${one%%:*}" 2>/dev/null
		ended=1
		echo "ended $one"
	done
	for port in $ports; do
		found=$(holders "$port")
		# What the ended ones held goes a moment after them.
		tries=0
		while [ -n "$found" ] && [ -n "$ended" ] && [ $tries -lt 5 ]; do
			sleep 0.1 2>/dev/null || break
			tries=$((tries + 1)) found=$(holders "$port")
		done
		if [ ! -r /proc/net/tcp ]; then
			echo "port $port unknown"
		elif [ -z "$found" ]; then
			echo "port $port free"
		else
			one=${found%%
*}
			pid=$(owner "${one#*:}") name=
			[ -n "$pid" ] && { read -r name <"/proc/$pid/comm"; } 2>/dev/null
			who=$(id -nu "${one%%:*}" 2>/dev/null) || who=${one%%:*}
			echo "port $port held ${one%%:*} $who ${pid:--} ${name:--}"
		fi
	done
}

case $1 in
mark) mark ;;
look) shift; look "$@" ;;
esac
echo end
