use super::*;
use crate::mux::engine::link::Place as _;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("podssh-dials-{name}-{:016x}", rand::random::<u64>()));
    podssh_relay::cache::private_dir(&dir).unwrap();
    podssh_relay::cache::private_dir(&dir.join("run")).unwrap();
    dir
}

fn toward(server: Option<&str>, through: Option<&str>) -> Toward {
    Toward { server: server.map(String::from), through: through.map(String::from) }
}

/// The places that are there now for one dial after another.
fn all(dials: &Arc<Dials>, toward: impl Fn(usize) -> Toward, hurry: bool) -> Vec<Ticket> {
    (0..100).map_while(|n| dials.try_take(0, &toward(n), hurry)).collect()
}

/// Where a dial goes, `--dials`, whether a command waits, and the places wanted.
type Row<'a> = (&'a dyn Fn(usize) -> Toward, Option<u32>, bool, usize);

/// The three limits: toward one server, through one helper, and in all; and
/// what `--dials` makes of them.
#[test]
fn one_server_gets_four_dials_and_many_servers_do_not_wait_for_each_other() {
    let dir = scratch("limits");
    let one = |_| toward(Some("a:22"), None);
    let many = |n: usize| toward(Some(&format!("{n}:22")), None);
    let helper = |_| toward(None, Some("program"));
    let relay = |_| toward(Some("a:22"), Some("relay"));
    #[rustfmt::skip]
    let rows: [Row<'_>; 12] = [
        (&one, None, false, 4), (&one, None, true, 4), (&one, Some(20), false, 4), (&one, Some(2), true, 2),
        (&many, None, false, 32), (&many, Some(10), false, 10), (&many, Some(40), true, 40),
        (&helper, None, false, 4), (&helper, None, true, 32), (&helper, Some(30), false, 30), (&helper, Some(1), true, 1),
        (&relay, None, true, 4),
    ];
    for (n, (toward, given, hurry, want)) in rows.into_iter().enumerate() {
        let dials = Dials::of(&dir, given);
        let held = all(&dials, toward, hurry);
        assert_eq!(held.len(), want, "row {n}");
        drop(held);
        assert_eq!(all(&dials, toward, hurry).len(), want, "row {n}, after each place was given back");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Another process of the home has places of the same server.
#[test]
fn two_processes_share_the_places_of_a_server() {
    let dir = scratch("shared");
    let (here, there) = (Dials::of(&dir, None), Dials::of(&dir, None));
    let server = || toward(Some("a:22"), None);
    let mut mine: Vec<_> = (0..3).map(|_| here.try_take(0, &server(), false).unwrap()).collect();
    let _theirs = there.try_take(0, &server(), false).unwrap();
    assert!(there.try_take(0, &server(), false).is_none() && here.try_take(0, &server(), true).is_none());
    assert_eq!((here.lock().runs, there.lock().runs), (3, 1), "a dial that got no file is not counted");
    mine.pop();
    assert!(there.try_take(0, &server(), false).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Thirty machines behind one helper: 4 dials, then 12, then the rest. A
/// helper that takes no more gets less, and never under four.
#[test]
fn the_room_through_a_helper_grows_with_each_login_and_halves_with_each_failure() {
    let dir = scratch("grows");
    let dials = Dials::of(&dir, None);
    let helper = |_| toward(None, Some("program"));
    let mut rounds = Vec::new();
    for connected in [true, true, true, false, false, false, false] {
        let held = all(&dials, helper, false);
        rounds.push(held.len());
        // One failure in a round is enough to be careful.
        for (n, ticket) in held.into_iter().enumerate() {
            if connected || n == 0 {
                Box::new(ticket).ended(connected);
            }
        }
    }
    assert_eq!(rounds, [4, 12, 32, 32, 16, 8, 4]);
    assert_eq!(all(&dials, |_| toward(None, Some("other")), false).len(), MOST, "each helper has its own room");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A machine that a command waits for gets the next place, whoever waited
/// before it, and also where the wish comes while it waits.
#[tokio::test(start_paused = true)]
async fn a_waiting_command_goes_before_the_others() {
    let dir = scratch("hurry");
    let dials = Dials::of(&dir, Some(1));
    let first = dials.take(toward(None, Some("program")), Hurry::default()).await;
    let got = Arc::new(Mutex::new(Vec::new()));
    let wish = Hurry::default();
    for n in 0..20 {
        let (dials, got, hurry) = (dials.clone(), got.clone(), if n == 17 { wish.clone() } else { Hurry::default() });
        tokio::spawn(async move {
            let ticket = dials.take(toward(None, Some("program")), hurry).await;
            got.lock().unwrap().push(n);
            tokio::time::sleep(Duration::from_secs(5)).await;
            drop(ticket);
        });
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let _waits = wish.one();
    drop(first);
    tokio::time::sleep(Duration::from_secs(300)).await;
    let got = got.lock().unwrap().clone();
    assert_eq!((got.first(), got.len()), (Some(&17), 20), "{got:?}");
    assert!(dials.lock().waiters.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a dial that hangs gives back, and what its start alone holds: the
/// others through the helper, and those of the same server, go on. So many
/// that hang are let go, and the next one keeps its place.
#[test]
fn a_dial_that_hangs_holds_nobody_up_and_so_many_may_hang() {
    let dir = scratch("hangs");
    let dials = Dials::of(&dir, None);
    let helper = |_| toward(None, Some("program"));
    let mut started = Vec::new();
    for _ in 0..WIDEST / MOST {
        let mut four = all(&dials, helper, false);
        assert_eq!(four.len(), MOST, "after {} started", started.len());
        four.iter_mut().for_each(|ticket| ticket.started());
        started.extend(four);
    }
    assert!(all(&dials, helper, true).is_empty(), "no more run at once");
    started.iter_mut().for_each(|ticket| ticket.hangs());
    let state = dials.lock();
    assert_eq!((state.runs, state.hung), (WIDEST - HUNG, HUNG));
    drop(state);
    drop(started);
    let state = dials.lock();
    assert_eq!((state.runs, state.hung, state.helpers["program"].runs), (0, 0, 0));
    drop(state);

    let server = |_| toward(Some("a:22"), None);
    let mut four = all(&dials, server, false);
    four.iter_mut().for_each(|ticket| ticket.started());
    assert!(all(&dials, server, true).is_empty(), "a login that runs counts at its server to its end");
    four[0].hangs();
    assert_eq!(all(&dials, server, false).len(), 1);
    drop(four);
    assert!(dials.lock().servers.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A home whose files cannot be locked dials all the same.
#[test]
fn a_home_without_locks_dials() {
    let dir = scratch("none");
    std::fs::write(dir.join("run").join("dials"), b"a file in the place of the directory").unwrap();
    let dials = Dials::of(&dir, None);
    assert_eq!(all(&dials, |_| toward(Some("a:22"), None), false).len(), MOST);
    let _ = std::fs::remove_dir_all(&dir);
}
