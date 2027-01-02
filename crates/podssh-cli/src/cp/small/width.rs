//! How many small files go at once (T-1309). The bytes and the files in
//! flight begin small and double while a file takes about as long as the
//! quickest one: more in flight then costs nothing. Once the files wait for
//! each other, the line or the server is full, and more would only make each
//! answer later, past its limit on a slow line.

use std::time::Duration;

/// The files and the bytes in flight at the start: less than any line has
/// trouble with, and a slow one (30 KB/s) answers well within its limit.
const FIRST_FILES: usize = 16;
const FIRST_BYTES: u64 = 256 << 10;

/// The wait of a server's own work, which is no sign of a full line.
const SLACK: Duration = Duration::from_millis(60);

#[derive(Debug)]
pub(super) struct Width {
    files: usize,
    bytes: u64,
    most_files: usize,
    most_bytes: u64,
    flying: usize,
    in_flight: u64,
    /// The quickest file so far.
    quickest: Option<Duration>,
    widest: usize,
}

impl Width {
    pub(super) fn new(most_files: usize, most_bytes: u64) -> Width {
        Width {
            files: FIRST_FILES.min(most_files),
            bytes: FIRST_BYTES.min(most_bytes),
            most_files: most_files.max(1),
            most_bytes,
            flying: 0,
            in_flight: 0,
            quickest: None,
            widest: 0,
        }
    }

    /// Whether one more file may go; one always may.
    pub(super) fn free(&self) -> bool {
        self.flying == 0 || (self.flying < self.files && self.in_flight < self.bytes)
    }

    /// The most files that were in flight together.
    pub(super) fn widest(&self) -> usize {
        self.widest
    }

    pub(super) fn went(&mut self, bytes: u64) {
        self.flying += 1;
        self.in_flight += bytes;
        self.widest = self.widest.max(self.flying);
    }

    /// A file of `bytes` ended after `took`; only a copy tells of the way.
    pub(super) fn came(&mut self, bytes: u64, took: Duration, copied: bool) {
        self.flying -= 1;
        self.in_flight -= bytes;
        if !copied {
            return;
        }
        let quickest = self.quickest.map_or(took, |q| q.min(took));
        self.quickest = Some(quickest);
        if took <= quickest * 2 + SLACK {
            // One more for each file that came: twice as many a round trip.
            self.files = (self.files + 1).min(self.most_files);
            self.bytes = (self.bytes + bytes.max(4 << 10)).min(self.most_bytes);
        } else if took > quickest * 4 + 4 * SLACK {
            self.files = (self.files - self.files / 16).max(FIRST_FILES.min(self.most_files));
            self.bytes = (self.bytes - self.bytes / 16).max(FIRST_BYTES.min(self.most_bytes));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// The files in flight after `rounds` of them that each took `took`.
    fn after(way: &mut Width, rounds: usize, took: Duration) -> usize {
        for _ in 0..rounds {
            let mut flying = 0;
            while way.free() {
                way.went(4096);
                flying += 1;
            }
            (0..flying).for_each(|_| way.came(4096, took, true));
        }
        way.files
    }

    #[test]
    fn the_width_doubles_on_a_free_way_and_shrinks_on_a_full_one() {
        let mut way = Width::new(256, 2 << 20);
        assert_eq!(after(&mut way, 1, 300 * MS), 32, "twice as many a round trip");
        assert_eq!(after(&mut way, 4, 300 * MS), 256, "and no more than the most");
        assert!(after(&mut way, 3, 3000 * MS) < 64, "the files wait for each other");
        assert_eq!(after(&mut way, 20, 3000 * MS), 16, "never under the first ones");
        // A file that did not go says nothing of the way, and one may always go.
        let mut narrow = Width::new(1, 10);
        narrow.went(1 << 20);
        assert!(!narrow.free());
        narrow.came(1 << 20, MS, false);
        assert!(narrow.free() && narrow.quickest.is_none());
    }
}
