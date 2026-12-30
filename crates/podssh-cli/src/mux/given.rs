//! What a command line of `podssh mux` gives of the flags of `podssh ssh`.

use crate::ssh::args::SshArgs;

/// The `ConnectTimeout` of `exec`, taken out of its `-o`: the one keyword of
/// a connection that a command of the engine has a use for.
pub(super) fn connect_timeout(ssh: &mut SshArgs) -> Result<Option<u64>, String> {
    let mut settings = crate::ssh::options::Settings::default();
    let is_it = |raw: &str| {
        let name = raw.trim_start().split(|c: char| c == '=' || c.is_whitespace()).next();
        name.is_some_and(|name| name.eq_ignore_ascii_case("ConnectTimeout"))
    };
    for list in [&mut ssh.options, &mut ssh.long_options] {
        for raw in list.iter().filter(|raw| is_it(raw)) {
            settings.apply(raw)?;
        }
        list.retain(|raw| !is_it(raw));
    }
    Ok(settings.connect_timeout)
}

/// Whether a flag of the connection was given: each field of `SshArgs` but
/// the positionals, `-v`, `-q`, and the flags that mux reads itself.
pub(super) fn connection_flags(ssh: &SshArgs) -> bool {
    let mut given = ssh.clone();
    given.destination = None;
    given.command.clear();
    given.verbose = 0;
    given.quiet = 0;
    given.local_forwards.clear();
    given.dynamic_forwards.clear();
    given.remote_forwards.clear();
    given.tty = 0;
    given.stdin_null = false;
    given != SshArgs::default()
}
