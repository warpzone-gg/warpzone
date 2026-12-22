//! A NAT emulator for tests: puts a [`crate::net::Net`] behind a userspace NAT
//! box instead of a real socket, so the NAT test matrix (`tests/nat_matrix.rs`
//! in warpzone-server, `scripts/nat-matrix.sh`) runs as a normal user on one
//! machine — no network namespaces, no nftables, no root.
//!
//! The box sits between `Net` and the "internet" (real loopback): every packet
//! `Net` sends leaves through a real UDP socket bound on the box's public IP
//! (its *mapping*), every packet arriving there is filtered and handed to `Net`
//! as if it came in on its one socket. The two halves of RFC 4787:
//!
//! * **Mapping**: endpoint-independent (one public port for all destinations;
//!   full-cone, restricted and port-restricted NAT) or address-and-port
//!   dependent (a new public port per destination; symmetric NAT).
//! * **Filtering**: none (full cone), by address (restricted), by address and
//!   port (port-restricted, symmetric, and the IPv6 stateful firewall).
//!
//! Each NAT gets its own public IPv4 address in 127.0.0.0/8 (all of it is on
//! `lo` under Linux) and, behind a private address (`10.N.0.2` /
//! `fd00:N::2`), a local candidate nobody else can reach. IPv6 has no
//! translation, only the firewall: the public address is `::1`.

use std::collections::HashSet;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

/// How a NAT box maps and filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NatKind {
    /// Endpoint-independent mapping, no filtering.
    FullCone,
    /// Endpoint-independent mapping, filtering by source address.
    Restricted,
    /// Endpoint-independent mapping, filtering by source address and port.
    PortRestricted,
    /// A new mapping per destination, filtering by source address and port.
    Symmetric,
}

impl NatKind {
    pub const ALL: [NatKind; 4] = [NatKind::FullCone, NatKind::Restricted, NatKind::PortRestricted, NatKind::Symmetric];

    pub fn name(self) -> &'static str {
        match self {
            NatKind::FullCone => "full-cone",
            NatKind::Restricted => "restricted",
            NatKind::PortRestricted => "port-restricted",
            NatKind::Symmetric => "symmetric",
        }
    }
}

/// One NAT box: `id` (1..=250) picks its public IPv4 `127.0.<id>.1` and private
/// net. `v4: None` means the network has no IPv4 at all; `v6: false` none of
/// IPv6. IPv6 always gets the port-restricted stateful firewall.
#[derive(Clone, Copy, Debug)]
pub struct NatSpec {
    pub id: u8,
    pub v4: Option<NatKind>,
    pub v6: bool,
}

struct Mapping {
    sock: UdpSocket,
    /// The destination it was made for (symmetric) or `None` (shared).
    dest: Option<SocketAddr>,
    /// Destinations sent to from this mapping.
    sent_to: HashSet<SocketAddr>,
}

pub(crate) struct NatBox {
    spec: NatSpec,
    mappings: Vec<Mapping>,
    /// Which mapping answers next in `recv_from`, so no one starves.
    turn: usize,
    /// The private port `Net` believes it is bound to.
    port: u16,
}

impl NatBox {
    pub(crate) fn new(spec: NatSpec) -> NatBox {
        NatBox { spec, mappings: Vec::new(), turn: 0, port: 40000 + spec.id as u16 }
    }

    pub(crate) fn local_addr(&self) -> SocketAddr {
        SocketAddr::new(IpAddr::V4(self.private_v4()), self.port)
    }

    fn private_v4(&self) -> Ipv4Addr {
        Ipv4Addr::new(10, self.spec.id, 0, 2)
    }

    /// The addresses `Net` sees as its own (local candidates).
    pub(crate) fn local_candidates(&self) -> Vec<SocketAddr> {
        let mut v = Vec::new();
        if self.spec.v6 {
            v.push(SocketAddr::new(IpAddr::V6(Ipv6Addr::new(0xfd00, self.spec.id as u16, 0, 0, 0, 0, 0, 2)), self.port));
        }
        if self.spec.v4.is_some() {
            v.push(self.local_addr());
        }
        v
    }

    fn kind(&self, to: SocketAddr) -> Option<NatKind> {
        if to.is_ipv6() { self.spec.v6.then_some(NatKind::PortRestricted) } else { self.spec.v4 }
    }

