//! The notes of `podssh net` (T-429), apart from the others so that each
//! file stays short.

pub const NET: &[&str] = &[
    "podssh net keeps a net of the user's own nodes, as a tailnet does but with no server to trust: one document of \
     JSON that names the net and each member. A member has its name and its Ed25519 key (the key that the node says as \
     it starts, or its fingerprint). It has its roles (node, exit, relay, share) and its tickets. The document has a \
     serial and an end. The owner's key signs it with SSHSIG in the namespace podssh-net, as ssh-keygen -Y sign does. \
     So ssh-keygen -Y verify -n podssh-net checks it too. The owner's key is an OpenSSH key, which podssh keygen \
     makes, and which can stay on one host.",
    "The owner's subcommands each sign a new document, its serial one higher: init NAME (the first, with --owner-key \
     or ~/.ssh/id_ed25519); add NAME KEY (a member, or a change of one); rm NAME (or rm KEY); and renew \
     (the same members, a new end). add takes --roles, --iroh-ticket, --derp-ticket, an exit's --routes and a node's --shares. Those are the \
     names of its shares, which podssh share --net lists with ls. add of a member that the net has changes only the \
     fields that it names; each other one stays. Its line says each change, and what stayed. An empty value takes a \
     field away, as --tunnel-host '' or --iroh-ticket ''. A new --roles drops each kept field of a role that it \
     leaves out. A new KEY drops each kept ticket that does not name it. A ticket is read before it is signed: a \
     word that is no ticket, or one of another key, is refused (64). --days sets how long a \
     document lasts, 365 days by default. Each owner command signs its own end from now, so a renew --days 400 is \
     undone by the next command with no --days. A node no longer lets in by a document after its end. Each end's: \
     ls, one line for each member on stdout (its name, roles, fingerprint and tickets, apart by tabs); show, the \
     document's bytes as signed, or with --signature its signature; take FILE, a document from its owner, as FILE \
     alone or as FILE and FILE.sig, as ssh-keygen -Y sign writes them. A FILE that is no regular file, such as a \
     FIFO, a device or a directory, is refused at once (66).",
    "podssh net invite NAME, on the owner's host, adds a new device by a short code, as podssh relay pair gives a pair \
     by one: the code, such as 7-crossover-clockwork-adroitness, shows on this run's terminal alone, beside the \
     owner's fingerprint. It never shows on stdout, in a log or in argv, and a run with no terminal is refused (64). \
     The owner's key is found, and its passphrase asked, before the code is made. On the device, podssh net join takes \
     the code; the two ends meet at a mailbox and run the exchange of the pairing, SPAKE2 keyed by the whole code. So \
     the mailbox learns nothing and changes nothing; the code lives 10 minutes and its first exchange spends it. So a \
     wrong code, or a guess, gets one try and adds no member (77 at both ends). The owner's host offers the net's \
     name, its owner's key, NAME and its roles (--roles, node by default); the device answers with its key; the \
     owner's host adds the member NAME with that key, signs and keeps the next serial as add does, and gives the \
     signed document back. A NAME that is a member already goes to its own key alone, with the document held, as after \
     a last word that was lost: another key is refused (77), so no code hands a member's name to a new key, and \
     --roles is refused with it (64). stdout has one line at each end.",
    "podssh net join takes the code at a prompt on the terminal, or as one line of stdin from a pipe, never from argv. \
     It checks the net's owner before it keeps anything: the owner that --owner KEY names, by its public key or its \
     fingerprint SHA256:...; else the owner of the net that this host holds; else the person at the terminal. That \
     person sees the owner key's fingerprint, made here from the key, and answers yes; the owner's host shows it \
     beside the code and in each line of its podssh net ls. With the code on a pipe and neither, the run is refused \
     (64) before the code is read. A stranger's code would make this host a member of the stranger's net. A refusal is \
     said to the owner's host, which signs nothing (77 at each end). The device's key is --key FILE, else \
     node-NAME.key in the cache, the key of podssh node NAME, made when missing; with --client-key and that file, a \
     client of this host reaches the other members as NAME. The document that comes is checked: the owner's signature, \
     the owner and the net of the offer, and this key as NAME. Then it is taken by the rule of take. The mailboxes are \
     the pairing's: magic-wormhole's public one, then Least Authority's, or --pair-mailbox URLS and \
     PODSSH_PAIR_MAILBOX, such as podssh relay serve's wss://HOST/v1/mailbox; no turns the code off (78 from the variable, \
     64 from the flag), and add and take are the way left.",
    "podssh net mint-token [NAME] --token-file FILE, on the owner's host, enrols a device with no person at either \
     end, for cloud-init or an image. It makes the member's key and signs the member NAME into the net, with the one \
     role of --role (node by default), as add does. NAME is ROLE-HEX by default, from the key. It writes the token to \
     FILE, a new file of mode 0600 (64 with no --token-file; 73 when FILE is there, or cannot be made, as in a \
     directory that is not there, which is not made; nothing is signed or kept then). The token never goes to \
     stdout or a terminal. The token holds the member's secret key and the signed document that names it. The owner's \
     key signs it with SSHSIG in the namespace podssh-net-token, so it is no document's signature. It can join \
     until --ttl passes, 1m to 720h, an hour by default; stdout has one line, with no secret.",
    "A token is a member's key. The net lets that key in from the mint on, whether a device joins or not, until \
     podssh net rm NAME or the document's end. --ttl and the use once bound podssh net join alone: whoever reads the \
     file can take the key out of it and use it, past --ttl too. So keep a token as a key is kept. Keep it out of \
     user data that each process of the host can read, out of images and out of backups. Remove the member with \
     podssh net rm NAME when the token leaks or no device used it; each mint prints that command.",
    "podssh net join --token-file FILE takes such a token on the device, with no code and no connection. FILE must \
     be a secret file (see FILES): a link, or a file that others can read, is refused (78). The owner's signature, \
     the document's and the member's key and role in it are checked (65 when one fails). A host that holds no net \
     must name the owner with --owner KEY: a token names its own owner, and anyone can sign one. Without it the run \
     is refused (64) before the file is read. With a net held, the owner is that net's, and --owner must match it. A \
     token of another owner or net is refused (77). So is a token past its end, or one that this host used already \
     or joins now; nothing is kept. Then the token's id is claimed by a marker file made new beside net.doc, which \
     one of two joins at once makes. The member's key goes to --key FILE, else node-NAME.key in the cache, never \
     over another key (78). The document is taken as take takes it, and FILE is removed, as the key file holds its \
     key now. A step that fails removes the marker.",
    "A token joins once on each host: the marker of its id refuses it again, whatever the marker holds. A copy used \
     on a second host before its end makes that host the same member, with the same key: no owner's host is there \
     to see it. podssh net rm NAME removes a member that you did not enrol.",
    "Each end keeps the newest document that it was given, in net.doc of the cache (or the file of PODSSH_NET). It \
     takes another only with the owner's signature, a serial higher than the one held, and an end still to come; its \
     first is the one that the user takes, whose owner --owner can name. Two ends of the net give each other the newer \
     one inside the end-to-end channel, on any road, and only to a member: the operator's before the node's verdict, \
     so that it counts for that session, and the node's after it. A node of the net says each document that it takes. \
     A field that this podssh does not know stays when the owner signs a change; a document that requires a part that \
     it does not read is refused, with podssh update as the remedy. An end that offers its document to a node that \
     gives none (it holds none, or its podssh is older) goes on without it. Such a node lets it in by its own door, \
     and podssh ssh says so once among its verbose lines.",
    "A node whose key is a member lets in each member of the document held, beside the keys of podssh node --allow. It \
     reads the document again for each session. A member removed by a newer document is refused from then on, and its \
     open sessions end within some seconds. It resumes none of them. The node says each with its key and the reason. The \
     client sees a lost connection (255). \
     No grant and no bearer lets its key in then, whoever signed it. A guest who never was a member still comes in by \
     one while the document is in force. A document that ended lets no key in by a grant or a bearer. \
     Nor does a copy of podssh node --net-url that is too old. A line of podssh node --allow is the word of the node's own owner: it lets in a removed key too, and the \
     node says so. A node of no net keeps its door as before. A node that its own net removed lets in \
     nobody by the pair's token. A key of podssh node --allow still comes in, and so does a grant of the node's own \
     key. podssh net add takes the node back. A document that ended, or one that is there and fails its \
     check, lets nobody in by the net. Neither does a file that PODSSH_NET names and that is not there. The node \
     keeps its net as its door while the document is missing. It writes the \
     net's name, owner and serial beside its key, in a file of the key's name and .net. A member that connects with \
     the net's document brings it, also where the file is damaged. The node reads the document of its net and owner \
     that names it, of the last serial that it saw or a later one. \
     Where the net names the node no more, its owner adds it again, then connects. To have no net on purpose, give the node PODSSH_NET=no. \
     Or stop it, remove that file and the net's document, and start it. A node that must not be locked out keeps an \
     allowlist too. A node of the DERP road \
     (podssh node --derp, or unasked with no pair) whose key is a member needs no podssh node --allow: the net's \
     members are then its door alone, on each of its roads, as a DERP server lets any key send; its first line says \
     so.",
    "podssh net rm keeps the key in the document, in its field removed, with the serial that removed it. So does a new \
     KEY of a member, for the old one. podssh net add of the key takes it back. podssh net rm KEY also takes a key \
     that is no member's: one that a podssh before v1.1.0-beta.5 removed, which kept no list. The list holds 256 keys. \
     Past that the oldest goes, and the command names it: a grant for it that has not ended counts again. An earlier \
     podssh keeps the list when it signs, but its own rm adds nothing to it. Its node does not read the list. Each \
     node needs the new document, and v1.1.0-beta.5 or later, before it refuses such a grant.",
    "A member is the key of the end-to-end channel, never an SSH key. A client's is client.key in the cache, or the \
     file of --client-key. podssh ssh makes client.key at its first run, and podssh status --keys shows it. So the \
     owner adds a client with podssh net add NAME KEY, KEY that key or its fingerprint. add warns when KEY is an \
     SSH key of this host, as no node's door checks one. The net opens a node's door. podssh serve logs a key in \
     by its authorized keys, or a member by a rule ssh of the policy (below). A refusal names the key that it saw \
     and the command that adds it. mint-token also says whether this host's client key is a member.",
    "The net's policy says who may reach what, as Tailscale's ACLs do; with none, each member reaches each other. Its \
     owner writes it as a file of JSON, {\"tags\": {\"dev\": [\"phone\"]}, \"rules\": [{\"from\": [\"laptop\", \
     \"tag:dev\"], \"to\": [\"lab/web\"], \"note\": \"...\"}]}, and signs it into the net with policy set FILE (policy \
     clear removes it); policy show gives it back. A rule is from *, a member's name or tag:TAG. It is to * (each \
     node, route, exit and range), or to NODE (its TARGET with no route and each route). It can be to NODE/ROUTE (one \
     route, as node://NODE/ROUTE reaches it), or to tag:TAG. It can be to exit:NODE or exit:* (an exit node's egress), \
     or to ADDR/BITS (a range of routes). It can be to relay:NODE or relay:* (the tokens and pairs of a relay role \
     that mints for the net). That role is the node's own behind its quick tunnel or each one, podssh relay serve's \
     too: see podssh relay. A rule only allows, and once a policy is there nothing else is allowed. The node that is \
     reached checks it, for each session, against the newest document that it holds. It refuses the rest with the \
     policy's words on its own lines; the keys of podssh node --allow are not narrowed by it. \
     A rule limits podssh's door, not what a login does behind it: who comes in to an SSH server reaches from there \
     what that machine reaches, its other ports too. The SSH server sets that limit, for a key with command= and \
     restrict in its line (sshd and podssh serve). policy check FROM TO \
     says what the policy lets, with no connection: FROM a member's name or key, TO NODE, NODE/ROUTE, exit:NODE, \
     relay:NODE, relay:* (a relay that is no member), USER@NODE (a login, below) or an address; \
     on stdout allowed or refused, a tab and the rule \
     or the reason, and 0 or 77. policy test FILE runs the cases of FILE, {\"expect\": [{\"from\": \"ci\", \"to\": \
     \"lab/db\", \"want\": \"allow\", \"note\": \"...\"}]} (want allow or refuse), through the same check: a line \
     each, ok or FAIL with the rule or the reason, and 65 when one is false. policy diff POLICY asks each question of \
     the net under the policy held and under POLICY. The questions are each member to each node, and each route of a share, exit and \
     relay role. Then the first address of each range, relay:*, and each login that a rule ssh names. \
     It prints each answer that changes, + widened and \
     - narrowed, then the counts; by the answers, so a reordered policy changes nothing; --exit-code makes a widened \
     pair 65. policy set FILE prints the same before it signs; --expect FILE signs nothing (65) when a case is false \
     under the new policy, and --dry-run signs nothing at all. A document with a policy requires it, so a podssh that \
     cannot read the rules refuses the document and keeps the one before.",
    "A rule may hold ssh, the login users that its members may take at its nodes with no SSH key: \"ssh\": \
     [\"deploy\"]. This is as Tailscale SSH's rules do. A word of ssh is * (each user but root), root, or a user's \
     name. root is taken only by its own word, never by *. podssh serve runs each session as the account that runs \
     it. So the rule is asked for that account, never for the login name. The node asks it at each login, with the \
     newest document that it holds. The member is the key that the end-to-end channel proved, never a word of the \
     client's. A document that ended, is too old, or fails its check lets no login in. So does a key that is no \
     member, and a policy with no rule ssh for it. The client logs in by the method none, which podssh ssh and \
     OpenSSH try first; with podssh serve --totp the code is still asked. Each such login is one line at the node: the member, \
     the rule and its note. A member that no rule lets in is told, in the login's banner, the rule that would. \
     The node logs the whole reason. The banner holds no serial and no other rule. policy check \
     FROM USER@NODE says which rule lets FROM log in at NODE as USER. A podssh before this one does not read ssh. \
     There such a rule lets nothing in, neither the login nor the reach, so a rule of reach alone keeps an older \
     node reachable.",
    "The document also holds the routes of a gateway, which podssh serve --gateway net:NAME reads. podssh net \
     gateway set NAME FILE signs them in: FILE is a route file of podssh serve --gateway FILE. Each ca-key in it is the \
     CA's public key, TYPE BASE64, as the private key stays on the gateway's host. set refuses FILE (65) as the \
     gateway would refuse it, with its line. gateway show NAME prints the routes, as a file that set takes again. \
     gateway rm NAME removes them, and the gateway then lets nobody in by them. A podssh that does not run the \
     gateway keeps them unread, so the document does not require them.",
    "podssh ssh [user@]tag:NAME names each member of the net held that the policy's tag NAME holds with the role node. \
     They come in a shuffled order, a member that no road reached in the last 30 s put last: each is tried as \
     node://[user@]MEMBER until a race reaches one, and a line names each tried and the one used; the run ends at the \
     first member reached, so a command never runs on two. When none is reached, a line names each, and the exit is \
     the last one's; a tag that no member has is 64 before any connection.",
    "A member's name is a destination: podssh ssh node://NAME, and podssh ssh NAME alone when NAME is a member with \
     the role node, as MagicDNS names a host of its tailnet; so is [user@]NAME:path of podssh cp, mv, scp and edit, \
     and NAME of podssh sftp, each read as podssh ssh reads it. A name has no dot, so no DNS name is a member's. \
     A member's name has 1 to 63 lower-case letters, digits, hyphens and underscores, and does not begin with \
     a hyphen. It is its pair's label, so add, mint-token and invite refuse an upper-case letter (64). A pair's \
     label takes more, a dot and 128 characters (see podssh node), so a pair may be no member's. The line of \
     an upper-case letter names what a member's name takes. net join \
     refuses a token that names one (65). A net's name and a tag take upper case too. A member that an older podssh \
     named in upper case still reads. podssh ssh NAME then refuses it (64) before any road, and its owner names \
     it again in lower case. The \
     net names the member's key, which the end-to-end channel checks in place of the pins of known-nodes. It names its \
     tickets too, which race beside the pair kept under NAME when the command line names none; a copy races them as \
     podssh ssh does. In a build with the iroh road, podssh ssh asks the member's record of pkarr by that key. It asks \
     once each road with a ticket failed, or at once with none. It races each road that the record names and no ticket \
     gave (see iroh record in THE RELAY); so does a copy. PODSSH_NET=no turns the net off: no name, no door and no \
     document of the channel comes from it.",
    "A name that the net held and holds no more is refused. When each end takes a document, the names that it took out \
     are kept with its date in net-gone.json of the cache, beside net.doc. podssh ssh NAME then ends with 64 before \
     any connection. Its one line says that NAME is no longer in the net, and the date. It says to \
     remove NAME from ssh_config too, or to use node://NAME for a pair. A name that no document held is read as \
     before, an ssh_config alias or a DNS name. A name that the owner adds again is a member again. podssh ssh NAME \
     needs no ssh_config and no pair file: the net's document names the member, its key and its roads.",
    "A word that is no member and no Host of ssh_config is tried as a DNS name. When that fails to resolve, the line \
     adds that NAME is not a member of the net, and that podssh net status lists them. A Host or HostName of \
     ssh_config for the word keeps the line as it was.",
    "An exit reaches the private networks of its host for the net, as a Tailscale subnet router does: inside the \
     ranges of its own --routes (see podssh node), for a member that the policy lets reach the address (a rule to \
     ADDR/BITS). A loopback address, or one of the exit's own host, is dialled only where a range names it alone \
     (127.0.0.1, or ADDR/32). So 10.0.0.0/8 does not hand the node's own services to the net. add NAME KEY --roles \
     node,exit --routes RANGES lists an exit's routes in the document, which --exit auto reads (see podssh exit); the \
     node says at its start when the document lists other routes than its own.",
    "A member with the role relay is a podssh relay serve of yours, whose key the net names: the key that signs its \
     list of deployments, which its first line names (see podssh relay). add NAME KEY --roles relay --relay-host \
     HOST[:PORT] names where it serves that list, one host, written as relay.example.org or relay.example.org:8443; \
     --relay-host with no role relay is refused (64). Each end that holds the net then asks that host's /relays.json \
     before the race of a session on the default list. It asks once a day whatever the answer, within 5 s. It takes \
     the list there only when the member's key signed it. So a client with no --relay-host and no key of its own \
     learns its role's deployments; the host itself joins no list by it, as the role's list names where sessions go. \
     podssh relay status names each relay member, its host, and whether its list was taken.",
    "A node may hold a named tunnel of Cloudflare's: podssh serve --tunnel-token-file FILE NAME. add NAME KEY \
     --tunnel-host HOST writes the tunnel's name in the member's entry; --tunnel-host with no role node is refused \
     (64). HOST is a DNS name of two labels or more, as cf://HOST takes it. An address, localhost, or a label over \
     63 characters is refused (64). podssh ssh node://NAME then races that tunnel as the road tunnel, after the pair's road and the roads of \
     tickets. It starts 250 ms after the road before it. It dials HOST as cf://HOST does, under the same resumable \
     layer: a session that loses the tunnel resumes on the pair's road, and the other way. The end-to-end channel \
     checks the member's key there, so a stranger at HOST gets no session. --no-e2e leaves the road out. The \
     credentials of Cloudflare Access go to HOST only when --access-host or AccessHost names it. A copy races the \
     road too; podssh ping times it; podssh verify-access --road tunnel takes it alone.",
];

