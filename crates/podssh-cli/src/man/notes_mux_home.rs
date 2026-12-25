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

/// ENVIRONMENT of a home.
pub(super) const VARIABLES: &[(&[&str], &str)] = &[(
    &["PODSSH_MUX_HOME"],
    "The home of podssh mux where --home is not given: the directory of one installation with its machines, its \
      tunnels and its processes. The commands that only a home has read it, and so do mux start and mux stop, \
      which then are for the home and no longer for the mux of one host. The other commands do not read it.",
)];

const HOME: &[&str] = &[
    "A HOME, for a program that keeps many machines: --home DIR, or PODSSH_MUX_HOME, names one installation, with \
     its machines, its tunnels and its processes. Two homes never meet. Each machine has a process of its own, so \
     one that fails takes no other with it. A guard starts each of them again when it ended, after a pause that \
     grows from 0.2 s to 30 s. When the guard itself is killed, the machines go on, and one of them, or the next \
     call, starts a new one.",
    "podssh mux add NAME --host-key KEY [SETTINGS] [--] [OPTIONS] [USER@]HOST keeps a machine: the words after -- \
     are those of podssh ssh. NAME is free text of at most 64 characters; on Windows its case does not count. KEY \
     is the line of the machine's public host key, or a file that holds it. Without it add gives 78: no key is \
     taken that nobody checked. A relative path in the words is read from DIR. podssh mux change NAME takes the \
     same flags and changes what is given; podssh mux remove NAME ends the machine's process and drops its \
     tunnels. None of them touches another machine. The machines are in DIR/registry.json, which is replaced \
     whole; a file that is damaged is named and left as it is (78).",
    "podssh mux tunnel add NAME -R SPEC keeps a standing remote forward, and -L and -D the local ones. It is there \
     again after each break and each start. podssh mux tunnel remove NAME -R SPEC, or -R PORT, ends it, and \
     returns once the port is free. podssh mux tunnel list [NAME] shows each of them.",
    "podssh mux start --all and stop --all start and stop the home; with NAME in place of --all, one machine. A \
     home that was stopped stays so until the next start. podssh mux status shows each machine and starts \
     nothing. It answers within a second, also when a process hangs, whose state is then no_answer. podssh mux \
     autostart on lets the home start at the sign-in, off ends that, and status says which. It is one entry for \
     each home: on Windows in the Run key of the user, with no window and no right of an administrator; on Linux a \
     user unit of systemd. Where there is neither, it changes nothing and says which line to put where (78).",
    "A NEW VERSION: put the new program in the place of the old one, then run podssh mux restart with it. On \
     Windows a program that runs can be renamed, not replaced: rename podssh.exe to another name, put the new one \
     in its place, run restart, and delete the old one later. For each machine by itself, a new process connects \
     first and then takes the name and the tunnels. The old one ends its running commands and streams and then \
     itself. No moment is without a process that answers. When the new process fails first, the old one goes on, \
     and restart gives 75 and names the machine. A process whose version of the take-over is not known is stopped \
     instead, and a line says that its commands ended.",
    "FOR PROGRAMS: --json gives one document on stdout, with schema 1 and ok; when ok is false also error, \
     reason_code and kind: retry, refused or usage. The exit codes of a home: 0 done; 64 usage; 69 nothing runs, \
     also from status and tunnel list, whose document is whole then; 75 try again; 78 a configuration, such as a \
     missing host key. DIR/mux.log has the events of each process, 2 MiB at most with one older file. It shows no \
     word of a machine's command line. In this build exec, forward, check and list do not take --home.",
];
