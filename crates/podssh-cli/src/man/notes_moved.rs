//! The manual's note on the exit codes of a byte pipe (`crate::moved`), apart
//! from `podssh operator`'s others for the length of that file.

pub(super) const OPERATOR: &str =
    "For a caller that has another way to the host: 64 to 70, 75, 77 and 78 are the code of a cause. Such a code says \
     that no byte of stdin was read, and that none went to stdout. The next way then loses nothing. After the first byte each \
     failure is 74, and its line ends with the cause as one word, as [cause: refused]. The words are usage, data, \
     no_input, unavailable, session, output, try_again, refused, config and failed. The first bytes of stdin go to the \
     node with this operator's proof, before the node said yes: that saves a round trip. So a refusal of the node \
     is 74 where stdin had bytes. --hold-stdin reads nothing before the yes. Each failure before it then has \
     the code of its cause, for one round trip more. With --no-e2e the yes is the first byte of the TARGET, or 5 s \
     of its silence. podssh proxy and pipe have the same flag and the same rule. podssh mux connect has the rule, and \
     reads stdin only once the mux took its stream.";
