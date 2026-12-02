# tailjump and hop: what podssh and its siblings take

Read on 2026-12-02 at the operator's request: evil8io/tailjump and ethvor/hop, two young projects (each with no
stars, one author) that solve parts of what podssh's mesh does (M10, `docs/mesh.md`). This page says what each is,
and what podssh, podnet and podcrates take from it.

## evil8io/tailjump

**What it is.** `tj`, a point-to-site VPN to one Tailscale peer with Tailscale SSH on, in the manner of sshuttle (Go,
Apache-2.0, created 2026-09-11, active). It solves overlapping CIDRs that many subnet routers of one tailnet publish:
the user picks one peer, and only that peer's networks are routed.

**How it works.**

1. Tailscale SSH authenticates. The client uploads a helper (the same binary, `tj _remote`, Linux amd64 or arm64)
   to `$XDG_RUNTIME_DIR` or `$HOME/.cache/tj`; the helper deletes its own file at start and runs with no privilege.
2. The client captures TCP, UDP and ICMP echo with wireguard-go's TUN and gVisor's netstack. Each flow is a QUIC
   stream (a fork of quic-go with BBR, and Brutal from Hysteria) to the peer's tailnet address on UDP 7443 to 7452. The
   fallback is SSH channels under yamux, optionally one SSH connection for each protocol ("lanes": tcp, udp, icmp,
   dns), because its spike 10 measured DNS at 355 to 795 ms behind a bulk transfer on one connection.
3. The peer can publish a manifest (YAML: networks, exclusions, DNS servers and domains, checks), or the client pipes
   a POSIX discovery script over SSH: `ip route`'s connected subnets, `resolvectl`, and each cloud's metadata
   service (AWS, Azure, GCP, OCI) for the VPC's CIDR.
4. The session runs as a transient systemd unit, with split or full DNS through systemd-resolved, reconnects for 10
   minutes, and has `tj bench` and `tj doctor`. The client needs root (a sudoers rule that `tj setup` writes) and
   Linux.

**For podssh.** Partly, at a low priority. podssh already has exit nodes (T-431) and routes (T-432), and `--exit
NAME` scopes a session to one node, which solves the overlap by scope. A TUN client conflicts with rule 1 of
`AGENTS.md` (no privilege assumed) unless it is an opt-in that a probe allows. Filed:

- T-1095: `podssh node --routes auto`, a node's networks found by a probe at run time, as tailjump's discovery
  script finds them, with TCP checks for `doctor --net`.
- T-1096: DNS and UDP in a stream measured behind a bulk copy, and a lane of their own if slow (its spike 10).
- Already covered: the congestion control's switch (T-665), QUIC datagrams (T-304), a node's egress (T-431).

**For the siblings.** podnet ("bring your own network to restricted hosts: virtual networks") is where an L3 road
over a user-space netstack belongs, and podcrates' `pod-netstack` is its shared part. Asked as COORD issues: the
per-flow QUIC streams, the lanes for each protocol, the discovery of a peer's networks and its manifest.

## ethvor/hop

**What it is.** `hop` (Rust 2024, MIT, created 2026-11-24): an orchestrator, not a transport. It shells out to `ssh
-J`, `mosh`, `et`, `rsync`, `tailscale serve` and `cloudflared`. `devices.toml` lists several addresses for each
device (LAN, tailnet, ZeroTier, WireGuard, Cloudflare Access); `hop probe` connects to port 22 of each in parallel,
builds a graph of edges (asking `relay = true` peers for theirs), ranks each path of 1 to 3 hops by its summed RTT,
races the two best, and runs ssh with ProxyJump. `hop serve` exposes declared development servers through `tailscale
serve` or Cloudflare, and refuses when the Tailscale ACL lets an untrusted device reach them. It also sends
Wake-on-LAN through a device on the same LAN.

**For podssh.** Nothing as a carrier: a host whose only way out is HTTPS can use none of it. Its ideas are already
podssh's: the roads of a node race (`docs/mesh.md`), and the fastest wins, which ranks the paths by what they
measure; `-J` chains hops; a member relays for two others (T-169); `funnel` and `serve` expose a service. Wake-on-LAN
has no use on the hosts that podssh is for. No entry.

**For the siblings.** Nothing.