    pub(crate) fn send_to(&mut self, data: &[u8], to: SocketAddr) -> io::Result<usize> {
        let to = canonical(to);
        // Only the "internet" (loopback) is routable; private candidates of
        // other networks and anything else go nowhere, as they would.
        if !to.ip().is_loopback() {
            return Ok(data.len());
        }
        let Some(kind) = self.kind(to) else { return Ok(data.len()) };
        let per_dest = kind == NatKind::Symmetric;
        let i = match self.mappings.iter().position(|m| m.sock_v6() == to.is_ipv6() && (!per_dest || m.dest == Some(to))) {
            Some(i) => i,
            None => {
                let ip = if to.is_ipv6() { IpAddr::V6(Ipv6Addr::LOCALHOST) } else { IpAddr::V4(Ipv4Addr::new(127, 0, self.spec.id, 1)) };
                let sock = UdpSocket::bind(SocketAddr::new(ip, 0))?;
                sock.set_nonblocking(true)?;
                self.mappings.push(Mapping { sock, dest: per_dest.then_some(to), sent_to: HashSet::new() });
                self.mappings.len() - 1
            }
        };
        let m = &mut self.mappings[i];
        m.sent_to.insert(to);
        m.sock.send_to(data, to)
    }

    pub(crate) fn recv_from(&mut self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let n = self.mappings.len();
        for k in 0..n {
            let i = (self.turn + k) % n;
            loop {
                let (len, from) = match self.mappings[i].sock.recv_from(buf) {
                    Ok(x) => x,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::ConnectionReset => continue,
                    Err(e) => return Err(e),
                };
                let from = canonical(from);
                let m = &self.mappings[i];
                let pass = match self.kind(from) {
                    None => false,
                    Some(NatKind::FullCone) => true,
                    Some(NatKind::Restricted) => m.sent_to.iter().any(|a| a.ip() == from.ip()),
                    Some(NatKind::PortRestricted | NatKind::Symmetric) => m.sent_to.contains(&from),
                };
                if pass {
                    self.turn = (i + 1) % n;
                    return Ok((len, from));
                }
            }
        }
        Err(ErrorKind::WouldBlock.into())
    }
}

impl Mapping {
    fn sock_v6(&self) -> bool {
        self.sock.local_addr().map(|a| a.is_ipv6()).unwrap_or(false)
    }
}

fn canonical(a: SocketAddr) -> SocketAddr {
    match a {
        SocketAddr::V6(v6) => match v6.ip().to_ipv4_mapped() {
            Some(v4) => SocketAddr::new(IpAddr::V4(v4), v6.port()),
            None => a,
        },
        _ => a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer() -> UdpSocket {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        s
    }

    fn recv(b: &mut NatBox) -> Option<(Vec<u8>, SocketAddr)> {
        let mut buf = [0u8; 64];
        for _ in 0..200 {
            if let Ok((n, f)) = b.recv_from(&mut buf) {
                return Some((buf[..n].to_vec(), f));
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        None
    }

    /// Mapping and filtering of each kind, against two outside hosts.
    #[test]
    fn kinds_map_and_filter() {
        for (id, kind) in (200u8..).zip(NatKind::ALL) {
            let mut b = NatBox::new(NatSpec { id, v4: Some(kind), v6: false });
            let (x, y, x2) = (peer(), peer(), UdpSocket::bind("127.0.0.2:0").unwrap());
            let xa = x.local_addr().unwrap();
            b.send_to(b"to-x", xa).unwrap();
            b.send_to(b"to-y", y.local_addr().unwrap()).unwrap();
            let mut buf = [0u8; 16];
            let (_, via_x) = x.recv_from(&mut buf).unwrap();
            let (_, via_y) = y.recv_from(&mut buf).unwrap();
            assert_eq!(via_x.ip(), IpAddr::V4(Ipv4Addr::new(127, 0, id, 1)), "{kind:?}");
            assert_eq!(via_x == via_y, kind != NatKind::Symmetric, "{kind:?}: mapping");
            // x answers: always passes.
            x.send_to(b"x", via_x).unwrap();
            assert_eq!(recv(&mut b).map(|r| r.1), Some(xa), "{kind:?}");
            // Same host, other port: only cones without port filtering.
            let x_other = UdpSocket::bind("127.0.0.1:0").unwrap();
            x_other.send_to(b"o", via_x).unwrap();
            assert_eq!(recv(&mut b).is_some(), matches!(kind, NatKind::FullCone | NatKind::Restricted), "{kind:?}: same ip, other port");
            // Another host never contacted: only full cone.
            x2.send_to(b"z", via_x).unwrap();
            assert_eq!(recv(&mut b).is_some(), kind == NatKind::FullCone, "{kind:?}: unknown host");
        }
    }

    #[test]
    fn private_destinations_go_nowhere() {
        let mut b = NatBox::new(NatSpec { id: 210, v4: Some(NatKind::FullCone), v6: true });
        assert!(b.send_to(b"x", "10.9.0.2:1".parse().unwrap()).is_ok());
        assert!(b.mappings.is_empty());
        assert_eq!(b.local_candidates().len(), 2);
    }
}
