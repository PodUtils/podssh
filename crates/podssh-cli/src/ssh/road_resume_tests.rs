//! A resume's race on a paused clock, with stand-in roads: the session's own
//! road cut and back again, and a transit relay that stands or does not.

use tokio::io::AsyncWriteExt;

use super::*;

/// One rule for each road: which are last fallbacks (GitHub #390), and
/// which of those join a resume: not a tunnel under a name of the node's,
/// where a process that does not know the session may answer.
#[test]
fn which_roads_are_the_last_fallbacks_and_which_know_the_session() {
    use Kind::*;
    // (road, a last fallback with the Piping Server road not asked for)
    let table = [
        (Iroh, false),
        (Pair, false),
        (Derp, false),
        (OpenTunnel, false),
        (Member, false),
        (Frp, false),
        (Tunnel, false),
        (Gsr, false),
        (Record("the iroh road of its record"), false),
        (Transit, true),
        (Piping, true),
        (Pinggy, true),
        (Croc, true),
        (ZeroTier, true),
        (Tox, true),
        (Ygg, true),
        (HyperDht, true),
        (Syncthing, true),
        (Onion, true),
        (Smee, true),
        (FileHost, true),
        (Serveo, true),
        (SshJ, true),
        (SshHttp(false, "localhost-run"), true),
        (SrvUs, true),
        (LocalTunnel, true),
        (Bore, true),
        (Bare, true),
    ];
    for (kind, last) in table {
        assert_eq!(kind.a_last_fallback(false), last, "{}", kind.name());
        let named = matches!(kind, Pinggy | Serveo | SshJ | SshHttp(..) | SrvUs | LocalTunnel | Bore | Bare);
        assert_eq!(kind.knows_the_session(), last && !named, "{}", kind.name());
    }
    // The Piping Server road that the user asked for is the session's own.
    assert!(!Piping.a_last_fallback(true));
}

/// An attempt that hangs ends at its bound with a line that says so; one
/// that answers keeps its answer.
#[tokio::test(start_paused = true)]
async fn an_attempt_of_a_resume_ends_at_its_bound() {
    for (bound, said) in [(RESUME_ATTEMPT, "no answer in 6 s"), (LAST_ATTEMPT, "no answer in 15 s")] {
        let hung: Going<'static> = Box::pin(std::future::pending());
        let why = bounded(hung, bound).await.err().unwrap_or_default();
        assert!(why.contains(said), "{why}");
    }
    let failed: Going<'static> = Box::pin(async { Err("refused".to_string()) });
    assert_eq!(bounded(failed, RESUME_ATTEMPT).await.err().as_deref(), Some("refused"));
}

/// The last fallbacks of a race start within the sweep's 30 s of the
/// first; one that would start after it sends nothing and says why.
#[tokio::test(start_paused = true)]
async fn no_last_fallback_starts_after_the_sweep_s_30_s() {
    let carried = Mutex::new(Carried::default());
    let slow: Going<'_> = Box::pin(async {
        tokio::time::sleep(Duration::from_secs(29)).await;
        Err("the first's own end".to_string())
    });
    assert_eq!(swept(&carried, slow).await.err().as_deref(), Some("the first's own end"));
    let second: Going<'_> = Box::pin(async { Err("the second ran".to_string()) });
    assert_eq!(swept(&carried, second).await.err().as_deref(), Some("the second ran"), "at 29 s");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let late: Going<'_> = Box::pin(async { Err("the late one ran".to_string()) });
    let why = swept(&carried, late).await.err().unwrap_or_default();
    assert!(why.starts_with("not tried: the last fallbacks had their 30 s"), "{why}");
}

const fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

/// The roads of a session whose link was lost at `lost`.
struct Net {
    lost: Instant,
    /// When its own road answers again, from the loss on.
    back: Option<Duration>,
    /// Until then a try is refused at once; else it hangs, as in a silent cut.
    refuses: bool,
    /// How long the transit relay takes to give a link; `None`: no node there.
    transit: Option<Duration>,
    /// How long the own road takes to give a link once it is back.
    takes: Duration,
    /// When each try of the own road and of the transit relay started.
    own: Mutex<Vec<Duration>>,
    last: Mutex<Vec<Duration>>,
}

impl Net {
    fn new(back: Option<Duration>, refuses: bool, transit: Option<Duration>) -> Net {
        let takes = Duration::from_millis(200);
        Net { lost: Instant::now(), back, refuses, transit, takes, own: Mutex::default(), last: Mutex::default() }
    }

