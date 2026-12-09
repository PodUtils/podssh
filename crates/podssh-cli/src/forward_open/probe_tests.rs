//! The parser of the host's listening sockets against rows as the kernel, `ss` and `netstat` write them
//! (T-1168), and against rows that a broken or hostile host writes.

use super::*;

const HEADER: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode";
const TAIL: &str = "00000000:00000000 00:00000000 00000000  1000        0";

fn row(n: u32, local: &str, state: &str, inode: u32) -> String {
    format!("   {n}: {local} 00000000:0000 {state} {TAIL} {inode} 1 0000000000000000 100 0 0 10 0")
}

fn script_output(parts: &[&str]) -> Vec<u8> {
    let mut out = String::new();
    for part in parts {
        out.push_str(part);
        out.push('\n');
    }
    out.into_bytes()
}

#[test]
fn the_script_is_one_line_in_single_quotes_and_the_command_names_sh() {
    let script = script();
    assert!(!script.contains('\''), "{script}");
    assert!(!script.contains('\n'));
    assert!(command().starts_with("sh -c '") && command().ends_with('\''));
    assert!(script.ends_with("echo \"$m done\""));
}

#[test]
fn proc_rows_give_ports_with_their_processes() {
    let out = script_output(&[
        &format!("{MARK} proc"),
        HEADER,
        &row(0, "0100007F:1F90", "0A", 111),
        &row(1, "00000000:0016", "0A", 222),
        // An established connection is no listener.
        &row(2, "0100007F:D2A0", "01", 333),
        &format!("{MARK} proc6"),
        HEADER,
        &row(0, "00000000000000000000000001000000:1F91", "0A", 444),
        &row(1, "00000000000000000000000000000000:0016", "0A", 555),
        &format!("{MARK} fds"),
        "/proc/10/fd:",
        "total 0",
        "lrwx------ 1 u g 64 Dec  9 10:00 3 -> socket:[111]",
        "l-wx------ 1 u g 64 Dec  9 10:00 4 -> /dev/null",
        "",
        "/proc/11/fd:",
        "lrwx------ 1 u g 64 Dec  9 10:00 3 -> socket:[444]",
        &format!("{MARK} comm"),
        "10 node",
        "11 py thon",
        &format!("{MARK} done"),
    ]);
    let found = parse(&out);
    assert!(found.whole && found.skipped == 0 && found.cut == 0);
    assert_eq!(found.sources, vec![Source::Proc]);
    let shown: Vec<(u16, &str, &str, Option<&str>)> =
        found.entries.iter().map(|e| (e.port, e.target.as_str(), e.bind.as_str(), e.process.as_deref())).collect();
    assert_eq!(
        shown,
        vec![
            (22, "127.0.0.1", "*", None),
            (8080, "127.0.0.1", "127.0.0.1", Some("node (10)")),
            // A blank in a name is a "?", as each byte that a terminal could read as more.
            (8081, "::1", "::1", Some("py?thon (11)")),
        ]
    );
}

#[test]
fn a_port_on_one_other_address_names_that_address_as_its_target() {
    // 10.1.2.3 is 0302010A in the kernel's order (a little-endian word), so 0A02010A is 10.1.2.10.
    let out = script_output(&[&format!("{MARK} proc"), &row(0, "0A02010A:1F90", "0A", 1), &format!("{MARK} done")]);
    let found = parse(&out);
    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].target, "10.1.2.10");
}

#[test]
fn ss_and_netstat_rows_are_read_and_the_other_states_and_headers_are_not() {
    let ss = script_output(&[
        &format!("{MARK} ss"),
        "State  Recv-Q Send-Q Local Address:Port Peer Address:Port Process",
        "LISTEN 0      128          0.0.0.0:22         0.0.0.0:*",
        "LISTEN 0      511        127.0.0.1:3000       0.0.0.0:*     users:((\"no de\",pid=77,fd=19))",
        "LISTEN 0      128             [::]:22            [::]:*",
        "LISTEN 0      5         [fe80::1%eth0]:53       [::]:*",
        "ESTAB  0      0         127.0.0.1:3000     127.0.0.1:5555",
        &format!("{MARK} done"),
    ]);
    let found = parse(&ss);
    let ports: Vec<u16> = found.entries.iter().map(|e| e.port).collect();
    assert_eq!(ports, vec![22, 53, 3000]);
    assert_eq!(found.entries[0].bind, "*");
    assert_eq!(found.entries[2].process.as_deref(), Some("no?de (77)"));
    assert_eq!(found.sources, vec![Source::Ss]);

    let net = script_output(&[
        &format!("{MARK} netstat"),
        "Active Internet connections (only servers)",
        "Proto Recv-Q Send-Q Local Address           Foreign Address         State",
        "tcp        0      0 0.0.0.0:8443            0.0.0.0:*               LISTEN",
        "tcp6       0      0 :::80                   :::*                    LISTEN",
        "udp        0      0 0.0.0.0:68              0.0.0.0:*",
        &format!("{MARK} done"),
    ]);
    let found = parse(&net);
    let ports: Vec<u16> = found.entries.iter().map(|e| e.port).collect();
    assert_eq!(ports, vec![80, 8443]);
    assert_eq!(found.sources, vec![Source::Netstat]);
}

