//! The row of the FILES table on the programs that a user allowed an
//! ssh_config file to start (#462, T-1351).

pub fn file() -> (Vec<String>, String) {
    let what = "The programs of ProxyCommand and KnownHostsCommand of ssh_config that you allowed (~/.config/podssh with \
         no XDG_CONFIG_HOME; on Windows %APPDATA%\\podssh): for each file, host and keyword the SHA-256 of the exact words, and \
         the words. podssh writes it, mode 0600. A program of a file starts only by an entry here. \
         --allow-proxy-command shows the program and its arguments, makes the entry, and connects. With a terminal \
         podssh asks. Else, and where the words changed since, it is refused (78), and the line says what changed. A run in the background \
         asks nobody and allows nothing by itself. To take a consent back, remove its entry or the file. A file that others can read, or that does not read, allows \
         nothing (78). The ssh_config file must be yours or root's, and nobody else may change it. podssh starts the \
         program itself, with no shell. Of ProxyCommand, quotes group words, a first ~/ is the home, and %h, %n, %p, \
         %r and %% are replaced in a word. What only a shell can do (; | & < > $ ` * and others) is refused: put such a \
         command in a script. So is a host or a user that a shell would read as more than a name. Its program is an \
         absolute path or a name of PATH. It is also the way of the first host of -J and ProxyJump, by the consent of \
         that host. The host key is checked as for each other road. -v says how much of the time the program took.";
    (vec!["$XDG_CONFIG_HOME/podssh/allowed-programs".to_string()], what.to_string())
}