    fn own(&self, late: bool) -> Race<'_> {
        let road = async {
            let at = self.lost.elapsed();
            self.own.lock().unwrap().push(at);
            match self.back {
                Some(back) if at >= back => link(self.takes).await,
                _ if self.refuses => Err("refused".to_string()),
                _ => std::future::pending().await,
            }
        };
        (vec![(Start::After(HEAD_START), bounded(Box::pin(road), own_bound(late)))], vec![Kind::Pair])
    }

    fn transit(&self) -> Race<'_> {
        let road = async {
            self.last.lock().unwrap().push(self.lost.elapsed());
            match self.transit {
                Some(took) => link(took).await,
                None => std::future::pending().await,
            }
        };
        (vec![(Start::WhenAllFailed, bounded(Box::pin(road), LAST_ATTEMPT))], vec![Kind::Transit])
    }

    /// The attempts of the layer for a session that `on` carried, each pause
    /// the layer's own times `factor`, until a road answers or `until` passed:
    /// the road, and when it answered.
    async fn resumes(&self, on: Kind, factor: f64, until: Duration) -> Option<(Kind, Duration)> {
        let carried = Mutex::new(Carried { won: Some(on), on: Some(on), ..Carried::default() });
        let mut pause = 1.0;
        while self.lost.elapsed() < until {
            let on_a_last = on.a_last_fallback(false);
            let tried = resumed(&carried, false, on_a_last, |late| self.own(late), |_, _| self.transit(), |_| {}).await;
            if let Ok((won, _, kinds)) = tried {
                return Some((kinds[won.at], self.lost.elapsed()));
            }
            tokio::time::sleep(Duration::from_secs_f64(pause * factor)).await;
            pause = f64::min(pause * 2.0, 30.0);
        }
        None
    }
}

/// A link after `took` whose far end greeted.
async fn link(took: Duration) -> Result<Road, String> {
    tokio::time::sleep(took).await;
    let (near, mut far) = tokio::io::duplex(64);
    far.write_all(&[1]).await.unwrap();
    Ok(Road::Pair(near))
}

/// The least, the middle and the most of the layer's random factor.
const FACTORS: [f64; 3] = [0.5, 1.0, 1.499];

/// No road of the session's own answers, refused or silent: the transit
/// relay carries the session on, also when its login takes longer than an
/// attempt of an own road may.
#[tokio::test(start_paused = true)]
async fn the_transit_relay_takes_a_session_whose_own_roads_are_gone() {
    for refuses in [false, true] {
        for factor in FACTORS {
            let net = Net::new(None, refuses, Some(Duration::from_millis(7900)));
            let (kind, after) = net.resumes(Kind::Pair, factor, secs(120)).await.expect("a road answered");
            assert!(kind == Kind::Transit, "refuses {refuses}, factor {factor}: {}", kind.name());
            let first = net.last.lock().unwrap()[0];
            assert!(first >= LAST_AFTER, "refuses {refuses}, factor {factor}: a third party dialed at {first:?}");
            assert!(after < secs(45), "refuses {refuses}, factor {factor}: only after {after:?}");
        }
    }
}

/// A loss shorter than [`LAST_AFTER`] ends on the session's own road, and
/// no byte goes to a third party, however fast that one is (GitHub #390).
#[tokio::test(start_paused = true)]
async fn a_blink_never_moves_a_session() {
    for refuses in [false, true] {
        for factor in FACTORS {
            for back in 0..LAST_AFTER.as_secs() * 4 {
                let back = Duration::from_millis(back * 250);
                let net = Net::new(Some(back), refuses, Some(Duration::ZERO));
                let (kind, _) = net.resumes(Kind::Pair, factor, secs(120)).await.expect("a road answered");
                assert!(kind == Kind::Pair, "refuses {refuses}, factor {factor}, back at {back:?}");
                assert!(net.last.lock().unwrap().is_empty(), "refuses {refuses}, factor {factor}, back at {back:?}");
            }
        }
    }
}

/// The own roads go on beside a last fallback: one that is back while the
/// transit relay still connects takes the session.
#[tokio::test(start_paused = true)]
async fn an_own_road_that_is_back_wins_beside_a_last_fallback() {
    let net = Net::new(Some(secs(16)), true, Some(secs(14)));
    let (kind, after) = net.resumes(Kind::Pair, 1.0, secs(120)).await.expect("a road answered");
    assert!(!net.last.lock().unwrap().is_empty(), "the transit relay was dialed");
    assert!(kind == Kind::Pair && after < secs(24), "{} after {after:?}", kind.name());
}

