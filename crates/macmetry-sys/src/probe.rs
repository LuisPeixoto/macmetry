//! How long the router and the DNS server take to answer. This is the only thing in macmetry that sends anything over
//! a network, and only the desktop app calls it, after the person turns it on. It talks to the two addresses this Mac
//! already uses and to no other.
//!
//! The router gets an ICMP echo, which macOS lets any program send on a datagram socket. The DNS server is asked for
//! the name servers of the root, a question that says nothing about the person.

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::os::fd::{FromRawFd, OwnedFd};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ECHO_V4: (u8, u8) = (8, 0);
const ECHO_V6: (u8, u8) = (128, 129);

/// Told apart from another program's traffic, not secret: the socket already takes answers from one address only.
fn token() -> u16 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    (nanos ^ std::process::id()) as u16
}

/// Sends `question` and waits for the first datagram `answers` accepts, returning how long it took.
fn exchange(
    socket: &UdpSocket,
    question: &[u8],
    timeout: Duration,
    answers: impl Fn(&[u8]) -> bool,
) -> Option<Duration> {
    let started = Instant::now();
    socket.send(question).ok()?;
    let mut buf = [0u8; 1500];
    loop {
        let left = timeout.checked_sub(started.elapsed()).filter(|d| !d.is_zero())?;
        socket.set_read_timeout(Some(left)).ok()?;
        let got = socket.recv(&mut buf).ok()?;
        if answers(&buf[..got]) {
            return Some(started.elapsed());
        }
    }
}

