//! LAN play without a server (docs/protocol.md, "LAN rooms").
//!
//! When the server cannot be reached, [`crate::client::Client`] hosts and joins
//! rooms on the local network instead, with the same calls and events:
//!
//! * **Discovery.** A host broadcasts a [`Beacon`] once a second (and at once
//!   when somebody asks with a probe) to UDP port [`LAN_PORT`] of every IPv4
//!   network it is on. Every client that lists or joins a LAN room listens
//!   there (several processes of one machine share the port).
//! * **Joining.** A guest sends a [`Control::Join`] to the host's peer socket
//!   (the beacon's source address and `port`). The host checks the entry rule
//!   (open, code, knock, invite secret) and answers with the same
//!   [`warpzone_protocol::api::Joined`] a server gives, the guest's ticket signed
//!   by a key the host made for this room (the beacon names it). The peer
//!   handshake, encryption and channels are the ones of server rooms.
//! * **Codes.** A beacon never carries a room's code, only a tag of it
//!   (`sha256(room id, code)`), so a code still has to be told to join.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};
use warpzone_protocol::api::{Joined, JoinRole, RoomInfo};

/// The UDP port beacons go to.
pub const LAN_PORT: u16 = 47_301;
/// First byte of a LAN control packet on the peer socket (see `net.rs`).
pub const CONTROL: u8 = 0xF3;
const BEACON_MAGIC: &[u8] = b"WZLAN1B";
const PROBE_MAGIC: &[u8] = b"WZLAN1P";
/// A room not heard of for this long is gone.
pub const BEACON_TTL: Duration = Duration::from_secs(4);
pub const BEACON_EVERY: Duration = Duration::from_secs(1);

/// LAN room ids: `lan` and ten characters, so they never clash with a server's.
pub fn is_lan_room(id: &str) -> bool {
    id.len() == 13 && id.starts_with("lan") && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub fn new_room_id() -> String {
    format!("lan{}", warpzone_protocol::names::generate_code(10).to_ascii_lowercase())
}

/// What a host announces.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Beacon {
    pub room: RoomInfo,
    /// The host's peer socket port (on the beacon's source address).
    pub port: u16,
    /// Public key (hex) the host signs this room's tickets with.
    pub key: String,
    /// Shown in room lists (public rooms); unlisted rooms are only found by code.
    pub listed: bool,
    /// [`code_tag`] of the room's code, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_tag: Option<String>,
}

pub fn code_tag(room: &str, code: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"warpzone-lan-code\n");
    h.update(room.as_bytes());
    h.update(b"\n");
    h.update(warpzone_protocol::names::normalize_code(code).as_bytes());
    hex::encode(&h.finalize()[..8])
}

/// Packets on the host's and guests' peer sockets, after the [`CONTROL`] byte.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Control {
    Join {
        room: String,
        #[serde(default)]
        code: Option<String>,
        #[serde(default)]
        invite: Option<String>,
        role: JoinRole,
        account: i64,
        username: String,
        /// The guest's device key (hex): its handshake must be signed by it.
        key: String,
    },
    Welcome {
        joined: Box<Joined>,
    },
    Knocking {
        room: RoomInfo,
    },
    Refused {
        room: String,
        code: String,
        message: String,
    },
}

pub fn encode_control(c: &Control) -> Vec<u8> {
    let mut v = vec![CONTROL];
    v.extend_from_slice(&serde_json::to_vec(c).expect("control serialises"));
    v
}

pub fn decode_control(pkt: &[u8]) -> Option<Control> {
    (pkt.first() == Some(&CONTROL)).then(|| serde_json::from_slice(&pkt[1..]).ok()).flatten()
}

/// A room heard of.
#[derive(Debug, Clone)]
pub struct Seen {
    pub beacon: Beacon,
    /// The host's peer socket.
    pub addr: SocketAddr,
    pub at: Instant,
}

/// The discovery socket: hears beacons and probes, sends them.
pub struct Discovery {
    sock: Option<UdpSocket>,
    rooms: HashMap<String, Seen>,
    /// A probe arrived since the last [`Discovery::take_probed`].
    probed: bool,
    targets: Vec<SocketAddr>,
    targets_at: Option<Instant>,
}

impl Default for Discovery {
    fn default() -> Self {
        Self::new()
    }
}

