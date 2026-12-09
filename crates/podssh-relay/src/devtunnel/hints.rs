//! What to do next after a refusal of the Dev Tunnels road (T-1177). The
//! crate's line names the form of the credential that was sent (`with no
//! token`, `with a GitHub user token`, `with a tunnel access token`) and the
//! tunnel; the service's refusal does not say that it takes no anonymous
//! creation, so these words add it. Static text: no token goes in a hint.

use pod_devtunnel::{step_of, Step};

use super::{Class, Failure, ACCESS_FILE_ENV, TOKEN_FILE_ENV};

/// The hint for a failure of `step` and `class` that was sent with a
/// credential of `form` (`Road::form`); none where the crate's line says
/// enough.
pub fn hint_for(step: Option<Step>, class: Class, form: &str) -> Option<String> {
    match (step, class) {
        (Some(Step::Management), Class::Refused) => Some(refused(form)),
        (Some(Step::Management), Class::NotFound) => Some(
            "no tunnel answers to that name, or that id and cluster: check them (devtunnel list), and that the \
             tunnel has not expired"
                .to_string(),
        ),
        _ => None,
    }
}

fn refused(form: &str) -> String {
    if form == "no token" {
        // Microsoft refuses anonymous creation: "Anonymous does not have 'create' access scope".
        format!(
            "Dev Tunnels lets an anonymous client reach a tunnel only when its owner allowed anonymous access, and \
             it never lets one create a tunnel: a host with no login runs with a token, and a client of another's \
             tunnel sets {ACCESS_FILE_ENV} (devtunnel token TUNNEL --scopes connect) or {TOKEN_FILE_ENV}"
        )
    } else if form == "a tunnel access token" {
        "the tunnel's access token is refused: it may have expired, or be for another tunnel or another scope \
         than connect"
            .to_string()
    } else {
        format!(
            "the user token is refused: it may have expired, or its account may have no access to this tunnel; \
             replace the token of {TOKEN_FILE_ENV}"
        )
    }
}

/// [`hint_for`] for `failure` of a road whose credential has `form`.
pub fn hint_of(failure: &Failure, form: &str) -> Option<String> {
    hint_for(step_of(failure), failure.class, form)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for each form: a refusal of the management API names the
    /// variable to set, and never holds more than static words.
    #[test]
    fn devtunnel_a_refusal_hints_by_the_form_that_was_sent() {
        let rows: &[(&str, &[&str])] = &[
            ("no token", &["never lets one create", ACCESS_FILE_ENV, TOKEN_FILE_ENV, "anonymous access"]),
            ("a tunnel access token", &["access token is refused", "another tunnel"]),
            ("a GitHub user token", &["user token is refused", TOKEN_FILE_ENV]),
            ("an AAD user token", &["user token is refused"]),
            ("a bearer user token", &["user token is refused"]),
        ];
        for (form, words) in rows {
            let hint = hint_for(Some(Step::Management), Class::Refused, form).expect(form);
            for word in *words {
                assert!(hint.contains(word), "{form}: {hint}");
            }
            assert!(!hint.contains('\n'), "{form}: one line");
        }
        assert!(hint_for(Some(Step::Management), Class::NotFound, "no token").unwrap().contains("devtunnel list"));
        // Other stages and classes say enough in the crate's own line.
        for (step, class) in [
            (Some(Step::WebSocket), Class::Refused),
            (Some(Step::Management), Class::Unavailable),
            (None, Class::Refused),
        ] {
            assert_eq!(hint_for(step, class, "no token"), None, "{step:?} {class}");
        }
    }
}
