//! The notes of `podssh job` (T-193, T-197), apart from the others so that each
//! file stays short.

pub const JOB: &[&str] = &[
    "job start --log-max BYTES rotates two parts per stream using a pipe. lost_bytes counts evicted bytes across streams. A cursor behind the retained log gets a gap record with lost_bytes and next. job log --follow --jsonl gives heartbeat records while the job runs. job log --since OFFSET --limit BYTES bounds a single read. Continue with next from its cursor record.",
    "JSON reason / code: accepted / 0, usage / 64, configuration / 78, output / 74, failed / 255, unknown / 255 (inspect the id before retrying).",
    "job start --id ID accepts eight hex digits. A private receipt survives stop. A replay of the same command and runner returns the accepted id, and a different request using that id fails. Preserve the remote request directory for as long as retry is possible. With --json, start returns schema, id, reason, code and replay (true for a previous acceptance). An uncertain send returns unknown and id. Query job status or retry the same id. Recognized JSON calls return reason and code on failure.",
    "job status HOST ID --json gives schema 1 and job. job list --json gives schema, host and jobs. Each job has id, command, state, status (shell wait status), exit_code and signal. It records started_ms (client epoch milliseconds), started_s and ended_s (remote epoch seconds at launch and finish), pid and pid_start_ticks (Linux ticks since boot). Log sizes are bytes, stdout_bytes and stderr_bytes. Unknown fields are null. Above 128 the shell wait status can be ambiguous. signal is then maybe and exit_code is null. For example both exit 143 and signal 15 give status 143. job activity HOST --json gives schema and activity, busy for queued or running jobs, otherwise unknown because detached writers can escape the shell.",
    "job stop --json returns schema 1, id, outcome (ended, stopped, removed, gone or lost), and descendants (never_started for a removed queued job, otherwise unknown). The plain runner asks its group or command to end gently before escalation. On Linux with a grep that supports NUL-delimited records, stop, status and activity check same-user environments for a random PODSSH_JOB mark. processes gives coverage (proc or unknown), found PIDs with start ticks, ended PIDs and unreadable PIDs. A process can clear its environment. No scan proves the machine idle.",
    "job log --since OFFSET returns JSON lines for the selected stream, also with --follow. Each bytes record has schema 1, event bytes, at (zero-based byte offset), next (first unread byte) and base64 (raw bytes). A cursor record gives schema, event and next at completion. Resume with the next value from the last complete record. An offset past the file is an error.",
    "job start passes one string to sh. Multiple words are literal by default, including pipes and wildcards. Use --argv for a single program or --shell to join words for sh. --cwd selects the directory and --env accepts a name and value joined by an equals sign and can be repeated. Request receipts keep these values, so avoid secrets. job start writes both streams directly to one file. With --split each goes to its own file. job log then labels stdout followed by stderr. Choose --stdout or --stderr for raw bytes or to use --since or --follow on a split job.",
    "podssh job start HOST -- COMMAND starts the command on the host in a tmux session of its own, podssh-job-ID, \
     and prints the ID on stdout: 8 hex digits. When stdout cannot take it, start and submit exit 74; the line names \
     the job, its ID and its host. The job runs on after the connection ends. The command runs in sh, \
     in the home directory, with no input; its output and its errors go to a file. The host is reached as podssh ssh \
     reaches it, with its connection flags and the Host blocks of ssh_config. It is reached through the relay or \
     with --direct, or as a node: node://[user@]NAME or a name of the net, whose TARGET has sh (an sshd, or podssh \
     serve), or the node of an iroh: or derp: ticket.",
    "Nothing of podssh runs on the host but a POSIX sh script, which each call sends and keeps as \
     ~/.podssh/jobs/v2.jobs.sh. Each job is a directory beside it, of mode 0700, with its command, its state, its \
     output and its exit status. tmux is probed, never assumed: with no tmux on PATH, start and submit exit 255, \
     name it, and start nothing. The refusal names the command that would install it, from the first package manager \
     on the host's PATH. It looks for apk, apt-get, dnf, yum, zypper, pacman, brew or pkg. The command has sudo \
     first for a login that is not root and has it, such as sudo apt-get install -y tmux; podssh runs no such \
     command. ssh --persist says the same.",
    "--no-tmux, the user's choice and never the default, runs a job of start or submit with no tmux. It is for a \
     host that has none and cannot get it: a runner of the far script, under nohup and in a session of its own where \
     setsid is there, is the parent of the command. stop writes a file that asks the runner, which signals its \
     own command: TERM to its process group where setsid made it the leader of one (on Linux, as /proc shows it), \
     else to the command alone. KILL follows 10 s later; no call signals a process ID read from a file, which the \
     system may have given to another process. stop waits 15 s for the end, and a job that still runs keeps its \
     directory (255). Such a job ends with the login where systemd's KillUserProcesses is on, as a tmux built \
     without systemd does; a stop also looks for marked processes outside the group. list, log, wait and fetch work as for a job in \
     tmux; a job whose runner is gone is lost. With --no-tmux, submit starts a runner of the queue in the same way, \
     whose lock is the directory runner.lock.",
    "podssh job list HOST prints a line for each job, in the order of their starts: the ID, the state (queued; \
     running; done; or lost, when no status is there and nothing runs it, neither its tmux session nor its --no-tmux \
     runner). Then the exit status (a dash while there is none) and the command. podssh job log HOST ID writes the \
     job's output to stdout, also after its end. podssh job stop HOST ID ends the tmux session of that exact name, \
     never another, and removes the job's directory with its output. Its line says what the job was: stopped, \
     ended with its status, queued and never run, or lost. For a lost job, wait, events and log --follow also \
     name the files that its directory held.",
    "podssh job log --follow HOST ID writes the job's output as it comes, on one connection, and exits with the \
     job's status once it ended: 255 for a job that is lost, and 75 at --timeout DURATION, the job running on. Each \
     call of the far script gives the new bytes each second, from the count of the bytes that came, for 20 s at \
     most. A read of the state follows it; so a quiet job costs one call each 20 s. A call that broke goes on where \
     the output stopped, with no byte twice. A dead link is found within 30 s, as for each call. --from-end starts \
     at the size of the output then. --jsonl writes one JSON object for each line, \
     {\"event\":\"line\",\"text\":...}, or \"base64\" for bytes that are not UTF-8, then \
     {\"event\":\"end\",\"state\":...,\"status\":...}. At --timeout the last object is \
     {\"event\":\"timeout\",\"state\":...,\"status\":null} instead, for the job has not ended. A reader that went (| head) ends it, with 0.",
    "podssh job submit HOST -- COMMAND queues the command on the host and prints its ID; a runner in the host's \
     tmux, podssh-runner, starts the oldest queued job while fewer jobs run there than the slots. --slots N sets the \
     slots, 1 to 64; they stay for the next submits, and are 1 until one sets them. The name of the runner's session \
     is its lock, so that no second runner starts; with nothing queued and nothing running it ends, and the next \
     submit starts one. HOST may be a list, with the braces and the groups of podssh each: one list of each host \
     gives its jobs queued or running. The host with the fewest gets the job (the first of the list on a tie), and \
     stdout gives HOST ID. There is no logic of GPUs and no list of devices: the slots are the only limit.",
    "podssh job wait HOST ID reads the job's state every 5 s, each read a call of its own, and exits with the job's \
     status; after a lost connection it connects again, 5 times in a row at most. With --timeout DURATION, it exits \
     75 when the job has not ended within DURATION, and the job runs on. podssh job fetch HOST ID [DIR] copies the \
     job's output to DIR/out, as podssh cp copies a file. With --files GLOB it also copies each file of that pattern \
     of sh in the host's home directory to DIR/files, by its path; DIR is ./podssh-job-ID by default. fetch makes \
     DIR before it connects, and takes it away again when it stays empty. A job that is queued or running is not fetched, as its output is not whole yet (75). A lost job's output is fetched as it \
     is; then a line names it lost, and the exit is 255. podssh job list HOST --json gives one \
     JSON object: the host, and each job with its id, state, status, started_ms and command.",
    "podssh job events HOST ID writes the job's states as JSON lines, for a program that waits for it. Each line \
     is an object with schema (1), event, job, host and time_ms. The events are status, with state and status, at \
     each change of the state. Then started, when the job ran, and child_exited, with exit_code. Last comes end, \
     with the state and exit_code. A job that is lost has an end with a null exit_code. It reads the state each second, \
     and a call that broke goes on with no event twice. The exit is that of wait; 75 at --timeout.",
    "--status-protocol of events asks the far script to read the job's output for OSC 7501, the Program Status \
     Protocol, and nothing else. Only the last 4 KiB are read, and only at the call of events. A running job \
     whose last sequence says state=blocked has the state blocked. The bytes of the output stay as they are. A \
     terminal on stderr gets OSC 7501 when the job enters or leaves blocked. Without the flag no byte of the \
     output is read as a status.",
    "--notify-url URL, with --status-protocol, posts each blocked event to the URL: the event as JSON, or ntfy's \
     text for a host whose first label is ntfy. The post goes through HTTPS_PROXY, takes 5 s at most, and is \
     made once more when it failed. A failure is one line with the host alone, never the path or the query, and \
     the stream goes on. The job's own host needs no tool for it.",
    "A webhook's path or an ntfy topic is a secret, and argv shows --notify-url to the other users of the host. \
     Prefer --notify-url-file FILE, whose first line is the URL. The file must be yours and closed to others, as \
     a key file is. Else set PODSSH_NOTIFY_URL, which counts only with --status-protocol. The flag wins, then the \
     file, then the variable. Two flags at once give 64. A bad file or variable gives 78 and names itself, never the URL.",
    "The exit status is that of podssh ssh: 0; 64 for a usage error and 78 for a setting, before anything connects; \
     255 when the host cannot be reached or logged in to, has no tmux, has no such job, or gives no answer. 255 also \
     when a job of --no-tmux runs on after its stop. wait, events and log --follow give the job's status, or 75 at their \
     --timeout. fetch gives 73, as podssh cp does, when DIR or a file in it cannot be made here. It gives 255 when \
     a file of the host cannot be read.",
];

/// Variables read or set by job commands.
pub(super) const VARIABLES: &[(&[&str], &str)] = &[(
    &["PODSSH_NOTIFY_URL"],
    "The URL that podssh job events posts each blocked event to, with --status-protocol. Unset or blank: no hook. \
      It is no argv, so other users of the host cannot see it. --notify-url and --notify-url-file win over it. \
      A bad URL gives 78 and the line names this variable alone.",
), (
    &["PODSSH_JOB"],
    "A random mark set by the remote runner and inherited by job processes. On Linux the runner uses it to find descendants after they leave their original process group.",
)];
