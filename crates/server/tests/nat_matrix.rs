//! The NAT test matrix: two real clients (`warpzone-core`) and the real server
//! binary, each client behind an emulated NAT (`warpzone_core::natsim`), for
//! every pair of full-cone, restricted, port-restricted and symmetric NAT over
//! IPv4, IPv6 behind stateful firewalls, dual-stack, and the relay fallback.
//! Each case asserts the path the peers settle on (direct or relayed) and that
//! reliable data arrives both ways. Runs as a normal user: no namespaces.
//! `scripts/nat-matrix.sh` runs it and prints the table.

#![allow(non_snake_case)] // `<nat a>__<nat b>` reads as the pair.

use std::net::{TcpListener, UdpSocket};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};
use warpzone_core::api::Api;
use warpzone_core::client::{Client, Config, Event, HostOptions};
use warpzone_core::identity::Identity;
use warpzone_core::natsim::{NatKind, NatSpec};
use warpzone_core::protocol::api::*;

use NatKind::*;

struct Server {
    child: Child,
    url: String,
    _dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const GAME: &str = r#"
id = "demo"
name = "Demo Game"
tagline = "A test game"
tier = 3
[rooms]
max_players = 2
[provenance]
method = "observation"
url = "https://example.org/demo/PROVENANCE.md"
licence = "MIT"
"#;

/// A free UDP port on both families (the server listens dual-stack).
fn free_udp() -> u16 {
    loop {
        let s = UdpSocket::bind("[::]:0").unwrap();
        let port = s.local_addr().unwrap().port();
        if UdpSocket::bind(("127.0.0.1", port)).is_err() || TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

fn start() -> Server {
    let dir = tempfile::tempdir().unwrap();
    let http = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let udp = free_udp();
    std::fs::create_dir_all(dir.path().join("games")).unwrap();
    std::fs::write(dir.path().join("games/demo.toml"), GAME).unwrap();
    std::fs::write(dir.path().join("staff.toml"), "moderators = []\n").unwrap();
    let url = format!("http://127.0.0.1:{http}");
    std::fs::write(
        dir.path().join("server.toml"),
        format!(
            "public_url = \"{url}\"\nhttp_listen = \"127.0.0.1:{http}\"\nudp_listen = \"[::]:{udp}\"\nudp_public = [\"127.0.0.1:{udp}\", \"[::1]:{udp}\"]\ndata_dir = \"data\"\ngames_dir = \"games\"\nstaff_file = \"staff.toml\"\n[limits]\nregistrations_per_ip_per_day = 100\nlogins_per_ip_per_minute = 1000\n"
        ),
    )
    .unwrap();
    let child =
        Command::new(env!("CARGO_BIN_EXE_warpzone-server")).arg("--config").arg(dir.path().join("server.toml")).env("WARPZONE_LOG", "warn").spawn().unwrap();
    let mut s = Server { child, url, _dir: dir };
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if let Some(status) = s.child.try_wait().unwrap() {
            panic!("server exited at start: {status}");
        }
        if std::net::TcpStream::connect(format!("127.0.0.1:{http}")).is_ok() {
            return s;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("server did not start");
}

fn client(s: &Server, name: &str, nat: NatSpec) -> Client {
    let id = Arc::new(Identity::generate());
    Api::new(&s.url, id.clone()).register(name).unwrap();
    let mut cfg = Config::new("demo", "1.0.0");
    cfg.server = s.url.clone();
    cfg.identity = Some(id);
    let mut c = Client::new(cfg).unwrap();
    c.emulate_nat(nat);
    c
}

/// What both peers must see once the path has settled.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Want {
    Direct,
    Relay,
}

/// Peer ids and the latest `relayed` per side.
#[derive(Default)]
struct Side {
    peer: Option<u32>,
    relayed: Option<bool>,
    got: Vec<Vec<u8>>,
}

fn pump(cs: &mut [&mut Client; 2], sides: &mut [Side; 2]) {
    for (c, side) in cs.iter_mut().zip(sides.iter_mut()) {
        c.poll();
        while let Some(e) = c.next_event() {
            match e {
                Event::PeerConnected { peer, relayed } => {
                    side.peer = Some(peer);
                    side.relayed = Some(relayed);
                }
                Event::PeerPathChanged { relayed, .. } => side.relayed = Some(relayed),
                Event::PeerData { data, reliable: true, .. } => side.got.push(data),
                Event::Error { op, message, .. } => eprintln!("error in {op}: {message}"),
                _ => {}
            }
        }
    }
}

fn run_until(cs: &mut [&mut Client; 2], sides: &mut [Side; 2], secs: u64, what: &str, mut done: impl FnMut(&[Side; 2]) -> bool) {
    let t = Instant::now();
    while !done(sides) {
        assert!(t.elapsed() < Duration::from_secs(secs), "timed out: {what}");
        pump(cs, sides);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn case(a: NatSpec, b: NatSpec, want: Want) {
    case_with(a, b, want, true)
}

/// `stun_first`: wait for both sides' reflexive candidates before hosting and
/// joining; without, they arrive later as candidate updates.
fn case_with(a: NatSpec, b: NatSpec, want: Want, stun_first: bool) {
    let s = start();
    let mut host = client(&s, "Hosty", a);
    let mut guest = client(&s, "Guesty", b);
    let mut sides: [Side; 2] = Default::default();
    {
        let cs = &mut [&mut host, &mut guest];
        // STUN through the NAT: candidates appear.
        let t = Instant::now();
        let specs = [a, b];
        let ready = |c: &Client, n: &NatSpec| {
            let cand = c.net_candidates();
            (n.v4.is_none() || cand.iter().any(|c| c.starts_with("127."))) && (!n.v6 || cand.iter().any(|c| c.starts_with("[::1]")))
        };
        while stun_first && !cs.iter().zip(&specs).all(|(c, n)| ready(c, n)) {
            pump(cs, &mut sides);
            assert!(t.elapsed() < Duration::from_secs(10), "no reflexive candidates: {:?} {:?}", cs[0].net_candidates(), cs[1].net_candidates());
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    host.host(HostOptions { max_players: 2, visibility: Visibility::Unlisted, ..Default::default() });
    let t = Instant::now();
    let invite = loop {
        host.poll();
        guest.poll();
        match host.next_event() {
            Some(Event::RoomHosted { invite, .. }) => break invite,
            Some(e) => eprintln!("host: {e:?}"),
            None => {}
        }
        assert!(t.elapsed() < Duration::from_secs(10), "no room");
        std::thread::sleep(Duration::from_millis(5));
    };
    let (room, secret) = warpzone_core::launch::parse_invite(&invite).unwrap();
    guest.join(&room, None, secret.as_deref());
    let cs = &mut [&mut host, &mut guest];
    run_until(cs, &mut sides, 20, "both connect", |s| s.iter().all(|s| s.peer.is_some()));
    // Direct paths win within a few seconds of the relay (relay_after 1.5 s);
    // give the punch time to settle either way.
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(4) {
        pump(cs, &mut sides);
        std::thread::sleep(Duration::from_millis(5));
    }
    for (i, side) in sides.iter().enumerate() {
        let got = if side.relayed == Some(true) { Want::Relay } else { Want::Direct };
        assert_eq!(got, want, "side {i} ({a:?} vs {b:?})");
    }
    for i in 0..2 {
        let peer = sides[i].peer.unwrap();
        assert!(cs[i].send(peer, 3, format!("hello from {i}").as_bytes(), true));
    }
    run_until(cs, &mut sides, 10, "data both ways", |s| s.iter().all(|s| !s.got.is_empty()));
    assert_eq!(sides[0].got[0], b"hello from 1");
    assert_eq!(sides[1].got[0], b"hello from 0");
    let late = if stun_first { "" } else { ", late STUN" };
    println!("NAT-MATRIX {:<56} {want:?}", format!("{} / {}{late}", label(a), label(b)));
}

fn label(n: NatSpec) -> String {
    match (n.v4, n.v6) {
        (Some(k), false) => format!("v4 {}", k.name()),
        (Some(k), true) => format!("v4 {} + v6 firewall", k.name()),
        (None, true) => "v6 firewall".into(),
        (None, false) => "offline".into(),
    }
}

fn v4(id: u8, k: NatKind) -> NatSpec {
    NatSpec { id, v4: Some(k), v6: false }
}

/// Only port-restricted (or symmetric) filtering against a symmetric mapping
/// cannot be punched: its new port per destination is never the one the other
/// side opened its filter for.
fn expected(a: NatKind, b: NatKind) -> Want {
    let hard = |k| matches!(k, PortRestricted | Symmetric);
    if (a == Symmetric && hard(b)) || (b == Symmetric && hard(a)) { Want::Relay } else { Want::Direct }
}

macro_rules! v4_cases {
    ($($name:ident: $a:expr, $b:expr;)*) => {$(
        #[test]
        fn $name() {
            case(v4(1, $a), v4(2, $b), expected($a, $b));
        }
    )*};
}

v4_cases! {
    v4_full_cone__full_cone: FullCone, FullCone;
    v4_full_cone__restricted: FullCone, Restricted;
    v4_full_cone__port_restricted: FullCone, PortRestricted;
    v4_full_cone__symmetric: FullCone, Symmetric;
    v4_restricted__restricted: Restricted, Restricted;
    v4_restricted__port_restricted: Restricted, PortRestricted;
    v4_restricted__symmetric: Restricted, Symmetric;
    v4_port_restricted__port_restricted: PortRestricted, PortRestricted;
    v4_port_restricted__symmetric: PortRestricted, Symmetric;
    v4_symmetric__symmetric: Symmetric, Symmetric;
    // The guest behind the symmetric NAT this time.
    v4_symmetric__full_cone: Symmetric, FullCone;
    v4_symmetric__port_restricted: Symmetric, PortRestricted;
}

#[test]
fn v6_firewall__v6_firewall() {
    let fw = |id| NatSpec { id, v4: None, v6: true };
    case(fw(1), fw(2), Want::Direct);
}

/// Dual-stack behind symmetric NATs: IPv4 alone would need the relay, the
/// IPv6 firewalls can be punched, so the peers go direct over IPv6.
#[test]
fn dual_stack_symmetric_v4__v6_firewall() {
    let ds = |id| NatSpec { id, v4: Some(Symmetric), v6: true };
    case(ds(1), ds(2), Want::Direct);
}

/// Dual-stack on one side, IPv6 only on the other: they meet over IPv6.
#[test]
fn dual_stack__v6_only() {
    case(NatSpec { id: 1, v4: Some(PortRestricted), v6: true }, NatSpec { id: 2, v4: None, v6: true }, Want::Direct);
}

/// IPv4-only meets IPv6-only: no common family, so the relay (dual-stack on
/// the server) carries it.
#[test]
fn v4_only__v6_only_relay() {
    case(v4(1, FullCone), NatSpec { id: 2, v4: None, v6: true }, Want::Relay);
}

/// Hosting and joining before STUN has answered: the reflexive candidates
/// reach the other side as updates and the punch still goes through.
#[test]
fn late_candidates_v4_port_restricted() {
    case_with(v4(1, PortRestricted), v4(2, PortRestricted), Want::Direct, false);
}

#[test]
fn late_candidates_v6_firewall() {
    let fw = |id| NatSpec { id, v4: None, v6: true };
    case_with(fw(1), fw(2), Want::Direct, false);
}

/// The relay fallback when the punch cannot work, joined before STUN.
#[test]
fn late_candidates_symmetric_relay() {
    case_with(v4(1, Symmetric), v4(2, Symmetric), Want::Relay, false);
}