/// A session on a last fallback: its own road takes it back at the next
/// resume; with none, that fallback is there after one try of the own ones.
#[tokio::test(start_paused = true)]
async fn a_session_on_a_last_fallback_goes_back_and_else_keeps_that_road() {
    let net = Net::new(Some(Duration::ZERO), false, Some(Duration::ZERO));
    let (kind, _) = net.resumes(Kind::Transit, 1.0, secs(60)).await.expect("a road answered");
    assert!(kind == Kind::Pair && net.last.lock().unwrap().is_empty(), "back on its own road");
    let net = Net::new(None, false, Some(secs(1)));
    let (kind, after) = net.resumes(Kind::Transit, 1.0, secs(60)).await.expect("a road answered");
    assert!(kind == Kind::Transit && after == RESUME_ATTEMPT + secs(1), "{} after {after:?}", kind.name());
}

/// A node that is off: the third parties are dialed 4 times in ten minutes
/// and about once each 15 minutes then, and the own road all the while.
#[tokio::test(start_paused = true)]
async fn a_node_that_is_off_costs_the_third_parties_few_dials() {
    for refuses in [false, true] {
        let net = Net::new(None, refuses, None);
        assert!(net.resumes(Kind::Pair, 1.0, secs(600)).await.is_none());
        let (own, last) = (net.own.lock().unwrap().clone(), net.last.lock().unwrap().clone());
        assert!((3..=4).contains(&last.len()), "refuses {refuses}: {last:?}");
        assert!(own.len() >= 12, "refuses {refuses}: {own:?}");
        // No more than 9 requests to the own relay in any minute, of 120 that
        // it lets an address make: 6 of them are the layer's own tries.
        let busiest = own.iter().map(|from| own.iter().filter(|at| **at >= *from && **at < *from + secs(60)).count());
        assert!(busiest.max().unwrap() <= 9, "refuses {refuses}: {own:?}");
    }
    let net = Net::new(None, true, None);
    assert!(net.resumes(Kind::Pair, 1.0, secs(72 * 3600)).await.is_none());
    let last = net.last.lock().unwrap().len();
    // The shortest pause is 11 min 15 s.
    assert!((200..=388).contains(&last), "{last} in 72 h");
    // The road that carried the session goes with the sweeps after 10 minutes.
    let net = Net::new(None, true, None);
    assert!(net.resumes(Kind::Transit, 1.0, secs(72 * 3600)).await.is_none());
    let last = net.last.lock().unwrap().len();
    assert!(last <= 440, "{last} in 72 h");
}

/// Beside a link that still stands (a spare, a move) no last fallback joins,
/// but the one that carries the session.
#[tokio::test(start_paused = true)]
async fn no_last_fallback_joins_beside_a_link_that_stands() {
    let now = Instant::now();
    assert!(Carried::default().joins(now, false).is_none());
    assert!(Carried::default().joins(now, true) == Some((now, false)));
}

/// One line when the session goes onto a last fallback, one when it is back,
/// and none for a resume on the same road or on another of its own.
#[test]
fn a_line_says_each_change_to_a_last_fallback_and_back() {
    let mut carried = Carried { on: Some(Kind::Pair), ..Carried::default() };
    let mut on = |won: Kind| {
        carried.won = Some(won);
        carried.carried_on(|kind| kind.a_last_fallback(false)).unwrap_or_default()
    };
    assert_eq!(on(Kind::Derp), "");
    assert!(on(Kind::Transit).starts_with("the session goes on over the transit road, a last fallback"));
    assert_eq!(on(Kind::Transit), "");
    assert!(on(Kind::Croc).starts_with("the session goes on over croc's relay road, a last fallback"));
    assert_eq!(on(Kind::Pair), "the session is back on a road of its own, the pair's road");
    assert_eq!(on(Kind::Pair), "");
}

/// An own road whose far end never greets, as a relay that waits for a node
/// that is cut off (30 s): the last fallbacks do not wait for its end.
#[tokio::test(start_paused = true)]
async fn an_own_road_that_connects_and_stays_silent_holds_nothing_back() {
    let (carried, begun, held) = (Mutex::new(Carried::default()), Instant::now(), Mutex::new(Vec::new()));
    let net = Net::new(None, false, Some(Duration::from_millis(7900)));
    let silent = |_| -> Race<'_> {
        let road = async {
            let (near, far) = tokio::io::duplex(64);
            held.lock().unwrap().push(far);
            Ok(Road::Pair(near))
        };
        (vec![(Start::After(HEAD_START), bounded(Box::pin(road), RESUME_ATTEMPT))], vec![Kind::Pair])
    };
    let won = resumed(&carried, false, false, silent, |_, _| net.transit(), |_| {}).await;
    assert!(won.is_ok_and(|(won, _, kinds)| kinds[won.at] == Kind::Transit));
    let at_once = LAST_AFTER + OWN_AHEAD + Duration::from_millis(7900);
    assert!((at_once..at_once + secs(5)).contains(&begun.elapsed()), "{:?}", begun.elapsed());
}

