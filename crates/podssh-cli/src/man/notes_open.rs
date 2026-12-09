//! The notes of `podssh open` (T-1169), apart from the others so that each file stays short.

pub const OPEN: &[&str] = &[
    "podssh open asks the client of a podssh ssh session to open a link or a file of this host. Type it in the \
     shell at the far end. Or set BROWSER to podssh open there: a program that prints a login URL then opens it \
     on the client. It writes one private escape sequence, OSC 7502, on the terminal of the shell, and nothing \
     else. No connection is made and nothing listens. No answer comes back, so its line says that the client \
     was asked.",
    "The client acts only in podssh ssh --allow-open, in a session with a pty and a local terminal. Without the \
     flag the sequence reaches the terminal as it came, and a terminal ignores it. The flag is off by \
     default, as any output of the host, a file that cat shows too, could carry the request. The client \
     says one line for each request, and acts on 32 at most in a session.",
    "A URL must be http or https. Another scheme is refused with 64, here and at the client. A localhost, \
     127.0.0.1 or [::1] URL must give the port that the host listens on. The client forwards that port, as \
     ~C -L PORT:127.0.0.1:PORT does. Then it opens the URL, so that the callback of a login reaches the program \
     on the host. A port that something holds at the client is refused, as the page would be that program's. \
     Any other URL is opened as it is.",
    "A file is named in full by the host, which must read it. The client fetches it over SFTP on the session's \
     own connection, 64 MiB at most. It goes into a directory that only the user enters, and the client opens its \
     path. The directory is removed when the session ends. With no SFTP, use podssh tx send FILE. The host asks \
     the client to open a URL or a file, never to run a command.",
    "The client finds the program that opens it by probing PATH. That is xdg-open or gio open on Linux, open on \
     macOS, and rundll32 of the system directory on Windows. With none, the client prints the URL or the path. \
     Inside tmux the sequence goes in tmux's passthrough, which needs set -g allow-passthrough on. Without it \
     tmux drops the request.",
    "podssh open exits 0 when the request was written. It exits 64 for a word that is no URL or file, and 65 for \
     a name that is not UTF-8. It exits 66 when FILE cannot be read, and 69 when the shell has no terminal.",
];
