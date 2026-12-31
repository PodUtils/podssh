//! The proof that no list changed, and the line of what ended. The rule
//! itself is tried with the state of a real older binary, in a run.

use std::time::Duration;

use super::*;

/// A file that changed after the start, one that is not there, and a start
/// or a list that nobody knows, are no proof; a time that a person set on
/// the file is none either.
#[test]
fn no_list_changed_only_where_each_file_is_older_than_the_process() {
    let dir = std::env::temp_dir().join(format!("podssh-door-older-{}", std::process::id()));
    podssh_relay::cache::private_dir(&dir).unwrap();
    let path = dir.join("allow");
    std::fs::write(&path, "x").unwrap();
    let (old, soon) = (SystemTime::now() - Duration::from_secs(60), SystemTime::now() + Duration::from_secs(60));
    let files = [path.clone()];
    assert_eq!(unchanged(Some(&files), Some(soon)), cfg!(unix));
    assert!(!unchanged(Some(&files), Some(old)));
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(old - Duration::from_secs(60)).unwrap();
    assert!(!unchanged(Some(&files), Some(old)), "a copy that keeps the time of its source");
    assert!(!unchanged(Some(&files), None) && !unchanged(None, Some(soon)));
    assert!(!unchanged(Some(&[path.clone(), dir.join("gone")]), Some(soon)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(target_os = "linux")]
#[test]
fn the_start_of_this_process_is_a_moment_ago() {
    let ago = SystemTime::now().duration_since(started().expect("a start")).expect("in the past");
    assert!(ago < Duration::from_secs(3_600), "{ago:?}");
}

#[test]
fn the_node_says_one_line_with_the_count() {
    let ended = Ended::default();
    assert_eq!(ended.line(), None);
    let key = |seed: u8| podssh_relay::identity::Identity::from_seed(&[seed; 32]).public();
    ended.put(key(1), "the owner removed it".into());
    ended.put(key(2), "no list names it".into());
    let line = ended.line().unwrap();
    assert!(line.starts_with("ended 2 sessions of the binary before this one") && !line.contains('\n'), "{line}");
    assert!(line.contains(&format!("{}: no list names it", key(2))), "{line}");
}

/// What a moved session can have asked, by its target's address: the routes to
/// a Unix socket, which has none, come first; a name is matched by its port,
/// so the exit is asked too; a node whose targets do not fit gives each.
#[test]
fn a_moved_session_is_asked_for_what_it_can_have_asked() {
    let route = |name: Option<&str>, host: &str, port| Route { name: name.map(Into::into), host: host.into(), port };
    let tcp = [route(None, "127.0.0.1", 22), route(Some("db"), "db.internal", 5432), route(Some("v6"), "::1", 22)];
    let to = |text: &str| Some(text.parse::<SocketAddr>().unwrap());
    let named = |name: &str| Ask::Route(name.into());
    let out = |host: &str, port| Ask::Exit { host: host.into(), port };
    let unix = ["web".to_string(), "log".to_string()];
    let each = vec![Ask::Target, named("db"), named("v6")];
    type Row<'a> = (&'a [Route], &'a [String], bool, Option<SocketAddr>, Vec<Ask>);
    let table: Vec<Row> = vec![
        (&tcp, &[], false, to("127.0.0.1:22"), vec![Ask::Target]),
        (&tcp, &[], false, to("[::ffff:127.0.0.1]:22"), vec![Ask::Target]),
        (&tcp, &[], true, to("127.0.0.1:22"), vec![Ask::Target]),
        (&tcp, &[], false, to("10.0.0.9:5432"), vec![named("db")]),
        (&tcp, &[], true, to("10.0.0.9:5432"), vec![named("db"), out("10.0.0.9", 5432)]),
        (&tcp, &[], true, to("203.0.113.7:443"), vec![out("203.0.113.7", 443)]),
        (&tcp, &unix, false, None, [vec![named("web"), named("log")], each.clone()].concat()),
        (&tcp, &unix, false, to("203.0.113.7:443"), each),
        (&[], &unix, false, None, vec![named("web"), named("log")]),
        (&[], &[], false, None, vec![Ask::Target]),
    ];
    for (targets, unix, exit, to, want) in table {
        assert_eq!(asks_of(targets, unix, exit, to), want, "{to:?}, exit {exit}, {} unix", unix.len());
    }
}

/// Each road says its targets before its keeper takes the sessions.
#[test]
fn each_road_says_its_targets_before_it_takes_the_sessions() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    // Their caller made the routes (`node_derp`, `node`); serve's do not move.
    let by_caller = ["node_derp_roads.rs", "node_transit.rs", "node_serve.rs"];
    let mut read = 0;
    for entry in std::fs::read_dir(src).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("node") || !name.ends_with(".rs") || by_caller.contains(&name.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).unwrap();
        let Some(keeper) = text.find("channel_keeper(") else { continue };
        read += 1;
        let says = ["routes_of(", "older::serves("].iter().filter_map(|call| text.find(call)).min();
        assert!(says.is_some_and(|says| says < keeper), "{name} takes the sessions before it says its targets");
    }
    assert!(read >= 10, "{read} roads read");
}
