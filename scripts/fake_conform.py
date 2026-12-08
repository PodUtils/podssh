"""Two faults of the stand-in relay (scripts/fake-relay.py) that `podssh
relay conform` must find (T-713): `headeronly` mints a token of one session
at `/v1/mint?once=1`, as podssh's relay role does, so that the check asks,
but takes a token of `/connect/` in its header alone, where the contract
takes the query too (T-1136); `wrongclose` (scripts/fake_lazy.py) answers a
client's Close before the dial with 1011. Each other mode takes the token in
the header or the query, as the contract says."""

import ipaddress
import urllib.parse

MODE = "normal"


def is_mint(path):
    """`/v1/mint`; and `/v1/mint?once=1` in the mode headeronly alone, so
    that the other modes answer it 404 as before."""
    return path == "/v1/mint" or (MODE == "headeronly" and path == "/v1/mint?once=1")


def minted(path, token, expires):
    """The answer of a mint: a token of one session says so."""
    body = {"token": token, "expires": expires, "scope": "forward"}
    if path.endswith("?once=1"):
        body["once"] = True
    return body


def token_ok(path, headers, token):
    """The token in the header, or in the query as the contract says; in
    the mode headeronly, in the header alone."""
    if headers.get("x-relay-token") == token:
        return True
    if MODE == "headeronly":
        return False
    query = urllib.parse.parse_qs(urllib.parse.urlsplit(path).query)
    return query.get("token") == [token]


def link_local(host):
    """A link-local address, the metadata service's among them: refused in
    each mode, as the contract's policy refuses it, so that the stand-in
    never dials one for a check of a refusal."""
    try:
        return ipaddress.ip_address(host.strip("[]")).is_link_local
    except ValueError:
        return False
