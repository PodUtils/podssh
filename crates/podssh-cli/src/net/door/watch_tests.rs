//! The thread of the door goes on after a fault, and holds no lock while a
//! file does not answer.

use super::*;

#[cfg(unix)]
type Hook = Box<dyn FnOnce() + Send>;
/// What runs as the file of this path is read, once.
#[cfg(unix)]
static HOOK: Mutex<Option<(std::path::PathBuf, Hook)>> = Mutex::new(None);

#[cfg(unix)]
pub(crate) fn hook(path: &Path) {
    let ours = {
        let mut hook = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
        if hook.as_ref().is_some_and(|(at, _)| at == path) {
            hook.take()
        } else {
            None
        }
    };
    if let Some((_, hook)) = ours {
        hook();
    }
}

#[test]
fn a_look_that_panics_ends_no_thread_and_is_said_once() {
    let (mut told, said) = (false, std::cell::RefCell::new(Vec::new()));
    let say = |line: &str| said.borrow_mut().push(line.to_string());
    for _ in 0..3 {
        assert!(unharmed(|| panic!("of a look"), &mut told, &say), "the open sessions are asked");
    }
    assert!(!unharmed(|| false, &mut told, &say));
    assert_eq!(said.borrow().len(), 1);
}

#[test]
fn a_look_that_takes_long_is_said_once_until_one_is_quick_again() {
    let (mut slow, start) = (Slow::default(), Instant::now());
    let reads = || Some((start, "/net/allow".to_string()));
    let at = |s: u64| start + Duration::from_secs(s);
    assert_eq!(slow.line(reads(), at(29)), None);
    let line = slow.line(reads(), at(31)).expect("a line");
    assert!(line.contains("/net/allow does not answer for 30 s") && !line.contains('\n'), "{line}");
    assert_eq!(slow.line(reads(), at(300)), None, "said once");
    assert_eq!(slow.line(None, at(301)), None);
    assert!(slow.line(reads(), at(302)).is_some());
}

/// A file of a dead share, whose read waits: each kind of list is read while no lock is held, so that a session is still
/// answered.
#[cfg(unix)]
#[test]
fn a_file_that_does_not_answer_holds_no_session() {
    let dir = std::env::temp_dir().join(format!("podssh-door-dead-{}", std::process::id()));
    podssh_relay::cache::private_dir(&dir).unwrap();
    for kind in ["allow", "revoked"] {
        let path = dir.join(kind);
        std::fs::write(&path, "# none\n").unwrap();
        // A place of its own: the thread of this process does not look at it
        // before the test does.
        let mut one = lists();
        match kind {
            "allow" => one.allows.push(List::new(path.clone(), None)),
            _ => one.revoked.push(List::new(path.clone(), None)),
        }
        drop(one);
        // The read of a list waits in this hook, as for a share.
        let (reached, waits) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        let hook: Hook = Box::new(move || {
            reached.0.send(()).unwrap();
            let _ = waits.1.recv();
        });
        *HOOK.lock().unwrap() = Some((path.clone(), hook));
        let looks = std::thread::spawn(look);
        reached.1.recv_timeout(Duration::from_secs(20)).expect("the look reads the file");
        let free = super::super::lists::LISTS.try_lock().is_ok() || {
            // Another test can hold it for a moment.
            std::thread::sleep(Duration::from_millis(200));
            super::super::lists::LISTS.try_lock().is_ok()
        };
        drop(waits.0);
        let _ = looks.join();
        assert!(free, "{kind}: the lock was held while the file was read");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