/// The note of `podssh status --net` (T-435), as `tailscale status` lists a
/// tailnet: the notes of status name it.
pub const STATUS_NET: &str = "The line's net is the net that this host holds, read with no connection: name, serial, \
     owner (its fingerprint), expires_ms, ended, file and count, the number of members; null when this host holds \
     none or PODSSH_NET is no, and error, with why, when its file does not read. With --net, net also holds members: \
     each member's name, roles, key (its fingerprint), tickets (their kinds, never a ticket) and routes. It also \
     holds what the races from this host last found of it: reached, the road that answered first in the words of \
     podssh ssh -v, with ms from the start of the race and ago_s; missed, why the last race found no road, with \
     ago_s; and last, reached or missed, whichever came last, or null when no race to it was kept. Each race of \
     podssh ssh, of the copies and of podssh ping to node://NAME, and the pair's road alone, keeps its end. It goes \
     in net-roads.json in the cache (see FILES), at most 256 nodes. Where a node takes its net from a URL (see podssh \
     node), net also holds url: the URL by its host alone, serial, age_s, ttl_s and stale_s of its last fetch. It \
     holds stale, true past the time between two fetches, and closed, true past the stale window too, when the net \
     lets nobody in. It holds error, the fault of the last fetch, else null; url is null with no fetch kept.";

