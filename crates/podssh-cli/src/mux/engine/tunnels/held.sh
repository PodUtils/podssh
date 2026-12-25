# podssh runs this on a machine of a mux, as `exec sh -s MODE ...` with this
# text on stdin: plain sh, no root, no other program than those of any system.
#
# mark                         who the sshd session of this connection is
# look PORTS [PID:START:BOOT]  end those processes where one of PORTS (with
#                              a comma between) is held by this user, then
#                              tell who holds each port

me=$(id -u)
boot=
{ read -r boot </proc/sys/kernel/random/boot_id; } 2>/dev/null

# When process $1 started, in ticks since the boot. A later process with the
# same pid has another start, so pid, start and boot name one process for ever.
start() {
	line=
	{ read -r line <"/proc/$1/stat"; } 2>/dev/null
	set -- ${line##*) }
	echo "${20}"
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

mark() {
	name= title=
	{ read -r name <"/proc/$PPID/comm"; title=$(tr '\0' ' ' <"/proc/$PPID/cmdline"); } 2>/dev/null
	case $name in
	sshd | sshd-session) ;;
	*) echo "none ${name:-unknown}"; return ;;
	esac
	# Not the server itself, nor the part of a session that root keeps.
	case $title in
	*"[listener]"* | *"[priv]"* | *"[net]"* | *"[accepted]"*) echo "none $name"; return ;;
	"$name: "*@*) ;;
	*) echo "none $name"; return ;;
	esac
	began=$(start "$PPID")
	if [ -n "$began" ] && [ -n "$boot" ] && [ "$(user "$PPID")" = "$me" ]; then
		echo "mark $PPID:$began:$boot"
	else
		echo "none $name"
	fi
}

# UID:INODE of what listens on port $1.
holders() {
	hex=$(printf %04X "$1")
	for table in /proc/net/tcp /proc/net/tcp6; do
		[ -r "$table" ] || continue
		while read -r n here there state queues timer again uid timeout inode rest; do
			case $here in
			*:"$hex") [ "$state" = 0A ] && echo "$uid:$inode" ;;
			esac
		done <"$table"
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

look() {
	ports=$(echo "$1" | tr , ' ')
	shift
	ours=
	for port in $ports; do
		for one in $(holders "$port"); do
			[ "${one%%:*}" = "$me" ] && ours=1
		done
	done
	ended=
	for one; do
		if ! runs "$one"; then
			echo "gone $one"
		elif [ -n "$ours" ]; then
			runs "$one" && kill -TERM "${one%%:*}" 2>/dev/null
			tries=0
			while runs "$one" && [ $tries -lt 20 ]; do
				sleep 0.1 2>/dev/null || sleep 1
				tries=$((tries + 1))
			done
			runs "$one" && kill -KILL "${one%%:*}" 2>/dev/null
			ended=1
			echo "ended $one"
		fi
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
