//! The FILES and EXIT STATUS tables, as data: the text, the man page and
//! `podssh man --json` read them, so the renderers cannot differ. Each number,
//! name and path comes from the constant that the code uses.

use crate::exitmap::sysexits;

/// An exit code: a number, or the status of the remote command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    Value(i32),
    /// `N`: the remote command's status, which `podssh ssh` passes on.
    Remote,
}

/// Each exit code and what it means, from the constants that the commands
/// return.
pub fn exit_codes() -> Vec<(Code, String)> {
    let row = |code: i32, what: &str| (Code::Value(code), what.to_string());
    super::notes_policy::exit_words(vec![
        row(
            0,
            "Success. For podssh ssh: the remote command exited 0. For podssh chat: each message was \
             acknowledged, and the one thing of --send or --file is done; with --listen --linger, also when \
             the --timeout passed, the run's planned end. For podssh ping: a relay host \
             gave its measures, or with a destination each measure has its number. For podssh health: the \
             facts came, or the host has no /proc and gave its system's name; with --preflight, also no \
             check failed. For podssh verify-access: each required road passed.",
        ),
        row(
            crate::doctor::EXIT_FAILED,
            "podssh doctor: a check failed. podssh relay spec: a fact of the relay's document disagrees. \
             podssh relay conform: a check of the relay failed. podssh keygen: a key could not be made or read. podssh health --preflight: after the login, a \
             check failed or the facts did not come. podssh play: the recording cannot be read, its version is \
             not one that it plays, or a line of it cannot be played. podssh ping --nodes: some nodes answered and some did not (69 when none did).",
        ),
        row(
            crate::exit_codes::EXIT_USAGE,
            "A usage error: an unknown command or flag, a bad value, a missing argument. podssh did nothing. \
             podssh verify-access gives it also for a road that the target does not have, once its roads are read.",
        ),
        row(
            sysexits::EX_DATAERR,
            "podssh agent add-passphrase: the passphrase does not open the key file, or the file needs none; \
             nothing is kept. podssh pipe: the bytes of a udp: address are not each datagram after its \
             length. podssh containers: a tool listed a name that podssh does not take, which is left out. \
             podssh net: a file or a document that cannot be used, nothing kept. Such a file is not UTF-8, not \
             JSON, too large, a policy or a gateway that is not valid, or a signature that fails; add of a key that another member \
             has; take of a document that the rule of the store refuses; policy test: a case is false; policy diff \
             --exit-code: the new policy widens the old. podssh agent: a key file that is no key, or lock \
             passwords that differ. podssh sftp: the file of -b is not UTF-8 text. podssh cp, mv and scp: the \
             file of --exclude-from is not UTF-8 text. podssh config import: \
             the file is not UTF-8 text, or a line or a session of it cannot be read.",
        ),
        row(
            sysexits::EX_NOINPUT,
            "podssh cp and mv: a source is missing or cannot be read. podssh mv: a source that changed \
             during the move, which stays. podssh chat: the file of --file or --sendfile cannot be read. podssh edit: the file is not on the host, \
             or is a link that a copy by exec cannot follow; or the editor removed the copy here, so nothing was sent. podssh sftp: the file of -b cannot be read, or a path that a \
             command names is not on the server. \
             podssh net: the FILE of take, policy set, test or diff, or gateway set is missing or unreadable, \
             or no regular file: a FIFO, a device, a directory. \
             podssh agent: a key file is missing or cannot be read, or no passphrase or password came. \
             podssh run: the directory of --from is not there.",
        ),
        row(
            sysexits::EX_UNAVAILABLE,
            "podssh mux with --home: no mux of the host answers there. podssh proxy: no relay host could be reached, or the relay ended the session abnormally. \
             podssh node, operator and relay: the relay or TARGET could not be reached, the node did not take \
             the session, the pair was stopped, or another node serves it; with --sshd, a TARGET that sent \
             no line within 10 s, or closed first; with --publish-tls and --acme, the first order of the \
             certificate failed. A node tries its relay again until it is stopped (see podssh node). podssh cp and \
             mv: no connection to \
             the server, or it has neither SFTP nor the sh and the tools of a copy by exec. podssh chat: \
             the same of the relay and the pair, or a message went with no acknowledgement; each is said. \
             podssh ping: no relay host answered, the relay refused its default target, or PODSSH_OFFLINE is set. podssh relay status: no relay \
             host answered; podssh relay trace: the relay would not dial the target. podssh agent: no agent \
             answers at SSH_AUTH_SOCK, or it keeps no passwords. podssh agent: the agent refused a key, a list, a \
             removal or a lock; a locked agent refuses each. podssh containers: the host has \
             none of docker, podman and kubectl, one of them failed, or --exec names no container that a \
             list has. podssh session: no session of that name answers, or its session ended (and the \
             status that it ended with is said). podssh detached status and stop: no run of that name \
             runs. podssh relay serve: the port of --listen is in use. podssh keygen -t ecdsa-tpm: no TPM \
             that podssh may reach. podssh verify-access: a required road was not reached, or true was refused \
             there or did not give 0, or PODSSH_OFFLINE is set.",
        ),
        row(
            crate::exit_codes::EXIT_NOT_IMPLEMENTED,
            "The command is not implemented yet, or podssh failed inside. podssh node and operator: the \
             relay closed the node or the session for a fault (1003, 1008 or 1009); or the end-to-end \
             channel failed (a peer with no channel, a message that failed its check). podssh cp and mv: the \
             digests of a copy differ, or the session broke; the destination was not changed. podssh mv: \
             the copy is verified and its source could not be removed; the data is in both places. podssh \
             chat: the peer broke the protocol, the channel failed, or the file of --file arrived with \
             another SHA-256. podssh verify-access: the end-to-end channel of a required road failed.",
        ),
        row(
            sysexits::EX_CANTCREAT,
            "podssh mux exec: the directory of --result is not there, or is no directory. podssh cp and mv: the destination cannot be written. podssh edit: the far file changed since \
             it was fetched, so nothing was sent and the copy here stays, or no cache directory takes the copy. \
             podssh chat: the path of --accept-dir is not there, or is no directory. podssh each: a file of --output-dir \
             cannot be made; no host has run. podssh keygen: the directory of -f is not there, or is no directory. \
             podssh ssh: the directory of --result-file, -E or --record is not there, so nothing ran; or the file \
             of -E or --record cannot be made. podssh job fetch: its DIR, or a file in it, cannot be made here. \
             podssh session start and serve: the path of --socket cannot take a socket, so nothing connected. \
             podssh agent: its socket, at --socket PATH or in its new directory, cannot be made, so no agent serves. \
             podssh net mint-token: the file of --token-file is there already, or cannot be made or written.",
        ),
        row(
            sysexits::EX_IOERR,
            "The output of a command could not be written, as to a full disk or a device that refuses it. Each \
             command whose answer is its stdout gives it: keygen, doctor, man, status, config, agent, update, health, \
             ping, play, --help and --version. It also holds for relay, job, net, share, session, detached, \
             containers, sftp, verify-access, pipe and proxy, and for podssh node --print-unit and podssh serve --print-unit. podssh \
             cp, mv and scp give it for the objects of --jsonl and the plan of --dry-run. podssh \
             ssh and run give it too, where the command gave 0, or no status once its output stopped. So do podssh \
             each, where each host gave 0, and podssh mux exec, where the command gave 0. The line \
             says so, and the command's own code stays when it failed first. For podssh job start and submit and \
             podssh session start, the line names what started and runs, with its ID or its socket. A reader that \
             went away, as head does, is no failure. podssh proxy, operator, pipe and mux connect: each failure after \
             a byte was read from stdin or written to stdout. Its line then ends with the cause as one word, as \
             [cause: refused] (see --hold-stdin in the notes of podssh operator).",
        ),
        row(
            sysexits::EX_TEMPFAIL,
            "podssh cp and mv: the --timeout passed before the copy ended; a later try can work. podssh \
             chat: the --timeout passed, or the peer talks with another peer; a later try can work. podssh \
             session start and wait: the --timeout passed first. podssh session send, wait, capture and stop: \
             the session's podssh gave no answer within 30 s, past a wait's own time. podssh job wait: the --timeout passed \
             before the job ended, which runs on; podssh job fetch: the job is queued or running, so its \
             output is not whole yet. podssh node --quick-tunnel: api.trycloudflare.com refused for now \
             (429 or a 5xx) and asked for a wait past 5 minutes, which the line names, or refused for 5 \
             minutes; a later run can work. --detach and -f: a run of the same --detach-name runs, and its \
             pid is said. podssh session start: a session of that name runs already; its state and socket are said. podssh serve NAME: another serve NAME of this user runs here, and its pid is said. \
             podssh detached stop: the run still holds its lock after it was killed. podssh \
             verify-access: the bound of a required road passed. podssh mux start: another start of the host \
             still connected after 120 s. podssh mux with a home: a process did not end, or a new one did not \
             take over and the one before goes on.",
        ),
        row(
            sysexits::EX_NOPERM,
            "podssh proxy: the relay or the proxy refused (a token, or each as a relay that issues none answers 503; \
             a blocked address; a proxy's 403 or 407). \
             podssh node, operator and relay: the relay refused the pair, or the pair expired; for relay \
             trace, the token. podssh operator and pipe node:: the node's key is not the one pinned in known-nodes or named by \
             --node-key; or the node's allowlist refused this client's key, its grant, or its route. podssh cp \
             and mv: the server refused the login, or podssh did not accept its host key. podssh chat: the same of the pair \
             and of the keys, or the peer declined the file of --file. podssh session start: this host refuses \
             the bind of the session's socket. podssh net policy check: the policy does not let FROM reach TO. \
             podssh agent: a wrong passphrase, or a wrong lock password. podssh verify-access: on a required \
             road, the node's key was refused, the node refused this client's key, or the server refused the \
             host key or the login. podssh net join --token-file: the token ended, this host used it already, or it \
             is of another owner or net. podssh mux on Windows: the mux's pipe is served by a process of another \
             user.",
        ),
        row(
            sysexits::EX_CONFIG,
            "A setting of the environment cannot be used: PODSSH_RELAY or PODSSH_RELAY_ADDR (podssh ssh, cp, proxy and \
             doctor). For podssh proxy also a proxy URL of another scheme than http://, https://, socks5:// or \
             socks5h://, \
             or a PODSSH_RELAY_TOKEN that is no token. The same value as a flag is a usage error \
             (64). A line that podssh cannot use, with its file and line named: in the settings file (see FILES), \
             or in an ssh_config file (-F, ~/.ssh/config, the system's, \
             or one that Include reads). Also such a file that cannot be read or that others can change; the same \
             keyword with -o on the command line is a usage error (64). podssh node, operator, relay and chat: no pair \
             is stored under the label, the pair cannot be read or stored, or a node cannot connect as it is set up; \
             podssh node and operator: the relay speaks a dialect of the reverse road that this podssh does not read, \
             or does not read its own (its hello, or 426); the line names the side to update. podssh edit: VISUAL, \
             EDITOR and PATH give no editor, the editor does not start, or PODSSH_CACHE_DIR is none. podssh node \
             --sshd: a TARGET that sends lines and no version line of SSH 2, which is another service. podssh node: \
             this host refuses UDP for a udp: TARGET. podssh each --interactive: the emergency stop cannot be armed. \
             podssh session start and serve: PODSSH_LISTEN is no, or no directory takes the session's socket. podssh \
             mux start and forward add: PODSSH_LISTEN is no; for start, also no directory that takes the mux's \
             socket. podssh mux with a home: a machine without a host key, a name that is taken or not known, or a \
             registry that cannot be read. podssh mux autostart: no way to start at the sign-in. podssh \
             serve: no authorized key, or a key file or the host key that cannot be used, or no shell that runs. \
             podssh node and serve: --run-as names a user with no entry in /etc/passwd. \
             podssh agent: no terminal and no SSH_ASKPASS that runs, to ask a passphrase or a password. podssh \
             verify-access: a setting or a pair that cannot be used, as for podssh ssh. Each command: a secret file \
             that a flag or a variable names (see FILES) cannot be used. It is a link, another user's, open to others \
             by its mode, missing, or no regular file; the line names the file and the cause.",
        ),
        row(
            crate::exit_codes::EXIT_DRAIN,
            "podssh mux remove and stop with --drain: the machine is ended, and a command that was sent to it may still \
             run there, or start. The answer names each.",
        ),
        row(
            crate::cp::EXIT_INTERRUPTED,
            "SIGINT (Ctrl-C) ended the run. podssh cp, mv, scp and sftp: the copy in flight stops, and each partial copy \
             stays with its record; the same command goes on from it. A second signal ends podssh at once. podssh \
             edit: SIGINT or SIGTERM came while a file moved or the editor ran; nothing was sent. podssh pipe: SIGINT \
             ended the pipe (see podssh pipe). podssh proxy and funnel: SIGINT stopped the command, and a line says so. \
             podssh funnel says stopped, and no line follows.",
        ),
        row(
            crate::cp::EXIT_TERMINATED,
            "SIGTERM ended the run. podssh cp, mv, scp and sftp: as for 130, the partial copy stays. podssh pipe: SIGTERM \
             ended the pipe (see podssh pipe). podssh proxy and funnel: SIGTERM stopped the command, as for 130.",
        ),
        row(
            podssh_ssh::EXIT_FAILURE,
            "podssh ssh: the connection, the host key, a node's key or the authentication failed; or the \
             server refused a session or ended the connection before one opened (the line says which); or the \
             session ended with no exit status (also when stdout closed and none came within 5 s); or the \
             connection was lost after the exit status and before the end of the output, which may be cut \
             (the line says the status); or the server ended a run of -N. OpenSSH uses the same code, but \
             for a cut, where it gives the status. A node://NAME with no pair stored under NAME is 255 too, as a \
             host that cannot be reached; podssh operator and proxy give 78. podssh ping: the destination could \
             not be reached or logged in to, or a measure broke. podssh each: a host could not be reached \
             or logged in to, or its session ended with no exit status. podssh health: the host could not \
             be reached or logged in to, or it has no sh; or its answer had none of the lines of the script \
             (with --preflight, the login alone). \
             podssh containers: the host could not be reached or logged in to, or its list did not end \
             within 60 s. podssh session start: the connection or the login failed. podssh job: the host \
             could not be reached or logged in to, has no tmux, has no such job, or gave no answer; for \
             wait, also a job that is lost. podssh run: the copy failed, and the command did not run. podssh mux: \
             no mux of the host answers, or the mux refused a forward or ended before the command's status. \
             At start, also a connection or a login that failed, or a program that is no mux on the place of \
             its socket.",
        ),
        (
            Code::Remote,
            "podssh ssh: the exit status of the remote command, unchanged. When signal N stopped the \
             command, 128 + N. podssh ping: the status of the remote program of a measure that failed, \
             127 when the host lacks it. podssh edit: the status of an editor that failed; nothing was sent. \
             podssh each: the largest status of the hosts, 0 only when each gave 0; with --interactive, of their \
             shells, and 130 for a host whose shell Ctrl-C cut after the end of the input. podssh containers \
             --exec: the status of the session in the container. podssh job wait: the exit status of the job. \
             podssh run: the status of the command, as podssh ssh gives it. podssh mux exec: the status of the \
             command."
                .to_string(),
        ),
    ])
}

// The FILES table lives beside this file, which the EXIT STATUS table fills.
#[path = "data_allowed.rs"]
mod allowed;
#[path = "data_files.rs"]
mod files_table;
pub use files_table::files;