/// The note of `podssh doctor`'s sections of the net and of the public
/// carriers (T-435), as `tailscale netcheck` says what a host reaches.
pub const DOCTOR_NET: &str = "The section carriers asks each public carrier that the roads of a node try unasked. It \
     makes one connection through the proxy each, one after another, carrying nothing of yours: the transit relay of \
     PODSSH_TRANSIT (Least Authority's by default), whose WebSocket opens and closes with no line said, so it pairs \
     nothing; each mailbox of PODSSH_PAIR_MAILBOX (magic-wormhole's and Least Authority's by default), which says its \
     welcome and is bound to podssh's application, no nameplate claimed; and the Piping Server of PODSSH_PIPING \
     (ppng.io, then piping.onrender.com, by default), each asked its /version; and croc's bridge of PODSSH_CROC \
     (getcroc.com's by default, a third party's, which PODSSH_LAST_RESORT=no turns off too). Its WebSocket to its \
     first relay opens and closes with no frame, so it joins no room. A variable's no asks none of its carrier, ????; \
     a value that its road refuses is a FAIL. The Wisp demo server is a forwarder, which the line fallback names. The \
     section net says the net held, read with no connection (FAIL for a file that does not read, or a net that ended). \
     Then it asks /health of each member with the role relay, at most 8. It asks at the host that the net's document \
     names for it, as the relay section asks the relay hosts; a member relay that the document names no host for is \
     ????. With PODSSH_OFFLINE, the net's line comes, and no member relay is asked.";

