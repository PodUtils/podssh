//! The notes of `podssh node --routes auto` (T-1095), apart from the others
//! so that each file stays short: the networks that the node finds, and the
//! cloud's metadata service that `auto,cloud` asks.

/// The node's side, after the note of `--exit`: the networks found.
pub(super) const NODE: &str = "With --exit or --relay, --routes auto adds the networks that this host reaches. They are \
     found as the node starts, so that the owner need not look each one up. Ranges given beside it stay as given, as in \
     --routes auto,10.9.0.0/16. Each source is optional, and one that cannot be read is one line. The kernel's \
     tables of routes (/proc/net/route and /proc/net/ipv6_route, on Linux) give the connected networks: up, with no \
     gateway, no reject and no cache. Left out are the default route, loopback, link-local and multicast. So are 100.64.0.0/10 \
     (the shared space of carriers and tailnets) and Tailscale's IPv6 range. So is one host, a gateway's route or \
     this host's own address. So is a public network, which the exit dials with no range. So is a network that a \
     wider one found holds. --routes-exclude RANGES leaves out what it names: a network found that holds such a \
     range is cut around it, into the networks beside it. One line names each network found and where from, and one \
     line each network left out and why. Each resolver of /etc/resolv.conf is said too, with the network found that \
     holds it, as the net's document has no place for a resolver. The last line gives the list, which the net's \
     owner can write for the exit in the net's document (see podssh net). A node that runs as a service finds them \
     again at each start. Each word is checked first: an empty word, an empty --routes-exclude and a range of \
     public addresses alone are refused (64) before anything is read. An exit finds its networks only once its \
     other checks passed. So a missing pair or a door that it lacks is refused first, with no scan and no read of a \
     metadata service. The relay role of --relay finds them as it starts.";

/// Then the word `cloud`: a cloud's metadata service.
pub(super) const CLOUD: &str = "The word cloud, as in --routes auto,cloud, also asks the metadata service of the \
     cloud whose VM this host is, as /sys/class/dmi/id names it: AWS (IMDSv2, the ranges of the VPC), GCP, Azure or \
     OCI (the subnet of each interface). This is one connection to 169.254.169.254, on the VM's own link and through \
     no proxy, beside the node's road. So the node makes it only when asked. It waits 1 s at most in all, and a step \
     that fails is one line. A host that names no such cloud asks nothing, and PODSSH_OFFLINE turns it off. cloud \
     without auto is refused (64), and so is --routes-exclude without auto.";

#[cfg(test)]
mod tests {
    use super::super::notes::for_verb;

    /// The notes follow the note of --exit in node's, and say each source,
    /// each range left out, and the bound of the cloud's read.
    #[test]
    fn the_notes_of_routes_auto_follow_the_exit_s() {
        let node = for_verb("node");
        let at = node.iter().position(|n| *n == super::NODE).expect("node's note of --routes auto");
        assert!(node[at - 1].starts_with("podssh node NAME [TARGET] --exit lends"), "{}", node[at - 1]);
        assert_eq!(node[at + 1], super::CLOUD);
        let text = format!("{} {}", super::NODE, super::CLOUD);
        for said in ["/proc/net/route", "/etc/resolv.conf", "100.64.0.0/10", "link-local", "--routes-exclude", "1 s"] {
            assert!(text.contains(said), "{said}");
        }
    }
}
