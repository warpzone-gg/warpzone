//! Federation end to end: three real servers gossiping over loopback, one of
//! them dying; a player of server A joining rooms on server B by code, from
//! the federated room list and by invite (as guest `name@A`), with encrypted
//! peer traffic to the host on B; and what a hostile server tries (claiming
//! another server's URL, inventing servers, forging guest assertions).
//!
//! Ports (docs: every test package has its own range): TCP 3181-3183 and
//! 3189 (a fake server), UDP 3581-3583.

use ed25519_dalek::SigningKey;
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};
use warpzone_core::api::Api;
use warpzone_core::client::{Client, Config, Event, HostOptions};
use warpzone_core::identity::Identity;
use warpzone_core::protocol::api::*;
use warpzone_core::protocol::federation::*;

const GAME: &str = r#"
id = "demo"
name = "Demo Game"
tagline = "A test game"
tier = 3
[rooms]
max_players = 4
presets = [{ id = "duel", label = "duel" }]
[provenance]
method = "observation"
url = "https://example.org/demo/PROVENANCE.md"
licence = "MIT"
"#;

struct Server {
    child: Option<Child>,
    url: String,
    _dir: tempfile::TempDir,
}

impl Server {
    fn kill(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.kill();
    }
}

fn start(http: u16, udp: u16, seeds: &[u16]) -> Server {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("games")).unwrap();
    std::fs::write(dir.path().join("games/demo.toml"), GAME).unwrap();
    std::fs::write(dir.path().join("staff.toml"), "").unwrap();
    let url = format!("http://127.0.0.1:{http}");
    let seeds: Vec<String> = seeds.iter().map(|p| format!("\"http://127.0.0.1:{p}\"")).collect();
    std::fs::write(
        dir.path().join("server.toml"),
        format!(
            r#"name = "Server {http}"
public_url = "{url}"
http_listen = "127.0.0.1:{http}"
udp_listen = "127.0.0.1:{udp}"
data_dir = "data"
games_dir = "games"
staff_file = "staff.toml"
[limits]
registrations_per_ip_per_day = 100
logins_per_ip_per_minute = 1000
code_guesses_per_ip_per_minute = 100
[federation]
enabled = true
seeds = [{}]
gossip_interval_secs = 1
stale_after_secs = 4
drop_after_secs = 8
rooms_refresh_secs = 1
max_servers_per_ip = 16
exchanges_per_ip_per_minute = 1000
allow_insecure_http = true
allow_private_addresses = true
"#,
            seeds.join(", ")
        ),
    )
    .unwrap();
    let child =
        Command::new(env!("CARGO_BIN_EXE_warpzone-server")).arg("--config").arg(dir.path().join("server.toml")).env("WARPZONE_LOG", "warn").spawn().unwrap();
    let s = Server { child: Some(child), url, _dir: dir };
    let t = Instant::now();
    while std::net::TcpStream::connect(format!("127.0.0.1:{http}")).is_err() {
        assert!(t.elapsed() < Duration::from_secs(10), "server {http} did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    s
}

fn info_of(url: &str) -> (ServerInfo, String) {
    let info: ServerInfo = agent().get(&format!("{url}/api/v1/info")).call().unwrap().body_mut().read_json().unwrap();
    let me: SelfResponse = agent().get(&format!("{url}/api/v1/federation/self")).call().unwrap().body_mut().read_json().unwrap();
    (info, me.descriptor)
}

/// A hostile server that presents another server's `/info` and descriptor
/// as its own. Returns the paths it was asked for.
fn fake_server(port: u16, (info, descriptor): &(ServerInfo, String)) -> Arc<std::sync::Mutex<Vec<String>>> {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (info, me) = (serde_json::to_string(info).unwrap(), serde_json::to_string(&SelfResponse { descriptor: descriptor.clone() }).unwrap());
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut r = BufReader::new(stream);
            let mut line = String::new();
            if r.read_line(&mut line).is_err() {
                continue;
            }
            let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
            log.lock().unwrap().push(path.clone());
            // Skip the headers; the bodies of what we answer do not matter.
            let mut h = String::new();
            while r.read_line(&mut h).is_ok_and(|n| n > 2) {
                h.clear();
            }
            let body = if path.ends_with("/info") {
                info.clone()
            } else if path.ends_with("/federation/self") {
                me.clone()
            } else {
                r#"{"nonce":"00","expires_in":60}"#.to_string()
            };
            let mut s = r.into_inner();
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    seen
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(10))).build().into()
}

