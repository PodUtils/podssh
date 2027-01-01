//! The chunks of one file from a server to another (T-1425), as [`super`]
//! copies them up or down: each task has an SFTP session on both connections,
//! reads a chunk from one and writes it to the other as it comes, so that no
//! more than the requests in flight is in memory. A file of one chunk goes over
//! the sessions that the connections have.

use super::*;
use crate::cp::pipe::Shape;
use crate::cp::tree_copy::sftp_on;

/// What each task copies: the file there, its temporary name here, and the
/// destination that a failure names.
struct File<'a> {
    sparse: bool,
    source: &'a str,
    temp: &'a str,
    target: &'a str,
}

/// Copy `source` of `size` bytes from the server of `from` into `temp` on that
/// of `to`.
#[allow(clippy::too_many_arguments)]
pub(in crate::cp) async fn across(
    from: &Link,
    to: &Link,
    source: &str,
    target: &str,
    temp: &str,
    size: u64,
    shape: Shape,
    progress: &mut Progress,
) -> Result<(), Failed> {
    let file = File { source, temp, target, sparse: shape.keep.sparse };
    let (shared, tasks) = Shared::new(source, size, shape.tasks, progress);
    let relay = from.meter.through_relay() || to.meter.through_relay();
    let room = [from, to].iter().filter_map(|link| sftp_on(link)).map(|sftp| sftp.limits().in_flight).min();
    let pipe = share(shape.pipe.within(room.unwrap_or(IN_FLIGHT)), tasks, relay);
    if tasks == 1 {
        if let (Some(a), Some(b)) = (sftp_on(from), sftp_on(to)) {
            chunks(a, b, &file, &shared, pipe, [&from.meter, &to.meter]).await;
        }
        return shared.end();
    }
    let further = further(&from.meter, size).zip(further(&to.meter, size)).map(|(a, b)| async {
        let (a, b) = tokio::join!(another(a), another(b));
        if let (Some(a), Some(b)) = (&a, &b) {
            let all = (0..tasks).map(|_| task(a, b, &file, &shared, pipe));
            futures_util::future::join_all(all).await;
        }
        for link in [a, b].into_iter().flatten() {
            link.close().await;
        }
    });
    let own = futures_util::future::join_all((0..tasks).map(|_| task(from, to, &file, &shared, pipe)));
    tokio::join!(own, futures_util::future::join_all(further));
    shared.end()
}

/// One task: a session on each connection, then chunks in turn.
async fn task(from: &Link, to: &Link, file: &File<'_>, shared: &Shared<'_>, pipe: Pipeline) {
    let limits = Limits { in_flight: pipe.in_flight, ..Limits::default() };
    let (a, b) = tokio::join!(Sftp::open(from.handle(), limits), Sftp::open(to.handle(), limits));
    match (a, b) {
        (Ok(a), Ok(b)) => {
            chunks(&a, &b, file, shared, pipe, [&from.meter, &to.meter]).await;
            let _ = (a.close_session(), b.close_session());
        }
        (Err(e), _) => shared.lose(None, transfer::from_sftp(e, Side::Source)),
        (_, Err(e)) => shared.lose(None, transfer::from_sftp(e, Side::Destination)),
    }
}

/// Chunks in turn over two sessions, until none is left or one fails.
async fn chunks(a: &Sftp, b: &Sftp, file: &File<'_>, shared: &Shared<'_>, pipe: Pipeline, meters: [&Meter; 2]) {
    let none = FileAttributes::default;
    let (read, write) = tokio::join!(
        a.open_file(file.source, OpenFlags::READ, none()),
        b.open_file(file.temp, OpenFlags::WRITE, none())
    );
    let (read, write) = match (read, write) {
        (Ok(read), Ok(write)) => (read, write),
        (Err(e), _) => return shared.lose(None, transfer::from_sftp(e, Side::Source)),
        (_, Err(e)) => return shared.lose(None, transfer::from_sftp(e, Side::Destination)),
    };
    // The session that may carry less says whether one more chunk goes.
    let meter = if meters[0].left() <= meters[1].left() { meters[0] } else { meters[1] };
    let stream = crate::cp::gauge::stream_id();
    while let Some((at, len)) = shared.take(meter) {
        let end = at + len;
        let mut reads = Reads::new(a, &read, at, pipe);
        let mut writes = Writes::new(b, &write, at, pipe);
        let block = writes.block() as usize;
        let mut allow = |offset: u64, _: u32| offset < end;
        let mut pos = at;
        let copied = loop {
            if pos >= end {
                break writes.finish().await.map(|_| ()).map_err(|e| transfer::write_failed(file.target, e));
            }
            let mut data = match reads.next(&mut allow).await {
                Ok(Some(data)) => data,
                // Shorter than its size at the start: it changed.
                Ok(None) => break Err(transfer::changed(file.source)),
                Err(e) => break Err(transfer::from_sftp(e, Side::Source)),
            };
            data.truncate((end - pos) as usize);
            crate::cp::rate::take(data.len() as u64).await;
            if file.sparse {
                let runs = crate::cp::meta::runs(pos, &data, true);
                if let Err(e) = crate::cp::meta::send_runs(&mut writes, &data, runs, block).await {
                    break Err(transfer::write_failed(file.target, e));
                }
            } else {
                let mut sent = Ok(());
                for part in data.chunks(block) {
                    sent = writes.send(part.to_vec()).await;
                    if sent.is_err() {
                        break;
                    }
                }
                if let Err(e) = sent {
                    break Err(transfer::write_failed(file.target, e));
                }
            }
            pos += data.len() as u64;
            shared.moved(stream, data.len() as u64);
        };
        match copied {
            Ok(()) => shared.done(at),
            Err(failed) => {
                let _ = writes.finish().await;
                shared.lose(Some((at, len)), failed);
                break;
            }
        }
    }
    let _ = tokio::join!(a.close(&read), b.close(&write));
}