impl Discovery {
    pub fn new() -> Discovery {
        Discovery { sock: None, rooms: HashMap::new(), probed: false, targets: Vec::new(), targets_at: None }
    }

    /// Open the socket (once); `false` if the port cannot be had.
    pub fn open(&mut self) -> bool {
        if self.sock.is_none() {
            match bind_shared(LAN_PORT) {
                Ok(s) => self.sock = Some(s),
                Err(e) => log::warn!("LAN discovery: cannot listen on UDP {LAN_PORT}: {e}"),
            }
        }
        self.sock.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.sock.is_some()
    }

    fn targets(&mut self) -> Vec<SocketAddr> {
        if self.targets_at.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.targets_at = Some(Instant::now());
            self.targets = broadcast_addrs().into_iter().map(|ip| SocketAddr::V4(SocketAddrV4::new(ip, LAN_PORT))).collect();
        }
        self.targets.clone()
    }

    fn send_all(&mut self, pkt: &[u8]) {
        let targets = self.targets();
        if let Some(s) = &self.sock {
            for t in targets {
                let _ = s.send_to(pkt, t);
            }
        }
    }

    pub fn announce(&mut self, b: &Beacon) {
        let mut pkt = BEACON_MAGIC.to_vec();
        pkt.extend_from_slice(&serde_json::to_vec(b).expect("beacon serialises"));
        self.send_all(&pkt);
    }

    /// Ask hosts to announce themselves now.
    pub fn probe(&mut self) {
        self.send_all(PROBE_MAGIC);
    }

    pub fn poll(&mut self) {
        let Some(s) = &self.sock else { return };
        let mut buf = [0u8; 8192];
        while let Ok((n, from)) = s.recv_from(&mut buf) {
            let pkt = &buf[..n];
            if pkt == PROBE_MAGIC {
                self.probed = true;
            } else if let Some(body) = pkt.strip_prefix(BEACON_MAGIC)
                && let Ok(b) = serde_json::from_slice::<Beacon>(body)
                && is_lan_room(&b.room.id)
            {
                let addr = SocketAddr::new(warpzone_protocol::wire::canonical(from).ip(), b.port);
                self.rooms.insert(b.room.id.clone(), Seen { beacon: b, addr, at: Instant::now() });
            }
        }
        self.rooms.retain(|_, r| r.at.elapsed() < BEACON_TTL);
    }

    pub fn take_probed(&mut self) -> bool {
        std::mem::take(&mut self.probed)
    }

    /// Forget a room (its host said it is gone).
    pub fn forget(&mut self, room: &str) {
        self.rooms.remove(room);
    }

    pub fn room(&self, id: &str) -> Option<&Seen> {
        self.rooms.get(id)
    }

    /// The room whose code this is.
    pub fn by_code(&self, code: &str) -> Option<&Seen> {
        self.rooms.values().find(|r| r.beacon.code_tag.as_deref() == Some(code_tag(&r.beacon.room.id, code).as_str()))
    }

    /// Listed rooms of `game` (all games: `None`).
    pub fn listed(&self, game: Option<&str>) -> Vec<RoomInfo> {
        let mut v: Vec<RoomInfo> = self
            .rooms
            .values()
            .filter(|r| r.beacon.listed && game.is_none_or(|g| r.beacon.room.game == g))
            .map(|r| r.beacon.room.clone())
            .collect();
        v.sort_by(|a, b| b.created.cmp(&a.created).then(a.id.cmp(&b.id)));
        v
    }
}

/// UDP port shared by every process of this machine that binds it the same way.
fn bind_shared(port: u16) -> std::io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let one: libc::c_int = 1;
        // SAFETY: setsockopt on our own open socket with a c_int option value.
        let r = unsafe {
            libc::setsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_REUSEPORT, (&one as *const libc::c_int).cast(), std::mem::size_of::<libc::c_int>() as libc::socklen_t)
        };
        if r != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    s.set_broadcast(true)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).into())?;
    s.set_nonblocking(true)?;
    Ok(s.into())
}

