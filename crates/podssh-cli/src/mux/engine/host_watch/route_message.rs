//! One message of a routing socket (`route(4)` of macOS): whether it is of the
//! network that a warm connection goes over, and whether a default route came.

/// Where the fields of `struct rt_msghdr` stand.
const TYPE: usize = 3;
const FLAGS: usize = 8;
const ADDRS: usize = 12;
const HEAD: usize = 92;
/// `RTM_ADD`, `RTM_DELETE`, `RTM_CHANGE`, `RTM_NEWADDR`.
const ADD: u8 = 1;
const DELETE: u8 = 2;
const CHANGE: u8 = 3;
const NEW_ADDRESS: u8 = 0xc;
/// `RTF_HOST`, and `RTA_DST` of `rtm_addrs`.
const HOST: i32 = 0x4;
const DESTINATION: i32 = 0x1;

/// `None`: nothing of interest; else whether a default route came or changed.
pub(super) fn read(message: &[u8]) -> Option<bool> {
    match *message.get(TYPE)? {
        NEW_ADDRESS => Some(false),
        kind @ (ADD | DELETE | CHANGE) => is_default(message).then_some(kind != DELETE),
        _ => None,
    }
}

/// Its destination is all zero, and it is no route to one host. The first
/// address behind the head is the destination; its length can be 0.
fn is_default(message: &[u8]) -> bool {
    let number = |at: usize| message.get(at..at + 4).map(|b| i32::from_ne_bytes([b[0], b[1], b[2], b[3]]));
    let (Some(flags), Some(addrs)) = (number(FLAGS), number(ADDRS)) else { return false };
    if flags & HOST != 0 || addrs & DESTINATION == 0 {
        return false;
    }
    let Some(address) = message.get(HEAD..) else { return false };
    let long = usize::from(address.first().copied().unwrap_or_default());
    // Length, family, then the port or the flow, and the address.
    address.len() >= long && address.get(2..long.max(2)).is_some_and(|rest| rest.iter().all(|b| *b == 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: u8, flags: i32, destination: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; HEAD];
        bytes[TYPE] = kind;
        bytes[FLAGS..FLAGS + 4].copy_from_slice(&flags.to_ne_bytes());
        bytes[ADDRS..ADDRS + 4].copy_from_slice(&0x7i32.to_ne_bytes());
        bytes.extend(destination);
        bytes
    }

    #[test]
    fn only_a_default_route_and_a_new_address_are_news() {
        let v4 = |last: u8| [16, 2, 0, 0, last, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        for (bytes, want) in [
            (message(ADD, 0x803, &v4(0)), Some(true)),
            (message(CHANGE, 0x803, &v4(0)), Some(true)),
            (message(DELETE, 0x803, &v4(0)), Some(false)),
            (message(ADD, 0x803, &v4(10)), None),
            (message(ADD, 0x807, &v4(0)), None),
            (message(ADD, 0x803, &[0, 0, 0, 0]), Some(true)),
            (message(NEW_ADDRESS, 0, &[]), Some(false)),
            (message(0xe, 0, &[]), None),
            // Cut short, or a length that is more than what came.
            (message(ADD, 0x803, &v4(0)[..8]), None),
            (message(ADD, 0x803, &[]), None),
            (vec![1, 2, 3], None),
            (Vec::new(), None),
        ] {
            assert_eq!(read(&bytes), want, "{bytes:?}");
        }
    }
}
