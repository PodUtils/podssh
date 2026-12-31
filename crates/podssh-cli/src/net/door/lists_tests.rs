//! What a look takes as the last good list.

use podssh_relay::identity::Identity;

use super::*;

fn list(seeds: &[u8]) -> Keys {
    let line = |seed: &u8| format!("{}\n", Identity::from_seed(&[*seed; 32]).public());
    let text: String = seeds.iter().map(line).collect();
    Plain { list: Allowlist::parse(&text), text, at: None }
}

/// A list with no signature takes the place of the last once its file stood
/// still for [`SETTLE`], from the last change on; each shorter state of it, a
/// part of a copy too, ends nobody.
#[test]
fn an_unsigned_list_counts_once_its_file_stood_still() {
    let start = Instant::now();
    let mut kept = List::new((), Some(list(&[1, 2])));
    let mut look = |got: Keys, s: u64| kept.looked(Ok(Some(got)), "allow", start + Duration::from_secs(s)).0;
    assert!(!look(list(&[1, 2]), 0), "the same");
    assert!(!look(list(&[1]), 2), "a copy holds a part");
    assert!(!look(list(&[1]), 10), "and rests");
    assert!(!look(list(&[1, 3]), 11), "and goes on: the time starts anew");
    assert!(!look(list(&[1, 3]), 13) && !look(list(&[1, 3]), 20));
    let touched = || Keys { at: Some(SystemTime::UNIX_EPOCH), ..list(&[1, 3]) };
    assert!(!look(touched(), 21) && !look(touched(), 30), "somebody writes the same again");
    assert!(look(touched(), 31), "it stood still for 10 s");
    assert!(!look(touched(), 40), "one change is one");
    assert!(!look(list(&[1]), 50));
    assert!(look(list(&[1, 3]), 52), "a session can have come in by the reading that went away");
    assert!(!look(list(&[1, 3]), 90));
}

/// A list that a tool writes again each few seconds never stands still, and
/// counts all the same.
#[test]
fn a_list_that_is_written_again_and_again_counts_after_a_minute() {
    let (start, mut kept) = (Instant::now(), List::new((), Some(list(&[1, 2]))));
    let mut look = |s: u64| {
        let got = Keys { at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(s)), ..list(&[1]) };
        kept.looked(Ok(Some(got)), "allow", start + Duration::from_secs(s)).0
    };
    assert!((0..60).step_by(4).all(|s| !look(s)));
    assert!(look(60));
}

/// A file that is gone, or empty, or does not read, keeps the last good list,
/// says so once, at its second look, and says when it is good again. What it
/// held before the fault starts its time anew.
#[test]
fn a_fault_keeps_the_last_good_list_and_is_said_once() {
    let mut kept = List::new((), Some(list(&[1])));
    let start = Instant::now();
    let at = |s: u64| start + Duration::from_secs(s);
    let fault = || Err("Permission denied".to_string());
    assert_eq!(kept.looked(fault(), "allow", at(0)), (false, None), "one moment");
    let (ask, line) = kept.looked(Ok(None), "allow", at(60));
    let line = line.expect("the second look says it");
    assert!(!ask && line.contains("allow is no good list now: it is gone"), "{line}");
    assert!(line.contains("the open sessions go on") && !line.contains('\n'), "{line}");
    assert!(line.contains("no new session comes in by a key of it until this one is right"), "{line}");
    assert_eq!(kept.looked(fault(), "allow", at(62)), (false, None), "said once");
    assert!(kept.last.as_ref().unwrap().same(&list(&[1])));
    assert_eq!(kept.looked(Ok(Some(list(&[1]))), "allow", at(64)), (false, Some("allow is read again".into())));
    assert!(!kept.looked(Ok(Some(list(&[2]))), "allow", at(70)).0);
    assert!(!kept.looked(fault(), "allow", at(79)).0 && !kept.looked(Ok(Some(list(&[2]))), "allow", at(81)).0);
    assert!(kept.looked(Ok(Some(list(&[2]))), "allow", at(89)).0);
    // A list that never read has no open session to keep.
    let mut none: List<(), Keys> = List::new((), None);
    assert_eq!([(); 3].map(|()| none.looked(fault(), "allow", at(0))), [(false, None), (false, None), (false, None)]);
}

/// The line says what holds for each kind of list: a grant for the serials,
/// the net's members for its document.
#[test]
fn the_line_of_a_fault_says_what_holds_for_its_list() {
    let mut serials: List<(), Serials> = List::new((), None);
    serials.last = Some(Arc::new(Plain { text: String::new(), at: None, list: Revoked::default() }));
    let now = Instant::now();
    let _ = serials.looked(Ok(None), "revoked", now);
    let line = serials.looked(Ok(None), "revoked", now).1.expect("a line");
    assert!(line.contains("this node takes no grant") && !line.contains("nobody new"), "{line}");
    assert_eq!(<Held as Same>::UNTIL, "nobody new comes in by the net");
}

/// An allowlist with nothing in it is a fault; one of a comment alone is the
/// word that nobody comes in. An empty file of serials revokes none.
#[test]
fn an_empty_allowlist_is_no_list() {
    let dir = std::env::temp_dir().join(format!("podssh-door-empty-{}", std::process::id()));
    cache::private_dir(&dir).unwrap();
    let path = dir.join("allow");
    let read = |text: &str| {
        let _ = std::fs::remove_file(&path);
        cache::create_private(&path, text.as_bytes()).unwrap();
        (keys(&path).map(|keys| keys.map(|keys| keys.list.len())), serials(&path).is_ok_and(|list| list.is_some()))
    };
    for empty in ["", " \n\n"] {
        let (keys, serials) = read(empty);
        assert!(keys.is_err_and(|why| why.contains("a line with # alone lets nobody in")) && serials, "{empty:?}");
    }
    assert_eq!(read("# nobody\n"), (Ok(Some(0)), true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A key of each reading since the last good one is on the list while no
/// change settled, as a session can have come in by it.
#[test]
fn a_key_of_each_newer_reading_stays_while_none_settles() {
    let dir = std::env::temp_dir().join(format!("podssh-door-lists-{}", std::process::id()));
    cache::private_dir(&dir).unwrap();
    let path = dir.join("allow");
    let key = |seed: u8| Identity::from_seed(&[seed; 32]).public();
    // No watch here, whose thread would settle it.
    lists().allows.push(List::new(path.clone(), Some(list(&[1]))));
    for seeds in [&[2u8][..], &[4]] {
        let _ = std::fs::remove_file(&path);
        cache::create_private(&path, list(seeds).text.as_bytes()).unwrap();
        saw_allow(&path);
    }
    let asks = |seed| allows(&path, &key(seed), &Ask::Target).expect("a list");
    assert_eq!((asks(1), asks(2), asks(4)), (Ok(()), Ok(()), Ok(())));
    assert!(asks(3).unwrap_err().contains("it is not in"));
    assert!(allows(&path, &key(1), &Ask::Route("web".into())).unwrap().unwrap_err().contains("the route web"));
    assert!(allows(&dir.join("other"), &key(1), &Ask::Target).is_none(), "never read");
    let _ = std::fs::remove_dir_all(&dir);
}
