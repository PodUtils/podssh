use super::*;
use pod_core::files::replace_private;
use pod_tls::ech::cache::{Why, CEILING};

/// A directory of the test's own, private to this user, gone when it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("podssh-ech-store-{}-{nanos}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        private_dir(&dir).unwrap();
        Scratch(dir)
    }

    fn dirs(&self) -> Vec<PathBuf> {
        vec![self.0.clone()]
    }

    /// The file as a trusted one, with the body as it is (a torn one too).
    fn put(&self, body: &[u8]) {
        replace_private(&self.0.join(FILE), body, 0o600, false).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const NOW: u64 = 1_800_000_000;
const NAME: &str = "relay.example.net";
/// "list" bytes `[1, 2, 3, 4]`.
const LIST: &str = "list AQIDBA==";

fn line(name: &str, end: u64, text: &str) -> String {
    format!("{name}\t{end}\t{text}\n")
}

/// ECHS-1: the store gives back a hit and a miss with their time left, and
/// nothing for an absent name, an end in the past or past the ceiling, a
/// line that does not parse, a torn last line or a file that is too large.
#[test]
fn the_store_answers_each_kind_of_file() {
    let list = Lookup::List(vec![1, 2, 3, 4]);
    let miss = Lookup::None(Why::NotPublished);
    let secs = Duration::from_secs;
    let ceiling = CEILING.as_secs();
    let big = format!("{HEADER}\n{}", line("pad.example", NOW + 60, &format!("list {}", "A".repeat(70_000))));
    // A good line of another name, then this name's line cut short.
    let torn = |cut: &str| format!("{}{NAME}\t{}\t{cut}", line("x.example", NOW + 60, LIST), NOW + 600);
    type Row<'a> = (&'a str, String, Option<(Lookup, Duration)>);
    let table: Vec<Row> = vec![
        ("a hit", line(NAME, NOW + 600, LIST), Some((list.clone(), secs(600)))),
        ("a miss", line(NAME, NOW + 300, "none"), Some((miss, secs(300)))),
        ("another name", line("other.example", NOW + 600, LIST), None),
        ("an end in the past", line(NAME, NOW - 1, LIST), None),
        ("an end now", line(NAME, NOW, LIST), None),
        ("an end past the ceiling", line(NAME, NOW + ceiling + 1, LIST), None),
        ("an end at the ceiling", line(NAME, NOW + ceiling, LIST), Some((list.clone(), CEILING))),
        ("a line with no end", format!("{NAME}\tsoon\t{LIST}\n"), None),
        ("a text that is none", line(NAME, NOW + 600, "list !!"), None),
        ("a torn last line", torn("list AQ"), None),
        ("a torn line after a good one", torn("list A"), None),
        ("a good line after a bad one", format!("junk\n{}", line(NAME, NOW + 600, LIST)), Some((list, secs(600)))),
        ("a file that is too large", big, None),
        ("no file at all", String::new(), None),
    ];
    for (what, body, want) in table {
        let dir = Scratch::new("table");
        if what != "no file at all" {
            dir.put(body.as_bytes());
        }
        assert_eq!(lookup_at(&dir.dirs(), NAME, NOW), want, "{what}");
    }
}

/// A symbolic link in the file's place is not read, as no file of the cache
/// is (T-243).
#[cfg(unix)]
#[test]
fn a_link_in_the_files_place_is_not_read() {
    let dir = Scratch::new("link");
    let real = dir.0.join("real.txt");
    replace_private(&real, line(NAME, NOW + 600, LIST).as_bytes(), 0o600, false).unwrap();
    std::os::unix::fs::symlink(&real, dir.0.join(FILE)).unwrap();
    assert_eq!(lookup_at(&dir.dirs(), NAME, NOW), None);
}

/// A file that others can read is not read.
#[cfg(unix)]
#[test]
fn a_file_that_others_can_read_is_not_read() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Scratch::new("open");
    dir.put(line(NAME, NOW + 600, LIST).as_bytes());
    std::fs::set_permissions(dir.0.join(FILE), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(lookup_at(&dir.dirs(), NAME, NOW), None);
}

/// A save is read back, keeps the other names, drops an entry that ended,
/// stays within [`MOST`], and a forget removes the name; the file is 0600.
#[test]
fn a_save_is_read_back_and_bounded() {
    let dir = Scratch::new("round");
    let list = Lookup::List(vec![9, 8, 7]);
    save_at(&dir.dirs(), NAME, &list, Duration::from_secs(600), NOW);
    save_at(&dir.dirs(), "old.example", &Lookup::None(Why::NotPublished), Duration::from_secs(30), NOW);
    assert_eq!(lookup_at(&dir.dirs(), NAME, NOW), Some((list.clone(), Duration::from_secs(600))));
    // A failed read and a cooled name are not stored.
    save_at(&dir.dirs(), "bad.example", &Lookup::None(Why::Cooled), Duration::from_secs(600), NOW);
    assert_eq!(lookup_at(&dir.dirs(), "bad.example", NOW), None);
    // Later, the short entry has ended and the next save drops it.
    save_at(&dir.dirs(), "new.example", &list, Duration::from_secs(600), NOW + 100);
    let text = std::fs::read_to_string(dir.0.join(FILE)).unwrap();
    assert!(!text.contains("old.example") && text.contains(NAME) && text.contains("new.example"), "{text}");
    for n in 0..(MOST + 10) {
        let ttl = Duration::from_secs(1000 + n as u64);
        save_at(&dir.dirs(), &format!("n{n}.example"), &list, ttl, NOW + 100);
    }
    let text = std::fs::read_to_string(dir.0.join(FILE)).unwrap();
    assert!(text.lines().filter(|l| !l.starts_with('#')).count() <= MOST, "bounded");
    assert!(text.len() as u64 <= MAX_FILE);
    forget_at(&dir.dirs(), "n70.example", NOW + 100);
    assert_eq!(lookup_at(&dir.dirs(), "n70.example", NOW + 100), None);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.0.join(FILE)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
