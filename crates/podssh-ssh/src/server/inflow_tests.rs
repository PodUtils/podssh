//! The queue of a forward (T-1102): bounded in bytes, a sender that finds
//! it full waits until the target took an item's bytes (not only until the
//! item was taken out), each item comes once and in its order, and the
//! stream over it gives each message back to the window once, whole.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tokio::io::AsyncReadExt;

use super::*;

/// A bound on each wait.
const LIMIT: Duration = Duration::from_secs(10);

/// A window of the tests: the bytes that came, and each grant in order.
#[derive(Clone, Default)]
struct Seen {
    arrived: Arc<AtomicUsize>,
    granted: Arc<Mutex<Vec<usize>>>,
}

impl Meters for Seen {
    fn arrived(&self, bytes: usize) {
        self.arrived.fetch_add(bytes, Ordering::SeqCst);
    }

    fn grant(&self, bytes: usize) {
        self.granted.lock().unwrap().push(bytes);
    }
}

/// `n` bytes of a pattern that differs from message to message.
fn chunk(seed: usize, n: usize) -> Bytes {
    (0..n).map(|i| (seed.wrapping_mul(31).wrapping_add(i) % 251) as u8).collect::<Vec<u8>>().into()
}

/// A push of `item` on a task of its own, and whether it ended after the
/// runtime had nothing else to do.
async fn pending_push(tx: &Arc<Sender>, item: Item) -> tokio::task::JoinHandle<Result<(), Item>> {
    let tx = tx.clone();
    let push = tokio::spawn(async move { tx.push(item).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    push
}

#[tokio::test]
async fn the_bytes_come_once_each_in_their_order_through_a_small_queue() {
    let (tx, rx) = queue(64 * 1024);
    let sizes: Vec<usize> = (0..2000).map(|i| (i * 7919) % 4001).collect();
    let sent: Vec<u8> = sizes.iter().enumerate().flat_map(|(i, n)| chunk(i, *n).to_vec()).collect();
    let pushing = {
        let sizes = sizes.clone();
        tokio::spawn(async move {
            for (i, n) in sizes.into_iter().enumerate() {
                tx.push(Item::Data(chunk(i, n))).await.expect("the target's side takes");
                if i % 97 == 0 {
                    tokio::task::yield_now().await;
                }
            }
            tx.push(Item::Eof).await.expect("the EOF too");
        })
    };
    let seen = Seen::default();
    let mut reader = Reader::new(rx, seen.clone());
    let mut got = Vec::new();
    let mut buf = [0u8; 1000];
    let read = async {
        loop {
            let n = reader.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
    };
    tokio::time::timeout(LIMIT, read).await.expect("the end in time");
    pushing.await.unwrap();
    assert_eq!(got.len(), sent.len());
    assert!(got == sent, "the bytes came changed or out of order");
    // Each message given back once, whole, in its order.
    assert_eq!(*seen.granted.lock().unwrap(), sizes);
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_holds_its_sender_until_the_target_took_the_bytes() {
    let most = 100_000;
    let (tx, mut rx) = queue(most);
    let tx = Arc::new(tx);
    for i in 0..3 {
        tx.push(Item::Data(chunk(i, 32 * 1024))).await.expect("room for three");
    }
    assert_eq!(rx.queued(), 3 * 32 * 1024);
    let fourth = pending_push(&tx, Item::Data(chunk(3, 32 * 1024))).await;
    assert!(!fourth.is_finished(), "a fourth of 32 KiB waits: the queue holds {most} bytes");
    assert!(rx.queued() <= most);
    // Taken out but not yet written: its bytes still count.
    let (first, held) = rx.next().await.expect("the first");
    assert_eq!(first, Item::Data(chunk(0, 32 * 1024)));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!fourth.is_finished(), "the room comes once the target took the bytes, not before");
    drop(held);
    let pushed = tokio::time::timeout(LIMIT, fourth).await.expect("the push in time").unwrap();
    assert!(pushed.is_ok());
    assert!(rx.queued() <= most);
    for i in 1..4 {
        let (item, _) = rx.next().await.expect("each one");
        assert_eq!(item, Item::Data(chunk(i, 32 * 1024)), "in its order");
    }
}

#[tokio::test(start_paused = true)]
async fn a_sender_that_waits_hears_when_the_target_s_side_is_gone() {
    let (tx, rx) = queue(MSG_COST * 4);
    let tx = Arc::new(tx);
    tx.push(Item::Data(chunk(0, MSG_COST * 4))).await.expect("room for one");
    let waiting = pending_push(&tx, Item::Data(chunk(1, 10))).await;
    assert!(!waiting.is_finished());
    drop(rx);
    let given = tokio::time::timeout(LIMIT, waiting).await.expect("an answer in time").unwrap();
    assert_eq!(given, Err(Item::Data(chunk(1, 10))), "the item comes back");
    assert_eq!(tx.push(Item::Eof).await, Err(Item::Eof), "and each later push is refused at once");
}

/// A row for each case of an item's cost: its bytes, at least the least of
/// a message, at most the whole queue.
#[tokio::test(start_paused = true)]
async fn each_item_costs_its_bytes_at_least_a_message_and_fits_alone() {
    let rows: [(usize, Item, usize); 4] = [
        (10_000, Item::Data(chunk(0, 5000)), 5000),
        (10_000, Item::Data(Bytes::new()), MSG_COST),
        (10_000, Item::Eof, MSG_COST),
        (1000, Item::Data(chunk(1, 5000)), 1000),
    ];
    for (most, item, cost) in rows {
        let (tx, rx) = queue(most);
        let tx = Arc::new(tx);
        tx.push(item).await.expect("one item fits alone");
        assert_eq!(rx.queued(), cost, "a queue of {most}");
        if cost == most {
            let next = pending_push(&tx, Item::Data(chunk(2, 1))).await;
            assert!(!next.is_finished(), "a full queue of {most} takes no more");
        }
    }
    // Messages with no data are bounded by their count.
    let (tx, rx) = queue(10 * MSG_COST);
    let tx = Arc::new(tx);
    for _ in 0..10 {
        tx.push(Item::Data(Bytes::new())).await.expect("room");
    }
    let eleventh = pending_push(&tx, Item::Data(Bytes::new())).await;
    assert!(!eleventh.is_finished(), "an eleventh empty message waits");
    assert_eq!(rx.queued(), 10 * MSG_COST);
}

#[tokio::test]
async fn the_stream_gives_each_message_back_whole_and_ends_at_the_eof() {
    let (tx, rx) = queue(MOST);
    for item in [Item::Data(chunk(0, 10)), Item::Data(Bytes::new()), Item::Data(chunk(1, 5)), Item::Eof] {
        tx.push(item).await.unwrap();
    }
    // Past the EOF: a client's fault, never read.
    tx.push(Item::Data(chunk(2, 7))).await.unwrap();
    let seen = Seen::default();
    let mut reader = Reader::new(rx, seen.clone());
    let mut got = Vec::new();
    let mut buf = [0u8; 3];
    let mut grants_as_read = Vec::new();
    loop {
        let n = tokio::time::timeout(LIMIT, reader.read(&mut buf)).await.expect("a read in time").unwrap();
        grants_as_read.push(seen.granted.lock().unwrap().len());
        if n == 0 {
            break;
        }
        got.extend_from_slice(&buf[..n]);
    }
    let mut want = chunk(0, 10).to_vec();
    want.extend_from_slice(&chunk(1, 5));
    assert_eq!(got, want);
    assert_eq!(*seen.granted.lock().unwrap(), vec![10, 0, 5], "each message once, whole");
    // The first message's grant waits for its last byte: reads of 3, 3, 3
    // and then 1.
    assert_eq!(&grants_as_read[..4], &[0, 0, 0, 1]);
    let again = reader.read(&mut buf).await.unwrap();
    assert_eq!(again, 0, "the end stays the end");
    assert_eq!(seen.arrived.load(Ordering::SeqCst), 0, "the stream counts no arrival: the channel's task does");
}

#[tokio::test]
async fn the_channel_s_end_is_the_stream_s_end_after_what_waits() {
    let (tx, rx) = queue(MOST);
    tx.push(Item::Data(chunk(0, 100))).await.unwrap();
    drop(tx);
    let mut reader = Reader::new(rx, Seen::default());
    let mut got = Vec::new();
    tokio::time::timeout(LIMIT, reader.read_to_end(&mut got)).await.expect("the end in time").unwrap();
    assert_eq!(got, chunk(0, 100).to_vec());
}
