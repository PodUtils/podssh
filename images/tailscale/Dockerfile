# Tailscale's own image, for the tailscaled nodes of scripts/ts-headscale.sh
# (T-334): the target, with Tailscale SSH, and the peer of OpenSSH's path.
# Pinned to the digest of its index (tailscale/tailscale:v1.104.4, Dependabot's
# GitHub #78 of 2026-11-01). headscale 0.29.7's table of client versions ends
# at an older release, but this one joins its tailnet: the harness's 14 runs
# passed on it in Actions (T-386).
FROM docker.io/tailscale/tailscale:v1.106.5@sha256:9119cc18a8d35d208f30dab95072c4311516c05f2419bc58b6f380008d10b387