/// Where beacons go: the broadcast address of every IPv4 network we are on,
/// the limited broadcast, and loopback (two programs on one machine).
pub fn broadcast_addrs() -> Vec<Ipv4Addr> {
    let mut v = vec![Ipv4Addr::BROADCAST];
    #[cfg(unix)]
    for b in interface_broadcasts() {
        if !v.contains(&b) {
            v.push(b);
        }
    }
    v.push(Ipv4Addr::LOCALHOST);
    v
}

#[cfg(unix)]
fn interface_broadcasts() -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    // SAFETY: getifaddrs/freeifaddrs as documented; the list is read only
    // between the two calls.
    unsafe {
        let Some((getifaddrs, freeifaddrs)) = ifaddrs_fns() else {
            return out;
        };
        let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
        if getifaddrs(&mut ifap) != 0 {
            return out;
        }
        let mut cur = ifap;
        while !cur.is_null() {
            let ifa = &*cur;
            let up = ifa.ifa_flags & (libc::IFF_UP as libc::c_uint) != 0;
            let loopback = ifa.ifa_flags & (libc::IFF_LOOPBACK as libc::c_uint) != 0;
            if up && !loopback && !ifa.ifa_addr.is_null() && !ifa.ifa_netmask.is_null() && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET {
                let addr = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                let mask = &*(ifa.ifa_netmask as *const libc::sockaddr_in);
                let a = u32::from_be(addr.sin_addr.s_addr);
                let m = u32::from_be(mask.sin_addr.s_addr);
                if m != u32::MAX {
                    out.push(Ipv4Addr::from(a | !m));
                }
            }
            cur = ifa.ifa_next;
        }
        freeifaddrs(ifap);
    }
    out
}

#[cfg(unix)]
type GetIfaddrs = unsafe extern "C" fn(*mut *mut libc::ifaddrs) -> libc::c_int;
#[cfg(unix)]
type FreeIfaddrs = unsafe extern "C" fn(*mut libc::ifaddrs);

/// Bionic has getifaddrs only from API 24, and libwarpzone.a promises API 21
/// (2026-11-08: a minSdk-21 game APK failed to link). On Android it is looked
/// up at run time; below API 24 there are no interface broadcasts (the
/// limited broadcast and loopback still go out).
#[cfg(target_os = "android")]
fn ifaddrs_fns() -> Option<(GetIfaddrs, FreeIfaddrs)> {
    static FNS: std::sync::OnceLock<Option<(usize, usize)>> = std::sync::OnceLock::new();
    let (g, f) = (*FNS.get_or_init(|| {
        // SAFETY: dlsym with RTLD_DEFAULT and NUL-terminated names.
        let g = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"getifaddrs".as_ptr()) };
        let f = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"freeifaddrs".as_ptr()) };
        (!g.is_null() && !f.is_null()).then_some((g as usize, f as usize))
    }))?;
    // SAFETY: the symbols are bionic's getifaddrs/freeifaddrs with these signatures.
    unsafe { Some((std::mem::transmute::<usize, GetIfaddrs>(g), std::mem::transmute::<usize, FreeIfaddrs>(f))) }
}

#[cfg(all(unix, not(target_os = "android")))]
fn ifaddrs_fns() -> Option<(GetIfaddrs, FreeIfaddrs)> {
    Some((libc::getifaddrs, libc::freeifaddrs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_codes() {
        let id = new_room_id();
        assert!(is_lan_room(&id), "{id}");
        assert!(warpzone_protocol::federation::valid_room_id(&id));
        assert!(!is_lan_room("k3x9q2m7ab"));
        assert_eq!(code_tag(&id, "k7qm-3x"), code_tag(&id, "K7QM3X"));
        assert_ne!(code_tag(&id, "K7QM3X"), code_tag("lanaaaaaaaaaa", "K7QM3X"));
    }

    #[test]
    fn control_roundtrip() {
        let c = Control::Refused { room: "r".into(), code: "full".into(), message: "m".into() };
        let pkt = encode_control(&c);
        assert!(matches!(decode_control(&pkt), Some(Control::Refused { code, .. }) if code == "full"));
        assert!(decode_control(b"\xF1junk").is_none());
    }

    #[test]
    fn broadcast_targets_include_limited_and_loopback() {
        let v = broadcast_addrs();
        assert!(v.contains(&Ipv4Addr::BROADCAST) && v.contains(&Ipv4Addr::LOCALHOST));
    }
}
