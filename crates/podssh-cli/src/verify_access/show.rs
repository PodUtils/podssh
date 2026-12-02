//! The rows of `verify-access` as lines and as one JSON object, and the
//! exit that they give. The keys of the JSON are stable: a monitor reads
//! them, as it reads those of `ping --json`.

use std::time::Duration;

use serde_json::{json, Map, Value};

use super::check::{Row, Step};
use super::Unlisted;

/// The version of the object's form.
pub(super) const SCHEMA: u32 = 1;

/// 0 when each required road passed; else the code of the first required
/// road that failed.
pub(super) fn exit(rows: &[Row]) -> i32 {
    rows.iter().find(|row| row.required && !row.ok()).map_or(0, |row| row.code)
}

/// A time in milliseconds, to a thousandth.
fn ms(time: Duration) -> f64 {
    (time.as_secs_f64() * 1_000_000.0).round() / 1000.0
}

/// One line for each road, then whether each required road passed.
pub(super) fn lines(target: &str, rows: &[Row]) -> Vec<String> {
    let mut lines: Vec<String> = rows.iter().map(|row| line(target, row)).collect();
    let required = rows.iter().filter(|row| row.required).count();
    let failed = rows.iter().filter(|row| row.required && !row.ok()).count();
    lines.push(match failed {
        0 => format!("{target}: each required road passed ({required})"),
        n => format!("{target}: {n} of {required} required roads failed"),
    });
    lines
}

/// The line of one road.
fn line(target: &str, row: &Row) -> String {
    let road = format!("{target}: {} ({})", row.id, row.name);
    if !row.checked {
        return format!(
            "{road}: not checked: a fallback, which starts only when each road before it failed; --road {} checks it",
            row.id
        );
    }
    let steps: Vec<String> = row.passed.iter().map(|(step, at)| format!("{} {:.1} ms", step.word(), ms(*at))).collect();
    let peer = row.peer.as_ref().map(|key| format!("; the node's key {key}")).unwrap_or_default();
    match &row.error {
        None => format!("{road}: ok: {}{peer}", steps.join(", ")),
        Some(why) => {
            let step = row.step.map_or("the start", Step::word);
            let after = match steps.is_empty() {
                true => String::new(),
                false => format!(" after {}", steps.join(", ")),
            };
            let optional = if row.required { "" } else { " (not required)" };
            format!("{road}: failed at {step}{after}{optional}: {why} (exit {}){peer}", row.code)
        }
    }
}

/// The object of one road.
fn road_value(row: &Row) -> Value {
    let mut times = Map::new();
    for step in Step::ALL {
        times.insert(step.word().into(), row.at(step).map_or(Value::Null, |at| json!(ms(at))));
    }
    json!({
        "road": row.id,
        "name": row.name,
        "required": row.required,
        "checked": row.checked,
        "ok": row.ok(),
        "step": row.step.map(Step::word),
        "ms": times,
        "peer": row.peer,
        "method": row.method,
        "error": row.error,
        "code": row.code,
    })
}

/// The run as one JSON object, also when no road could be listed.
pub(super) fn json(target: &str, found: &Result<Vec<Row>, Unlisted>, code: i32) -> Value {
    let (roads, error) = match found {
        Ok(rows) => (rows.iter().map(road_value).collect::<Vec<_>>(), None),
        Err(unlisted) => (Vec::new(), Some(unlisted.why.clone())),
    };
    json!({
        "schema": SCHEMA,
        "podssh": crate::help::version(),
        "target": target,
        "roads": roads,
        "error": error,
        "exit": code,
    })
}

#[cfg(test)]
mod tests {
    use super::super::roads::Listed;
    use super::*;

    fn row(id: &str, required: bool) -> Row {
        let road = Listed { id: id.into(), name: format!("the {id} road"), fallback: !required, read: None };
        Row::listed(&road, required)
    }

    fn passed(id: &str) -> Row {
        let mut row = row(id, true);
        row.checked = true;
        row.step = Some(Step::Exec);
        let ms = Duration::from_millis;
        row.passed = vec![(Step::Reach, ms(12)), (Step::Channel, ms(30)), (Step::Login, ms(80)), (Step::Exec, ms(95))];
        row.peer = Some("SHA256:abc".into());
        row.method = Some("publickey");
        row
    }

    fn refused(id: &str) -> Row {
        let mut row = row(id, true);
        row.checked = true;
        row.step = Some(Step::Login);
        row.passed = vec![(Step::Reach, Duration::from_millis(20))];
        row.fail(77, "Permission denied (publickey)".into());
        row
    }

    /// The keys of the object and of each road are stable, a step not
    /// reached is null, and the exit is the first required failure's code.
    #[test]
    fn the_json_has_stable_keys() {
        let rows = vec![passed("pair"), refused("iroh"), row("transit", false)];
        let code = exit(&rows);
        assert_eq!(code, 77);
        let doc = json("node://lab", &Ok(rows), code);
        let keys = |value: &Value| {
            let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
            keys.sort();
            keys
        };
        assert_eq!(keys(&doc), ["error", "exit", "podssh", "roads", "schema", "target"]);
        let roads = doc["roads"].as_array().unwrap();
        let want = ["checked", "code", "error", "method", "ms", "name", "ok", "peer", "required", "road", "step"];
        for road in roads {
            assert_eq!(keys(road), want, "{road}");
            assert_eq!(keys(&road["ms"]), ["channel", "exec", "login", "reach"], "{road}");
        }
        assert_eq!((roads[0]["ok"].as_bool(), roads[0]["ms"]["exec"].as_f64()), (Some(true), Some(95.0)));
        assert_eq!((&roads[0]["peer"], &roads[0]["method"]), (&json!("SHA256:abc"), &json!("publickey")));
        let failed = (&roads[1]["step"], &roads[1]["code"], &roads[1]["ms"]["login"]);
        assert_eq!(failed, (&json!("login"), &json!(77), &Value::Null));
        let fallback = (&roads[2]["checked"], &roads[2]["step"], &roads[2]["required"]);
        assert_eq!(fallback, (&json!(false), &Value::Null, &json!(false)));
        assert_eq!((doc["exit"].as_i64(), doc["schema"].as_u64()), (Some(77), Some(1)));
        let none = json("node://gone", &Err(Unlisted { code: 78, why: "no pair is stored".into() }), 78);
        assert_eq!((none["roads"].as_array().map(Vec::len), &none["error"]), (Some(0), &json!("no pair is stored")));
    }

    /// One line for each road, in the words of its end, then the verdict.
    #[test]
    fn each_road_has_its_line() {
        let rows = vec![passed("pair"), refused("iroh"), row("transit", false)];
        let lines = lines("node://lab", &rows);
        let first = "node://lab: pair (the pair road): ok: reach 12.0 ms, channel 30.0 ms, login 80.0 ms";
        assert_eq!(lines[0], format!("{first}, exec 95.0 ms; the node's key SHA256:abc"));
        let second = "node://lab: iroh (the iroh road): failed at login after reach 20.0 ms";
        assert_eq!(lines[1], format!("{second}: Permission denied (publickey) (exit 77)"));
        assert!(lines[2].contains("not checked: a fallback") && lines[2].ends_with("--road transit checks it"));
        assert_eq!(lines[3], "node://lab: 1 of 2 required roads failed");
        assert_eq!(super::lines("h", &[passed("relay")]).last().unwrap(), "h: each required road passed (1)");
        assert_eq!(exit(&[passed("relay"), row("direct", false)]), 0, "a fallback not checked fails nothing");
    }
}
