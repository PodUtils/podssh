//! The machine contract uses the same command and status tables as the manual.
use crate::flags::{self, Availability, FlagKind, VERBS};
use serde_json::{json, Map, Value};
use std::io::Write;

pub(crate) const V1: u32 = 1;

pub(crate) fn parsed(matches: &clap::ArgMatches) -> crate::parsed::Parsed {
    if matches.get_flag("json") {
        crate::parsed::Parsed::Compat
    } else {
        crate::parsed::Parsed::Usage("give podssh compat --json".into())
    }
}

fn document() -> Value {
    let mut commands = Map::new();
    let mut abilities = Vec::new();
    for verb in VERBS {
        if flags::availability(verb) != Availability::Works {
            continue;
        }
        let mut flags = Vec::new();
        for row in verb.flags.iter().chain([&flags::HELP_FLAG]).filter(|row| row.kind == FlagKind::Supported) {
            flags.push(row.spelling());
            match (verb.name, row.long) {
                ("mux", "lock-file") => abilities.push("mux.lock_file"),
                ("mux", "drain") => abilities.push("mux.drain"),
                ("mux", "no-start") => abilities.push("mux.no_start"),
                ("mux", "env-keep") => abilities.push("mux.env_keep"),
                ("mux", "result") => abilities.push("mux.sent_certain"),
                ("ssh", "jump-proxy") => abilities.push("jump.dial_program"),
                _ => {}
            }
        }
        commands.insert(verb.name.into(), json!(flags));
    }
    let mut codes = Map::new();
    for (code, text) in super::data::exit_codes() {
        let code = match code {
            super::data::Code::Remote => "N".to_string(),
            super::data::Code::Value(code) => code.to_string(),
        };
        codes.insert(code, json!(text));
    }
    let schemas = json!({
        "compat": V1, "doctor": V1, "ping": V1, "ping.node": V1, "ping.nodes": V1,
        "relay.status": V1, "relay.info": V1, "relay.trace": V1, "relay.conform": V1,
        "relay.rank": V1, "relay.pair_status": V1, "relay.rank_forget": V1, "mux.result": V1,
        "mux.error": crate::mux::home::answer::SCHEMA, "mux.home": crate::mux::home::answer::SCHEMA, "mux.frame": crate::mux::frame::SCHEMA,
        "man": pod_manual::model::SCHEMA, "status": crate::status::SCHEMA,
        "each": crate::each::record::SCHEMA, "ssh.result": crate::ssh::result::SCHEMA,
        "job.events": crate::job::events::SCHEMA, "health": crate::health::show::SCHEMA,
        "error_program": crate::error_program::report::SCHEMA, "verify-access": crate::verify_access::show::SCHEMA,
        "session": crate::session::wire::SCHEMA
    });
    json!({"schema": V1, "version": crate::help::version(), "abilities": abilities, "commands": commands,
           "schemas": schemas, "exit_codes": codes, "reason_words": crate::mux::home::answer::WORDS})
}

pub fn write(out: &mut dyn Write) -> i32 {
    if writeln!(out, "{}", document()).is_err() {
        crate::exitmap::sysexits::EX_IOERR
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_includes_the_supported_flags_statuses_and_words() {
        let doc = document();
        for verb in VERBS.iter().filter(|v| flags::availability(v) == Availability::Works) {
            let names = doc["commands"][verb.name].as_array().unwrap();
            for row in verb.flags.iter().filter(|r| r.kind == FlagKind::Supported) {
                assert!(names.contains(&json!(row.spelling())), "{} {}", verb.name, row.long);
            }
        }
        for (code, _) in super::super::data::exit_codes() {
            if let super::super::data::Code::Value(code) = code {
                assert!(doc["exit_codes"][code.to_string()].is_string());
            }
        }
        for word in crate::mux::home::answer::WORDS {
            assert!(doc["reason_words"].as_array().unwrap().contains(&json!(word)));
        }
        for ability in ["mux.lock_file", "mux.no_start", "mux.sent_certain", "mux.drain", "jump.dial_program"] {
            assert!(doc["abilities"].as_array().unwrap().contains(&json!(ability)), "{ability}");
        }
    }

    #[test]
    fn each_version_names_its_published_schema() {
        let doc = document();
        for (name, version) in doc["schemas"].as_object().unwrap() {
            let file = format!("{}/../../docs/schemas/{name}.v{version}.json", env!("CARGO_MANIFEST_DIR"));
            let schema: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
            assert_eq!(schema["properties"]["schema"]["const"], *version);
            if name == "compat" {
                let required = schema["required"].as_array().unwrap();
                assert_eq!(required.len(), doc.as_object().unwrap().len());
                assert!(required.iter().all(|key| doc.get(key.as_str().unwrap()).is_some()));
            }
        }
    }
}
