//! The line `ech` (T-642), in the section relay, after `http2`: what
//! Encrypted Client Hello did for the host that `http2` names, at the
//! connection of its `/health` above, from what the process kept of it and
//! with no connection of its own. It names the choice of the run (`auto` by
//! default, T-1173) and whether the host published a list in its HTTPS
//! record; then the name went sealed, and whether with the server's retry
//! configs; or why its hello named it (no list, a read of its record that
//! failed or that `auto` did not make, a refusal, or the 5 minutes after one).

use podssh_ws::ech::{self, Choice, Mode, Outcome};
use podssh_ws::Verdict;

use super::Report;

/// The line of the section relay, for `host`. Where `connected` is false (the
/// CONNECT was refused, the dial failed) no hello went, so the process kept
/// no outcome of a connection: the record's read that failed beside it says
/// nothing of a hello (T-1287).
pub(super) fn check(report: &mut Report<'_>, host: &str, connected: bool) {
    let outcome = if connected { ech::outcome(host) } else { None };
    report.line("ech", verdict(host, ech::mode(), outcome));
}

/// The verdict for the process's `mode`, in the words of the choice that
/// set it.
pub(super) fn verdict(host: &str, mode: Mode, outcome: Option<Outcome>) -> Verdict {
    verdict_of(host, ech::choice_for(mode), outcome)
}

/// The verdict: `ok`, a fact, whatever ECH did, as a hello that names the
/// host reaches it as before; `????` where no connection to the host was
/// made; `FAIL` where `strict` sent no plain hello, so that no session
/// reaches the host.
fn verdict_of(host: &str, choice: Choice, outcome: Option<Outcome>) -> Verdict {
    if choice == Choice::No {
        return Verdict::Ok {
            detail: "no: each hello names its host, and no record is read; PODSSH_ECH=auto (the default), or ECH \
                     auto in the settings file, seals a name that publishes a list in its HTTPS record"
                .into(),
        };
    }
    let word = choice.word();
    match outcome {
        None => Verdict::Unknown { why: format!("not measured: no connection to {host} was made (ECH {word})") },
        // The why of a strict failure names its host already: one prefix.
        Some(outcome @ Outcome::Strict(_)) => {
            let words = outcome.words(&ech::strict_words());
            let named = if words.starts_with(&format!("{host}:")) { String::new() } else { format!("{host}: ") };
            Verdict::Failed { detail: format!("{word}: {named}{words}") }
        }
        // The cooldown is kept in this process, so its failure was made by this run's own hello.
        Some(Outcome::Cooled) => Verdict::Ok {
            detail: format!(
                "{word}: {host}: {}; its sealed hello failed earlier in this run, so a plain hello named it",
                record(&Outcome::Cooled)
            ),
        },
        Some(outcome) => {
            let record = record(&outcome);
            Verdict::Ok { detail: format!("{word}: {host}: {record}; {}", outcome.words(&ech::strict_words())) }
        }
    }
}

/// Whether the host published a list, as the connection learned it.
fn record(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Sealed { .. } | Outcome::Refused(_) | Outcome::Cooled => "it publishes a list",
        Outcome::NotPublished => "it publishes no list",
        Outcome::ReadFailed(_) | Outcome::Strict(_) => "whether it publishes a list is not known",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `no` is a fact that says how to ask; each outcome of a connection is
    /// a fact that names the choice and the record; none is not measured;
    /// `strict` with no plain hello fails.
    #[test]
    fn each_outcome_is_its_verdict() {
        let off = verdict_of("r.test", Choice::No, Some(Outcome::Sealed { retried: false }));
        assert!(
            matches!(&off, Verdict::Ok { detail } if detail.starts_with("no: ") && detail.contains("PODSSH_ECH=auto")),
            "{off:?}"
        );
        let table: [(Choice, Option<Outcome>, &str, &str); 7] = [
            (
                Choice::Yes,
                Some(Outcome::Sealed { retried: true }),
                "yes: r.test: it publishes a list; the name went",
                "ok",
            ),
            (Choice::Auto, Some(Outcome::NotPublished), "auto: r.test: it publishes no list; the name publishes", "ok"),
            (Choice::Auto, Some(Outcome::ReadFailed("no read".into())), "auto: r.test: whether it publishes", "ok"),
            (
                Choice::Auto,
                Some(Outcome::Refused("a reset".into())),
                "auto: r.test: it publishes a list; the sealed",
                "ok",
            ),
            (
                Choice::Yes,
                Some(Outcome::Cooled),
                "yes: r.test: it publishes a list; its sealed hello failed earlier in this run, so a plain hello",
                "ok",
            ),
            (Choice::Auto, None, "not measured: no connection to r.test was made (ECH auto)", "????"),
            (
                Choice::Strict,
                Some(Outcome::Strict("r.test: a reset".into())),
                "strict: r.test: a reset; with PODSSH_ECH=strict",
                "FAIL",
            ),
        ];
        for (choice, outcome, start, label) in table {
            let verdict = verdict_of("r.test", choice, outcome.clone());
            let text = match &verdict {
                Verdict::Ok { detail } | Verdict::Failed { detail } => detail.clone(),
                Verdict::Unknown { why } => why.clone(),
            };
            assert!(text.starts_with(start) && verdict.label() == label, "{choice:?} {outcome:?}: {verdict:?}");
        }
        let strict = verdict_of("r.test", Choice::Strict, Some(Outcome::Strict("r.test: a reset".into())));
        assert!(matches!(&strict, Verdict::Failed { detail } if detail.contains("PODSSH_ECH=strict")), "{strict:?}");
        // A why that does not name the host gets one prefix; one that does gets none.
        let bare = verdict_of("r.test", Choice::Strict, Some(Outcome::Strict("a reset".into())));
        assert!(
            matches!(&bare, Verdict::Failed { detail } if detail.starts_with("strict: r.test: a reset")),
            "{bare:?}"
        );
        let text = |v: &Verdict| match v {
            Verdict::Failed { detail } => detail.matches("r.test:").count(),
            _ => 0,
        };
        assert_eq!((text(&strict), text(&bare)), (1, 1));
    }
}
