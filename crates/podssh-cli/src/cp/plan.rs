//! What a `cp` command line asks for: which way the bytes go, the server, and
//! each source. Each refusal here is a usage error, before anything connects.

use super::operand::{parse, Operand, Remote};
use super::pipe::Shape;
use super::tree::Tree;

/// Which way the bytes go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// From this host to the server.
    Up,
    /// From the server to this host.
    Down,
    /// From one server to another, or within one, through this host.
    Across,
}

/// One copy command, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub direction: Direction,
    /// The sources, in order: local paths for `Up`, remote ones else.
    pub sources: Vec<Operand>,
    /// The destination.
    pub destination: Operand,
    /// The requests in flight and their size, on the SFTP road (T-140), and
    /// the tasks of one file (T-141).
    pub shape: Shape,
    /// `-r`: each source that is a directory goes with what it holds
    /// (T-143).
    pub tree: Option<Tree>,
    /// `--dry-run`, with or without `-r` (T-1128): each action said, and
    /// nothing changed.
    pub dry_run: bool,
}

impl Plan {
    /// The server of a copy up or down: the one that each remote operand
    /// names.
    pub fn server(&self) -> Option<&Remote> {
        match (&self.destination, self.sources.first()) {
            (Operand::Remote(r), _) => Some(r),
            (_, Some(Operand::Remote(r))) => Some(r),
            _ => None,
        }
    }
}

/// Read `paths` (SRC... DST); `windows` makes a drive letter local.
pub fn plan(paths: &[String], windows: bool) -> Result<Plan, String> {
    if paths.len() < 2 {
        return Err("give a source and a destination: SRC... DST, one of them [user@]host:path".into());
    }
    let mut operands = Vec::with_capacity(paths.len());
    for path in paths {
        operands.push(parse(path, windows)?);
    }
    let destination = operands.pop().expect("two operands at least");
    let mut sources = operands;
    // `host:` as a source is the login directory, as it is as a
    // destination: SFTP has no name "" to stat (T-1128).
    for source in &mut sources {
        if let Operand::Remote(remote) = source {
            if remote.path.is_empty() {
                remote.path = ".".into();
            }
        }
    }
    let remote_sources = sources.iter().filter(|o| matches!(o, Operand::Remote(_))).count();
    if remote_sources != 0 && remote_sources != sources.len() {
        return Err("give the sources from one side: each local, or each [user@]host:path".into());
    }
    let direction = match (remote_sources > 0, &destination) {
        (false, Operand::Local(_)) => {
            return Err("both sides are local paths; one side must be a server, [user@]host:path".into())
        }
        (false, Operand::Remote(_)) => Direction::Up,
        (true, Operand::Local(_)) => Direction::Down,
        (true, Operand::Remote(_)) => Direction::Across,
    };
    // One connection at a time: the remote sources come from one server.
    let mut servers = sources.iter().filter_map(|o| match o {
        Operand::Remote(r) => Some(r),
        Operand::Local(_) => None,
    });
    if let Some(first) = servers.next() {
        if servers.any(|r| !r.same_server(first)) {
            return Err("the remote sources name more than one server; give one server at a time".into());
        }
    }
    if direction == Direction::Across && sources.len() > 1 {
        return Err("a copy from server to server takes one source at a time".into());
    }
    Ok(Plan { direction, sources, destination, shape: Shape::default(), tree: None, dry_run: false })
}

/// `-P PORT` of `cp`, `mv` and `scp`, read before anything connects: its
/// refusal names `-P`, as `-p` is `--preserve` in these verbs (T-1128).
pub fn port_refusal(port: Option<&str>) -> Option<String> {
    let port = port?;
    crate::ssh::options::parse_port(port).is_none().then(|| format!("-P {port}: not a port"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(words: &[&str]) -> Result<Plan, String> {
        plan(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>(), false)
    }

    #[test]
    fn up_down_and_across() {
        assert_eq!(p(&["a", "h:b"]).map(|p| p.direction), Ok(Direction::Up));
        assert_eq!(p(&["a", "c", "h:dir/"]).map(|p| p.direction), Ok(Direction::Up));
        assert_eq!(p(&["h:a", "."]).map(|p| p.direction), Ok(Direction::Down));
        assert_eq!(p(&["h:a", "h:b", "."]).map(|p| p.direction), Ok(Direction::Down));
        assert_eq!(p(&["h:a", "g:b"]).map(|p| p.direction), Ok(Direction::Across));
        assert_eq!(p(&["a", "u@h:b"]).ok().and_then(|p| p.server().map(|r| r.destination())), Some("u@h".into()));
    }

    #[test]
    fn each_refusal_is_a_usage_error() {
        for words in [
            &[][..],
            &["a"][..],
            &["a", "b"][..],
            &["a", "h:b", "c"][..],
            &["h:a", "b", "c"][..],
            &["h:a", "g:b", "."][..],
            &["h:a", "h:b", "g:c"][..],
            &["u@:a", "b"][..],
        ] {
            assert!(p(words).is_err(), "{words:?} must be refused");
        }
    }

    /// `host:` is the login directory as a source too (T-1128); a
    /// destination keeps its empty path, which its copy reads already.
    #[test]
    fn an_empty_remote_source_is_the_login_directory() {
        let path = |words: &[&str]| -> (Vec<String>, String) {
            let plan = p(words).unwrap();
            let paths = plan.sources.iter().map(|s| match s {
                Operand::Remote(r) => r.path.clone(),
                Operand::Local(l) => l.clone(),
            });
            let dest = match plan.destination {
                Operand::Remote(r) => r.path,
                Operand::Local(l) => l,
            };
            (paths.collect(), dest)
        };
        assert_eq!(path(&["h:", "dl"]), (vec![".".to_string()], "dl".to_string()));
        assert_eq!(path(&["u@h:", "g:x"]), (vec![".".to_string()], "x".to_string()));
        assert_eq!(path(&["a", "h:"]), (vec!["a".to_string()], String::new()));
        assert_eq!(path(&["h:/srv/a", "."]), (vec!["/srv/a".to_string()], ".".to_string()));
    }

    /// One table: each `-P` that is no port is refused with `-P` in its
    /// words; a port, and no `-P`, are not.
    #[test]
    fn a_port_that_is_none_names_capital_p() {
        for (given, refused) in [
            (Some("0"), true),
            (Some("70000"), true),
            (Some("x"), true),
            (Some(""), true),
            (Some("22"), false),
            (Some("65535"), false),
            (None, false),
        ] {
            let got = port_refusal(given);
            assert_eq!(got.is_some(), refused, "{given:?}: {got:?}");
            if let Some(why) = got {
                assert!(why.starts_with("-P ") && why.ends_with(": not a port"), "{why}");
            }
        }
    }
}
