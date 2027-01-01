//! The parts of a home with no process of their own; the life of the
//! processes is in `tests/mux_home.rs`.

use std::path::PathBuf;
use std::time::Duration;

#[cfg(unix)]
use super::place::Who;
use super::place::{key, Home};
use super::slots::{Slots, MOST};

/// An empty directory of this test.
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("podssh-home-{name}-{:08x}", rand::random::<u32>()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Two names have two keys, also where a file system folds the case, and a
/// key is a plain file name.
#[test]
fn each_name_has_a_file_name_of_its_own() {
    let names = ["box1", "Box1", "box 1", "b\u{f6}x", "../x", "con", "a/b", "a:b", &"x".repeat(64), "@"];
    let mut keys: Vec<String> = names.iter().map(|n| key(n).to_lowercase()).collect();
    for key in &keys {
        assert!(key.len() <= 49, "{key}");
        assert!(key.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-+".contains(&b)), "{key}");
    }
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), if cfg!(windows) { names.len() - 1 } else { names.len() });
    assert_eq!(key("box1"), "box1");
}

/// The address of a socket fits its place also in a deep home, and two homes
/// have two.
#[cfg(unix)]
#[test]
fn an_address_is_short_and_of_one_home() {
    // Not the temporary directory, whose own name is long on macOS.
    let base = std::path::PathBuf::from(format!("/tmp/pma-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let deep = base.join("d".repeat(90));
    let (near, far) = (Home::open(&base, true).unwrap(), Home::open(&deep, true).unwrap());
    for home in [&near, &far] {
        for who in [Who::Guard, Who::Machine("box1"), Who::Machine(&"x".repeat(64))] {
            let address = home.address(who);
            assert!(address.as_os_str().len() + 9 < crate::pipe::unix::SUN_PATH, "{}", address.display());
        }
    }
    assert!(near.address(Who::Guard).starts_with(&near.dir));
    assert!(!far.address(Who::Guard).starts_with(&far.dir));
    assert_ne!(near.short(), far.short());
    // Another spelling of one directory is the same home.
    assert_eq!(Home::open(&base.join("m/.."), false).unwrap(), near);
    let _ = std::fs::remove_dir_all(&base);
}

/// Four tickets and no fifth; the fifth waits, says so once, and gets the
/// first place that is given back.
#[tokio::test]
async fn four_dials_at_once_and_the_fifth_waits() {
    let dir = scratch("slots");
    let slots = Slots::of(&Home::open(&dir, true).unwrap().dir);
    let mut held: Vec<_> = (0..MOST).map(|_| slots.try_take().expect("a free place")).collect();
    assert!(slots.try_take().is_none());
    let mut queued = 0;
    let mut waiting = Box::pin(slots.take(|| queued += 1));
    assert!(tokio::time::timeout(Duration::from_millis(200), &mut waiting).await.is_err());
    held.pop();
    tokio::time::timeout(Duration::from_secs(5), waiting).await.expect("the place that was given back");
    assert_eq!(queued, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A guard spawned before stop may first get CPU after stop has returned.
#[tokio::test]
async fn a_late_guard_obeys_the_stop_mark() {
    let dir = scratch("late-guard");
    let home = Home::open(&dir, true).unwrap();
    super::client::stop(&home, &[]).await.unwrap();
    let published = async {
        while !home.guard_serves() {
            tokio::task::yield_now().await;
        }
    };
    let code = tokio::select! {
        biased;
        code = super::guard::run(home.clone()) => Some(code),
        () = published => None,
        () = tokio::time::sleep(Duration::from_secs(5)) => panic!("guard startup stalled"),
    };
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(code, Some(69), "a late guard published its socket");
}
