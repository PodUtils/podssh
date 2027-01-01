//! What a fetch of the net's document from its URL came to (`super::remote`).

use crate::exitmap::sysexits;

/// What a fetch came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Got {
    /// A newer document, taken in place of the serial before (none: the first).
    New { serial: u64, before: Option<u64> },
    /// The document held: the copy is new again.
    Same(u64),
    /// In the place of one that went, or that was damaged, the last serial
    /// known of it `last`.
    Back { serial: u64, last: Option<u64> },
}

/// Why a fetch took no document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Miss {
    /// The network, the server, the disk, the clock: a later fetch can work.
    Later(String),
    /// The owner's document, and not the last one that this node saw: the
    /// server gives the later one in time, or the owner began the net again.
    Before(String),
    /// The document of another owner, or of no good signature: no start
    /// changes it.
    Wrong(String),
}

impl Miss {
    /// The exit of a start with no copy: a service manager starts a run
    /// again after 69, and not after 78, so a machine that boots before its
    /// network must not end with 78 (T-1412).
    pub(super) fn code(&self) -> i32 {
        match self {
            Miss::Later(_) | Miss::Before(_) => sysexits::EX_UNAVAILABLE,
            Miss::Wrong(_) => sysexits::EX_CONFIG,
        }
    }
}

impl std::fmt::Display for Miss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Miss::Later(why) | Miss::Before(why) | Miss::Wrong(why)) = self;
        f.write_str(why)
    }
}

impl Got {
    pub(super) fn words(&self) -> String {
        match self {
            Got::New { serial, before: Some(before) } => format!("serial {serial}, in place of {before}"),
            Got::New { serial, before: None } => format!("serial {serial}, the first held here"),
            Got::Same(serial) => format!("serial {serial}, the one held"),
            Got::Back { serial, last: Some(last) } => {
                format!("serial {serial}, where no whole one was held (the last one seen here: {last})")
            }
            Got::Back { serial, last: None } => {
                format!("serial {serial}, where no whole one was held (no earlier serial is known here)")
            }
        }
    }
}
