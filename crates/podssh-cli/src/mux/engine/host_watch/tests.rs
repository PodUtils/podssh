use std::cell::{Cell, RefCell};

use super::*;

fn seen(wall: u64, timer: Instant, routes: &str, own: &[&str]) -> Seen {
    Seen {
        wall: SystemTime::UNIX_EPOCH + Duration::from_secs(wall),
        timer,
        asleep: Some(Duration::ZERO),
        routes: Some(routes.into()),
        addresses: own.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn a_new_route_an_address_and_a_sleep_are_changes_and_a_lost_one_is_none() {
    let start = Instant::now();
    let after = |wall: u64, timer: u64, routes: &str, own: &[&str]| {
        seen(wall, start + Duration::from_secs(timer), routes, own)
    };
    let before = after(0, 0, "a", &["x", "y"]);
    for (now, want) in [
        (after(2, 2, "a", &["x", "y"]), false),
        (after(2, 2, "b", &["x", "y"]), true),
        (after(2, 2, "", &[]), false),
        (after(2, 2, "a", &["x"]), false),
        (after(2, 2, "a", &["x", "z"]), true),
        (after(3600, 2, "a", &["x", "y"]), true),
        (after(6, 2, "a", &["x", "y"]), false),
        (Seen { asleep: Some(Duration::from_secs(3)), ..after(5, 5, "a", &["x", "y"]) }, true),
        (Seen { asleep: Some(Duration::from_millis(20)), ..after(2, 2, "a", &["x", "y"]) }, false),
        (Seen { asleep: None, ..after(2, 2, "a", &["x", "y"]) }, false),
    ] {
        assert_eq!(now.differs(&before), want, "{:?} {:?} {:?}", now.routes, now.addresses, now.asleep);
    }
    assert!(after(4, 4, "a", &["x"]).differs(&after(2, 2, "", &[])), "the route is back");
}

/// The moments at which a watch over a host with `routes` calls, in
/// milliseconds, while `during` runs.
async fn called(routes: &RefCell<String>, heard: &Heard, during: impl Future<Output = ()>) -> Vec<u128> {
    let (start, calls) = (Instant::now(), RefCell::new(Vec::new()));
    // The wall clock goes with the timer's: only what is told changes here.
    let look = |_: Option<&Seen>| seen(0, start, &routes.borrow(), &[]);
    let watch = watch(heard, look, || calls.borrow_mut().push(start.elapsed().as_millis()));
    tokio::select! {
        never = watch => match never {},
        () = during => {}
    }
    calls.into_inner()
}

async fn wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

/// The word of the system brings the look at once; with none, the look every
/// two seconds sees the same change.
#[tokio::test(start_paused = true)]
async fn a_notice_is_quicker_than_the_look_and_is_not_needed() {
    let (heard, routes) = (Heard::new(), RefCell::new(String::from("a")));
    let woke = called(&routes, &heard, async {
        wait(100).await;
        heard.woke();
        wait(5000).await;
    });
    assert_eq!(woke.await, [100], "a sleep is told once, and at once");

    let told = called(&routes, &heard, async {
        wait(100).await;
        *routes.borrow_mut() = "b".into();
        heard.network(false);
        wait(5000).await;
    });
    assert_eq!(told.await, [400], "once the change has settled");

    let untold = called(&routes, &heard, async {
        wait(100).await;
        *routes.borrow_mut() = "c".into();
        wait(5000).await;
    });
    assert_eq!(untold.await, [2000]);
}

/// Another network with the same gateway: the route went and came between two
/// looks, and is equal. What changes nothing is no event.
#[tokio::test(start_paused = true)]
async fn an_equal_route_that_came_anew_is_a_change_and_a_notice_of_nothing_is_none() {
    let (heard, routes) = (Heard::new(), RefCell::new(String::from("a")));
    let anew = called(&routes, &heard, async {
        wait(100).await;
        heard.network(false);
        heard.network(true);
        wait(5000).await;
    });
    assert_eq!(anew.await, [400]);

    let nothing = called(&routes, &heard, async {
        for _ in 0..50 {
            wait(100).await;
            heard.network(false);
        }
    });
    assert_eq!(nothing.await, [0u128; 0]);

    // It came, and is not in the table yet: it counts once it is.
    let heard = Heard::new();
    *routes.borrow_mut() = String::new();
    let later = called(&routes, &heard, async {
        wait(100).await;
        heard.network(true);
        wait(500).await;
        *routes.borrow_mut() = "a".into();
        wait(5000).await;
    });
    assert_eq!(later.await, [2400]);
}

/// A process that stood still, as one that was stopped or that the system
/// froze, finds its look late.
#[tokio::test(start_paused = true)]
async fn a_look_that_comes_late_is_a_change() {
    let (heard, calls, start) = (Heard::new(), Cell::new(0), Instant::now());
    let watch = watch(&heard, |_| seen(0, start, "a", &[]), || calls.set(calls.get() + 1));
    tokio::pin!(watch);
    // It is not polled while the time passes, as in a process that is stopped.
    assert!(futures_util::poll!(watch.as_mut()).is_pending());
    tokio::time::advance(Duration::from_secs(8 * 3600)).await;
    assert!(futures_util::poll!(watch.as_mut()).is_pending());
    assert_eq!(calls.get(), 1);
    tokio::time::advance(EVERY).await;
    assert!(futures_util::poll!(watch.as_mut()).is_pending());
    assert_eq!(calls.get(), 1);
}

/// The host's own tables are read here too: what they hold is not known, but
/// a look that finds nothing new is no change.
#[tokio::test]
async fn two_looks_at_this_host_do_not_differ() {
    let first = Seen::now(None);
    let second = Seen::now(Some(&first));
    assert_eq!(first.routes.is_some(), cfg!(any(target_os = "linux", windows)));
    assert!(!second.differs(&first), "{:?} {:?}", first.routes, second.routes);
}
