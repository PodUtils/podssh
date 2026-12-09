//! The flag rows of `up` (T-1162): this host as a node of the net, as one
//! command. `up` is a thin verb over `serve NAME`: each row is a flag that
//! `serve` has, kept short here, and a flag that `serve` has and `up` does
//! not stays on `serve`. The member's tag is the owner's to give in the
//! net's policy, so no row names one.

use super::{row, FlagKind, FlagRow};

pub const UP_FLAGS: &[FlagRow] = &[
    row(None, "name", Some("NAME"), FlagKind::Supported,
        "this node's name in the net, as podssh net add NAME KEY wrote it; the same as the word NAME (default: the member of the net held here whose key is one of this host's node keys)", None),
    row(None, "service", None, FlagKind::Supported,
        "make the run a service of this user, which starts it again whenever it ends, as serve NAME --install does; no token is written into it; with --system, a system unit", None),
    row(None, "net-url", Some("URL"), FlagKind::Supported,
        "take the net's document from URL, an https:// URL, as serve --net-url does (default: NetUrl of the settings file, else the document that this host holds)", None),
    row(None, "net-owner", Some("KEY"), FlagKind::Supported,
        "with --net-url: the owner that each document must have, its fingerprint SHA256:... or its public key (default: NetOwner of the settings file)", None),
    row(None, "allow", Some("FILE"), FlagKind::Supported,
        "a file of the client keys that may log in, as serve --allow takes it", None),
    row(None, "print-unit", None, FlagKind::Supported,
        "print the unit of systemd that --service would write, on stdout, and write nothing", None),
    row(None, "system", None, FlagKind::Supported,
        "with --service or --print-unit: a system unit, as serve --system, which needs root to install and --run-as USER", None),
    row(None, "run-as", Some("USER"), FlagKind::Supported,
        "with --system: the user that the node runs as, a user of /etc/passwd other than root", None),
];
