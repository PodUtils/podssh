//! The notes of the DNS road (T-875, T-877): doctor's `--dns-zone`, the
//! node's `--carrier dns:FILE` and its file in FILES, and their bound, the
//! owner's ruling Q107.

/// The note of `podssh doctor --dns-zone ZONE`.
pub(super) const DOCTOR: &str = "With --dns-zone ZONE, the section dns asks whether a resolver passes a TXT query \
     for a zone of your own, as the DNS road needs. ZONE follows the file's rule: two labels at least, none that \
     starts or ends with -. The resolver is --dns-server ADDR, else the first nameserver of \
     /etc/resolv.conf. First a UDP socket is opened toward it, which sends nothing. Where the host refuses UDP, the \
     line dns resolver says so, and nothing is sent. Then two queries go, each for a random name under ZONE, so \
     that no cache answers. The first has an OPT record of EDNS0 of 1232 bytes, the second none; each waits 3 s. \
     Each line gives the RCODE, the time, the size and the TC bit. It says whether the OPT record came back. It \
     names each record that is no TXT by its type: A, AAAA, CNAME, or the number. NOERROR and NXDOMAIN are ok: the resolver answered for the zone. SERVFAIL, \
     REFUSED, silence and an address in the answer are FAIL. A portal that answers each name itself gives that \
     address, and a resolver that rewrites answers gives it in the place of the TXT record. A datagram that answers another query is not taken. No HTTP proxy carries UDP, so the queries go \
     straight to the resolver. Nothing is sent without --dns-zone. The DNS road is a last resort: slow, and plain \
     to the resolver's operator.";

/// The note of `podssh node NAME TARGET --carrier dns:FILE` (T-877).
pub(super) const NODE: &str = "--carrier dns:FILE carries the node's stream in DNS, for a host that reaches a \
     resolver and nothing else. The client's bytes go up in names under a zone of your own; the node's come down \
     in TXT records. The road is pod-link's: an ARQ, and TLS 1.3 with each end's key pinned by the other. The node \
     needs a public address and UDP, and the zone delegated to it by an NS record. It answers at FILE's listen, a \
     listener that you ask for; PODSSH_LISTEN=no refuses it (78). A bind that the host refuses gives 77, as pipe's \
     listeners do. An address in use, or not of this host, gives 69. The node says that it serves only once it is \
     bound and its key is read. It takes the first client whose key is a peer of FILE, then serves that one \
     stream. The client sends to its resolver: resolver of FILE, else the first \
     nameserver of /etc/resolv.conf. A UDP socket toward it, which sends nothing, comes first. Where the host \
     refuses UDP, the run ends with one line (69), and nothing is sent. A resolver of FILE that is \
     https://NAME[:PORT]/PATH takes the queries as DNS over HTTPS instead, through HTTPS_PROXY when it is set: \
     no UDP, so no probe, and a 429 pauses the next query. At most 20 queries a second and 8 in \
     flight; FILE may lower them, never raise them (78). The road is slow: about 2.6 KB/s up and 18 KB/s down at \
     best. A resolver's operator sees about 2,000 queries an hour while it is idle, and can block the zone. It is \
     a last resort; podssh doctor --dns-zone says whether a resolver passes the zone.";

/// FILE in FILES.
pub(super) fn file() -> (Vec<String>, String) {
    (
        vec!["the file of --carrier dns:FILE".to_string()],
        "The DNS road of a carrier: NAME = VALUE lines. A line that starts with # is a comment; a # after a value \
         is refused. zone, the zone whose names carry the stream: two labels at least, none that starts or ends \
         with -. resolver, the client's: system (the default), IP[:PORT], or https://NAME[:PORT]/PATH, a resolver \
         of DNS over HTTPS whose certificate names NAME. listen, the node's IP:PORT of UDP. Each end refuses a \
         setting of the other end's (78). key-file, the path of this end's key file, which is required. podssh \
         makes it, private, where it does not exist; a line then gives its key for the other end. A key in the \
         place of the path is refused, and not shown. peer, the other end's key: on a client the node's, on a node \
         each client's, by spaces or commas. queries-per-second, more than 0 and at most 20; a fraction is \
         allowed. in-flight, 1 to 8. query-timeout and poll-max, in seconds, more than 0 and at most 60. answer, \
         in bytes, 512 to 4096 (1232 by default). A relative path is read beside FILE. On Unix, FILE must be \
         yours or root's, and nobody else may change it. A name that is no setting or is given twice, and a value \
         out of its bound, are refused (78). A refusal of one line names that line. A FILE that is no regular \
         file, such as a FIFO, or past 64 KiB is refused at once (78)."
            .to_string(),
    )
}
