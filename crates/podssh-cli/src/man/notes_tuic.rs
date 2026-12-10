//! The notes of `--tuic` (T-581) for `podssh ssh`, apart from the others so
//! that each file stays short.

pub const SSH_TUIC: &str = "--tuic FILE reaches the first hop through TUIC servers that you run (sing-box, mihomo, \
     shoes, Itsusinn's tuic), in place of the relay. It goes over QUIC where UDP passes: TUIC version 5, a server \
     that takes a user's UUID and a token of its password, then the target, and dials it. FILE must be yours and \
     closed to others (chmod 600), as each secret file is: each line is a share link as panels and clients give it, \
     tuic://UUID:PASSWORD@HOST:PORT, then ?sni= (or peer=) and alpn= (a comma list; h3 when none), joined by &, \
     and #TAG; # starts a comment. congestion_control, udp_relay_mode, disable_sni and reduce_rtt pass: the \
     first is the sender's own and no server reads it, and this road carries no UDP of its own. A certificate that is \
     not checked (allow_insecure), a version other than 5, and a line that cannot be read are refused (78). The line \
     is named by its number and never its text. QUIC is UDP, which no HTTP proxy carries, so the road goes \
     beside HTTPS_PROXY, and only where a probe found that UDP reaches the server: one QUIC packet of a reserved \
     version, which a server of QUIC answers at once; with no answer within 1 s the server is not tried, and \
     the line says that UDP does not pass. Then TLS 1.3 inside QUIC, checked for sni (else HOST) with podssh's \
     trust (--ca-file); the token is 32 bytes of TLS's keying material exporter, the UUID its label and the \
     password its context, so neither crosses; and a heartbeat each 10 s while the session lives. Under \
     PODSSH_ECH=strict, a server whose sni is a dotted name is not tried, and nothing is sent (69; ssh 255): QUIC's \
     hello cannot be sealed. TUIC has no \
     answer: the servers are tried in the order of the file, and each waits up to 10 s for the target's version \
     line. A server that closes the connection did not take the UUID or the password. Its words are said (ssh 255, as \
     for each first hop that it does not reach); one that ends the stream with no byte could not reach the target, or \
     its rules refuse it. Itsusinn's tuic refuses a loopback or private target unless its experimental drop_loopback \
     and drop_private are off; each gives way to the next, and -v says the address \
     that QUIC reached. The host key of SSH protects the session, as on each road: the server sees the \
     target's name and SSH's encrypted bytes. A run has one road: --relay-host, --relay-failover, --direct, \
     --forwarder, --shadowsocks, --via, --vless, --trojan, --wstunnel, --chisel, -4 and -6 cannot go with it (64). Nor \
     can a destination with a road of its own.";

/// The note of `podssh proxy --tuic` (T-581).
pub const PROXY_TUIC: &str = "podssh proxy --tuic FILE carries the pipe through the TUIC servers of FILE, in order, \
     where UDP passes. It takes no relay, as podssh ssh does (see its notes); the flag wins over PODSSH_CHISEL, \
     PODSSH_WSTUNNEL and PODSSH_VIA. A TUIC server never answers the request, so a pipe whose client speaks first \
     takes the stream after 3 s of silence. The end of stdin closes the stream's way up, which the server passes on to \
     the target.";

/// The note of `podssh doctor --tuic` (T-581).
pub const DOCTOR_TUIC: &str = "With --tuic FILE, the section tuic gives a line for each server of FILE, after the \
     roads over TCP and Hysteria's: whether UDP reaches its port, and the time of the session through it. Then the \
     section opens a session through it to github.com port 22, whose host key must be one that GitHub publishes. Where \
     the probe gets no answer, the line says that UDP does not pass here, with no wait for QUIC.";