#[test]
fn the_same_port_of_two_sources_is_one_entry_and_keeps_the_name() {
    let out = script_output(&[
        &format!("{MARK} proc"),
        &row(0, "0100007F:1F90", "0A", 5),
        &format!("{MARK} ss"),
        "LISTEN 0 1 127.0.0.1:8080 0.0.0.0:* users:((\"srv\",pid=9,fd=3))",
        &format!("{MARK} done"),
    ]);
    let found = parse(&out);
    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].process.as_deref(), Some("srv (9)"));
}

/// Each bad input is left out and counted, or ignored, and none panics.
#[test]
fn bad_rows_are_counted_and_never_a_panic() {
    let cases: &[(&str, &[&str], usize, usize)] = &[
        // (what, the lines after `proc`, entries, skipped)
        ("a short row", &["   0: 0100007F:1F90 00000000:0000 0A"], 0, 1),
        ("a port of five digits", &["   0: 0100007F:01F90 00000000:0000 0A 0:0 0:0 0 0 0 5"], 0, 1),
        ("an address that is not hex", &["   0: 0100007Z:1F90 00000000:0000 0A 0:0 0:0 0 0 0 5"], 0, 1),
        ("an inode that is no number", &["   0: 0100007F:1F90 00000000:0000 0A 0:0 0:0 0 0 0 x"], 0, 1),
        (
            "a v6 address in the table of v4",
            &["   0: 00000000000000000000000001000000:1F90 0:0 0A 0:0 0:0 0 0 0 5"],
            0,
            1,
        ),
        ("lines of no table", &["garbage", "", "\u{1b}[31m red", "0 0 0"], 0, 0),
        ("a row of another state", &["   0: 0100007F:1F90 00000000:0000 06 0:0 0:0 0 0 0 5"], 0, 0),
    ];
    for (what, lines, entries, skipped) in cases {
        let mut all = vec![format!("{MARK} proc")];
        all.extend(lines.iter().map(|l| l.to_string()));
        all.push(format!("{MARK} done"));
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        let found = parse(&script_output(&refs));
        assert_eq!((found.entries.len(), found.skipped), (*entries, *skipped), "{what}");
    }
    // Bytes that are not UTF-8, and nothing at all.
    let _ = parse(&[0xff, 0xfe, b'\n', 0x00]);
    let empty = parse(b"");
    assert!(!empty.whole && empty.entries.is_empty() && empty.sources.is_empty());
}

#[test]
fn an_output_with_no_end_is_not_whole_and_a_host_with_no_source_has_none() {
    let cut = parse(&script_output(&[&format!("{MARK} proc"), &row(0, "0100007F:1F90", "0A", 1)]));
    assert!(!cut.whole);
    assert_eq!(cut.entries.len(), 1);
    let none = parse(&script_output(&[&format!("{MARK} done")]));
    assert!(none.whole && none.sources.is_empty() && none.entries.is_empty());
}

#[test]
fn a_hostile_name_is_made_safe_and_the_list_is_bounded() {
    let out = script_output(&[
        &format!("{MARK} proc"),
        &row(0, "0100007F:1F90", "0A", 1),
        &format!("{MARK} fds"),
        "/proc/5/fd:",
        "lrwx------ 1 u g 64 Dec  9 10:00 3 -> socket:[1]",
        &format!("{MARK} comm"),
        "5 \u{1b}]0;x\u{7}aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        &format!("{MARK} done"),
    ]);
    let found = parse(&out);
    let name = found.entries[0].process.clone().unwrap();
    assert!(!name.chars().any(char::is_control), "{name:?}");
    assert!(name.len() <= 32 + " (5)".len());

    let mut lines = vec![format!("{MARK} proc")];
    for port in 1..=(MAX_PORTS as u32 + 10) {
        lines.push(row(0, &format!("0100007F:{port:04X}"), "0A", port));
    }
    lines.push(format!("{MARK} done"));
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let found = parse(&script_output(&refs));
    assert_eq!(found.entries.len(), MAX_PORTS);
    assert_eq!(found.cut, 10);
}

#[test]
fn an_answer_names_a_port_of_the_list_or_a_row_and_nothing_else() {
    let e = |port: u16| Entry { port, target: "127.0.0.1".into(), bind: "*".into(), process: None };
    let list = vec![e(22), e(3000), e(8080)];
    let cases: &[(&str, Result<Option<usize>, ()>)] = &[
        ("3000", Ok(Some(1))),
        (" 8080 \n", Ok(Some(2))),
        // 3 is no port of the list, so it is a row.
        ("3", Ok(Some(2))),
        // 22 is a port of the list, and no row.
        ("22", Ok(Some(0))),
        ("", Ok(None)),
        ("q", Ok(None)),
        ("Q", Ok(None)),
        ("4", Err(())),
        ("0", Err(())),
        ("9999", Err(())),
        ("-1", Err(())),
        ("node", Err(())),
        ("99999999999999999999", Err(())),
    ];
    for (answer, want) in cases {
        let got = choose(answer, &list).map_err(|_| ());
        assert_eq!(&got, want, "{answer:?}");
    }
    assert_eq!(choose("1", &[]).map_err(|_| ()), Err(()));
}

#[test]
fn a_line_has_the_port_the_bind_and_the_process() {
    let a = Entry { port: 22, target: "127.0.0.1".into(), bind: "*".into(), process: None };
    let b =
        Entry { port: 8080, target: "127.0.0.1".into(), bind: "127.0.0.1".into(), process: Some("node (10)".into()) };
    let width = width(&[a.clone(), b.clone()]);
    assert_eq!(line(&a, width), "   22  *          -");
    assert_eq!(line(&b, width), " 8080  127.0.0.1  node (10)");
}
