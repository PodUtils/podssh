"""The allowance of the listener scan of scripts/check-repo.py (check 6): each
pattern that makes or names a listening socket, and the files outside a
crate's tests/ where it may stand. Apart from check-repo.py so that each file
stays within 500 lines (T-400).
"""

# Each pattern that makes or names a listening socket, and the files outside
# a crate's tests/ where it may stand. A listener that the user asks for, and
# that a probe allows, joins its row in the commit that adds it, with the
# flag that asks for it and the probe that allows it.
LISTENER_RULE = "no listener unless the user asks for it and a probe at run time allows the bind"
LISTENERS = {
    # The listening side of `podssh pipe`, which the user asks for with
    # unix-listen:, tcp-listen:, http-listen: or ws-listen: (T-177, T-367,
    # T-368): the bind itself is the probe, and PODSSH_LISTEN turns it off;
    # pipe/serve.rs binds each.
    # And the target of the tests of -R (T-035), on the loopback, and the
    # stand-in agent of the tests of -A (T-036), on a socket in a scratch
    # directory: test modules of src/ that reach the crate's own login. And
    # -L and -D of `podssh ssh` (T-038), which the user asks for: the bind and
    # the listen, before anything connects, are the probe, and PODSSH_LISTEN
    # turns them off.
    # And the relay as a role of podssh
    # (T-169, Q63), which the user asks for with `podssh relay serve --listen
    # ADDR:PORT`: the bind is the probe, and PODSSH_LISTEN turns it off;
    # its QUIC (T-667) takes the bound listener's address, and its test binds
    # one on the loopback. And the stand-in of ZeroTier's relay (T-733),
    # for tests alone, on the loopback, and the stand-in bucket of the S3
    # API (T-725), a test module of src/ that its tests/ start too. And the
    # target that the exit behind a quick tunnel dials in its tests (T-459),
    # on the loopback, as the node's real dial reaches it. And `podssh serve
    # --listen ADDR` (T-124), which the user asks for: the bind is the probe,
    # before the capability drop, and PODSSH_LISTEN turns it off; its tests
    # bind port 0 on the loopback and a socket in a scratch directory. And
    # `podssh serve --remote-listen` (T-123, step 4), which the user asks
    # for: a listener on 127.0.0.1 for each -R, the bind its probe, after
    # PODSSH_LISTEN at serve's start.
    # And the sockets of a deployment's middleware (T-1133), each asked for by
    # a flag of `podssh relay serve`, after PODSSH_LISTEN at its start, each
    # bind its probe: `--http-listen` (relay_serve/plain.rs), `--stun`
    # (relay_serve/udp.rs, served by serve/stun.rs, whose test binds the
    # loopback); `--iroh-qad` is iroh-relay's own server, which binds in the
    # crate.
    # And the tests of the link of a warm mux (#458), a test module of src/
    # that finds a free port for a stock sshd and plays a server that says
    # nothing, on the loopback.
    # And the unit test of the role's socket options (T-1138), a listener on the
    # loopback that a test module of src/ binds.
    # And the tests of the link of a warm mux (#458): a server and a way in
    # front of it, on the loopback.
    # And `podssh mux helper` (#460), which a mux starts on its machine for a
    # `-R` that its user asked for, where the sshd there forbids forwards: it
    # binds the loopback alone, the bind its probe, and ends with its session.
    # And the test of who holds a port, on the loopback.
    "TcpListener": [
        "crates/podssh-ssh/src/warm/helper/far.rs",
        "crates/podssh-cli/src/mux/engine/tunnels/script_tests.rs",
        "crates/podssh-cli/src/mux/engine/link/ssh/tests.rs",
        "crates/podssh-relay/src/serve/sockets.rs",
        "crates/podssh-cli/src/relay_serve/plain.rs",
        "crates/podssh-cli/src/serve_listen_forward.rs",
        "crates/podssh-cli/src/serve_listen.rs",
        "crates/podssh-cli/src/serve_listen_tests.rs",
        "crates/podssh-cli/src/exit/tunnel_tests.rs",
        "crates/podssh-cli/src/relay_serve.rs",
        "crates/podssh-cli/src/relay_serve/quic.rs",
        "crates/podssh-cli/src/pipe/listen.rs",
        "crates/podssh-cli/src/mux/engine/link/ssh/tests.rs",
        "crates/podssh-ssh/src/remote_tests.rs",
        "crates/podssh-cli/src/ssh/local_bind.rs",
        "crates/podssh-zerotier/src/stand_in.rs",
        "crates/podssh-relay/src/bucket/standin.rs",
    ],
    # The control socket of `podssh ssh -M` (T-039), which the user asks for:
    # pipe/listen.rs makes it before anything connects (the probe), and the
    # master serves it; its tests make one in a scratch directory. And the
    # target of the tests of -R to a socket on this host (T-365), in one. And
    # a socket file in the directory of `ws-listen --cover`'s tests (T-639),
    # which the cover must refuse to serve as it is no regular file.
    # And the owner's socket of `podssh relay serve --cover`, which the user
    # asks for with --control-socket PATH and which serves the documents that
    # the cover moved off the public listener (T-767, #225): a socket of mode
    # 0600 beside the role, no network bind, and a path that exists already is
    # refused. pod-core's `bind_staged` binds it in a private stage beside
    # the path, through a short way to the stage where a socket's address
    # cannot hold the path, and links it to the path (T-857). And the test of
    # StreamLocalBindUnlink of -L (T-962), which leaves a stale socket in a
    # scratch directory for the refusal to find. And the test of a copy's
    # destination that is a socket (T-1038), which cp must refuse to write.
    # And `podssh mux start` (T-1082), which the user asks for: on Unix the
    # control socket of -M above, through `podssh ssh`, after PODSSH_LISTEN;
    # on Windows a named pipe of this user's (mux/win_pipe.rs), after
    # PODSSH_LISTEN, its first instance the probe. No pattern of this scan
    # names a named pipe; the file is named here so that a reader finds it.
    # With --home on Unix, `mux start` serves a socket of mode 0600 that
    # pipe/listen.rs makes for it (mux/unix_sock.rs), after PODSSH_LISTEN too.
    # And the stand-ins of a box's two sockets of podvm (T-1085), for the
    # tests of serve's link into a box alone, in a scratch directory; serve
    # itself only connects to podvm's sockets.
    # And `podssh serve`'s agent socket of a login shell (T-1166), which the
    # client asks for with -A and serve's user allows by the key's rules: a
    # socket of mode 0600 in a directory of 0700, after PODSSH_LISTEN, the
    # bind its probe; a refused bind starts the shell without it.
    # And the stream of each process of a home of `podssh mux`, which the user
    # asks for with `mux start --home`: a socket of mode 0600 in a directory
    # of 0700, after PODSSH_LISTEN, the bind its probe (pipe/listen.rs binds
    # it; mux/home/listen.rs names its type and publishes it by a rename).
    "UnixListener": [
        "crates/podssh-ssh/src/server/agent_relay.rs",
        "crates/podssh-cli/src/cp/special_tests.rs",
        "crates/podssh-cli/src/pipe/cover_tests.rs",
        "crates/podssh-cli/src/pipe/listen.rs",
        # Its tests alone: a stand-in of the engine in a private directory.
        "crates/podssh-cli/src/mux/client_exec/tests.rs",
        "crates/podssh-cli/src/mux/home/listen.rs",
        "crates/podssh-relay/src/serve/control.rs",
        "crates/podssh-cli/src/ssh/local_bind.rs",
        "crates/podssh-ssh/src/agent_forward_tests.rs",
        "crates/podssh-ssh/src/keys_agent_tests.rs",
        "crates/podssh-cli/src/mux/engine/link/ssh/tests.rs",
        "crates/podssh-ssh/src/remote_tests.rs",
        "crates/podssh-ssh/src/mux/master.rs",
        "crates/podssh-ssh/src/mux/tests.rs",
        "crates/podssh-cli/src/mux/unix_sock.rs",
        "crates/podssh-ssh/src/server/podvm_link_tests.rs",
    ],
    # A node's UDP TARGET (T-168), which the user names (`podssh node NAME
    # udp:HOST:PORT`): each flow is a socket of port 0, connected to the
    # target, made only after the node's probe made and closed one. And the
    # quick tunnel over QUIC (T-301), which the user asks for with `podssh
    # node --quick-tunnel`: one socket of port 0 for its one connection to
    # the edge, only with no proxy set; a bind that fails is the probe's
    # answer, and the node takes HTTP/2. And the quick tunnel's probe of
    # UDP before QUIC (T-400), with the same flag and only with no proxy set:
    # a socket of port 0 for each address probed, connected to it, which
    # sends one packet and closes within 300 ms; doctor's --full sends it too.
    # And the relay role's QUIC (T-667), which the user asks for with `podssh
    # relay serve --listen ADDR:PORT --quic yes`: UDP at the listener's own
    # address and port, bound with it after PODSSH_LISTEN, the bind its probe,
    # held by relay_serve.rs and served by the role's endpoint. A client's
    # race of QUIC binds through quick/quic.rs and probes through
    # quick/probe.rs, as above, only with no proxy set.
    # And doctor's line nat (T-641, the call of Q86 that the operator is to
    # confirm): one socket of port 0, not connected while it asks two STUN
    # servers in turn, 3 tries of 1 s each, taking only their answers, then
    # connected to the first that answered to read this host's address, and
    # closed; PODSSH_STUN=no and PODSSH_OFFLINE send nothing; its tests' stand-in
    # STUN servers on the loopback.
    # And the Hysteria 2 road (T-580), which the user asks for with
    # `--hysteria FILE`, only where no proxy is set for the server's host: its
    # probe of UDP, a socket of port 0 for each address probed, connected to
    # it, which sends its packet three times and closes within 1.5 s; then
    # one socket of port 0 for its one connection, through pod-quic's
    # endpoint, wrapped in Salamander where the link names it (quic.rs); and
    # the tests of Salamander's wrapper, on the loopback.
    # And the DNS road's lines in doctor (T-875, the owner's ruling Q107),
    # only with `--dns-zone ZONE`: the probe of UDP, a socket of port 0
    # connected to the resolver, which sends nothing (dns_road.rs); then two
    # queries, each from a socket of port 0 connected to the resolver alone,
    # 3 s each (doctor/dns_zone.rs); and their tests' stand-in resolvers on
    # the loopback. And the DNS road (T-877, Q107), only with `--carrier
    # dns:FILE`: the client's probe as above, then pod-link's one socket of
    # port 0 toward the resolver; the node's UDP listener at FILE's `listen`,
    # which the user asks for, after PODSSH_LISTEN, the bind its probe
    # (carrier_dns.rs); and its tests' silent socket on the loopback.
    "UdpSocket": [
        "crates/podssh-cli/src/relay_serve/udp.rs",
        "crates/podssh-relay/src/serve/stun.rs",
        "crates/podssh-cli/src/carrier_dns_tests.rs",
        "crates/podssh-cli/src/dns_road.rs",
        "crates/podssh-cli/src/doctor/dns_zone.rs",
        "crates/podssh-cli/src/doctor/dns_zone_tests.rs",
        "crates/podssh-ws/src/hysteria/probe.rs",
        "crates/podssh-relay/src/udp/flow.rs",
        "crates/podssh-relay/src/quick/quic.rs",
        "crates/podssh-relay/src/quick/probe.rs",
        "crates/podssh-relay/src/serve/quic.rs",
        "crates/podssh-cli/src/relay_serve.rs",
        "crates/podssh-cli/src/relay_serve/quic.rs",
        "crates/podssh-cli/src/doctor/nat.rs",
        "crates/podssh-cli/src/doctor/nat_tests.rs",
    ],
    # The bind probes of `podssh doctor`, which close at once and never listen;
    # and the commands that make the iroh road's endpoint (pod-iroh of
    # PodUtils/podcrates binds it, after its probe of UDP): `podssh node
    # --iroh`, `podssh ssh iroh:` (T-163) and the race of `podssh ssh
    # --iroh-ticket` (T-164). And `podssh agent`
    # (T-034), which the user starts: it binds through `podssh pipe`'s
    # listener, after PODSSH_LISTEN, and the bind is its probe. And the
    # flows of a node's UDP TARGET (T-168), as above. And the daemon of
    # `podssh session start` and `serve` (T-186), which the user asks for:
    # it binds through the same listener, after PODSSH_LISTEN, before it
    # connects, and the bind is its probe. And the quick tunnel over QUIC
    # (T-301) and its probe of UDP (T-400), as above. And
    # `podssh exit --listen` (T-431), which the user asks for: it binds
    # through `podssh pipe`'s listener, after PODSSH_LISTEN, on a loopback
    # address alone, and the bind is its probe. And the tests of a service's
    # journal (T-640): a datagram socket in a scratch directory that stands
    # for the journal's own and reads what the sink sent; the sink itself
    # binds nothing. And the socket file of `ws-listen --cover`'s tests
    # (T-639), as above. And the relay role's QUIC (T-667), as above. And the
    # tests of `relay serve`'s bind, then its drop of capabilities (T-629),
    # beside it so that it stays within 500 lines: the loopback's port 0. And
    # doctor's line nat and its stand-ins (T-641), as above. And the Hysteria 2
    # road's probe, its connection's socket and the tests of Salamander's
    # wrapper (T-580), as above. And the stand-in bucket (T-725), as above.
    # And the DNS road's lines in doctor and their tests (T-875), and the
    # road's node and its tests (T-877), as above. And serve's listener of
    # -R (T-123, step 4), as above. And the node's call of the DNS road's
    # bind before it says that it serves (T-908), the same listener. And the
    # stand-ins of podvm's sockets (T-1085), as above. And serve's agent
    # socket (T-1166), as above, which program.rs asks for at a shell's
    # start, and its test, in the system's temporary directory.
    # And the link's tests, as above.
    "bind(": [
        "crates/podssh-cli/src/mux/client_exec/tests.rs",
        "crates/podssh-ssh/src/warm/helper/far.rs",
        "crates/podssh-cli/src/mux/engine/tunnels/script_tests.rs",
        # The -L and -D that a mux keeps (#460), through ssh/local_bind.rs.
        "crates/podssh-cli/src/mux/engine/tunnels.rs",
        "crates/podssh-cli/src/mux/engine/tunnels/local.rs",
        "crates/podssh-cli/src/mux/engine/link/ssh/tests.rs",
        "crates/podssh-ssh/src/server/agent_relay.rs",
        "crates/podssh-ssh/src/server/agent_relay_tests.rs",
        "crates/podssh-ssh/src/server/program.rs",
        "crates/podssh-relay/src/serve/sockets.rs",
        "crates/podssh-cli/src/relay_serve/plain.rs",
        "crates/podssh-cli/src/relay_serve/udp.rs",
        "crates/podssh-relay/src/serve/stun.rs",
        "crates/podssh-cli/src/cp/special_tests.rs",
        "crates/podssh-cli/src/serve_listen_forward.rs",
        "crates/podssh-cli/src/carrier_dns.rs",
        "crates/podssh-cli/src/node_carrier.rs",
        "crates/podssh-cli/src/carrier_dns_tests.rs",
        "crates/podssh-cli/src/dns_road.rs",
        "crates/podssh-cli/src/doctor/dns_zone.rs",
        "crates/podssh-cli/src/doctor/dns_zone_tests.rs",
        "crates/podssh-cli/src/serve_listen.rs",
        "crates/podssh-cli/src/serve_listen_tests.rs",
        "crates/podssh-cli/src/exit/tunnel_tests.rs",
        "crates/podssh-relay/src/bucket/standin.rs",
        "crates/podssh-ws/src/hysteria/probe.rs",
        "crates/podssh-ws/src/hysteria/quic.rs",
        "crates/podssh-ws/src/hysteria/salamander.rs",
        "crates/podssh-cli/src/doctor/nat.rs",
        "crates/podssh-cli/src/doctor/nat_tests.rs",
        "crates/podssh-cli/src/journal/tests.rs",
        "crates/podssh-cli/src/pipe/cover_tests.rs",
        "crates/podssh-relay/src/serve/control.rs",
        "crates/podssh-cli/src/exit/listen.rs",
        "crates/podssh-cli/src/relay_serve.rs",
        "crates/podssh-cli/src/relay_serve/quic.rs",
        "crates/podssh-cli/src/relay_serve/tests.rs",
        "crates/podssh-relay/src/udp/flow.rs",
        "crates/podssh-relay/src/quick/quic.rs",
        "crates/podssh-relay/src/quick/probe.rs",
        "crates/podssh-cli/src/agent/serve.rs",
        "crates/podssh-cli/src/session/daemon.rs",
        "crates/podssh-cli/src/doctor/unix.rs",
        "crates/podssh-cli/src/pipe/listen.rs",
        "crates/podssh-cli/src/pipe/listen_win.rs",
        "crates/podssh-cli/src/pipe/serve.rs",
        "crates/podssh-cli/src/node_iroh.rs",
        "crates/podssh-cli/src/ssh/iroh/dial.rs",
        "crates/podssh-cli/src/ssh/iroh/race.rs",
        "crates/podssh-cli/src/mux/engine/link/ssh/tests.rs",
        "crates/podssh-ssh/src/remote_tests.rs",
        "crates/podssh-ssh/src/agent_forward_tests.rs",
        "crates/podssh-ssh/src/keys_agent_tests.rs",
        "crates/podssh-cli/src/ssh/local_bind.rs",
        "crates/podssh-ssh/src/mux/tests.rs",
        "crates/podssh-zerotier/src/stand_in.rs",
        "crates/podssh-ssh/src/server/podvm_link_tests.rs",
    ],
    # And the Tor road's TCP provider (T-353): Arti's trait asks each
    # provider for a listen method, and podssh's refuses each call with an
    # error, binding nothing.
    # And a member of ZeroTier's road (T-733), whose test waits for a
    # connection inside the network: a socket of smoltcp in the process, on
    # pod-netstack's stack, no socket of the system; and the node of the pair's road,
    # which waits the same way at its 6plane address.
    # And the echo of the live test with two nodes of `podssh ts` (T-106),
    # node A, which its example and its test start: a socket of the fork's
    # smoltcp on the node's own tailnet stack, in the process, no socket of
    # the system; nothing outside the tailnet reaches it, and no command of
    # the binary starts it.
    # And what a warm connection is asked for (#459): `listen` there is a
    # request to the far side (tcpip-forward), which listens; nothing binds
    # here (warm/upstream.rs, and the mux's answer to it in mux/engine/).
    "listen(": [
        "crates/podssh-ssh/src/warm/endpoint.rs",
        "crates/podssh-ssh/src/warm/listeners.rs",
        "crates/podssh-ssh/src/warm/listeners_tests.rs",
        "crates/podssh-ssh/src/warm/over.rs",
        "crates/podssh-cli/src/mux/engine/tunnels/remote.rs",
        "crates/podssh-cli/src/mux/engine/tunnels/side.rs",
        "crates/podssh-ssh/src/warm/upstream.rs",
        "crates/podssh-cli/src/mux/engine/pool/streams.rs",
        "crates/podssh-ts/src/echo.rs",
        "crates/podssh-cli/src/pipe/listen_win.rs",
        "crates/podssh-cli/src/doctor/unix.rs",
        "crates/podssh-zerotier/src/stand_in.rs",
        "crates/podssh-zerotier/src/member_tests.rs",
        "crates/podssh-zerotier/src/road.rs",
    ],
    "socket2": [],
}
