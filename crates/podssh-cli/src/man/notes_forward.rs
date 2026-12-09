//! The notes of `podssh forward` (T-1168), apart from the others so that each file stays short.

pub const FORWARD: &[&str] = &[
    "podssh forward open HOST asks the host which TCP ports its processes listen on. It lists them. At a terminal \
     it asks which one to forward. It forwards that port to a port here, and prints the URL on stdout. The \
     forward is podssh ssh -N -L, so it persists through a loss of the connection as any forward of -N does. \
     It ends when you stop the command.",
    "The list is read on one login, with the connection flags of podssh ssh: -p, -l, -i, -o, -F and -J. One \
     command runs sh there. sh reads /proc/net/tcp and /proc/net/tcp6 where they can be read, and runs ss where \
     the PATH has it. Only a host with neither of them gets netstat: netstat -ltn, or netstat -an -p tcp where \
     uname names Darwin or a BSD. The BSD form also runs where -ltn listed no listener. No program runs there \
     that sh did not find. The command waits 30 s at most.",
    "Each line gives a port, the addresses it listens on, and the process. A star is each address. A process is \
     named only where this login can read its descriptors. The sockets of other users show no name. A port that \
     listens on one address other than loopback is forwarded to that address. The list holds 1024 ports at most.",
    "With no terminal on stdin and stdout, or with --list, the list is printed and nothing is forwarded. At a \
     terminal each line has a row number. Type a port of the list, or its row number. A port of the list wins \
     over a row with the same number. An empty answer quits. After five wrong answers the exit is 64.",
    "--target PORT forwards that port and asks the host nothing. A terminal's shell integration can call it for \
     a localhost:PORT that it saw in the output. It also works for a node:// destination, which the list does \
     not. There is then no probe, so a port that nobody listens on is forwarded all the same.",
    "The port here is the same port. A port under 1024 has 8000 added, so that 80 is 8080 and 443 is 8443. \
     --local-port PORT gives another. The URL is http://localhost:PORT/ on this port, printed before the login. \
     A port that something holds here fails the forward with the system's words, and the exit is as podssh ssh gives it.",
    "-b BLOCK names a Host block of ssh_config in the place of the host word. Give one of them. Two that differ \
     are a usage error.",
    "The exit status of the list: 0 when it was shown or nothing was picked. It is 69 when the host has no way \
     to read its sockets, or its command did not run to its end. It is 69 too when no row of its tables \
     could be read: podssh then does not say that nothing listens. It is 255 when the connection or the login \
     failed. It is 64 for a usage error, before anything connects. The forward's status is that of podssh ssh -N. \
     A password is asked once for the list and once for the forward.",
];