/// The roads of a run with the transit relay alone.
fn on_transit() -> Roads<'static> {
    let (trust, log) = (podssh_ws::Trust::Default, std::sync::Arc::new(Log::new(podssh_ssh::LogLevel::Quiet)));
    let url = podssh_ws::url::WsUrl::parse("ws://127.0.0.1:9/").unwrap();
    let say: podssh_relay::transit::Say = std::sync::Arc::new(|_| {});
    let config = podssh_relay::transit::config(url, &trust, &podssh_ws::ProxyChoice::FromEnvironment, say);
    let keys = podssh_relay::transit::Keys::of_pair("p-0123456789abcdef0123456789abcdef", "testonlyconnect");
    Roads {
        iroh: None,
        pair: None,
        derp: None,
        derp_bound: crate::ssh::derp::wait::Bound::of(None),
        opentunnel: None,
        transit: podssh_relay::transit::Dialer::new(config, keys).ok(),
        piping: None,
        record: None,
        member: None,
        frp: None,
        tunnel: None,
        pinggy: None,
        croc: None,
        last: super::super::last::LastRoads::asked("no-such-node", &trust, &log, "node://no-such-node"),
        refused: Default::default(),
        label: "no-such-node",
        legs: Mutex::default(),
        pair_final: true.into(),
        carried: Default::default(),
    }
}

/// A session that the transit relay carried has a road that can link again,
/// also where the pair's ended for good and no other last fallback is on.
#[tokio::test]
async fn a_session_on_the_transit_relay_has_not_ended_for_good() {
    let roads = on_transit();
    lock(&roads.carried).on = Some(Kind::Pair);
    assert!(roads.ended_for_good().await, "a refused pair ends a session of its own roads");
    lock(&roads.carried).on = Some(Kind::Transit);
    assert!(!roads.ended_for_good().await);
    lock(&roads.carried).refused_on(Kind::Croc, "unknown session: gone");
    assert!(!roads.ended_for_good().await, "another road's word");
    lock(&roads.carried).refused_on(Kind::Transit, "unknown session: gone");
    assert!(roads.ended_for_good().await, "no road of its own is left, and the relay's node refused");
}

/// An own road that needs 7 s for a link, as through a proxy with 1.5 s of
/// round trip: it takes the session beside a last fallback, takes it back
/// from one, and comes back also where no last fallback is on.
#[tokio::test(start_paused = true)]
async fn an_own_road_that_needs_7_s_is_not_shut_out() {
    for refuses in [false, true] {
        for on in [Kind::Pair, Kind::Transit] {
            let back = if on == Kind::Pair { secs(8) } else { Duration::ZERO };
            let mut net = Net::new(Some(back), refuses, Some(Duration::from_millis(5500)));
            net.takes = secs(7);
            let (kind, _) = net.resumes(on, 1.0, secs(120)).await.expect("a road answered");
            assert!(kind == Kind::Pair, "refuses {refuses}, on {}: {}", on.name(), kind.name());
        }
        let mut net = Net::new(Some(secs(8)), refuses, None);
        net.takes = secs(7);
        let carried = Mutex::new(Carried { on: Some(Kind::Pair), ..Carried::default() });
        let none = |_: Option<Kind>, _: bool| -> Race<'_> { Default::default() };
        let mut won = false;
        for pause in [1, 2, 4, 8, 16] {
            won = won || resumed(&carried, false, false, |late| net.own(late), none, |_| {}).await.is_ok();
            tokio::time::sleep(secs(pause)).await;
        }
        assert!(won, "refuses {refuses}: with no last fallback on");
    }
}

