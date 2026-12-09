//! The command line of `forward open` before anything connects (T-1168): one table for what it
//! accepts and what it refuses, and the forms of the port, the spec and the URL.

use super::*;
use crate::parsed::Parsed;

fn args(words: &[&str]) -> ForwardArgs {
    let mut full = vec!["forward"];
    full.extend_from_slice(words);
    match crate::tree::parse(full) {
        Parsed::Forward(args) => *args,
        other => panic!("{words:?}: {other:?}"),
    }
}

/// The plan's destination, target, local port and --list.
type Planned<'a> = (&'a str, Option<u16>, Option<u16>, bool);

#[test]
fn the_command_line_is_read_or_refused_before_anything_connects() {
    // (words, the plan or the part of the refusal)
    let cases: &[(&[&str], Result<Planned, &str>)] = &[
        (&["open", "user@host"], Ok(("user@host", None, None, false))),
        (&["open", "-b", "web", "--list"], Ok(("web", None, None, true))),
        (&["open", "web", "-b", "web"], Ok(("web", None, None, false))),
        (&["open", "--target", "8080", "host"], Ok(("host", Some(8080), None, false))),
        (&["open", "--target", "80", "--local-port", "9000", "host"], Ok(("host", Some(80), Some(9000), false))),
        (&["open", "--local-port", "9000", "host"], Ok(("host", None, Some(9000), false))),
        (&["open", "web", "-b", "other"], Err("not two that differ")),
        (&["open"], Err("give the host")),
        (&["close", "host"], Err("takes open, not close")),
        (&["open", "--target", "0", "host"], Err("--target 0: give a port from 1 to 65535")),
        (&["open", "--target", "65536", "host"], Err("give a port from 1 to 65535")),
        (&["open", "--target", "web", "host"], Err("give a port from 1 to 65535")),
        (&["open", "--local-port", "x", "host"], Err("--local-port x: give a port")),
        (&["open", "--list", "--target", "80", "host"], Err("--list shows the ports")),
    ];
    for (words, want) in cases {
        let got = plan(&args(words));
        match (got, want) {
            (Ok(plan), Ok((destination, target, local, list))) => {
                assert_eq!(
                    plan,
                    Plan { destination: destination.to_string(), target: *target, local: *local, list: *list },
                    "{words:?}"
                )
            }
            (Err(refusal), Err(part)) => {
                assert!(refusal.message.contains(part), "{words:?}: {}", refusal.message);
                assert_eq!(refusal.code, EXIT_USAGE, "{words:?}");
            }
            (got, want) => panic!("{words:?}: {got:?} against {want:?}"),
        }
    }
}

#[test]
fn a_command_line_with_no_subcommand_is_a_usage_error() {
    let refusal = plan(&args(&[])).unwrap_err();
    assert!(refusal.message.contains("takes a subcommand"), "{}", refusal.message);
}

#[test]
fn the_local_port_the_spec_and_the_url_have_one_form_each() {
    for (port, local) in [(80, 8080), (443, 8443), (22, 8022), (1023, 9023), (1024, 1024), (3000, 3000), (65535, 65535)]
    {
        assert_eq!(local_default(port), local, "{port}");
    }
    assert_eq!(spec(8080, "127.0.0.1", 80), "8080:127.0.0.1:80");
    assert_eq!(spec(3000, "::1", 3000), "3000:[::1]:3000");
    assert_eq!(url(8080), "http://localhost:8080/");
    // Each spec is one that -L reads, so the forward cannot be refused as a spec after the URL.
    for host in ["127.0.0.1", "::1", "10.1.2.3"] {
        let text = spec(8080, host, 80);
        assert!(local_spec::local(&text).is_ok(), "{text}");
    }
}

#[test]
fn a_destination_that_the_probe_does_not_take_names_target() {
    for destination in ["node://web", "iroh:ticket", "derp:ticket"] {
        let a = args(&["open", destination]);
        let p = plan(&a).unwrap();
        let refusal = resolved(&a, &p, &Env::from_process()).unwrap_err();
        assert!(refusal.message.contains("--target PORT"), "{destination}: {}", refusal.message);
        assert_eq!(refusal.code, EXIT_USAGE);
    }
}