/// The question: the name servers of the root, with the answer wanted.
fn dns_query(id: u16) -> Vec<u8> {
    let mut out = id.to_be_bytes().to_vec();
    // Recursion desired; one question, no records.
    out.extend([0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    // The root name, type NS, class IN.
    out.extend([0, 0, 2, 0, 1]);
    out
}

/// Whether a datagram answers the query `id`. Any reply code counts: a server that refuses has still answered.
fn is_dns_answer(packet: &[u8], id: u16) -> bool {
    packet.len() >= 12 && packet[..2] == id.to_be_bytes() && packet[2] & 0x80 != 0
}

fn dns_at(server: SocketAddr, timeout: Duration) -> Option<Duration> {
    let local: SocketAddr = if server.is_ipv4() { "0.0.0.0:0".parse().ok()? } else { "[::]:0".parse().ok()? };
    let socket = UdpSocket::bind(local).ok()?;
    socket.connect(server).ok()?;
    let id = token();
    exchange(&socket, &dns_query(id), timeout, |packet| is_dns_answer(packet, id))
}

/// How long the DNS server took to answer, or `None` when it did not.
pub fn dns(server: IpAddr, timeout: Duration) -> Option<Duration> {
    dns_at(SocketAddr::new(server, 53), timeout)
}

fn checksum(bytes: &[u8]) -> u16 {
    let mut sum: u32 =
        bytes.chunks(2).map(|c| u32::from(u16::from_be_bytes([c[0], c.get(1).copied().unwrap_or(0)]))).sum();
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

fn echo_request(kind: u8, id: u16) -> Vec<u8> {
    let mut out = vec![kind, 0, 0, 0];
    out.extend(id.to_be_bytes());
    out.extend([0, 1]);
    out.extend(*b"macmetry");
    // The kernel works out the IPv6 one itself, over addresses this program does not know.
    if kind == ECHO_V4.0 {
        let sum = checksum(&out);
        out[2..4].copy_from_slice(&sum.to_be_bytes());
    }
    out
}

/// Whether a datagram is the reply to our echo. macOS hands an IPv4 one over with its IP header in front.
fn is_echo_reply(packet: &[u8], reply: u8, id: u16) -> bool {
    let icmp = match packet.first() {
        Some(first) if reply == ECHO_V4.1 && first >> 4 == 4 => packet.get(usize::from(first & 0x0f) * 4..),
        _ => Some(packet),
    };
    icmp.is_some_and(|m| m.len() >= 8 && m[0] == reply && m[4..6] == id.to_be_bytes())
}

fn icmp_socket(address: IpAddr) -> Option<UdpSocket> {
    let (family, protocol) = match address {
        IpAddr::V4(_) => (libc::AF_INET, libc::IPPROTO_ICMP),
        IpAddr::V6(_) => (libc::AF_INET6, libc::IPPROTO_ICMPV6),
    };
    // SAFETY: the call takes no pointers.
    let fd = unsafe { libc::socket(family, libc::SOCK_DGRAM, protocol) };
    if fd < 0 {
        return None;
    }
    // SAFETY: `fd` was just created and nothing else owns it.
    let socket = UdpSocket::from(unsafe { OwnedFd::from_raw_fd(fd) });
    // There are no ports in ICMP; connecting only fixes whom answers are taken from.
    socket.connect(SocketAddr::new(address, 0)).ok()?;
    Some(socket)
}

/// How long `address` took to answer an echo, or `None` when it did not. Some routers never answer.
pub fn ping(address: IpAddr, timeout: Duration) -> Option<Duration> {
    let (request, reply) = if address.is_ipv4() { ECHO_V4 } else { ECHO_V6 };
    let socket = icmp_socket(address)?;
    let id = token();
    exchange(&socket, &echo_request(request, id), timeout, |packet| is_echo_reply(packet, reply, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: Duration = Duration::from_millis(500);

    /// A DNS server of our own on this Mac that answers each query with what `reply` makes of it.
    fn server(reply: fn(&[u8]) -> Vec<u8>) -> SocketAddr {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let at = socket.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 512];
            if let Ok((got, from)) = socket.recv_from(&mut buf) {
                let _ = socket.send_to(&reply(&buf[..got]), from);
            }
        });
        at
    }

    #[test]
    fn times_a_server_that_answers() {
        let at = server(|query| {
            let mut out = query.to_vec();
            out[2] |= 0x80;
            out
        });
        assert!(dns_at(at, WAIT).is_some());
    }

    #[test]
    fn takes_nothing_but_the_answer_to_its_question() {
        assert_eq!(dns_at(server(|q| q.to_vec()), WAIT), None, "the query sent back is not an answer");
        let other = server(|q| {
            let mut out = q.to_vec();
            out[0] ^= 0xff;
            out[2] |= 0x80;
            out
        });
        assert_eq!(dns_at(other, WAIT), None, "another query's answer");
        assert_eq!(dns_at(server(|q| q[..5].to_vec()), WAIT), None, "cut short");
    }

    #[test]
    fn asks_only_for_the_roots_name_servers() {
        let query = dns_query(0x1234);
        assert_eq!(query, [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1]);
    }

    #[test]
    fn reads_a_reply_with_or_without_the_ip_header() {
        let reply = [0u8, 0, 0, 0, 0xab, 0xcd, 0, 1];
        let mut wrapped = vec![0x45u8];
        wrapped.resize(20, 0);
        wrapped.extend(reply);
        assert!(is_echo_reply(&wrapped, ECHO_V4.1, 0xabcd));
        assert!(is_echo_reply(&reply, ECHO_V4.1, 0xabcd));
        assert!(!is_echo_reply(&wrapped, ECHO_V4.1, 0x1111), "another program's ping");
        assert!(!is_echo_reply(&[0x4f, 0, 0], ECHO_V4.1, 0xabcd), "a header longer than the packet");
        assert!(!is_echo_reply(&[], ECHO_V6.1, 0));
        assert!(is_echo_reply(&[129, 0, 0, 0, 0, 7, 0, 1], ECHO_V6.1, 7));
    }

    #[test]
    fn a_checksum_makes_the_message_sum_to_zero() {
        assert_eq!(checksum(&echo_request(ECHO_V4.0, 0xbeef)), 0);
    }

    #[test]
    fn this_mac_answers_its_own_ping() {
        assert!(ping("127.0.0.1".parse().unwrap(), WAIT).is_some());
    }
}