/// Two clients that lost their links together do not come back in step: the
/// sweeps and the pauses differ, each within its band.
#[tokio::test(start_paused = true)]
async fn the_sweeps_and_the_pauses_of_two_clients_drift_apart() {
    let now = Instant::now();
    let next = || {
        let mut carried = Carried { lost: Some(now), ..Carried::default() };
        carried.swept_at(now);
        carried.next.unwrap() - now
    };
    let first = || {
        let mut carried = Carried::default();
        carried.lost_at(now);
        carried.lost_at(now + secs(1));
        assert!(carried.lost == Some(now), "the first attempt says when");
        carried.next.unwrap() - now
    };
    let firsts: Vec<Duration> = (0..20).map(|_| first()).collect();
    assert!(firsts.iter().all(|at| (LAST_AFTER..LAST_AFTER + secs(5)).contains(at)), "{firsts:?}");
    assert!(firsts.iter().any(|at| *at != firsts[0]), "{firsts:?}");
    let gaps: Vec<Duration> = (0..20).map(|_| next()).collect();
    assert!(gaps.iter().all(|gap| (secs(45)..secs(75)).contains(gap)), "{gaps:?}");
    assert!(gaps.iter().any(|gap| *gap != gaps[0]), "{gaps:?}");
    let pauses: Vec<Duration> = (0..20).map(|_| apart(OWN_PAUSE, 0.5)).collect();
    assert!(pauses.iter().all(|pause| *pause >= OWN_PAUSE / 2 && *pause < OWN_PAUSE * 3 / 2), "{pauses:?}");
    assert!(pauses.iter().any(|pause| *pause != pauses[0]), "{pauses:?}");
}

/// The order of the last fallbacks: the transit relay in each sweep, and each
/// other one second in its turn, as two silent ones use up a sweep's 30 s.
#[test]
fn each_last_fallback_has_its_turn_behind_the_transit_relay() {
    use Kind::*;
    let order = |on: Kind, sweeps: u32| -> Vec<&str> {
        let last = [Transit, Croc, Tox, Smee].map(|kind| ((), kind)).to_vec();
        turns(last, Some(on), sweeps, &[]).into_iter().map(|(_, kind)| kind.name()).collect()
    };
    let names = |kinds: [Kind; 4]| kinds.map(|kind| kind.name()).to_vec();
    assert_eq!(order(Pair, 0), names([Transit, Croc, Tox, Smee]));
    assert_eq!(order(Pair, 1), names([Transit, Tox, Smee, Croc]));
    assert_eq!(order(Pair, 2), names([Transit, Smee, Croc, Tox]));
    assert_eq!(order(Pair, 3), names([Transit, Croc, Tox, Smee]));
    assert_eq!(order(Smee, 0), names([Smee, Transit, Croc, Tox]));
    assert_eq!(order(Smee, 1), names([Transit, Tox, Smee, Croc]));
    assert!(turns(vec![((), Transit)], None, 5, &[]).len() == 1);
    // One that refused answers at once each time: it takes turns too.
    let last = [Transit, Croc, Tox].map(|kind| ((), kind)).to_vec();
    let after = turns(last, Some(Transit), 1, &[Transit]);
    assert!(after.iter().map(|(_, kind)| *kind).eq([Croc, Tox, Transit]));
}

/// A far end on the last fallback that does not take the session: that road,
/// also the one that carried it, rests with the sweeps, and after 90 minutes
/// for the rest of the loss; one line says why, and a resume forgets it.
#[tokio::test(start_paused = true)]
async fn a_last_fallback_that_refused_rests_and_is_not_asked_for_hours() {
    let now = Instant::now();
    let mut carried = Carried { on: Some(Kind::Transit), ..Carried::default() };
    carried.lost_at(now);
    assert!(carried.joins(now, true) == Some((now, false)), "the road that carried it, at each attempt");
    carried.refused_on(Kind::Transit, "unknown session: gone");
    carried.refused_on(Kind::Croc, "unknown session: gone");
    let line = carried.refused_line.take().unwrap();
    assert!(line.starts_with("what answers on the transit road does not take the session (unknown session: gone)"));
    assert!(carried.joins(now, true).is_some_and(|(at, each)| each && at >= now + LAST_AFTER), "with the sweeps now");

    // 72 h of a wait whose sweeps each meet the same refusal.
    let (mut at, mut asked) = (now, 0);
    while let Some((next, _)) = carried.joins(at, true) {
        at = next;
        carried.swept_at(at);
        carried.refused_on(Kind::Transit, "unknown session: gone");
        asked += 1;
    }
    assert!((6..=11).contains(&asked), "{asked} times");
    assert!(at - now < secs(2 * 3600), "{:?}", at - now);
    assert!(carried.refused_line.is_none(), "one line in a loss");

    carried.won = Some(Kind::Pair);
    carried.carried_on(|kind| kind.a_last_fallback(false));
    assert!(carried.refused.is_empty() && carried.refused_since.is_none());
}