/// The notes of `podssh exit` (T-431), beside the net's, as an exit is a
/// node of the net.
pub const EXIT: &[&str] = &[
    "podssh exit NAME --listen ADDR:PORT is a local proxy for the programs of this host. Each of its connections \
     starts at NAME, a node of your net that lends its egress (podssh node --exit). This is as a Tailscale exit node \
     carries a device's traffic. One port takes SOCKS5, SOCKS4a and HTTP CONNECT: a program reaches it with \
     ALL_PROXY=socks5h://ADDR:PORT, or HTTPS_PROXY=http://ADDR:PORT; through socks5h://, a program sends the name of \
     its target, which the exit resolves. NAME is the label of the exit's pair here (or --pair-file), and a member \
     of the net, whose key the end-to-end channel checks.",
    "Each connection is one session to the exit, over its pair's road, in the resumable layer and the end-to-end \
     channel, which carries the target: the relay sees neither the target nor a byte. A client hears its success \
     only once the exit reached the target; a refusal of the exit, of its net's policy, or of an address that is not \
     public, is the refusal of its protocol. That is SOCKS 2 or HTTP 403, and for a target out of reach SOCKS 5 or \
     HTTP 502. It comes with one line on stderr. 32 connections go at once; -q says no line for each one.",
    "The listener is one that you ask for, on a loopback address alone (127.0.0.1:0 takes a free port, which the \
     first line names): SOCKS here takes no credentials, and each host that found the port would spend the exit's \
     egress. PODSSH_LISTEN=no refuses it before anything binds (78), and a refused bind is 77. The proxy runs until \
     Ctrl-C or SIGTERM (0).",
    "With --carrier ADDR, the exit is the node at the other end of ADDR, a stream that exists already, with no relay \
     and no pair. podssh node NAME --exit --carrier serves it so: stdio (or -), the stdin and stdout that the exec \
     channel of a platform's own SSH gives the program that it starts; fd:N (Unix); or exec:CMD, a program started \
     with no shell. So a host whose every road out is closed, but that such a channel reaches, gets egress through \
     the channel's other end: there, podssh node gw --exit --carrier \"exec:ssh -T sandbox podssh exit gw --listen \
     127.0.0.1:1080 --carrier stdio\"; in the sandbox, HTTPS_PROXY=http://127.0.0.1:1080. Each connection is a \
     session of the one stream; NAME is a member of the net, whose key the channel checks, and the net's rule of the \
     exit holds as on each road. The stream starts with the proxy; one of stdio or fd:N has one life, and when its \
     node leaves, the proxy ends (0); a program of exec: is started again for the next connection. Ctrl-C ends the \
     stream with a Close, which ends the node (0). --pair-file, --relay-addr and --ca-file are refused with it (64), \
     and so is --carrier stdio on a terminal. podssh ssh, podssh proxy and podssh pipe take --exit NAME beside \
     --carrier ADDR too, on a stream of their own, exec:CMD or fd:N. This is because their stdin and stdout are \
     their own (see their notes).",
    "--exit auto works in place of NAME here and for podssh ssh, proxy, pipe and doctor. It takes the exit whose \
     route of the net holds the target's address: the routes that the net's owner lists for each exit (see podssh \
     net), the narrowest first, then the first by name; a line says which, for each connection here. podssh ssh \
     --exit auto user@10.1.2.3 reaches a host of a lab whose exit routes 10.1.0.0/16. It takes an address, not a \
     name, as the exit resolves a name itself and may resolve it otherwise; an address that no route holds is \
     refused (78), and so are --pair-file and --carrier beside it (64), as each names one exit. auto is no member's \
     name.",
    "cf://HOST, in place of NAME here and for podssh proxy and pipe, names the exit behind that quick tunnel. It is \
     the quick tunnel of a node that lends its egress, whose line prints HOST. Each connection is a WebSocket of the \
     tunnel, through HTTPS_PROXY, in the resumable layer and the end-to-end channel. A new WebSocket carries the \
     session after each lost one, as for podssh ssh --exit cf://HOST. The node's key is pinned under cf://HOST at \
     its first sight, or named by --node-key; a far end that greets with no layer is no podssh node (77). The tunnel \
     is its one road: --pair-file, --carrier and a user name are refused with it (64).",
];
