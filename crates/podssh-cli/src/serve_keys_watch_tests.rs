use std::time::{Duration, Instant, SystemTime};

use podssh_ssh::server::{Control, Keys};

use super::*;

fn line(name: &str) -> (podssh_ssh::russh::keys::PrivateKey, String) {
    let key = podssh_ssh::keygen::generate(podssh_ssh::keygen::KeyKind::Ed25519, name).unwrap();
    let text = key.public_key().to_openssh().unwrap();
    (key, text)
}

fn scratch() -> std::path::PathBuf {
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().subsec_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-keys-watch-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The file's time moved ahead, as a write a second later would, whatever
/// the file system's clock grain.
fn touch(file: &std::path::Path, ahead: u64) {
    let f = std::fs::OpenOptions::new().write(true).open(file).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(ahead)).unwrap();
}

#[test]
fn a_read_is_due_only_for_a_changed_file_and_a_second_after_the_last_look() {
    let dir = scratch();
    let file = dir.join("authorized_keys");
    std::fs::write(&file, "").unwrap();
    let watch = Watch::new(vec![file.clone()]);
    let start = Instant::now();
    // (what happens to the file, seconds after the start, a read is due)
    let table: [(Option<u64>, u64, bool); 5] = [
        (None, 2, false),     // not changed: not read
        (Some(10), 4, true),  // changed: read
        (Some(20), 4, false), // changed again, but the last look is not a second old
        (None, 6, true),      // that change is read once a second has passed
        (None, 8, false),     // nothing new
    ];
    for (change, at, due) in table {
        if let Some(ahead) = change {
            touch(&file, ahead);
        }
        assert_eq!(watch.due(start + Duration::from_secs(at)), due, "{change:?} at {at}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_key_added_after_the_start_logs_in_and_a_file_that_did_not_change_is_not_read_again() {
    let dir = scratch();
    let file = dir.join("authorized_keys");
    let ((_, one_line), (two, two_line)) = (line("one"), line("two"));
    crate::ssh::private_test_file::write(&file, &format!("{one_line}\n"));
    let sources = Sources::of(&[], &[file.display().to_string()], None).unwrap();
    let keys = watched(Keys::new(sources.read(&mut Vec::new()).unwrap()), &sources);
    assert!(keys.rereads());
    let (control, said) = (Control::new(), |_: &str| {});
    assert!(!keys.refresh(&control, false, &said), "no change, no read");
    std::fs::write(&file, format!("{one_line}\n{two_line}\n")).unwrap();
    touch(&file, 30);
    assert!(!keys.allows(two.public_key()));
    // The look of the refusal above is under a second old: a second later.
    std::thread::sleep(EVERY + Duration::from_millis(50));
    assert!(keys.refresh(&control, false, &said), "the changed file is read");
    assert!(keys.allows(two.public_key()));
    std::thread::sleep(EVERY + Duration::from_millis(50));
    assert!(!keys.refresh(&control, false, &said), "the same file is not read twice");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn keys_that_come_from_no_file_read_nothing_again() {
    let (_, text) = line("one");
    let sources = Sources::of(&[text], &[], None).unwrap();
    let keys = watched(Keys::new(sources.read(&mut Vec::new()).unwrap()), &sources);
    assert!(!keys.rereads());
}