/// URLs a server lists as live peers.
fn listed(s: &Server) -> Vec<String> {
    let r: ServersResponse = agent().get(&format!("{}/api/v1/federation/servers", s.url)).call().unwrap().body_mut().read_json().unwrap();
    let mut v: Vec<String> = r.servers.iter().map(|e| ServerDescriptor::verify(&e.descriptor, warpzone_protocol::now()).unwrap().url).collect();
    v.sort();
    v
}

fn wait_until(secs: u64, what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(secs), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn client(url: &str, name: &str) -> Client {
    let id = Arc::new(Identity::generate());
    Api::new(url, id.clone()).register(name).unwrap();
    let mut cfg = Config::new("demo", "1.0.0");
    cfg.server = url.into();
    cfg.identity = Some(id);
    Client::new(cfg).unwrap()
}

/// Poll all clients until `f` finds what it waits for in client `i`'s events.
fn wait<T>(clients: &mut [&mut Client], i: usize, secs: u64, mut f: impl FnMut(&Event) -> Option<T>) -> T {
    let t = Instant::now();
    loop {
        for (k, c) in clients.iter_mut().enumerate() {
            c.poll();
            if k == i {
                while let Some(e) = c.next_event() {
                    if let Event::Error { op, message, .. } = &e {
                        eprintln!("client {k} error in {op}: {message}");
                    }
                    if let Some(v) = f(&e) {
                        return v;
                    }
                }
            }
        }
        assert!(t.elapsed() < Duration::from_secs(secs), "timed out waiting");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_ready(c: &mut Client) {
    let t = Instant::now();
    while c.net_candidates().is_empty() {
        c.poll();
        assert!(t.elapsed() < Duration::from_secs(10), "client never got ready");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Guest and host connect and exchange a reliable message each way.
fn talk(host: &mut Client, guest: &mut Client) {
    let to_host = wait(&mut [host, guest], 1, 15, |e| match e {
        Event::PeerConnected { peer, .. } => Some(*peer),
        _ => None,
    });
    let to_guest = wait(&mut [host, guest], 0, 15, |e| match e {
        Event::PeerConnected { peer, .. } => Some(*peer),
        _ => None,
    });
    assert!(guest.send(to_host, 3, b"hello from A", true));
    let got = wait(&mut [host, guest], 0, 10, |e| match e {
        Event::PeerData { data, channel: 3, .. } => Some(data.clone()),
        _ => None,
    });
    assert_eq!(got, b"hello from A");
    assert!(host.send(to_guest, 3, b"welcome to B", true));
    let got = wait(&mut [host, guest], 1, 10, |e| match e {
        Event::PeerData { data, channel: 3, .. } => Some(data.clone()),
        _ => None,
    });
    assert_eq!(got, b"welcome to B");
}

#[test]
fn three_servers_gossip_and_play_across() {
    let a = start(3181, 3581, &[3182]);
    let b = start(3182, 3582, &[3181]);
    let mut c = start(3183, 3583, &[3182]);
    let (au, bu, cu) = (a.url.clone(), b.url.clone(), c.url.clone());

    // --- gossip: C only knows B, yet A learns of C and C of A.
    wait_until(30, "everybody knows everybody", || {
        listed(&a) == vec![bu.clone(), cu.clone()] && listed(&b) == vec![au.clone(), cu.clone()] && listed(&c) == vec![au.clone(), bu.clone()]
    });
    let info: ServerInfo = agent().get(&format!("{bu}/api/v1/info")).call().unwrap().body_mut().read_json().unwrap();
    assert!(info.features.iter().any(|f| f == "federation"));

    // --- hostile gossip: a descriptor claiming B's URL with another key, and
    // invented servers. Dial-back keeps B's real key; nothing invented is listed.
    let evil = SigningKey::from_bytes(&[66; 32]);
    let t = warpzone_protocol::now();
    let fake = |url: &str| {
        ServerDescriptor {
            v: 1,
            key: hex::encode(evil.verifying_key().to_bytes()),
            url: url.into(),
            name: "Evil".into(),
            version: "6.6.6".into(),
            udp: vec![],
            features: vec!["rooms".into(), "codes".into()],
            issued: t,
            expires: t + 3600,
        }
        .sign(&evil)
    };
    let mut servers: Vec<PeerEntry> = (0..300).map(|i| PeerEntry { descriptor: fake(&format!("http://127.0.0.{}:3199", i % 200 + 2)), last_ok: t }).collect();
    servers.insert(0, PeerEntry { descriptor: fake(&bu), last_ok: t });
    let r = agent().post(&format!("{au}/api/v1/federation/exchange")).send_json(Exchange { descriptor: fake("http://127.0.0.1:3198"), servers }).unwrap();
    assert_eq!(r.status().as_u16(), 200);
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(listed(&a), vec![bu.clone(), cu.clone()], "invented servers never appear");
    let b_key: String = {
        let r: ServersResponse = agent().get(&format!("{au}/api/v1/federation/servers")).call().unwrap().body_mut().read_json().unwrap();
        r.servers.iter().map(|e| ServerDescriptor::verify(&e.descriptor, warpzone_protocol::now()).unwrap()).find(|d| d.url == bu).unwrap().key
    };
    assert_eq!(b_key, info.server_key, "A still has B's real key");

    // --- a room on B, found and joined by a player of A by its code.
    let mut host = client(&bu, "Hosty");
    let mut alice = client(&au, "alice");
    wait_ready(&mut host);
    wait_ready(&mut alice);
    host.host(HostOptions { max_players: 4, entry: Entry::Code, preset: Some("duel".into()), ..Default::default() });
    let (room1, code) = wait(&mut [&mut host, &mut alice], 0, 10, |e| match e {
        Event::RoomHosted { room, code, .. } => Some((room.id.clone(), code.clone().unwrap())),
        _ => None,
    });
    // The federated room list at A shows it, named as B's player.
    let rooms = Api::new(&au, Arc::new(Identity::generate())).rooms(Some("demo"), false).unwrap();
    let r = rooms.iter().find(|r| r.id == room1).expect("B's room is listed at A");
    assert_eq!(r.server.as_deref(), Some(bu.as_str()));
    assert_eq!(r.host, "Hosty@127.0.0.1:3182");
    assert_eq!(r.name, "Hosty@127.0.0.1:3182's duel");
    assert!(r.members.is_empty());

    alice.join_code(&code);
    let guest_name = wait(&mut [&mut host, &mut alice], 0, 15, |e| match e {
        Event::PeerJoined { username, .. } => Some(username.clone()),
        _ => None,
    });
    assert_eq!(guest_name, "alice@127.0.0.1:3181", "a player of A is the guest alice@A on B");
    assert_eq!(alice.server(), bu, "the session moved to the room's server");
    assert_eq!(alice.account().unwrap().username, "alice@127.0.0.1:3181");
    talk(&mut host, &mut alice);
    alice.leave();
    assert_eq!(alice.server(), au, "back home after leaving");
    wait(&mut [&mut host, &mut alice], 0, 10, |e| matches!(e, Event::PeerLeft { .. }).then_some(()));

    // --- the same room from A's federated listing, joined by its id.
    wait_ready(&mut alice);
    alice.list_rooms(false);
    let listed_rooms = wait(&mut [&mut host, &mut alice], 1, 10, |e| match e {
        Event::RoomList(v) => Some(v.clone()),
        _ => None,
    });
    assert!(listed_rooms.iter().any(|r| r.id == room1 && r.server.as_deref() == Some(bu.as_str())));
    alice.join(&room1, Some(&code), None);
    wait(&mut [&mut host, &mut alice], 1, 15, |e| matches!(e, Event::RoomJoined { host: false, .. }).then_some(()));
    talk(&mut host, &mut alice);
    alice.leave();
    host.leave();

    // --- an invite to a private, host-approves room on B.
    host.host(HostOptions { max_players: 4, visibility: Visibility::Unlisted, entry: Entry::Approve, ..Default::default() });
    let invite = wait(&mut [&mut host, &mut alice], 0, 10, |e| match e {
        Event::RoomHosted { invite, .. } => Some(invite.clone()),
        _ => None,
    });
    assert!(invite.starts_with("warpzone://join/127.0.0.1:3182/"), "{invite}");
    let (room_ref, secret) = warpzone_core::launch::parse_invite(&invite).unwrap();
    wait_ready(&mut alice);
    alice.join(&room_ref, None, secret.as_deref());
    wait(&mut [&mut host, &mut alice], 1, 15, |e| matches!(e, Event::RoomJoined { host: false, .. }).then_some(()));
    talk(&mut host, &mut alice);
    alice.leave();
    host.leave();

    // --- alice's second device (linked at home) is the same guest on B.
    let home = alice.api();
    let first = warpzone_core::federation::foreign_api(&home, &bu).unwrap().login().unwrap().account.unwrap();
    let link = home.link_code().unwrap();
    let second = Arc::new(Api::new(&au, Arc::new(Identity::generate())));
    second.link(&link.code).unwrap();
    let on_b = warpzone_core::federation::foreign_api(&second, &bu).unwrap();
    assert_eq!(on_b.login().unwrap().account.unwrap(), first, "one player, one guest account");
    assert_eq!(on_b.get::<Vec<DeviceKey>>("/accounts/me/keys").unwrap().len(), 2);

    // --- a friends-only room stays at home, whatever a guest holds. The public
    // room next to it shows the listing is alive.
    let host_api = host.api();
    let room = |visibility| CreateRoom { game: "demo".into(), game_version: "1.0.0".into(), max_players: 4, visibility, ..Default::default() };
    let friends_room = host_api.create_room(&room(Visibility::Friends)).unwrap();
    assert!(friends_room.link.is_none() && friends_room.code.is_none(), "nothing to reach it by from another server");
    let public_room = host_api.create_room(&room(Visibility::Public)).unwrap();
    assert!(public_room.link.is_some());
    let t = Instant::now();
    let seen = loop {
        let v = home.rooms(None, false).unwrap();
        if v.iter().any(|r| r.id == public_room.room.id) || t.elapsed() > Duration::from_secs(10) {
            break v;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(seen.iter().any(|r| r.id == public_room.room.id), "A lists B's public room");
    assert!(!seen.iter().any(|r| r.id == friends_room.room.id || r.visibility == Visibility::Friends), "but not the friends-only one");
    let secret = friends_room.invite.rsplit('#').next().unwrap().to_string();
    assert_eq!(on_b.room(&friends_room.room.id, Some(&secret)).unwrap_err().code(), "not_found");
    let join = JoinRequest { invite: Some(secret), ..Default::default() };
    assert_eq!(on_b.join_room(&friends_room.room.id, &join).unwrap_err().code(), "not_found", "a guest is nobody's friend");
    assert_eq!(on_b.create_room(&room(Visibility::Friends)).unwrap_err().code(), "forbidden");
    host_api.close_room(&friends_room.room.id).unwrap();
    host_api.close_room(&public_room.room.id).unwrap();

    // --- a hostile server borrowing A's key (to pass A's login challenge on
    // to alice and log in at A as her) cannot prove it: alice never signs.
    let fake = fake_server(3189, &info_of(&au));
    let lured = warpzone_core::federation::foreign_api(&home, "http://127.0.0.1:3189").unwrap();
    let err = lured.login().unwrap_err();
    assert_eq!(err.code(), "unproven_server", "{err}");
    assert!(!fake.lock().unwrap().iter().any(|p| p.contains("/auth/")), "no challenge was ever asked for: {:?}", fake.lock().unwrap());

    // --- forged guest assertions are refused by B.
    let mallory = Arc::new(Identity::generate());
    let mapi = Api::new(&bu, mallory.clone());
    mapi.login().unwrap();
    let assertion = |home_key: &SigningKey, audience: &str, key: &str| {
        GuestAssertion {
            v: 1,
            key: key.into(),
            account: 1,
            username: "alice".into(),
            home: au.clone(),
            home_key: hex::encode(home_key.verifying_key().to_bytes()),
            audience: audience.into(),
            issued: warpzone_protocol::now(),
            expires: warpzone_protocol::now() + 60,
        }
        .sign(home_key)
    };
    let try_guest = |a: String| mapi.post::<_, Account>("/federation/guest", &GuestRequest { assertion: a }).map_err(|e| e.code().to_string());
    // Signed by a key that is not A's (A's real key decides, by dial-back).
    assert_eq!(try_guest(assertion(&evil, &info.server_key, &mallory.public_hex())), Err("bad_assertion".into()));
    // For another server, or another device.
    let a_info: ServerInfo = agent().get(&format!("{au}/api/v1/info")).call().unwrap().body_mut().read_json().unwrap();
    assert!(try_guest(assertion(&evil, &a_info.server_key, &mallory.public_hex())).is_err());
    let real = Api::new(&au, mallory.clone());
    real.register("mallory").unwrap();
    let elsewhere = hex::encode(SigningKey::from_bytes(&[7; 32]).verifying_key().to_bytes());
    let other_server: AssertResponse = real.post("/federation/assert", &AssertRequest { audience: elsewhere }).unwrap();
    assert!(try_guest(other_server.assertion).is_err(), "an assertion for another audience");
    let someone = Arc::new(Identity::generate());
    let sapi = Api::new(&au, someone.clone());
    sapi.register("someone").unwrap();
    let theirs: AssertResponse = sapi.post("/federation/assert", &AssertRequest { audience: info.server_key.clone() }).unwrap();
    assert_eq!(try_guest(theirs.assertion), Err("bad_assertion".into()), "somebody else's assertion is useless");

    // --- C dies: A and B stop listing it.
    c.kill();
    wait_until(20, "C drops out", || listed(&a) == vec![bu.clone()] && listed(&b) == vec![au.clone()]);
}
