//! The notes of a home of `podssh mux`, beside those of the mux of one host.

use super::notes_mux::MUX;

/// The notes of `podssh mux`: of one host, then of a home.
pub const ALL: &[&str] = &joined();

const fn joined() -> [&'static str; MUX.len() + HOME.len()] {
    let mut all = [""; MUX.len() + HOME.len()];
    let mut at = 0;
    while at < all.len() {
        all[at] = if at < MUX.len() { MUX[at] } else { HOME[at - MUX.len()] };
        at += 1;
    }
    all
}

const HOME: &[&str] = &[
    "A HOME, for a program that keeps many machines: --home DIR, or PODSSH_MUX_HOME, names one installation, with \
     its machines, its tunnels and its processes. Two homes never meet. A home is its user's alone: in that of \
     another user each command gives 77 and changes nothing, for root and an administrator too. One process holds all machines; a \
     fault of the program in one of them ends no other. With podssh mux start --all --processes each every machine \
     has a process of its own, which takes more memory; one is the way back, and the home keeps the choice. A guard \
     starts a process again when it ended, after a pause that grows from 0.2 s to 30 s. When the guard itself is \
     killed, the machines go on, and their process, or the next call, starts a new one. When DIR is deleted, each \
     process checks every 30 s. On deletion it refuses new commands and lets running commands finish.",
    "podssh mux add NAME --host-key KEY [SETTINGS] [--] [OPTIONS] [USER@]HOST keeps a machine: the words after -- \
     are those of podssh ssh. NAME is free text of at most 64 characters; on Windows its case does not count. KEY \
     is the line of the machine's public host key, or a file that holds it. Without it add gives 78: no key is \
     taken that nobody checked. A relative path in the words is read from DIR. podssh mux change NAME takes the \
     same flags and changes what is given. Another key or another host ends the old connection at once, \
     with what runs on it. A command that waits then runs on the new machine. podssh mux remove NAME ends its \
     connection and drops its tunnels. None of them touches another machine. The machines are in DIR/registry.json, which is replaced \
     whole; a file that is damaged is named and left as it is (78).",
    "podssh mux exec NAME COMMAND, connect NAME, ssh-config NAME and check NAME take a machine by its name or \
     by an alias. exec and connect start a home that was not stopped and does not run. With --no-start they start \
     nothing. Where nothing of the home runs, exec then gives 69 and connect says so. A command that still waits when \
     its process ends gives 69 too, and is not sent by the next process. sent is false in its result. ssh-config \
     --no-start writes the flag into its block. A name that no machine has gives 78. \
     --fallback WORDS is a further way. After three failures of a way the next one is tried. While a further \
     way serves, the first is tried again after 2 minutes, then ever less often, up to 30 minutes. status says \
     first or fallback.",
    "A home connects several machines at a time. To one SSH server it opens four connections at once at most, as an \
     sshd drops the logins beyond its MaxStartups. Through one program of ProxyCommand, or one relay, it begins with \
     four. Each login that works makes room for two more, up to 32, and each failure halves that. A machine that a \
     command waits for goes first. podssh mux start --all --dials N sets the number for the home, and auto takes it \
     back. Toward one server four stay the most.",
    "A DIAL THAT HANGS: one try has 30 s for the first byte of an SSH server, or what --answer-limit TIME of add and change \
     says. Then podssh ends the program of the way, and the reason is that no SSH server answered. The next way or the next try follows. Where no limit was \
     given, each such try gets twice the time of the one before, up to --dial-limit. A dial holds the others up for its \
     first second, and after 10 s with no answer not at all. At most 16 programs hang beside the 32 that may run. \
     An exec or connect that waits says on stderr for how long, and why the last try failed. podssh mux status says how \
     many commands wait and how many dials hang.",
    "podssh mux tunnel add NAME -R SPEC keeps a standing remote forward, and -L and -D the local ones. It is there \
     again after each break and each start. podssh mux tunnel remove NAME -R SPEC, or -R PORT, ends it, and \
     returns once the port is free. podssh mux tunnel list [NAME] shows each of them. podssh mux \
     forward add, rm and list on a machine are the same three. add gives 0 once the tunnel is kept, and says \
     whether it is up. A -L or -D with no address is up only with 127.0.0.1 and ::1 both. Where another program has \
     one of them it waits, and its state is refused.",
    "podssh mux start --all and stop --all start and stop the home; with NAME in place of --all, one machine. \
     start returns once the home runs; with --wait SECONDS once each machine is connected, else with the reason of \
     the first that is not (75, 77 or 78). It dials at once to a machine that refused before. A \
     home that was stopped stays so until the next start. podssh mux status shows each machine and starts \
     nothing. It answers within a second, also when a process hangs, whose state is then no_answer. podssh mux \
     autostart on lets the home start at the sign-in, off ends that, and status says which. It is one entry for \
     each home: on Windows in the Run key of the user, with no window and no right of an administrator; on Linux a \
     user unit of systemd. Where there is neither, it changes nothing and says which line to put where (78).",
    "THE END OF ITS TIME: add and change take --valid-until TIME, in seconds since 1970 or as 2027-01-02T03:04:05Z. From \
     then on nothing new goes to the machine: exec gives 77, sent false and the reason_code expired. The clock of this host \
     counts, and mux looks at it in the last moment before each command. So a sleep or a late timer lets nothing out. What \
     runs goes on, then the connection ends and nothing dials again. The machine stays in the home with the state \
     expired. change --valid-until TIME gives it more time, and none takes the end away. A TIME of the past is an end too.",
    "A MACHINE THAT NOBODY USES: with --idle-limit TIME of add and change its connection ends after TIME without use, and so \
     does its dial program. Its state is then idle. The next command connects again and waits for that. Commands, \
     streams, clients that speak SSH and standing tunnels are use; status and check are none.",
    "A HOME THAT ENDS BY ITSELF: start --until-idle TIME ends it, the guard too, once nothing used it for TIME. start \
     --while-pid PID ends it with that process, by its number and its start. Commands that were sent go on to their end, \
     and streams to other hosts end. No process is left after the last command. The home is then stopped, as after stop --all: exec gives 69 until the next \
     start, and so no late caller starts it for nobody. That start can come at once, beside commands that still run. A \
     start of a stopped home takes only the ends that it names.",
    "WHICH HOME, WHICH MACHINE: status --json has pid, start_time and version of the guard and of each process. A pid and a \
     start_time together name one process for ever. settings_hash of a machine changes with each of its words and settings, and docs/cli.md \
     says how it is made. add --replace puts another machine in the place of NAME in one step. What waited for the old \
     one gives 69, and what ran there is cut. The same words with another setting end nothing.",
    "settings_hash is lowercase hex SHA-256 of a compact UTF-8 JSON array with no final newline. The first fields are \
     name, aliases, args, fallbacks and host key without comment. Next come the silent limit in seconds, whether it was given, \
     the dial limit in seconds, ahead and lock file or null. Then append \
     idle_limit and its seconds if nonzero. Append valid_until and its seconds since 1970 if set. Append answer_limit and \
     its seconds if given. Each name is a string. Use JSON short escapes for controls where possible \
     and lowercase hex for the rest. Leave non-ASCII characters and slashes unescaped.",
    "podssh mux apply FILE makes the home what one JSON document says; - is stdin. It has machines, each with name, \
     args and host_key, and tunnels, each with machine, kind and spec. The other fields of a machine are the flags of add, such as \
     idle_limit. What is the same is not touched. With --prune each machine and tunnel that FILE does not name is removed. \
     A fault in FILE changes nothing. The answer has one line for each: added, changed, unchanged or removed.",
    "podssh mux exec --each NAME,NAME COMMAND runs one command on many machines at once, and --all on each of the home. \
     It reads no stdin. Each machine has one JSON line on stdout as it ends: name, sent, exit_code, signal, \
     reason_code, milliseconds, stdout and stderr, each at most 64 KiB. --wait SECONDS bounds how long \
     each waits until it is sent, 60 with none. One that runs has no limit. None is sent twice. The exit code is 0 where each command gave 0, \
     else 1. podssh each --home DIR --all uses its own output format. The limit of podssh each --timeout covers running commands too.",
    "For a named, registered machine, stop or remove returns 0 only with an empty report from the covered processes. Exit 79 names unresolved requests and counts unnamed groups. The mux checks the lock \
     after PTY and environment setup and reservation of the writer slot. A later lock cannot recall the request.",
    "A retiring process checks the current registered lock path before admitting work on an existing SSH connection. \
     A live predecessor with no reachable owner counts as an unknown group. A stopped machine keeps an interrupted drain \
     in its off mark until an explicit start or add.",
    "THE END OF A MACHINE: once podssh mux remove NAME or podssh mux stop NAME returns 0, no queued command is sent \
     any more. Each queued exec gives 69 with sent false and reason_code not_running. This holds for a process that \
     restart just replaces too. It holds also for podssh mux stop HOST of a mux in a home or on Windows. A command that was sent before can still run, and on a slow line it can still \
     start. The document names each one whose end nobody saw. remaining has its id, its age_ms, its state and started. state \
     is running where the machine answers and took the command, else unknown. started false: the machine never said that it \
     took the command, so it can start later. unnamed is the number of further ones that nobody can name. A lost \
     process counts as one, and so does each loss beyond the last 1000 of a machine. Give each exec a unique --id NAME.",
    "remove NAME --drain SECONDS, and stop NAME --drain SECONDS, wait for the commands that were sent, and take nothing new. They return \
     once each has ended, or at the end of the time, and then end the connection in any case. 0: each command ended, and \
     none starts any more. 79: remaining or unnamed says what may still run or start. reason_code is then \
     drain_incomplete, and kind is unknown. A command of a connection that is lost already is not waited for. \
     A lock refusal has sent false and leaves no entry in remaining. A command on a silent connection is unknown. \
     A process of an older podssh cannot drain. That gives 75, and nothing is changed: run podssh mux restart first. The home keeps the ID of each command that is out, in one small file of a fixed size for each machine. \
     If the process dies, drain reports these IDs as unknown. On a full disk commands go on, and such a drain counts them in unnamed. \
     A home that takes no change at all refuses the command with 75, reason_code command_record and sent false. \
     Never resend an unknown command. \
     A drain covers this mux and its reachable predecessors. Detached children can outlive an SSH session. \
     Wait for the end before starting or adding the name again. On 75 the daemon may still serve it.",
    "A NEW VERSION: put the new program in the place of the old one, then run podssh mux restart with it. On \
     Windows a program that runs can be renamed, not replaced: rename podssh.exe to another name, put the new one \
     in its place, run restart, and delete the old one later. A new process connects each machine \
     first and then takes the name and the tunnels. The old one ends its running commands and streams and then \
     itself. A stock ssh keeps the process that it \
     came to, its -R too. No moment is without a process that answers. When the new process fails first, the old one goes on, \
     and restart gives 75 and says why. A process whose version of the take-over is not known is stopped \
     instead, and a line says that its commands ended.",
    "FOR PROGRAMS: --json gives one document on stdout, with schema 1 and ok. exec and connect keep stdout for their \
     bytes. For exec, --result FILE writes its document. --json or PODSSH_ERRORS=json adds one failure object on stderr. When ok is false there are also error, \
     reason_code and kind: retry, refused, unknown or usage. The exit codes of a home: 0 done; 64 usage; 69 nothing runs, \
     also from status and tunnel list, whose document is whole then; 75 try again; 77 a host that refuses, a machine that is locked, or a \
     home or a name of another user; 78 a configuration, such as a \
     missing host key; 79 a drain that left commands. DIR/mux.log has the events of each process, 2 MiB at most with one older file. It has \
     the reasons of failures, which can name a host, and no option of a machine. podssh mux exec --home DIR NAME COMMAND runs a command on a machine by its name.",
];
