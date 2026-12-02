//! The notes of `podssh serve` on SSH certificates (T-1078): a user
//! certificate of a trusted CA, its checks and its options; the revoked keys;
//! and the host certificate. Apart from `notes_serve` so that each file stays
//! short; `notes_serve` names these paragraphs.

/// A user certificate: where its CA is trusted, and what is checked.
pub const USER: &str = "A user certificate (a key signed by ssh-keygen -s CA, or podssh keygen -s) logs in by its CA. \
     A line of --trusted-user-ca-keys FILE trusts a CA: one public key a line, as sshd's TrustedUserCAKeys. A key \
     line of authorized_keys with the option cert-authority trusts one too. The key of a cert-authority line is a CA \
     alone: it never logs in as itself. A certificate logs in when each of these holds, as sshd checks them: it is a \
     user certificate, not a host's; its CA did not sign it with ssh-rsa, whose SHA-1 OpenSSH refuses since 8.2, and \
     its CA's signature verifies; the time is inside its validity, its start taken 60 s early for a CA whose clock \
     runs ahead (its end has no such grace); it is not revoked (below); it names a principal that serve takes; and \
     serve knows each of its critical options.";

/// The principal: the account's, never the login name.
pub const PRINCIPAL: &str = "The principal is the account's, never the login name. Each login of serve gets the one \
     account that runs it, so a name that the client asks for grants nothing. A certificate of another person is \
     refused, even when the client logs in under that person's name. A certificate must name one of the principals of \
     its cert-authority line's principals=\"NAME,...\"; else one of --cert-principals NAME,...; else the name of the \
     account that runs serve, in the user database (never USER or LOGNAME), as sshd asks for the target account's \
     name. Where the account has no name there, a CA with no principals= refuses the start (78) until \
     --cert-principals names them. A certificate that names no principal is refused (sshd takes one under a \
     cert-authority line). serve's line names the principal that was taken.";

/// The options of a certificate, its end, a reload, and a shared shell.
pub const OPTIONS: &str = "The critical options of a certificate are rules of the login: force-command runs in place \
     of each command, as command= does, and a line whose command= forces another refuses the certificate; \
     source-address must hold the client's address, which serve knows only on a TCP socket (on a pipe, no address \
     matches); verify-required asks a security key to verify the user. Any other critical option refuses the \
     certificate. Each permit- extension that the certificate lacks (permit-pty, permit-port-forwarding, \
     permit-agent-forwarding, permit-X11-forwarding, permit-user-rc) turns that permission off; a cert-authority \
     line's options hold too, the stricter of each. A security key's certificate logs in without a touch only where it \
     says no-touch-required (and, on a cert-authority line, the line does). The certificate's end is the key's expiry: \
     --revoke-ends-sessions ends its sessions at that second, and a SIGHUP that no longer trusts its CA ends them too. \
     At a SIGHUP, a --trusted-user-ca-keys file that is empty or gone trusts no CA, even when nobody can then log in: \
     that is how a CA that leaked is taken out with no restart; at the start it is refused (78). A shared shell's name \
     (--share) takes no revoked key and no certificate that is not valid now. Each refusal goes to serve's stderr with \
     the key's fingerprint, the certificate's ID, its serial and its CA, as the client hears Permission denied. podssh \
     ssh offers a user certificate as OpenSSH's ssh does: with -i KEY when KEY-cert.pub is beside KEY, or by \
     CertificateFile.";

/// `--revoked-keys`: a binary KRL, or a text list in ssh-keygen's words.
pub const REVOKED: &str = "--revoked-keys FILE names the keys that never log in, as sshd's RevokedKeys: as a key, as \
     the key of a certificate, or as the CA of a certificate. The file is a binary KRL, as ssh-keygen -k writes it \
     (OpenSSH's PROTOCOL.krl, known by its first bytes SSHKRL). Or it is text, one entry a line, in the words of \
     ssh-keygen's KRL spec: a public key or a certificate line as it stands, or after key:, sha1: or sha256:; hash: \
     SHA256:... for a key by its fingerprint; serial: N or serial: N-M; and id: KEYID. A KRL is read as sshd reads \
     it. Its serials (a list, a range or a bitmap) and its key IDs hold for the certificates of their section's CA. \
     Where the section names none, they hold for each CA; its keys are revoked by blob, by SHA-1 hash and by SHA-256 \
     hash. An extension of a KRL that is not critical is passed over, and so is its signature, each with a line: \
     serve, as sshd, does not check a KRL's signature, and trusts the file by its owner and its mode. A serial and an \
     ID of the text hold for the certificates of each CA; ssh-keygen names one CA for them. So the text can refuse \
     more than a KRL, never less. The file holds at most 16 MiB and 1048576 entries. A line, or a section of a KRL, \
     that cannot be read refuses the whole file, in one line that names it: the start ends with 78, and a SIGHUP \
     keeps the set before. The file is read again at each SIGHUP, with the keys and the CAs, so a revocation needs \
     no restart; with --revoke-ends-sessions it also ends the sessions of what it revokes.";

/// `--host-certificate`: offered beside the host key.
pub const HOST: &str = "--host-certificate FILE is the host key's certificate, as ssh-keygen or podssh keygen writes \
     it for a host (HOSTKEY-cert.pub beside HOSTKEY.pub). serve offers it beside the plain key. A client may trust \
     the CA by a @cert-authority line of its known_hosts. It then takes the certificate with no prompt and records \
     nothing, when the host's name is one of its principals; a client that does not trust the CA checks the plain key, as before. At the start, \
     these are refused (78): a file that does not read, a user certificate, and the certificate of another key. So \
     are one whose CA's signature does not verify, and one that expired; one that starts later is said. A line names its CA, its principals \
     and its end. podssh ssh checks a host certificate against the @cert-authority lines of known_hosts. It refuses \
     one for another name, an expired one, or one marked @revoked, each with a line that says which (exit 255).";
