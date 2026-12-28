//! End-to-end: the real server binary, real clients (`warpzone-core`) over
//! loopback. Covers accounts, hosting, joining by code, knocking, direct and
//! relayed encrypted peer traffic (unreliable and reliable), a ranked match,
//! leaderboards, the whole mod path: upload → moderation → resolve → sync, and
//! friends, friends-only rooms, spectators, achievements, replays and `/legal`.

use std::collections::BTreeSet;
use std::io::Write;
use std::net::{TcpListener, UdpSocket};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use warpzone_core::api::Api;
use warpzone_core::client::{Client, Config, Event, HostOptions};
use warpzone_core::identity::Identity;
use warpzone_core::protocol::api::*;
use warpzone_core::protocol::mods::Manifest;
use warpzone_core::protocol::replay::{self, ReplayHeader, ReplayParticipant, ReplaySeat};

struct Server {
    child: Child,
    url: String,
    _dir: tempfile::TempDir,
    moderator: Arc<Identity>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A port is only free until the next caller asks: tests start their servers in
/// parallel, and two of them handed one port would share the first server, one
/// test failing when the other one ends. So no port is given out twice.
fn unused(next: impl Fn() -> u16) -> u16 {
    static GIVEN: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());
    loop {
        let port = next();
        if GIVEN.lock().unwrap().insert(port) {
            return port;
        }
    }
}

fn free_tcp() -> u16 {
    unused(|| TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port())
}

fn free_udp() -> u16 {
    unused(|| UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port())
}

const GAME: &str = r#"
id = "demo"
name = "Demo Game"
tagline = "A test game"
tier = 3
[rooms]
max_players = 4
presets = [{ id = "duel", label = "duel" }]
display = [{ key = "map", label = "Map" }]
[mods]
categories = [{ id = "level", label = "Levels" }, { id = "tiles", label = "Tiles" }]
install = "extract"
[[ladder]]
id = "1v1"
title = "1 vs 1"
teams = 2
[[ladder]]
id = "ffa"
title = "Free-for-all (4)"
teams = 4
[[leaderboards]]
id = "any"
title = "Any%"
kind = "time"
seasonal = true
[[leaderboards]]
id = "moves"
title = "Fewest moves"
kind = "count"
per_key = true
[provenance]
method = "observation"
url = "https://example.org/demo/PROVENANCE.md"
licence = "MIT"
[[achievements]]
id = "first-win"
points = 10
name = { en = "First win", de = "Erster Sieg" }
description = { en = "Win a game" }
[[achievements]]
id = "wins-10"
points = 25
goal = 10
series = "wins"
name = { en = "Ten wins" }
description = { en = "Win ten games" }
[[achievements]]
id = "secret"
hidden = true
name = { en = "Secret" }
description = { en = "Find it" }
"#;

fn start() -> Server {
    start_with("")
}

/// `extra_config` lands in `[limits]`, unless it opens a table of its own.
fn start_with(extra_config: &str) -> Server {
    start_full("", extra_config)
}

/// `top` lands at the top level of `server.toml`.
fn start_full(top: &str, extra_config: &str) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let http = free_tcp();
    let udp = free_udp();
    std::fs::create_dir_all(dir.path().join("games")).unwrap();
    std::fs::write(dir.path().join("games/demo.toml"), GAME).unwrap();
    let moderator = Arc::new(Identity::generate());
    std::fs::write(dir.path().join("staff.toml"), format!("moderators = [\"{}\"]\nblocked_words = [\"badword\"]\n", moderator.public_hex())).unwrap();
    let url = format!("http://127.0.0.1:{http}");
    std::fs::write(
        dir.path().join("server.toml"),
        format!(
            "{top}\npublic_url = \"{url}\"\nhttp_listen = \"127.0.0.1:{http}\"\nudp_listen = \"127.0.0.1:{udp}\"\ndata_dir = \"data\"\ngames_dir = \"games\"\nstaff_file = \"staff.toml\"\n[limits]\nregistrations_per_ip_per_day = 100\nlogins_per_ip_per_minute = 1000\ncode_guesses_per_ip_per_minute = 100\n{extra_config}"
        ),
    )
    .unwrap();
    let child =
        Command::new(env!("CARGO_BIN_EXE_warpzone-server")).arg("--config").arg(dir.path().join("server.toml")).env("WARPZONE_LOG", "warn").spawn().unwrap();
    let mut s = Server { child, url, _dir: dir, moderator };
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

fn client(s: &Server, name: &str) -> Client {
    let id = Arc::new(Identity::generate());
    let api = Api::new(&s.url, id.clone());
    api.register(name).unwrap();
    client_as(s, id)
}

fn client_as(s: &Server, id: Arc<Identity>) -> Client {
    let mut cfg = Config::new("demo", "1.0.0");
    cfg.server = s.url.clone();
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

#[test]
fn rooms_peers_and_relay() {
    let s = start();
    let mut host = client(&s, "Hosty");
    let mut guest = client(&s, "Guesty");
    wait_ready(&mut host);
    wait_ready(&mut guest);

    host.host(HostOptions { max_players: 4, entry: Entry::Code, preset: Some("duel".into()), ..Default::default() });
    let code = wait(&mut [&mut host, &mut guest], 0, 10, |e| match e {
        Event::RoomHosted { code, room, .. } => {
            assert_eq!(room.name, "Hosty's duel");
            code.clone()
        }
        _ => None,
    });
    guest.join_code(&code);
    let guest_peer = wait(&mut [&mut host, &mut guest], 1, 10, |e| match e {
        Event::PeerConnected { peer, relayed } => {
            assert!(!relayed, "loopback must connect directly");
            Some(*peer)
        }
        _ => None,
    });
    let host_peer = wait(&mut [&mut host, &mut guest], 0, 10, |e| match e {
        Event::PeerConnected { peer, .. } => Some(*peer),
        _ => None,
    });

    // Unreliable datagram and 300 reliable messages in order.
    assert!(guest.send(guest_peer, 1, b"hello host", false));
    let got = wait(&mut [&mut host, &mut guest], 0, 5, |e| match e {
        Event::PeerData { data, reliable: false, .. } => Some(data.clone()),
        _ => None,
    });
    assert_eq!(got, b"hello host");
    for i in 0u32..300 {
        assert!(host.send(host_peer, 2, &i.to_be_bytes(), true));
    }
    let mut next = 0u32;
    while next < 300 {
        let v = wait(&mut [&mut host, &mut guest], 1, 10, |e| match e {
            Event::PeerData { data, reliable: true, channel: 2, .. } => Some(u32::from_be_bytes(data[..4].try_into().unwrap())),
            _ => None,
        });
        assert_eq!(v, next, "reliable messages arrive in order");
        next += 1;
    }

    // A third player knocks on an approve-only room and is let in.
    host.leave();
    let mut third = client(&s, "Thirdy");
    wait_ready(&mut third);
    host.host(HostOptions { max_players: 4, entry: Entry::Approve, visibility: Visibility::Public, ..Default::default() });
    let room = wait(&mut [&mut host, &mut third], 0, 10, |e| match e {
        Event::RoomJoined { room, .. } => Some(room.id.clone()),
        _ => None,
    });
    let api = Api::new(&s.url, Arc::new(Identity::generate()));
    let listed = api.rooms(Some("demo"), true).unwrap();
    assert!(listed.iter().any(|r| r.id == room), "public room is listed");
    third.join(&room, None, None);
    let knock = wait(&mut [&mut host, &mut third], 0, 10, |e| match e {
        Event::Knock { knock, username, .. } => {
            assert_eq!(username, "Thirdy");
            Some(knock.clone())
        }
        _ => None,
    });
    host.answer_knock(&knock, true);
    wait(&mut [&mut host, &mut third], 1, 10, |e| matches!(e, Event::PeerConnected { .. }).then_some(()));

    // Relay: force both sides through it.
    host.leave();
    third.leave();
    let mut a = client(&s, "RelayA");
    let mut b = client(&s, "RelayB");
    wait_ready(&mut a);
    wait_ready(&mut b);
    a.force_relay(true);
    b.force_relay(true);
    a.host(HostOptions { max_players: 2, visibility: Visibility::Unlisted, ..Default::default() });
    let (code, invite) = wait(&mut [&mut a, &mut b], 0, 10, |e| match e {
        Event::RoomHosted { code, invite, .. } => Some((code.clone().expect("unlisted rooms get a code"), invite.clone())),
        _ => None,
    });
    assert!(api.rooms(Some("demo"), false).unwrap().iter().all(|r| r.visibility == Visibility::Public), "unlisted rooms are not listed");
    let (room, secret) = warpzone_core::launch::parse_invite(&invite).unwrap();
    let _ = code;
    b.join(&room, None, secret.as_deref());
    let peer = wait(&mut [&mut a, &mut b], 1, 15, |e| match e {
        Event::PeerConnected { peer, relayed } => {
            assert!(relayed, "forced relay");
            Some(*peer)
        }
        _ => None,
    });
    assert!(b.send(peer, 9, b"through the relay", true));
    let got = wait(&mut [&mut a, &mut b], 0, 10, |e| match e {
        Event::PeerData { data, .. } => Some(data.clone()),
        _ => None,
    });
    assert_eq!(got, b"through the relay");
    let stats: serde_json::Value = api.get_public("/stats").unwrap();
    assert!(stats["relay_bytes"].as_u64().unwrap() > 0);
}

#[test]
fn accounts_and_privacy() {
    let s = start();
    let id = Arc::new(Identity::generate());
    let api = Api::new(&s.url, id.clone());
    api.login().unwrap();
    assert!(api.register("ab").is_err(), "too short");
    assert!(api.register("admin").is_err(), "reserved");
    assert!(api.register("mybadwordname").is_err(), "blocked word");
    let alice = api.register("Alice").unwrap();
    // A retried claim (its answer got lost) is answered with the same account.
    assert_eq!(api.register("alice").unwrap().id, alice.id);
    assert!(matches!(api.register("Alina"), Err(warpzone_core::Error::Api { status: 409, .. })), "one account per key");
    let other = Api::new(&s.url, Arc::new(Identity::generate()));
    assert!(matches!(other.register("alice"), Err(warpzone_core::Error::Api { status: 409, .. })), "names are case-insensitively unique");
    // Second device via link code.
    let code = api.link_code().unwrap().code;
    let dev2 = Api::new(&s.url, Arc::new(Identity::generate()));
    dev2.login().unwrap();
    assert_eq!(dev2.link(&code).unwrap().username, "Alice");
    // A session lost on the server is renewed transparently.
    let p = api.profile("alice").unwrap();
    assert_eq!(p.username, "Alice");
    // The player renames their own account; every device follows.
    other.register("Bob").unwrap();
    assert!(matches!(api.rename("bob"), Err(warpzone_core::Error::Api { status: 409, .. })), "taken");
    assert!(api.rename("x").is_err(), "invalid");
    assert_eq!(api.rename("Alicia").unwrap().username, "Alicia");
    assert!(api.profile("alice").is_err());
    assert_eq!(dev2.login().unwrap().account.unwrap().username, "Alicia");
    // Once every 30 days; another spelling of the same name is free.
    assert_eq!(dev2.rename("ALICIA").unwrap().username, "ALICIA");
    match dev2.rename("alicia2") {
        Err(warpzone_core::Error::Api { status: 409, message, .. }) => assert!(message.contains("30 days"), "{message}"),
        r => panic!("a second name within 30 days: {r:?}"),
    }
    let me = Http::of(&api).get("/accounts/me").1;
    assert!(me["next_rename"].as_i64().unwrap() > p.created + 29 * 86_400, "{me}");
    // The old name stays reserved: nobody else takes it over.
    let third = Api::new(&s.url, Arc::new(Identity::generate()));
    assert!(matches!(third.register("alice"), Err(warpzone_core::Error::Api { status: 409, .. })), "reserved");
    assert_eq!(third.register("Carol").unwrap().username, "Carol");
    // A moderator's rename: the player may choose another at once, not that one.
    let moderator = Http::of(&Api::new(&s.url, s.moderator.clone()));
    assert_eq!(Http::of(&third).get("/moderation/accounts/alice/names").0, 403);
    assert_eq!(moderator.post("/moderation/accounts/alicia/rename", serde_json::json!({ "username": "Al4" })).0, 200);
    let (code, h) = moderator.get("/moderation/accounts/alice/names");
    assert_eq!(code, 200, "found by a former name: {h}");
    assert_eq!(h["username"], "Al4");
    assert_eq!(h["former"][0]["username"], "ALICIA");
    assert_eq!(h["former"][0]["by_moderator"], true);
    assert_eq!(h["former"][1]["username"], "Alice");
    assert_eq!(h["former"][1]["by_moderator"], false);
    assert!(matches!(api.rename("Alicia"), Err(warpzone_core::Error::Api { status: 409, .. })), "not back to what a moderator took");
    assert_eq!(api.rename("Alice").unwrap().username, "Alice", "its own reserved name");
    assert!(matches!(api.rename("Al6"), Err(warpzone_core::Error::Api { status: 409, .. })), "30 days again");
    // A device leaves a shared account; the last one cannot (it deletes instead).
    assert_eq!(api.keys().unwrap().len(), 2);
    dev2.remove_key(&dev2.identity().public_hex()).unwrap();
    assert!(dev2.login().unwrap().account.is_none(), "dev2 is nobody now");
    assert_eq!(api.keys().unwrap().len(), 1);
    assert!(matches!(api.remove_key(&id.public_hex()), Err(warpzone_core::Error::Api { status: 400, .. })), "only device");
    // Deleting the account kills its link codes: no 500 for a late link.
    let code = api.link_code().unwrap().code;
    let deleted: serde_json::Value = api.delete_account().unwrap();
    assert_eq!(deleted["deleted"], "Alice");
    // Its names go with it.
    assert_eq!(moderator.get("/moderation/accounts/alice/names").0, 404);
    assert!(api.profile("alice").is_err());
    assert!(matches!(dev2.link(&code), Err(warpzone_core::Error::Api { status: 404, .. })), "code of a deleted account");
}

#[test]
fn ladder_and_boards() {
    let s = start();
    let id1 = Arc::new(Identity::generate());
    Api::new(&s.url, id1.clone()).register("LadderOne").unwrap();
    let mut p1 = client_as(&s, id1.clone());
    let mut p2 = client(&s, "LadderTwo");
    wait_ready(&mut p1);
    wait_ready(&mut p2);
    p1.queue("1v1", "stock");
    p2.queue("1v1", "stock");
    let (m1, host1) = wait(&mut [&mut p1, &mut p2], 0, 15, |e| match e {
        Event::MatchFound { match_id, host, .. } => Some((match_id.clone(), *host)),
        _ => None,
    });
    let m2 = wait(&mut [&mut p1, &mut p2], 1, 15, |e| match e {
        Event::MatchFound { match_id, .. } => Some(match_id.clone()),
        _ => None,
    });
    assert_eq!(m1, m2);
    // Both join the match room automatically and connect.
    let joiner = if host1 { 1 } else { 0 };
    wait(&mut [&mut p1, &mut p2], joiner, 15, |e| matches!(e, Event::PeerConnected { .. }).then_some(()));
    let a1 = p1.account().unwrap().id;
    let a2 = p2.account().unwrap().id;
    // The host may open a ladder match to spectators, but not without the delay.
    let info = p1.api().match_info(&m1).unwrap();
    let host_api = if host1 { p1.api() } else { p2.api() };
    let room = host_api.heartbeat(&info.room, &Heartbeat { spectators: Some(Spectators::Everyone), spectator_delay_s: Some(5), ..Default::default() }).unwrap();
    assert_eq!((room.spectators, room.spectator_delay_s), (Spectators::Everyone, RANKED_SPECTATOR_DELAY));
    let report = MatchReport { placements: vec![vec![a1], vec![a2]], state_hash: Some("abc".into()) };
    p1.report_match(&m1, report.clone());
    p2.report_match(&m1, report);
    let state = wait(&mut [&mut p1, &mut p2], 0, 15, |e| match e {
        Event::MatchFinished { state, .. } => Some(state.clone()),
        _ => None,
    });
    assert_eq!(state, "rated");

    // Ranked replays are public, but only for a match that really was one.
    let h1 = Http::of(&p1.api());
    let ranked = |seat_account: i64, match_id: &str| {
        let mut h = replay_header(&[(0, Some(seat_account), None), (1, Some(if seat_account == a1 { a2 } else { a1 }), None)]);
        h.ranked = true;
        h.match_id = Some(match_id.to_string());
        replay_file(&h, b"inputs")
    };
    // The uploader's word on the winner does not count for a rated match: its result does.
    let (code, up) = h1.post_bytes("/games/demo/replays?duration_ticks=600&winner=1", ranked(a1, &m1));
    assert_eq!(code, 200, "{up}");
    assert_eq!((up["ranked"].as_bool(), up["visibility"].as_str()), (Some(true), Some("public")));
    assert_eq!(up["match_id"], m1.as_str());
    assert_eq!((up["winner"].clone(), up["queue"].as_str(), up["duration_s"].as_u64()), (serde_json::json!([0]), Some("1v1"), Some(10)), "{up}");
    assert_eq!(up["season"], info.season.as_str());
    let anon = Http::anonymous(&s);
    let id = up["id"].as_str().unwrap().to_string();
    assert_eq!(anon.get(&format!("/replays/{id}")).0, 200, "anyone sees a ranked replay");
    assert_eq!(anon.get("/games/demo/replays").1.as_array().unwrap().len(), 1);
    assert_eq!(h1.post_bytes("/games/demo/replays", ranked(a1, "ffffffffffffffff")).0, 400, "no such match");
    let outsider = Http::of(&{
        let a = Api::new(&s.url, Arc::new(Identity::generate()));
        a.register("Outsider").unwrap();
        a
    });
    let mut stolen = replay_header(&[(0, Some(outsider.account()), None)]);
    stolen.ranked = true;
    stolen.match_id = Some(m1.clone());
    assert_eq!(outsider.post_bytes("/games/demo/replays", replay_file(&stolen, b"")).0, 403, "only its players");

    // A game started later on the same account does not replay that match.
    let mut again = client_as(&s, id1);
    wait(&mut [&mut again], 0, 10, |e| matches!(e, Event::LoggedIn { .. }).then_some(()));
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(500) {
        again.poll();
        while let Some(e) = again.next_event() {
            assert!(!matches!(e, Event::MatchFound { .. } | Event::MatchFinished { .. } | Event::Error { .. }), "replayed: {e:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(again);
    let api = p1.api();
    let info = api.match_info(&m1).unwrap();
    let winner = info.teams.iter().flatten().find(|p| p.account == a1).unwrap();
    assert!(winner.rating_after.unwrap() > winner.rating_before);
    let st = api.standings("demo", "1v1", None).unwrap();
    assert_eq!(st.placing, 2, "both are still in placement matches");

    // Leaderboard: lower time wins, only improvements count.
    let r = api.submit_score("demo", "any", &ScoreSubmit { value: 61_000, ruleset: "stock".into(), replay_hash: None, replay: None }).unwrap();
    assert!(r.improved && r.rank == 1);
    let r = api.submit_score("demo", "any", &ScoreSubmit { value: 65_000, ruleset: "stock".into(), replay_hash: None, replay: None }).unwrap();
    assert!(!r.improved && r.best == 61_000);
    let b = api.board("demo", "any", "stock", "all").unwrap();
    assert_eq!(b.entries[0].username, "LadderOne");
}

/// Four players matched at once all join the room at the same moment, so the
/// host hears about guests through events racing its own join. Everybody must
/// end up connected to the host, and stay connected.
#[test]
fn ranked_ffa_four_players_connect() {
    let s = start();
    let mut cs: Vec<Client> = (0..4).map(|i| client(&s, &format!("Tester{i}"))).collect();
    for c in cs.iter_mut() {
        wait_ready(c);
    }
    for c in cs.iter_mut() {
        c.queue("ffa", "stock");
    }
    let mut host = None;
    let mut connected = [0usize; 4];
    let mut left = Vec::new();
    let t = Instant::now();
    // Connect, then keep polling past the 15 s peer timeout.
    while t.elapsed() < Duration::from_secs(25) {
        for (k, c) in cs.iter_mut().enumerate() {
            c.poll();
            while let Some(e) = c.next_event() {
                match e {
                    Event::MatchFound { host: true, .. } => host = Some(k),
                    Event::PeerConnected { .. } => connected[k] += 1,
                    Event::PeerLeft { account, .. } => left.push((k, account)),
                    Event::Error { op, message, .. } => panic!("client {k} error in {op}: {message}"),
                    _ => {}
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let host = host.expect("a host was chosen");
    assert!(left.is_empty(), "nobody left, but got PeerLeft: {left:?}");
    for (k, c) in cs.iter().enumerate() {
        let want = if k == host { 3 } else { 1 };
        assert_eq!(connected[k], want, "client {k} (host {host}) connections");
        assert_eq!(c.peers().len(), want, "client {k} (host {host}) peers");
    }
}

fn zip_with(path: &Path, files: &[(&str, &str)]) {
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    for (n, d) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(d.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

fn manifest(name: &str, version: &str, category: &str, deps: &[&str]) -> Manifest {
    Manifest {
        name: name.into(),
        version: version.into(),
        title: format!("{name} title"),
        category: category.into(),
        game_version: ">=1".into(),
        dependencies: deps.iter().map(|s| s.to_string()).collect(),
        license: "CC0-1.0".into(),
        description: "test".into(),
        tags: vec![],
        homepage: None,
        extra: serde_json::Value::Null,
    }
}

#[test]
fn mods_moderation_resolve_sync() {
    let s = start();
    let tmp = tempfile::tempdir().unwrap();
    let author = Api::new(&s.url, Arc::new(Identity::generate()));
    author.register("Modder").unwrap();
    let tiles = tmp.path().join("tiles.zip");
    zip_with(&tiles, &[("tiles/a.png", "png")]);
    let level = tmp.path().join("level.zip");
    zip_with(&level, &[("level.json", "{}")]);
    let up = author.upload_mod("demo", &manifest("cave-tiles", "1.0.0", "tiles", &[]), &tiles).unwrap();
    assert_eq!(up.state, "pending");
    author.upload_mod("demo", &manifest("cave-level", "1.0.0", "level", &["cave-tiles >= 1"]), &level).unwrap();
    assert!(author.upload_mod("demo", &manifest("cave-tiles", "1.0.0", "tiles", &[]), &tiles).is_err(), "versions are immutable");
    assert!(author.upload_mod("demo", &manifest("x", "1.0.0", "nope", &[]), &tiles).is_err(), "unknown category");

    // Not visible before approval; the author sees it.
    let anon = Api::new(&s.url, Arc::new(Identity::generate()));
    assert!(anon.mods("demo", None, None).unwrap().is_empty());
    assert_eq!(author.mod_detail("demo", "cave-tiles").unwrap().versions[0].state, "pending");
    // The author's own mods with their state, as wz_mods_mine shows them (2026-12-07).
    let mine = Api::new(&s.url, author.identity_shared()).my_mods("demo").unwrap();
    assert_eq!(mine.len(), 2);
    assert!(mine.iter().all(|d| d.versions.iter().all(|v| v.state == "pending")), "{mine:?}");
    assert!(anon.my_mods("demo").is_err(), "needs an account");
    let thief = Api::new(&s.url, Arc::new(Identity::generate()));
    thief.register("Thief").unwrap();
    assert!(thief.upload_mod("demo", &manifest("cave-tiles", "2.0.0", "tiles", &[]), &tiles).is_err(), "names belong to their author");
    assert!(thief.my_mods("demo").unwrap().is_empty());

    // The author resolves and installs their own pending versions to test them;
    // nobody else does, not even staff (2026-12-06).
    let mine = author.resolve("demo", "1.2.0", vec!["cave-level".into()]).unwrap();
    assert_eq!(mine.order, vec!["cave-tiles", "cave-level"]);
    // Also on a fresh Api that never logged in, as the CLI and wz_mods_add make one.
    let fresh = Api::new(&s.url, author.identity_shared());
    assert_eq!(fresh.resolve("demo", "1.2.0", vec!["cave-level".into()]).unwrap().order, vec!["cave-tiles", "cave-level"]);
    let test = warpzone_core::modstore::ModStore::at(tmp.path().join("author"), "demo", false);
    let (_, p) = test.change(&author, "1.2.0", "cave-level", true).unwrap();
    assert!(p[1].is_file(), "{p:?}");
    assert!(anon.resolve("demo", "1.2.0", vec!["cave-tiles".into()]).unwrap_err().to_string().contains("does not exist"));
    assert!(thief.resolve("demo", "1.2.0", vec!["cave-tiles".into()]).is_err());

    // Moderator approves both.
    let m = Api::new(&s.url, s.moderator.clone());
    m.login().unwrap();
    assert!(m.resolve("demo", "1.2.0", vec!["cave-tiles".into()]).is_err(), "staff resolves stay approved-only");
    assert!(m.roles().contains(&"moderator".to_string()));
    let q = m.moderation_queue().unwrap();
    assert_eq!(q.pending.len(), 2);
    assert!(author.decide("demo", "cave-tiles", "1.0.0", "approve", None).is_err(), "authors cannot approve");
    assert!(m.decide("demo", "cave-tiles", "1.0.0", "reject", None).is_err(), "rejections need a reason");
    m.decide("demo", "cave-tiles", "1.0.0", "approve", None).unwrap();
    m.decide("demo", "cave-level", "1.0.0", "approve", None).unwrap();
    assert_eq!(anon.mods("demo", None, None).unwrap().len(), 2);

    // Resolve and sync into a private store.
    let lock = anon.resolve("demo", "1.2.0", vec!["cave-level".into()]).unwrap();
    assert_eq!(lock.order, vec!["cave-tiles", "cave-level"]);
    assert_eq!(anon.lockfile("demo", &lock.hash).unwrap(), lock);
    let store = warpzone_core::modstore::ModStore::at(tmp.path().join("store"), "demo", true);
    let paths = store.sync(&anon, &lock, &mut |_, _| {}).unwrap();
    assert!(paths[0].join("tiles/a.png").exists());
    assert!(paths[1].join("level.json").exists());
    assert_eq!(store.active().unwrap().hash, lock.hash);
    assert!(store.validate(&[("cave-level".into(), "1.0.0".into())], "1.2.0").iter().any(|p| p.contains("cave-tiles")));
    // Downloads are counted.
    assert!(anon.mod_detail("demo", "cave-tiles").is_ok());

    // One mod at a time, as a game does it (wz_mods_add / wz_mods_remove).
    let game = warpzone_core::modstore::ModStore::at(tmp.path().join("game"), "demo", false);
    let (l, p) = game.change(&anon, "1.2.0", "cave-level", true).unwrap();
    assert_eq!(l.unwrap().order, vec!["cave-tiles", "cave-level"]);
    assert!(p[1].ends_with("cave-level_1.0.0.zip") && p[1].is_file(), "{p:?}");
    assert!(game.change(&anon, "1.2.0", "cave-tiles", false).unwrap_err().to_string().contains("needed"));
    let (l, p) = game.change(&anon, "1.2.0", "cave-level", false).unwrap();
    assert_eq!((l.unwrap().order, p.len()), (vec!["cave-tiles".to_string()], 1));
    assert_eq!(game.change(&anon, "1.2.0", "cave-tiles", false).unwrap(), (None, vec![]));
    assert!(game.active().is_none());
}

#[test]
fn mods_get_an_automated_pre_review() {
    let s = start();
    let tmp = tempfile::tempdir().unwrap();
    let author = Api::new(&s.url, Arc::new(Identity::generate()));
    author.register("Modder").unwrap();
    let clean = tmp.path().join("clean.zip");
    zip_with(&clean, &[("level.json", "{}")]);
    let shady = tmp.path().join("shady.zip");
    zip_with(&shady, &[("level.json", "{}"), ("setup.exe", "MZ..."), ("game.gb", "rom")]);
    author.upload_mod("demo", &manifest("clean", "1.0.0", "level", &[]), &clean).unwrap();
    author.upload_mod("demo", &manifest("shady", "1.0.0", "level", &[]), &shady).unwrap();
    assert!(warpzone_core::prereview::run_once(&author, tmp.path()).is_err(), "only staff pre-review");

    let m = Api::new(&s.url, s.moderator.clone());
    m.login().unwrap();
    let pass = warpzone_core::prereview::run_once(&m, &tmp.path().join("work")).unwrap();
    assert_eq!(pass.reviewed.len(), 2, "{pass:?}");
    assert!(pass.failed.is_empty(), "{pass:?}");
    let q = m.moderation_queue().unwrap();
    let note = |name: &str| q.pending.iter().find(|p| p.name == name).unwrap().notes.iter().map(|n| n.text.clone()).collect::<Vec<_>>();
    let c = note("clean");
    assert_eq!(c.len(), 1);
    assert!(c[0].starts_with("Automated pre-review: nothing found, 1 file(s)"), "{c:?}");
    let sh = note("shady");
    assert!(sh[0].starts_with("Automated pre-review: 2 warning(s)"), "{sh:?}");
    assert!(sh[0].contains("setup.exe (Windows executable)") && sh[0].contains("ROM or disc image: game.gb"), "{sh:?}");
    // Nothing is decided, and a second pass leaves reviewed versions alone.
    assert_eq!(author.mod_detail("demo", "shady").unwrap().versions[0].state, "pending");
    let again = warpzone_core::prereview::run_once(&m, &tmp.path().join("work")).unwrap();
    assert_eq!((again.reviewed.len(), again.skipped), (0, 2));
    assert_eq!(std::fs::read_dir(tmp.path().join("work")).unwrap().count(), 0, "downloads are cleaned up");
}

/// A one-shot HTTP receiver: answers 200 to every POST and hands over the bodies.
fn receiver() -> (String, std::sync::mpsc::Receiver<serde_json::Value>) {
    use std::io::{BufRead, BufReader, Read};
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/report/secret", l.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut r = BufReader::new(s);
            let mut len = 0;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let _ = r.get_mut().write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}");
            let _ = tx.send(serde_json::from_slice(&body).unwrap());
        }
    });
    (url, rx)
}

/// The JSON field of a forwarded report that carries its project
/// (`config::PROJECT_FIELD` in the server).
const PROJECT_FIELD: &str = "lane";

#[test]
fn feedback_is_kept_counted_and_passed_on() {
    let (url, got) = receiver();
    let s = start_with(&format!("[feedback]\nurl = \"{url}\"\nprojects = {{ demo = \"demo-project\" }}\nper_ip_per_hour = 3\nforward_after_s = 0\n"));
    let anon = Api::new(&s.url, Arc::new(Identity::generate()));
    let crash = warpzone_core::feedback::request("demo", "crash", "ended with signal 11 (SIGSEGV)", "stack…", Some("1.0.0"), "test");
    let first = anon.feedback(&crash).unwrap();
    assert!(!first.duplicate);
    let fwd = got.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!((fwd[PROJECT_FIELD].as_str(), fwd["kind"].as_str()), (Some("demo-project"), Some("bug")));
    assert_eq!(fwd["title"], "Demo Game crashed: ended with signal 11 (SIGSEGV)");
    assert!(fwd["detail"].as_str().unwrap().ends_with("stack…"));
    // The same crash again is counted, not passed on twice.
    let again = anon.feedback(&crash).unwrap();
    assert!(again.duplicate && again.id == first.id);
    // Ideas for Warpzone itself go to the default project as feature requests.
    anon.feedback(&warpzone_core::feedback::request("warpzone", "idea", "dark mode", "", None, "test")).unwrap();
    let fwd = got.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!((fwd[PROJECT_FIELD].as_str(), fwd["kind"].as_str()), (Some("warpzone"), Some("feature")));
    // Unknown games and kinds are refused; the per-address limit holds.
    assert!(anon.feedback(&warpzone_core::feedback::request("nope", "bug", "x", "", None, "t")).is_err());
    assert!(anon.feedback(&warpzone_core::feedback::request("demo", "rant", "x", "", None, "t")).is_err());
    let limited = anon.feedback(&warpzone_core::feedback::request("demo", "bug", "fifth", "", None, "t"));
    assert!(matches!(limited, Err(warpzone_core::Error::Api { status: 429, .. })), "{limited:?}");
    // Staff see it, with the count.
    let staff = Api::new(&s.url, s.moderator.clone());
    let list = staff.feedback_list(Some("demo")).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].count, 2);
    assert!(list[0].forwarded.is_some());
    assert!(anon.feedback_list(None).is_err());
}

// ---------------------------------------------------------------- friends, rooms, replays

/// Plain HTTP for what `Api` has no call for (PUT, raw bodies). It sends no
/// `warpzone-core` user agent, so it stands for a client newer than the server's
/// compatibility filters, which `Api` of this very version is still subject to.
struct Http {
    base: String,
    token: Option<String>,
    account: i64,
    agent: ureq::Agent,
}

/// No pooled connections: under load a kept-alive one the server had already
/// closed failed a request now and then ("Peer disconnected").
fn agent() -> ureq::Agent {
    warpzone_core::http_config().http_status_as_error(false).max_idle_connections(0).build().into()
}

impl Http {
    fn of(api: &Api) -> Http {
        let login = api.login().unwrap();
        let account = login.account.map(|a| a.id).unwrap_or(0);
        Http { base: format!("{}/api/v1", api.base()), token: Some(login.token), account, agent: agent() }
    }

    fn anonymous(s: &Server) -> Http {
        Http { base: format!("{}/api/v1", s.url), token: None, account: 0, agent: agent() }
    }

    fn registered(s: &Server, name: &str) -> Http {
        let api = Api::new(&s.url, Arc::new(Identity::generate()));
        api.register(name).unwrap();
        Http::of(&api)
    }

    /// Say to be a client of before 0.2.1, which the server shows less.
    fn old_client(mut self) -> Http {
        self.agent = warpzone_core::http_config().http_status_as_error(false).user_agent("warpzone-core/0.2.0").build().into();
        self
    }

    fn account(&self) -> i64 {
        self.account
    }

    fn bytes(&self, method: &str, url: &str, body: Option<(Vec<u8>, &str)>) -> (u16, Vec<u8>, Option<String>) {
        let mut r = ureq::http::Request::builder().method(method).uri(url);
        if let Some(t) = &self.token {
            r = r.header("authorization", format!("Bearer {t}"));
        }
        let (body, ct) = body.unwrap_or_default();
        if !ct.is_empty() {
            r = r.header("content-type", ct);
        }
        let mut resp = self.agent.run(r.body(body).unwrap()).unwrap();
        let sha = resp.headers().get("x-warpzone-sha256").map(|h| h.to_str().unwrap().to_string());
        let code = resp.status().as_u16();
        (code, resp.body_mut().with_config().limit(64 * 1024 * 1024).read_to_vec().unwrap(), sha)
    }

    fn call(&self, method: &str, path: &str, body: Option<serde_json::Value>) -> (u16, serde_json::Value) {
        let body = body.map(|b| (serde_json::to_vec(&b).unwrap(), "application/json"));
        let (code, bytes, _) = self.bytes(method, &format!("{}{path}", self.base), body);
        (code, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
    }

    fn get(&self, path: &str) -> (u16, serde_json::Value) {
        self.call("GET", path, None)
    }

    fn post(&self, path: &str, body: serde_json::Value) -> (u16, serde_json::Value) {
        self.call("POST", path, Some(body))
    }

    fn put(&self, path: &str, body: serde_json::Value) -> (u16, serde_json::Value) {
        self.call("PUT", path, Some(body))
    }

    fn delete(&self, path: &str) -> (u16, serde_json::Value) {
        self.call("DELETE", path, None)
    }

    fn post_bytes(&self, path: &str, body: Vec<u8>) -> (u16, serde_json::Value) {
        let (code, bytes, _) = self.bytes("POST", &format!("{}{path}", self.base), Some((body, "application/octet-stream")));
        (code, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
    }

    /// The event types waiting after `*after`, moving it on.
    fn events(&self, after: &mut u64) -> Vec<serde_json::Value> {
        let (code, r) = self.get(&format!("/events?after={after}&timeout=0"));
        assert_eq!(code, 200, "{r}");
        *after = r["next"].as_u64().unwrap();
        r["events"].as_array().unwrap().clone()
    }

    fn friends(&self) -> serde_json::Value {
        let (code, r) = self.get("/friends");
        assert_eq!(code, 200, "{r}");
        r
    }

    fn befriend(&self, other: &Http, name: &str) {
        let (code, r) = self.post("/friends/requests", serde_json::json!({ "username": name }));
        assert_eq!((code, r["status"].as_str()), (200, Some("sent")), "{r}");
        let (code, r) = other.post(&format!("/friends/requests/{}", r["id"]), serde_json::json!({ "accept": true }));
        assert_eq!(code, 200, "{r}");
    }

    fn host(&self, body: serde_json::Value) -> serde_json::Value {
        let (code, r) = self.post("/rooms", body);
        assert_eq!(code, 200, "{r}");
        r
    }
}

fn names(list: &serde_json::Value) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|f| f["username"].as_str().unwrap()).collect()
}

#[test]
fn friends_requests_and_presence() {
    let s = start();
    let info = Http::anonymous(&s).get("/info").1;
    for f in ["friends", "presence", "spectators", "achievements", "replays"] {
        assert!(info["features"].as_array().unwrap().iter().any(|x| x == f), "{f} in {info}");
    }
    assert_eq!(info["limits"]["max_match_replay_kb"], 20480);
    let pa_api = Api::new(&s.url, Arc::new(Identity::generate()));
    pa_api.register("PlayerA").unwrap();
    let pa = Http::of(&pa_api);
    let pb = Http::registered(&s, "PlayerB");
    let pc = Http::registered(&s, "PlayerC");
    assert_eq!(Http::anonymous(&s).get("/friends").0, 401);

    // A request, by name, case-insensitively; no text in it.
    let (mut a_seq, mut b_seq) = (0, 0);
    let (code, sent) = pa.post("/friends/requests", serde_json::json!({ "username": "PLAYERB" }));
    assert_eq!((code, sent["status"].as_str()), (200, Some("sent")), "{sent}");
    let id = sent["id"].as_i64().unwrap();
    assert_eq!(pa.post("/friends/requests", serde_json::json!({ "username": "PlayerB" })).1["id"], id, "asking again changes nothing");
    assert_eq!(names(&pa.friends()["outgoing"]), ["PlayerB"]);
    assert_eq!(names(&pb.friends()["incoming"]), ["PlayerA"]);
    let ev = pb.events(&mut b_seq);
    assert_eq!((ev[0]["type"].as_str(), ev[0]["username"].as_str(), ev[0]["id"].as_i64()), (Some("friend_request"), Some("PlayerA"), Some(id)));
    assert_eq!(ev.len(), 1, "one request, one event");
    assert_eq!(pc.post(&format!("/friends/requests/{id}"), serde_json::json!({ "accept": true })).0, 404, "not yours to answer");
    assert_eq!(pa.post(&format!("/friends/requests/{id}"), serde_json::json!({ "accept": true })).0, 403, "not yours to accept");
    assert_eq!(pb.post(&format!("/friends/requests/{id}"), serde_json::json!({ "accept": true })).0, 200);
    assert_eq!(names(&pa.friends()["friends"]), ["PlayerB"]);
    assert_eq!(names(&pb.friends()["friends"]), ["PlayerA"]);
    assert!(pa.friends()["outgoing"].as_array().unwrap().is_empty());
    let ev = pa.events(&mut a_seq);
    assert!(ev.iter().any(|e| e["type"] == "friend_accepted" && e["username"] == "PlayerB"), "{ev:?}");

    // A client up to 0.2.0 must not see these: it cannot parse them. This one can.
    let (code, polled) = Http::of(&pa_api).old_client().get("/events?after=0&timeout=0");
    assert_eq!(code, 200);
    let polled: EventsResponse = serde_json::from_value(polled).expect("the poll survives");
    assert!(polled.events.iter().all(|e| !e.event.unreadable_before_0_2_1()), "{:?}", polled.events);
    assert!(polled.next > 0);
    assert!(pa_api.events(0, 0).unwrap().events.iter().any(|e| e.event.unreadable_before_0_2_1()));

    // Refusals.
    assert_eq!(pa.post("/friends/requests", serde_json::json!({ "username": "Nobody99" })).0, 404);
    assert_eq!(pa.post("/friends/requests", serde_json::json!({ "username": "PlayerA" })).0, 400);
    assert_eq!(pa.post("/friends/requests", serde_json::json!({})).0, 400);
    assert_eq!(pa.post("/friends/requests", serde_json::json!({ "username": "PlayerB", "code": "X" })).0, 400);

    // Friend codes: stable until rotated.
    let code1 = pa.get("/accounts/me/friend-code").1["code"].as_str().unwrap().to_string();
    assert_eq!(code1.len(), warpzone_core::protocol::names::FRIEND_CODE_LEN);
    assert_eq!(pa.get("/accounts/me/friend-code").1["code"], code1.as_str());
    let code2 = pa.post("/accounts/me/friend-code", serde_json::json!({})).1["code"].as_str().unwrap().to_string();
    assert_ne!(code1, code2);
    assert_eq!(pc.post("/friends/requests", serde_json::json!({ "code": code1 })).0, 404, "the old code is dead");
    assert_eq!(pc.post("/friends/requests", serde_json::json!({ "code": "not a code" })).0, 404);
    let (code, sent) = pc.post("/friends/requests", serde_json::json!({ "code": code2.to_lowercase() }));
    assert_eq!((code, sent["status"].as_str()), (200, Some("sent")), "{sent}");
    // Both asked: that is a friendship at once.
    let (code, both) = pa.post("/friends/requests", serde_json::json!({ "username": "PlayerC" }));
    assert_eq!((code, both["status"].as_str()), (200, Some("friends")), "{both}");
    assert_eq!(names(&pa.friends()["friends"]), ["PlayerB", "PlayerC"]);

    // Presence: for friends only, from a long poll or a client saying so.
    let _ = pa.events(&mut a_seq);
    assert_eq!(pa.delete("/friends/PlayerC").0, 200);
    assert_eq!(pa.delete("/friends/PlayerC").0, 404);
    assert_eq!(pb.put("/presence", serde_json::json!({ "game": "nope" })).0, 404, "unknown game");
    assert_eq!(pb.put("/presence", serde_json::json!({ "game": "demo" })).0, 200);
    let shown = pa.friends()["friends"][0].clone();
    assert_eq!((shown["online"].as_bool(), shown["game"].as_str()), (Some(true), Some("demo")), "{shown}");
    let ev = pa.events(&mut a_seq);
    assert!(ev.iter().any(|e| e["type"] == "friend_presence" && e["username"] == "PlayerB" && e["online"] == true && e["game"] == "demo"), "{ev:?}");
    assert!(pc.events(&mut 0).iter().all(|e| e["type"] != "friend_presence"), "not a friend of PlayerB");

    // Away: still online, with the game, until the player says otherwise.
    assert_eq!(pb.put("/presence", serde_json::json!({ "away": true, "game": "demo" })).0, 200);
    let shown = pa.friends()["friends"][0].clone();
    assert_eq!((shown["online"].as_bool(), shown["away"].as_bool(), shown["game"].as_str()), (Some(true), Some(true), Some("demo")), "{shown}");
    let ev = pa.events(&mut a_seq);
    assert!(ev.iter().any(|e| e["type"] == "friend_presence" && e["username"] == "PlayerB" && e["away"] == true), "{ev:?}");
    assert_eq!(pb.friends()["away"], true);
    assert_eq!(pb.put("/presence", serde_json::json!({ "game": "demo" })).0, 200);
    assert_eq!(pa.friends()["friends"][0]["away"], true, "absent keeps it");
    assert_eq!(pb.put("/presence", serde_json::json!({ "away": false, "game": "demo" })).0, 200);
    assert_eq!(pa.friends()["friends"][0].get("away"), None);
    let ev = pa.events(&mut a_seq);
    assert!(ev.iter().any(|e| e["type"] == "friend_presence" && e["username"] == "PlayerB" && e.get("away").is_none()), "{ev:?}");

    // Appearing offline hides everything, and is remembered.
    assert_eq!(pb.put("/presence", serde_json::json!({ "appear_offline": true, "game": "demo" })).0, 200);
    let shown = pa.friends()["friends"][0].clone();
    assert_eq!((shown["online"].as_bool(), shown.get("game")), (Some(false), None), "{shown}");
    let ev = pa.events(&mut a_seq);
    assert!(ev.iter().any(|e| e["type"] == "friend_presence" && e["username"] == "PlayerB" && e["online"] == false), "{ev:?}");
    assert_eq!(pb.friends()["appear_offline"], true);
    let _ = pb.events(&mut b_seq);
    assert_eq!(pa.friends()["friends"][0]["online"], false, "a long poll does not give them away");
    assert_eq!(pb.put("/presence", serde_json::json!({ "appear_offline": false })).0, 200);
    assert_eq!(pa.friends()["friends"][0]["online"], true);

    // A friend's account deletion cascades, and they go offline first.
    let _ = pa.events(&mut a_seq);
    assert_eq!(pb.delete("/accounts/me").0, 200);
    assert!(pa.friends()["friends"].as_array().unwrap().is_empty());
    let ev = pa.events(&mut a_seq);
    assert!(ev.iter().any(|e| e["type"] == "friend_presence" && e["online"] == false), "{ev:?}");
}

#[test]
fn friend_requests_are_limited() {
    let s = start_with("friend_requests_per_hour = 2\nmax_friends = 1\n");
    let a = Http::registered(&s, "Asker");
    let (b, c) = (Http::registered(&s, "PlayerB"), Http::registered(&s, "PlayerC"));
    a.befriend(&b, "PlayerB");
    assert_eq!(a.post("/friends/requests", serde_json::json!({ "username": "PlayerC" })).0, 409, "the friend list is full");
    assert_eq!(a.post("/friends/requests", serde_json::json!({ "username": "PlayerC" })).0, 429, "two an hour");
    // Accepting is checked too.
    let (code, r) = c.post("/friends/requests", serde_json::json!({ "username": "Asker" }));
    assert_eq!(code, 200, "{r}");
    assert_eq!(a.post(&format!("/friends/requests/{}", r["id"]), serde_json::json!({ "accept": true })).0, 409);
}

#[test]
fn blocking_is_silent() {
    let s = start();
    let (pa, pb) = (Http::registered(&s, "PlayerA"), Http::registered(&s, "PlayerB"));
    pa.befriend(&pb, "PlayerB");
    let room = pa.host(serde_json::json!({ "game": "demo", "game_version": "1", "max_players": 4, "visibility": "friends" }));
    let id = room["room"]["id"].as_str().unwrap().to_string();
    assert_eq!(pb.get(&format!("/rooms/{id}")).0, 200, "a friend sees it");

    assert_eq!(pa.put("/blocks/PlayerB", serde_json::json!({})).0, 200);
    assert_eq!(pa.put("/blocks/PlayerB", serde_json::json!({})).0, 200, "again is fine");
    assert_eq!(pa.put("/blocks/PlayerA", serde_json::json!({})).0, 400);
    assert_eq!(pa.put("/blocks/Nobody99", serde_json::json!({})).0, 404);
    assert!(pa.friends()["friends"].as_array().unwrap().is_empty(), "the friendship is gone");
    assert!(pb.friends()["friends"].as_array().unwrap().is_empty());
    assert_eq!(names(&pa.friends()["blocks"]), ["PlayerB"]);
    assert!(pb.friends()["blocks"].as_array().unwrap().is_empty(), "the blocked side sees nothing");

    // Blocked accounts see "request sent", looks exactly like the real thing.
    let mut seq = 0;
    let _ = pa.events(&mut seq);
    let (code, sent) = pb.post("/friends/requests", serde_json::json!({ "username": "PlayerA" }));
    assert_eq!((code, sent["status"].as_str()), (200, Some("sent")), "{sent}");
    assert!(sent["id"].as_i64().is_some());
    assert_eq!(names(&pb.friends()["outgoing"]), ["PlayerA"], "the sender's list looks normal");
    assert!(pa.friends()["incoming"].as_array().unwrap().is_empty(), "the blocker never sees it");
    assert!(pa.events(&mut seq).is_empty(), "and is not told");
    assert_eq!(pa.post(&format!("/friends/requests/{}", sent["id"]), serde_json::json!({ "accept": true })).0, 404);
    assert_eq!(pa.post("/friends/requests", serde_json::json!({ "username": "PlayerB" })).0, 409, "unblock first");

    // Blocked accounts cannot see presence or friends-only rooms.
    assert_eq!(pb.get(&format!("/rooms/{id}")).0, 404);
    assert_eq!(pb.post(&format!("/rooms/{id}/join"), serde_json::json!({})).0, 404);
    let secret = room["invite"].as_str().unwrap().rsplit('#').next().unwrap();
    assert_eq!(pb.get(&format!("/rooms/{id}?s={secret}")).0, 404, "not even with the invite");
    assert_eq!(pb.post(&format!("/rooms/{id}/join"), serde_json::json!({ "invite": secret })).0, 404);
    assert!(pb.get("/rooms?friends=true").1.as_array().unwrap().is_empty());
    assert!(pb.events(&mut 0).iter().all(|e| e["type"] != "friend_presence"));

    // Unblocking does not bring back what was sent meanwhile.
    assert_eq!(pa.delete("/blocks/PlayerB").0, 200);
    assert_eq!(pa.delete("/blocks/PlayerB").0, 404);
    assert!(pa.friends()["incoming"].as_array().unwrap().is_empty());
    assert!(pb.friends()["outgoing"].as_array().unwrap().is_empty());
    pa.befriend(&pb, "PlayerB");
}

#[test]
fn friends_only_rooms() {
    let s = start();
    let (host, friend, stranger) = (Http::registered(&s, "Hostess"), Http::registered(&s, "Friend"), Http::registered(&s, "Stranger"));
    host.befriend(&friend, "Friend");
    let anon = Http::anonymous(&s);
    let body = serde_json::json!({ "game": "demo", "game_version": "1", "max_players": 4, "visibility": "friends" });
    let created = host.host(body.clone());
    let id = created["room"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["room"]["visibility"], "friends");
    assert!(created["room"]["since"]["Hostess"].as_i64().unwrap() > 1_700_000_000, "the account's age: {created}");
    assert!(created["code"].is_null(), "friends join without a code: {created}");
    assert!(created.get("link").is_none(), "and it is not for other servers: {created}");
    let secret = created["invite"].as_str().unwrap().rsplit('#').next().unwrap().to_string();
    assert_eq!(
        host.post("/rooms", serde_json::json!({ "game": "demo", "game_version": "1", "max_players": 4, "visibility": "friends", "entry": "code" })).0,
        400
    );

    // Listed for friends only, and only when asked for: clients up to 0.2.0
    // cannot parse the visibility.
    assert!(anon.get("/rooms").1.as_array().unwrap().is_empty());
    assert!(friend.get("/rooms").1.as_array().unwrap().is_empty());
    assert!(Api::new(&s.url, Arc::new(Identity::generate())).rooms(None, false).unwrap().is_empty(), "the federated list too");
    assert_eq!(friend.get("/rooms?friends=true").1[0]["id"], id.as_str());
    assert_eq!(host.get("/rooms?friends=true").1[0]["id"], id.as_str());
    assert!(stranger.get("/rooms?friends=true").1.as_array().unwrap().is_empty());
    assert_eq!(anon.get("/rooms?friends=true").0, 401);
    assert!(friend.get("/rooms?friends=true&game=other").1.as_array().unwrap().is_empty(), "the filters apply");
    // The public list must not care about a stale login.
    let stale = Http { base: anon.base.clone(), token: Some("stale".into()), account: 0, agent: agent() };
    assert_eq!(stale.get("/rooms").0, 200);

    // Anyone else finds no such room, invite or not.
    assert_eq!(friend.get(&format!("/rooms/{id}")).0, 200);
    assert_eq!(stranger.get(&format!("/rooms/{id}")).0, 404);
    assert_eq!(anon.get(&format!("/rooms/{id}")).0, 404);
    assert_eq!(anon.get(&format!("/rooms/{id}?s={secret}")).0, 404);
    assert_eq!(stranger.post(&format!("/rooms/{id}/join"), serde_json::json!({})).0, 404);
    assert_eq!(stranger.post(&format!("/rooms/{id}/join"), serde_json::json!({ "invite": secret })).0, 404);
    let (code, joined) = friend.post(&format!("/rooms/{id}/join"), serde_json::json!({}));
    assert_eq!((code, joined["status"].as_str()), (200, Some("joined")), "friends need no code: {joined}");
    assert_eq!(joined["room"]["players"], 2);
    assert!(joined["room"]["since"]["Friend"].as_i64().unwrap() > 0, "{joined}");
    assert!(joined["peers"][0]["since"].as_i64().unwrap() > 0, "the host's age: {joined}");

    // Approval works as ever, for friends.
    let r2 = host.host(serde_json::json!({ "game": "demo", "game_version": "1", "max_players": 4, "visibility": "friends", "entry": "approve" }));
    let (code, knock) = friend.post(&format!("/rooms/{}/join", r2["room"]["id"].as_str().unwrap()), serde_json::json!({}));
    assert_eq!((code, knock["status"].as_str()), (200, Some("knocking")), "{knock}");
}

#[test]
fn spectators() {
    let s = start_with("rooms_per_account = 20\n");
    let (host, friend, stranger, late) =
        (Http::registered(&s, "Hostess"), Http::registered(&s, "Friend"), Http::registered(&s, "Stranger"), Http::registered(&s, "Late"));
    host.befriend(&friend, "Friend");
    let watch = serde_json::json!({ "role": "spectator" });
    let hosted = |extra: serde_json::Value| {
        let mut b = serde_json::json!({ "game": "demo", "game_version": "1", "max_players": 2 });
        b.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        host.host(b)
    };
    let join = |who: &Http, id: &str, body: &serde_json::Value| who.post(&format!("/rooms/{id}/join"), body.clone());

    // Nobody by default, and the room says so.
    let closed = hosted(serde_json::json!({}));
    assert_eq!(
        (closed["room"]["spectators"].as_str(), closed["room"]["max_spectators"].as_i64(), closed["room"]["spectator_count"].as_i64()),
        (Some("nobody"), Some(16), Some(0))
    );
    assert_eq!(join(&friend, closed["room"]["id"].as_str().unwrap(), &watch).0, 403);

    // Friends only.
    let friends = hosted(serde_json::json!({ "spectators": "friends", "spectator_delay_s": 30 }));
    assert_eq!(friends["room"]["spectator_delay_s"], 30);
    let id = friends["room"]["id"].as_str().unwrap().to_string();
    assert_eq!(join(&stranger, &id, &watch).0, 403);
    let (code, j) = join(&friend, &id, &watch);
    assert_eq!((code, j["session"]["role"].as_str()), (200, Some("spectator")), "{j}");
    assert_eq!(j["peers"][0]["role"], "host");
    let ticket = warpzone_core::protocol::ticket::Ticket::peek(j["session"]["ticket"].as_str().unwrap()).unwrap();
    assert_eq!(ticket.role, Role::Spectator, "the host can tell from the signed ticket");
    assert_eq!((j["room"]["players"].as_i64(), j["room"]["spectator_count"].as_i64()), (Some(1), Some(1)));
    assert!(j["room"]["members"].as_array().unwrap().iter().all(|m| m != "Friend"), "spectators hold no seat");
    let ev = host.events(&mut 0);
    assert!(ev.iter().any(|e| e["type"] == "peer_joined" && e["peer"]["role"] == "spectator" && e["room"] == id.as_str()), "{ev:?}");
    assert_eq!(friend.post(&format!("/rooms/{id}/leave"), serde_json::json!({})).0, 200);
    assert_eq!(host.get(&format!("/rooms/{id}")).1["spectator_count"], 0);

    // Everyone, up to max_spectators, and past max_players.
    let open = hosted(serde_json::json!({ "spectators": "everyone", "max_spectators": 1 }));
    let id = open["room"]["id"].as_str().unwrap().to_string();
    assert_eq!(join(&friend, &id, &serde_json::json!({})).1["room"]["players"], 2, "the room is full now");
    assert_eq!(join(&stranger, &id, &serde_json::json!({})).0, 409);
    assert_eq!(join(&stranger, &id, &watch).0, 200, "spectators do not count against max_players");
    assert_eq!(join(&stranger, &id, &watch).0, 200, "joining again is fine");
    assert_eq!(join(&late, &id, &watch).0, 409, "max_spectators");
    assert_eq!(join(&friend, &id, &watch).0, 409, "a player does not watch");
    assert_eq!(host.get(&format!("/rooms/{id}")).1["spectator_count"], 1);
    // They can also be kicked like anyone else.
    assert_eq!(host.post(&format!("/rooms/{id}/kick"), serde_json::json!({ "account": stranger.account(), "ban": true })).0, 200);
    assert_eq!(host.get(&format!("/rooms/{id}")).1["spectator_count"], 0);
    assert_eq!(join(&stranger, &id, &watch).0, 403, "banned");

    // A started game is closed to players, not to spectators.
    let open = hosted(serde_json::json!({ "spectators": "everyone" }));
    let id = open["room"]["id"].as_str().unwrap().to_string();
    assert_eq!(host.post(&format!("/rooms/{id}/heartbeat"), serde_json::json!({ "closed_to_joins": true })).0, 200);
    assert_eq!(join(&friend, &id, &serde_json::json!({})).0, 403);
    assert_eq!(join(&friend, &id, &watch).0, 200);
    assert_eq!(host.post(&format!("/rooms/{id}/heartbeat"), serde_json::json!({ "closed_to_joins": false })).0, 200);
    // And a spectator can take a free seat.
    assert_eq!(join(&friend, &id, &serde_json::json!({})).1["room"]["spectator_count"], 0, "from the stand to a seat");

    // A blocked account does not get to watch either.
    let open = hosted(serde_json::json!({ "spectators": "everyone" }));
    assert_eq!(host.put("/blocks/Late", serde_json::json!({})).0, 200);
    assert_eq!(join(&late, open["room"]["id"].as_str().unwrap(), &watch).0, 403);

    // The host can change its mind; limits are checked.
    let (code, r) = host
        .post(&format!("/rooms/{}/heartbeat", open["room"]["id"].as_str().unwrap()), serde_json::json!({ "spectators": "nobody", "spectator_delay_s": 60 }));
    assert_eq!((code, r["spectators"].as_str(), r["spectator_delay_s"].as_i64()), (200, Some("nobody"), Some(60)), "{r}");
    assert_eq!(host.post("/rooms", serde_json::json!({ "game": "demo", "game_version": "1", "max_players": 2, "spectator_delay_s": 99999 })).0, 400);
    assert_eq!(host.post("/rooms", serde_json::json!({ "game": "demo", "game_version": "1", "max_players": 2, "max_spectators": 1000 })).0, 400);
}

#[test]
fn achievements() {
    let s = start();
    let api = Api::new(&s.url, Arc::new(Identity::generate()));
    api.register("PlayerA").unwrap();
    let pa = Http::of(&api);
    let unlock = |id: &str, at: i64| pa.post("/games/demo/achievements", serde_json::json!({ "id": id, "at": at }));

    // An id journalled offline that the game does not define is refused.
    let (code, r) = unlock("made-up-offline", 1000);
    assert_eq!((code, r["error"].as_str()), (404, Some("not_found")), "{r}");
    assert_eq!(pa.post("/games/nope/achievements", serde_json::json!({ "id": "first-win" })).0, 404);
    assert_eq!(Http::anonymous(&s).post("/games/demo/achievements", serde_json::json!({ "id": "first-win" })).0, 401);
    assert!(pa.get("/accounts/playera/achievements").1["achievements"].as_array().unwrap().is_empty());

    // Idempotent; the earliest time wins, however late it arrives.
    assert_eq!(unlock("first-win", 2000).1["unlocked"], 2000);
    assert_eq!(unlock("first-win", 3000).1["unlocked"], 2000);
    assert_eq!(unlock("first-win", 1000).1["unlocked"], 1000);
    let now = warpzone_core::protocol::now();
    assert!(unlock("secret", now + 999_999).1["unlocked"].as_i64().unwrap() <= now + 5, "no times from the future");
    assert!(unlock("secret", 0).1["unlocked"].as_i64().unwrap() >= now - 5);

    // Public, like a profile.
    let anon = Http::anonymous(&s);
    let got = anon.get("/accounts/PLAYERA/achievements").1;
    assert_eq!(got["username"], "PlayerA");
    let list = got["achievements"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|a| a["game"] == "demo" && a["id"] == "first-win" && a["unlocked"] == 1000), "{list:?}");
    assert!(anon.get("/accounts/playera/achievements?game=other").1["achievements"].as_array().unwrap().is_empty());
    assert_eq!(anon.get("/accounts/nobody99/achievements").0, 404);

    // The descriptor carries them, except to clients that would choke on it.
    assert_eq!(anon.get("/games/demo").1["achievements"][0]["name"]["de"], "Erster Sieg");
    assert!(!api.game("demo").unwrap().achievements.is_empty());
    assert!(Http::of(&api).old_client().get("/games/demo").1.get("achievements").is_none());

    // Progress towards a goal (0.3.92): kept, highest wins, earned at the goal.
    let progress = |v: u32, at: i64| pa.post("/games/demo/achievements", serde_json::json!({ "id": "wins-10", "progress": v, "at": at }));
    let (code, r) = progress(4, 500);
    assert_eq!((code, r["unlocked"].as_i64(), r["progress"].as_u64()), (200, Some(0), Some(4)), "{r}");
    assert_eq!(progress(2, 500).1["progress"], 4, "lower values do not count");
    assert_eq!(pa.post("/games/demo/achievements", serde_json::json!({ "id": "first-win", "progress": 1 })).0, 400, "no goal");
    let got = anon.get("/accounts/playera/achievements?game=demo").1;
    assert_eq!(got["achievements"].as_array().unwrap().len(), 2, "progress alone is not earned: {got}");
    assert_eq!((got["progress"][0]["id"].as_str(), got["progress"][0]["progress"].as_u64()), (Some("wins-10"), Some(4)), "{got}");
    assert_eq!(got["points"], 10);
    // Nobody but PlayerA has anything yet; the stats say how rare each is.
    let st = anon.get("/games/demo/achievements/stats").1;
    assert_eq!(st, serde_json::json!({ "game": "demo", "players": 1, "earned": { "first-win": 1, "secret": 1 } }));
    let (_, r) = progress(12, 600);
    assert_eq!((r["unlocked"].as_i64(), r["progress"].as_u64()), (Some(600), Some(12)), "{r}");
    assert_eq!(progress(20, 700).1["unlocked"], 600, "earned once, progress goes on");
    assert_eq!(anon.get("/accounts/playera/achievements").1["points"], 35);
    // The best collectors (0.3.94): public, without an account.
    let leaders = anon.get("/games/demo/achievements/leaders?limit=10").1;
    assert_eq!(leaders, serde_json::json!([{ "rank": 1, "username": "PlayerA", "points": 35, "earned": 3 }]));
    assert_eq!(anon.get("/games/nope/achievements/leaders").0, 404);
    assert_eq!(anon.get("/games/demo").1["achievements"][1]["goal"], 10);

    // The showcase: up to five earned ones, in the player's order.
    let show = |list: serde_json::Value| pa.put("/accounts/me/achievements/showcase", serde_json::json!({ "achievements": list }));
    let wins = serde_json::json!({ "game": "demo", "id": "wins-10" });
    let first = serde_json::json!({ "game": "demo", "id": "first-win" });
    assert_eq!(show(serde_json::json!([wins, first])).0, 200);
    assert_eq!(anon.get("/accounts/playera/achievements").1["showcase"], serde_json::json!([wins, first]));
    assert_eq!(show(serde_json::json!([first, first])).0, 400, "twice");
    assert_eq!(show(serde_json::json!([{ "game": "demo", "id": "nope" }])).0, 400, "not earned");
    assert_eq!(show(serde_json::Value::Array(vec![first.clone(); 6])).0, 400, "too many");
    assert_eq!(show(serde_json::json!([first])).0, 200);
    assert_eq!(anon.get("/accounts/playera/achievements").1["showcase"], serde_json::json!([first]));
    assert_eq!(anon.put("/accounts/me/achievements/showcase", serde_json::json!({ "achievements": [] })).0, 401);

    assert_eq!(pa.delete("/accounts/me").0, 200);
    assert_eq!(anon.get("/accounts/playera/achievements").0, 404);
}

fn replay_header(players: &[(u32, Option<i64>, Option<&str>)]) -> ReplayHeader {
    ReplayHeader {
        game: "demo".into(),
        game_version: "1.0.0".into(),
        build: "build-1".into(),
        seed: 42,
        tick_rate: 60,
        started: 1_800_000_000,
        seats: (0..4).map(|seat| ReplaySeat { seat, team: None, bot: seat == 3 }).collect(),
        participants: players.iter().map(|(seat, account, name)| ReplayParticipant { seat: *seat, account: *account, name: name.map(String::from) }).collect(),
        ..Default::default()
    }
}

fn replay_file(h: &ReplayHeader, chunks: &[u8]) -> Vec<u8> {
    let mut f = Vec::new();
    replay::write_prefix(&mut f, h).unwrap();
    f.extend_from_slice(chunks);
    f
}

/// Files in `data/match-replays`, leaving out the upload area.
fn stored_replays(s: &Server) -> usize {
    std::fs::read_dir(s._dir.path().join("data/match-replays")).map_or(0, |d| d.flatten().filter(|e| e.path().is_file()).count())
}

#[test]
fn replays_upload_share_and_delete() {
    let s = start_with("max_match_replay_kb = 64\n");
    let (pa, pb, pc) = (Http::registered(&s, "PlayerA"), Http::registered(&s, "PlayerB"), Http::registered(&s, "PlayerC"));
    let anon = Http::anonymous(&s);
    let moderator = Http::of(&Api::new(&s.url, s.moderator.clone()));
    let (a, b) = (pa.account(), pb.account());
    let header =
        replay_header(&[(0, Some(a), Some("PlayerA")), (1, Some(b), Some("Secret Name")), (2, None, Some("Rude Words")), (3, None, Some("Robot Name"))]);
    let chunks: Vec<u8> = (0u8..=255).cycle().take(5000).collect();
    let file = replay_file(&header, &chunks);

    // Upload: the metadata comes from the header, the names from the accounts.
    assert_eq!(anon.post_bytes("/games/demo/replays", file.clone()).0, 401);
    assert_eq!(pa.post_bytes("/games/nope/replays", file.clone()).0, 404);
    let (code, info) = pa.post_bytes("/games/demo/replays?duration_ticks=3600", file.clone());
    assert_eq!(code, 200, "{info}");
    let id = info["id"].as_str().unwrap().to_string();
    assert_eq!(id.len(), 32);
    assert_eq!((info["game"].as_str(), info["version"].as_str(), info["owner"].as_str()), (Some("demo"), Some("1.0.0"), Some("PlayerA")));
    assert_eq!((info["ranked"].as_bool(), info["visibility"].as_str(), info["duration_ticks"].as_u64()), (Some(false), Some("participants"), Some(3600)));
    let players: Vec<(i64, &str)> = info["players"].as_array().unwrap().iter().map(|p| (p["seat"].as_i64().unwrap(), p["name"].as_str().unwrap())).collect();
    assert_eq!(players, [(0, "PlayerA"), (1, "PlayerB"), (2, "guest"), (3, "bot")], "no name from the upload is shown");
    let (again, same) = pa.post_bytes("/games/demo/replays", file.clone());
    assert_eq!((again, same["id"].as_str()), (200, Some(id.as_str())), "a retry stores nothing new");
    assert_eq!(stored_replays(&s), 1);

    // The stored file has no participants, and otherwise is what was uploaded.
    let url = format!("{}/replays/{id}/file", pa.base);
    let (code, stored, sha) = pa.bytes("GET", &url, None);
    assert_eq!(code, 200);
    use sha2::Digest;
    assert_eq!(sha.as_deref(), Some(hex::encode(sha2::Sha256::digest(&stored)).as_str()));
    assert_eq!(info["sha256"].as_str(), sha.as_deref());
    assert_eq!(info["size"].as_u64(), Some(stored.len() as u64));
    let mut rest = stored.as_slice();
    let kept = replay::read_prefix(&mut rest).unwrap();
    assert_eq!(rest, chunks.as_slice());
    assert!(kept.participants.is_empty());
    assert_eq!((kept.seed, kept.seats.len()), (42, 4));
    for name in ["PlayerA", "Secret Name", "Rude Words", "Robot Name"] {
        assert!(!stored.windows(name.len()).any(|w| w == name.as_bytes()), "{name} left in the file");
    }

    // Who can see it: its players, and nobody else; "no such replay" otherwise.
    let meta = format!("/replays/{id}");
    let bytes = |who: &Http, tail: &str| who.bytes("GET", &format!("{}{meta}{tail}", who.base), None).0;
    assert_eq!(pb.get(&meta).0, 200);
    assert_eq!(bytes(&pb, "/file"), 200);
    assert_eq!(pc.get(&meta).0, 404);
    assert_eq!(bytes(&pc, "/file"), 404);
    assert_eq!(anon.get(&meta).0, 404);
    assert_eq!(bytes(&anon, "/file"), 404);
    assert_eq!(moderator.get(&meta).0, 200, "staff act on reports");
    assert_eq!(names_of(&pa.get("/games/demo/replays").1), [id.as_str()]);
    assert_eq!(names_of(&pb.get("/games/demo/replays").1), [id.as_str()]);
    assert!(pc.get("/games/demo/replays").1.as_array().unwrap().is_empty());
    assert!(anon.get("/games/demo/replays").1.as_array().unwrap().is_empty());

    // A share link: any player can make one, and revoke it.
    assert_eq!(pc.post(&format!("{meta}/share"), serde_json::json!({})).0, 404);
    let token = pa.post(&format!("{meta}/share"), serde_json::json!({})).1["token"].as_str().unwrap().to_string();
    assert_eq!(pb.post(&format!("{meta}/share"), serde_json::json!({})).1["token"], token.as_str(), "the same link");
    assert_eq!(anon.get(&format!("{meta}?token={token}")).0, 200);
    assert!(anon.get(&format!("{meta}?token={token}")).1.get("share_token").is_none(), "a link does not hand out the link");
    assert_eq!(pb.get(&meta).1["share_token"], token.as_str());
    assert_eq!(bytes(&pc, &format!("/file?token={token}")), 200);
    assert_eq!(bytes(&pc, "/file?token=wrong"), 404);
    assert_eq!(pa.post(&format!("{meta}/share"), serde_json::json!({ "revoke": true })).1["token"], serde_json::Value::Null);
    assert_eq!(anon.get(&format!("{meta}?token={token}")).0, 404);

    // What lists of replays say (0.3.94): map, mode, the room's metadata,
    // the winner and the length in seconds.
    let mut told = replay_header(&[(0, Some(a), None), (1, Some(b), None)]);
    told.map = Some("Twin Valley".into());
    told.mode = Some("coop".into());
    told.metadata.insert("players".into(), "4".into());
    let (code, rich) = pa.post_bytes("/games/demo/replays?duration_ticks=7260&winner=1,0,1", replay_file(&told, b"rich"));
    assert_eq!(code, 200, "{rich}");
    assert_eq!((rich["map"].as_str(), rich["mode"].as_str(), rich["metadata"]["players"].as_str()), (Some("Twin Valley"), Some("coop"), Some("4")));
    assert_eq!((rich["winner"].clone(), rich["duration_s"].as_u64()), (serde_json::json!([0, 1]), Some(121)));
    assert!(rich.get("queue").is_none() && rich.get("season").is_none(), "not ranked: {rich}");
    assert!(info.get("winner").is_none() && info.get("map").is_none(), "nothing said, nothing shown: {info}");
    let up = |who: &Http, h: &ReplayHeader, body: &[u8]| who.post_bytes("/games/demo/replays", replay_file(h, body));
    assert_eq!(pa.post_bytes("/games/demo/replays?winner=9", replay_file(&told, b"seat")).0, 400, "no seat 9");
    assert_eq!(pa.post_bytes("/games/demo/replays?winner=x", replay_file(&told, b"seat")).0, 400);
    let mut bad = told.clone();
    bad.map = Some("two\nlines".into());
    assert_eq!(up(&pa, &bad, b"bad").0, 400);
    assert_eq!(pa.delete(&format!("/replays/{}", rich["id"].as_str().unwrap())).0, 200);

    // Refused uploads store nothing.
    let up = |who: &Http, h: &ReplayHeader, body: &[u8]| who.post_bytes("/games/demo/replays", replay_file(h, body));
    let mut other = replay_header(&[(0, Some(a), None)]);
    other.game = "other-game".into();
    assert_eq!(up(&pa, &other, b"").0, 400, "another game");
    assert_eq!(up(&pc, &replay_header(&[(0, Some(a), None)]), b"").0, 400, "the uploader did not play");
    let mut flag = replay_header(&[(0, Some(a), None)]);
    flag.ranked = true;
    assert_eq!(up(&pa, &flag, b"").0, 400, "a flag alone does not publish a replay");
    assert_eq!(pa.post_bytes("/games/demo/replays", b"not a replay at all".to_vec()).0, 400);
    assert_eq!(pa.post_bytes("/games/demo/replays", vec![0; 70 * 1024]).0, 413);
    assert_eq!(up(&pa, &replay_header(&[(0, Some(a), None)]), &vec![0; 70 * 1024]).0, 413);
    assert_eq!(stored_replays(&s), 1);

    // Reports go to the moderators; there is a replay id to report by.
    let report = |target: &str| pa.post("/reports", serde_json::json!({ "target": target, "reason": "inappropriate" }));
    assert_eq!(report(&format!("replay:{id}")).0, 200);
    assert_eq!(report("replay:0123").0, 404);
    assert_eq!(report("thing").0, 400);
    assert_eq!(report("user").0, 400, "only a replay needs no name");
    let q = moderator.get("/moderation/queue").1;
    let r = &q["reports"][0];
    assert_eq!((r["target"].as_str(), r["game"].as_str(), r["name"].as_str()), (Some(format!("replay:{id}").as_str()), Some("demo"), Some(id.as_str())));

    // Deleting: the uploader or a moderator.
    let (_, second) = up(&pa, &replay_header(&[(0, Some(a), None), (1, Some(b), None)]), b"other");
    let second = second["id"].as_str().unwrap().to_string();
    assert_eq!(pb.delete(&format!("/replays/{second}")).0, 403, "a player who is not the uploader");
    assert_eq!(pc.delete(&format!("/replays/{second}")).0, 404);
    assert_eq!(moderator.delete(&format!("/replays/{second}")).0, 200);
    assert_eq!(stored_replays(&s), 1);
    let (_, third) = up(&pa, &replay_header(&[(0, Some(a), None)]), b"third");
    assert_eq!(pa.delete(&format!("/replays/{}", third["id"].as_str().unwrap())).0, 200);
    assert_eq!(stored_replays(&s), 1);

    // Account deletion: a player's seats become "deleted player" ...
    assert_eq!(pb.delete("/accounts/me").0, 200);
    let seen = pa.get(&meta).1;
    let seat = seen["players"].as_array().unwrap().iter().find(|p| p["seat"] == 1).unwrap().clone();
    assert_eq!((seat["name"].as_str(), seat.get("account")), (Some("deleted player"), None), "{seat}");
    // ... and the name does not return with a new account of that name.
    let _ = Http::registered(&s, "PlayerB");
    assert_eq!(pa.get(&meta).1["players"][1]["name"], "deleted player");
    assert_eq!(stored_replays(&s), 1, "someone else's replay stays");
    // The owner's own uploads go.
    assert_eq!(moderator.get(&meta).0, 200);
    assert_eq!(pa.delete("/accounts/me").0, 200);
    assert_eq!(moderator.get(&meta).0, 404);
    assert_eq!(stored_replays(&s), 0);
}

fn names_of(list: &serde_json::Value) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect()
}

/// A `per_key` family: one descriptor entry, a board per key made on its
/// first score, `count` lower wins, the own best on GET, the key list.
#[test]
fn leaderboard_families() {
    let s = start();
    let a = Api::new(&s.url, Arc::new(Identity::generate()));
    a.register("Mover").unwrap();
    let b = Api::new(&s.url, Arc::new(Identity::generate()));
    b.register("Shaker").unwrap();
    let sub =
        |api: &Api, board: &str, value: i64| api.submit_score("demo", board, &ScoreSubmit { value, ruleset: "stock".into(), replay_hash: None, replay: None });
    let r = sub(&a, "moves.w1.l3", 40).unwrap();
    assert!(r.improved && r.rank == 1 && r.best == 40);
    assert!(!sub(&a, "moves.w1.l3", 41).unwrap().improved, "count: lower wins");
    assert_eq!(sub(&b, "moves.w1.l3", 12).unwrap().rank, 1);
    sub(&b, "moves.w2.l1", 0).unwrap();
    assert!(matches!(sub(&a, "moves.w1.l3", -1), Err(warpzone_core::Error::Api { status: 400, .. })));
    for bad in ["moves", "moves.", "moves.W1", "moves./x", &format!("moves.{}", "a".repeat(49)), "movesx.l1", "nope.l1"] {
        assert!(matches!(sub(&a, bad, 1), Err(warpzone_core::Error::Api { status: 404, .. })), "{bad}");
    }
    let board = a.board("demo", "moves.w1.l3", "stock", "all").unwrap();
    assert_eq!((board.kind.as_str(), board.key.as_deref()), ("count", Some("w1.l3")));
    assert_eq!(board.entries.iter().map(|e| (e.username.as_str(), e.value)).collect::<Vec<_>>(), [("Shaker", 12), ("Mover", 40)]);
    let me = board.me.expect("own best");
    assert_eq!((me.username.as_str(), me.value, me.rank), ("Mover", 40, 2));
    assert!(a.board("demo", "moves.w2.l1", "stock", "all").unwrap().me.is_none(), "no score there");
    let anon = Http::anonymous(&s);
    let (code, j) = anon.get("/games/demo/boards/moves.w1.l3");
    assert_eq!(code, 200);
    assert!(j.get("me").is_none(), "anonymous: no me");
    assert_eq!(anon.get("/games/demo/boards/moves.zz").1["entries"].as_array().unwrap().len(), 0, "an unplayed key is an empty board");
    let k = a.board_keys("demo", "moves", "stock", "all", 10).unwrap();
    assert_eq!(k.keys.iter().map(|k| (k.key.as_str(), k.players)).collect::<Vec<_>>(), [("w1.l3", 2), ("w2.l1", 1)]);
    assert_eq!(anon.get("/games/demo/boards/any/keys").0, 404, "not a family");
    // The game page shows the family once, with its boards.
    let (code, page, _) = anon.bytes("GET", &format!("{}/games/demo", s.url), None);
    assert_eq!(code, 200);
    let page = String::from_utf8(page).unwrap();
    assert!(page.contains("Fewest moves") && page.contains("w1.l3") && page.contains("Shaker"), "{page}");
}

/// `/replays/{sha256}` was there first, for leaderboards, and must not notice the
/// match replays that now share its path.
#[test]
fn leaderboard_replays_keep_their_route() {
    use base64::Engine;
    use sha2::Digest;
    let s = start();
    let api = Api::new(&s.url, Arc::new(Identity::generate()));
    api.register("Runner").unwrap();
    let bytes = b"a leaderboard replay".to_vec();
    let hash = hex::encode(sha2::Sha256::digest(&bytes));
    let score = ScoreSubmit {
        value: 1000,
        ruleset: "stock".into(),
        replay_hash: Some(hash.clone()),
        replay: Some(base64::engine::general_purpose::STANDARD.encode(&bytes)),
    };
    api.submit_score("demo", "any", &score).unwrap();
    let anon = Http::anonymous(&s);
    let url = format!("{}/replays/{hash}", anon.base);
    let (code, got, _) = anon.bytes("GET", &url, None);
    assert_eq!((code, got), (200, bytes.clone()));
    // That route never looked at logins, so a stale one must not fail it.
    let stale = Http { base: anon.base.clone(), token: Some("stale".into()), account: 0, agent: agent() };
    assert_eq!(stale.bytes("GET", &url, None).0, 200);
    assert_eq!(anon.bytes("GET", &format!("{}/replays/{}", anon.base, "0".repeat(64)), None).0, 404);
    assert_eq!(anon.get("/replays/nonsense").0, 404);
}

#[test]
fn replay_quota() {
    let s = start_with("replay_quota_mb = 1\nreplays_per_account_per_day = 3\n");
    let pa = Http::registered(&s, "PlayerA");
    let a = pa.account();
    let up = |seed: u64, size: usize| {
        let mut h = replay_header(&[(0, Some(a), None)]);
        h.seed = seed;
        pa.post_bytes("/games/demo/replays", replay_file(&h, &vec![0; size]))
    };
    assert_eq!(up(1, 700 * 1024).0, 200);
    assert_eq!(up(2, 700 * 1024).0, 413, "over the quota");
    assert_eq!(up(3, 100 * 1024).0, 200, "a refused upload does not count");
    assert_eq!(up(4, 100 * 1024).0, 200);
    assert_eq!(up(5, 100).0, 429, "the daily limit");
}

fn page(s: &Server, path: &str) -> (u16, String) {
    let mut r = agent().get(format!("{}{path}", s.url)).call().unwrap();
    let code = r.status().as_u16();
    (code, r.body_mut().read_to_string().unwrap())
}

/// A page with an `Accept-Language`, its `Vary` and its text.
fn page_in(s: &Server, path: &str, accept: &str) -> (Option<String>, String) {
    let mut r = agent().get(format!("{}{path}", s.url)).header("Accept-Language", accept).call().unwrap();
    let vary = r.headers().get("vary").and_then(|v| v.to_str().ok()).map(String::from);
    (vary, r.body_mut().read_to_string().unwrap())
}

#[test]
fn the_website_speaks_the_reader_s_language() {
    let s = start_full("legal_email = \"contact@example.org\"", "");
    // Nothing asked: English, and caches are told it depends on the header.
    let (vary, en) = page_in(&s, "/", "");
    assert_eq!(vary.as_deref(), Some("Accept-Language"));
    assert!(en.contains(r#"<html lang="en">"#) && en.contains("Browse games"));
    let (vary, de) = page_in(&s, "/", "de-AT,de;q=0.9,en;q=0.5");
    assert_eq!(vary.as_deref(), Some("Accept-Language"));
    assert!(de.contains(r#"<html lang="de">"#) && !de.contains("Browse games"), "{de}");
    // No `lang=` in links unless it was asked for that way.
    assert!(de.contains(r#"href="/legal""#) && !de.contains("/legal?lang"));
    // `?lang=` goes first, every page has the switcher, and its links keep the language.
    let (_, ru) = page_in(&s, "/?lang=ru", "de");
    assert!(ru.contains(r#"<html lang="ru">"#) && ru.contains(r#"href="/legal?lang=ru""#) && ru.contains(r#"href="/static/style.css"#), "{ru}");
    for (tag, name) in [("en", "English"), ("de", "Deutsch"), ("fr", "Français"), ("es", "Español"), ("zh-Hans", "简体中文"), ("ru", "Русский")] {
        assert!(ru.contains(&format!(r#"<a href="?lang={tag}" hreflang="{tag}" lang="{tag}""#)) && ru.contains(name), "{tag}");
        let (_, legal) = page_in(&s, &format!("/legal?lang={tag}"), "");
        assert!(legal.contains(&format!(r#"<html lang="{tag}">"#)) && legal.contains("180") && legal.contains("contact@example.org"), "{tag}");
        if tag != "en" {
            assert!(!legal.contains("personal project"), "{tag}");
        }
    }
    // A language we do not have.
    assert!(page_in(&s, "/", "zh-TW").1.contains(r#"<html lang="en">"#));
    assert!(page_in(&s, "/", "zh-CN").1.contains(r#"<html lang="zh-Hans">"#));
    assert!(page_in(&s, "/?lang=xx", "fr").1.contains(r#"<html lang="fr">"#));
    // Long documents stay English, inside a translated page, and say so.
    let (_, doc) = page_in(&s, "/warpzone-game", "fr");
    assert!(
        doc.contains(r#"<html lang="fr">"#)
            && doc.contains(r#"<article class="doc" lang="en">"#)
            && doc.contains("<h1 id=\"recommended-features\">Recommended features</h1>")
            && !doc.contains("public:omit")
            && doc.contains(r#"class="notice""#)
    );
    let (_, en_doc) = page_in(&s, "/warpzone-game", "en");
    assert!(!en_doc.contains(r#"class="notice""#));
    let (_, agents) = page_in(&s, "/for-ai-agents", "es");
    assert!(agents.contains(r#"<html lang="es">"#) && agents.contains(r#"<article class="doc" lang="en">"#));
    // Pages that fail are translated too, and a feature name comes from the shared table.
    let mut missing =
        agent().get(format!("{}/no-such-page", s.url)).header("Accept-Language", "de").config().http_status_as_error(false).build().call().unwrap();
    assert_eq!(missing.status().as_u16(), 404);
    assert!(missing.body_mut().read_to_string().unwrap().contains(r#"<html lang="de">"#));
    assert!(de.contains(warpzone_protocol::features::localized("sync", "de").0));
}

fn page_as(s: &Server, path: &str, view: Option<&str>) -> String {
    let mut r = agent().get(format!("{}{path}", s.url));
    if let Some(v) = view {
        r = r.header("X-Warpzone-View", v);
    }
    r.call().unwrap().body_mut().read_to_string().unwrap()
}

#[test]
fn the_public_start_page_shows_the_library_and_hides_the_rest() {
    // 2026-12-21: a private instance's proxy marks visitors who have not signed in.
    let s = start_full("public_games = [\"demo\"]", "");
    let public = page_as(&s, "/", Some("public"));
    for text in ["One library.", "What it offers", "Recommended features", "Direct connections", r#"href="/unlock?next=/""#] {
        assert!(public.contains(text), "{text} missing");
    }
    // The feature table names the game but links nowhere behind the sign-in.
    assert!(public.contains("<td>Demo Game</td>") && !public.contains("/games/demo"), "{public}");
    for hidden in ["/#rooms", "/#launcher", "/warpzone-game\"", "/for-ai-agents", "/join/", "Browse games"] {
        assert!(!public.contains(hidden), "{hidden} is public");
    }
    // Signed in (or a server without a proxy that says so): the whole site, as before.
    for view in [Some("private"), None] {
        let full = page_as(&s, "/", view);
        assert!(full.contains("Browse games") && full.contains(r#"href="/games/demo""#) && !full.contains("/unlock"), "{view:?}");
    }
    // Warpzone says it is open source (2026-12-25), in both faces' footers and
    // nowhere else: never of the games, which decide that for themselves.
    for html in [public, page_as(&s, "/", None), page_as(&s, "/warpzone-game", None), page_as(&s, "/for-ai-agents", None)] {
        let lower = html.to_lowercase();
        assert_eq!(lower.matches("open source").count(), 1, "{html}");
        assert!(html.contains(">Warpzone is open source (MIT)</a>") && !lower.contains("open-source"), "{html}");
    }
    // A game left out of `public_games` is not in the public table.
    let none = start_full("public_games = []", "");
    let p = page_as(&none, "/?lang=de", Some("public"));
    assert!(p.contains("Noch keine Spiele aufgeführt.") && !p.contains("Demo Game"), "{p}");
}

#[test]
fn legal_page_and_footer() {
    let s = start_full("legal_email = \"contact@example.org\"", "");
    let (code, html) = page(&s, "/legal");
    assert_eq!(code, 200);
    assert!(html.contains(r#"href="mailto:contact@example.org""#), "{html}");
    for text in [
        "personal project",
        "What is stored",
        "Who can see what",
        "How to delete it",
        "How to report content",
        "Deleted after 180 days",
        "deleted player",
        "friends-only rooms",
    ] {
        assert!(html.contains(text), "{text} missing");
    }
    // It does not call the games open source (2026-12-25); the footer's line is Warpzone's own.
    assert_eq!(html.to_lowercase().matches("open source").count(), 1, "{html}");
    assert!(!html.to_lowercase().contains("open-source"));
    assert!(page(&s, "/").1.contains(r#"<a href="/legal">Legal &amp; contact</a>"#), "the footer links it");

    // Without any: the page is honest about it, and no footer link.
    let bare = start();
    let (code, html) = page(&bare, "/legal");
    assert_eq!(code, 200);
    assert!(html.contains("has not published a contact address"));
    assert!(!page(&bare, "/").1.contains("Legal &amp; contact"));

    // Your own page goes first.
    let own = start_full("legal_url = \"https://example.org/imprint\"\nlegal_email = \"contact@example.org\"", "");
    assert!(page(&own, "/").1.contains(r#"<a href="https://example.org/imprint">Legal &amp; contact</a>"#));
}

/// A guest pushes 300 KB of reliable 1100-byte frames through the relay and the
/// host echoes each one reliably (as `wz host --relay` does): everything comes
/// back, in order, although the relay's per-channel cap drops datagrams.
#[test]
fn relayed_bulk_echo() {
    let s = start();
    let mut a = client(&s, "BulkHost");
    let mut b = client(&s, "BulkGuest");
    // Forced before the UDP side exists: must still hold.
    a.force_relay(true);
    b.force_relay(true);
    wait_ready(&mut a);
    wait_ready(&mut b);
    a.host(HostOptions { max_players: 2, visibility: Visibility::Unlisted, ..Default::default() });
    let invite = wait(&mut [&mut a, &mut b], 0, 10, |e| match e {
        Event::RoomHosted { invite, .. } => Some(invite.clone()),
        _ => None,
    });
    let (room, secret) = warpzone_core::launch::parse_invite(&invite).unwrap();
    b.join(&room, None, secret.as_deref());
    let to_host = wait(&mut [&mut a, &mut b], 1, 15, |e| match e {
        Event::PeerConnected { peer, relayed } => {
            assert!(relayed, "forced relay");
            Some(*peer)
        }
        _ => None,
    });
    let frames = 300_000 / 1100 + 1;
    let frame = |i: usize| -> Vec<u8> { (0..1100).map(|k| (i * 31 + k) as u8).collect() };
    for i in 0..frames {
        assert!(b.send(to_host, 0, &frame(i), true));
    }
    let mut back = 0usize;
    let t = Instant::now();
    while back < frames {
        assert!(t.elapsed() < Duration::from_secs(30), "only {back}/{frames} frames came back");
        a.poll();
        while let Some(e) = a.next_event() {
            if let Event::PeerData { peer, channel, data, reliable: true } = e {
                assert!(a.send(peer, channel, &data, true));
            }
        }
        b.poll();
        while let Some(e) = b.next_event() {
            if let Event::PeerData { data, reliable: true, .. } = e {
                assert_eq!(data, frame(back), "frame {back} intact and in order");
                back += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let api = Api::new(&s.url, Arc::new(Identity::generate()));
    let stats: serde_json::Value = api.get_public("/stats").unwrap();
    eprintln!("300 KB echoed through the relay in {:?}; relay stats {stats}", t.elapsed());
}

/// A game that destroys its client and exits at once (`wz_destroy`, then
/// exit) must not leave its room open: the drop waits for the close, so the
/// same account can host again and again (a host has three rooms at most).
#[test]
fn dropping_the_client_closes_its_room() {
    let s = start();
    let id = Arc::new(Identity::generate());
    Api::new(&s.url, id.clone()).register("Switchy").unwrap();
    let lister = Api::new(&s.url, Arc::new(Identity::generate()));
    for round in 0..4 {
        let mut host = client_as(&s, id.clone());
        wait_ready(&mut host);
        host.host(HostOptions { max_players: 4, visibility: Visibility::Public, ..Default::default() });
        let room = wait(&mut [&mut host], 0, 10, |e| match e {
            Event::RoomHosted { room, .. } => Some(room.id.clone()),
            Event::Error { op, message, .. } if op == "host" => panic!("round {round}: {message}"),
            _ => None,
        });
        drop(host);
        let open = lister.rooms(Some("demo"), false).unwrap();
        assert!(!open.iter().any(|r| r.id == room), "round {round}: room still open after the drop");
    }
}

/// One player linked to two devices: the second device joining the first's
/// room by code must not take the host's seat over (both sat as host, each
/// waiting for an opponent) but be told why it cannot join.
#[test]
fn own_account_on_another_device_cannot_join_its_room() {
    let s = start();
    let tablet = Arc::new(Identity::generate());
    let api = Api::new(&s.url, tablet.clone());
    api.register("Twodev").unwrap();
    let phone = Arc::new(Identity::generate());
    let phone_api = Api::new(&s.url, phone.clone());
    phone_api.login().unwrap();
    phone_api.link(&api.link_code().unwrap().code).unwrap();
    let mut host = client_as(&s, tablet);
    let mut guest = client_as(&s, phone);
    wait_ready(&mut host);
    wait_ready(&mut guest);
    host.host(HostOptions { max_players: 2, entry: Entry::Code, ..Default::default() });
    let code = wait(&mut [&mut host, &mut guest], 0, 10, |e| match e {
        Event::RoomHosted { code, .. } => code.clone(),
        _ => None,
    });
    guest.join_code(&code);
    let msg = wait(&mut [&mut host, &mut guest], 1, 10, |e| match e {
        Event::Error { message, .. } => Some(message.clone()),
        Event::RoomJoined { host, .. } => panic!("joined (as host: {host})"),
        _ => None,
    });
    assert!(msg.contains("another device"), "{msg}");
    assert!(host.is_host());
}

#[test]
fn a_seat_that_picks_its_account_in_a_room_is_named_to_it() {
    let s = start();
    let mut host = client(&s, "Seathost");
    wait_ready(&mut host);
    host.host(HostOptions { max_players: 2, entry: Entry::Code, ..Default::default() });
    let room = wait(&mut [&mut host], 0, 10, |e| match e {
        Event::RoomHosted { room, .. } => Some(room.id.clone()),
        _ => None,
    });
    let home = tempfile::tempdir().unwrap();
    let accounts = warpzone_core::accounts::Accounts::at(home.path());
    let p2 = accounts.create("Seattwo").unwrap();
    accounts.register(&p2.id, &s.url).unwrap();
    // Seat 2 picks its account now, with the room up.
    host.set_local_players(vec![accounts.local_seat(&p2.id).unwrap()]);
    let viewer = Api::new(&s.url, Arc::new(Identity::generate()));
    viewer.register("Seatview").unwrap();
    let t = Instant::now();
    loop {
        host.poll();
        while let Some(e) = host.next_event() {
            assert!(!matches!(e, Event::Error { .. }), "{e:?}");
        }
        if viewer.room(&room, None).unwrap().local_players == vec!["Seattwo".to_string()] {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(10), "the room never learned the seat");
        std::thread::sleep(Duration::from_millis(20));
    }
    // And it goes again.
    host.set_local_players(Vec::new());
    let t = Instant::now();
    while !viewer.room(&room, None).unwrap().local_players.is_empty() {
        host.poll();
        assert!(t.elapsed() < Duration::from_secs(10), "the seat never left");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// 2026-12-21: with `public_games`, a beta game is there only for a request
/// with the beta key (header, cookie, or the proxy's access path), and a
/// game's own publish token publishes only that game.
#[test]
fn beta_games_are_there_only_with_the_key() {
    const KEY: &str = "beta-key-for-the-test-0123456789";
    const DEMO_TOKEN: &str = "demo-only-publish-token-0123456789";
    let keydir = tempfile::tempdir().unwrap();
    let keyfile = keydir.path().join("beta-key");
    std::fs::write(&keyfile, format!("{KEY}\n")).unwrap();
    let s = start_full(
        &format!(
            "public_games = [\"demo\"]\nbeta_key_file = \"{}\"\nbeta_path = \"/k/\"\ntrust_forwarded_for = true\ngame_publish_tokens = {{ demo = \"sha256:{}\" }}",
            keyfile.display(),
            hex_sha256(DEMO_TOKEN)
        ),
        "",
    );
    std::fs::write(s._dir.path().join("games/hush.toml"), "id = \"hush\"\nname = \"Hush Game\"\ntagline = \"in the beta\"\n").unwrap();
    let get = |path: &str, headers: &[(&str, &str)]| -> (u16, String) {
        let mut r = agent().get(format!("{}{path}", s.url));
        for (k, v) in headers {
            r = r.header(*k, *v);
        }
        let mut resp = r.call().unwrap();
        (resp.status().as_u16(), resp.body_mut().read_to_string().unwrap())
    };
    let ids = |body: &str| -> Vec<String> {
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        v.as_array().unwrap().iter().map(|g| g["id"].as_str().unwrap().to_string()).collect()
    };
    let cookie = format!("other=1; wz_beta={KEY}");
    let with_key: [&[(&str, &str)]; 3] = [&[("X-Warpzone-Beta-Key", KEY)], &[("Cookie", &cookie)], &[("X-Warpzone-View", "private")]];

    // Without the key: only the public game, everywhere.
    assert_eq!(ids(&get("/api/v1/games", &[]).1), ["demo"]);
    assert_eq!(get("/api/v1/games/hush", &[]).0, 404);
    assert_eq!(get("/api/v1/games/hush/release", &[]).0, 404);
    assert_eq!(get("/games/hush", &[]).0, 404);
    assert!(!get("/llms.txt", &[]).1.contains("Hush"));
    assert!(!get("/", &[]).1.contains("Hush Game"));
    assert!(get("/", &[]).1.contains(r#"href="/beta""#), "the footer leads to the key");
    let info: serde_json::Value = serde_json::from_str(&get("/api/v1/info", &[]).1).unwrap();
    assert_eq!((info["beta"].as_bool(), info["public_url"].as_str()), (Some(false), Some(s.url.as_str())));
    // A wrong key is no key.
    assert_eq!(ids(&get("/api/v1/games", &[("X-Warpzone-Beta-Key", "wrong-key-wrong-key-wrong")]).1), ["demo"]);

    // With it, in each of its three ways: every game.
    for h in with_key {
        assert_eq!(ids(&get("/api/v1/games", h).1), ["demo", "hush"], "{h:?}");
        assert_eq!(get("/api/v1/games/hush", h).0, 200, "{h:?}");
        assert!(get("/", h).1.contains("Hush Game"), "{h:?}");
        let info: serde_json::Value = serde_json::from_str(&get("/api/v1/info", h).1).unwrap();
        assert_eq!(info["beta"].as_bool(), Some(true), "{h:?}");
    }
    // Through the access path, links keep it; with header or cookie they do not.
    let info: serde_json::Value = serde_json::from_str(&get("/api/v1/info", with_key[2]).1).unwrap();
    assert_eq!(info["public_url"].as_str().unwrap(), format!("{}/k/{KEY}", s.url));
    let info: serde_json::Value = serde_json::from_str(&get("/api/v1/info", with_key[0]).1).unwrap();
    assert_eq!(info["public_url"].as_str().unwrap(), s.url);
    // The proxy's word counts only with trust_forwarded_for.
    let untrusting = start_full(&format!("public_games = [\"demo\"]\nbeta_key_file = \"{}\"", keyfile.display()), "");
    let mut r = agent().get(format!("{}/api/v1/games", untrusting.url)).header("X-Warpzone-View", "private").call().unwrap();
    assert_eq!(ids(&r.body_mut().read_to_string().unwrap()), ["demo"]);

    // The website's key page.
    let (code, html) = get("/beta", &[]);
    assert!(code == 200 && html.contains(r#"id="beta-form""#) && html.contains("X-Warpzone-Beta-Key"), "{html}");
    assert!(get("/beta", with_key[1]).1.contains(r#"id="beta-leave""#));

    // demo's own token publishes demo, and nothing else.
    let put = |game: &str, token: &str| -> u16 {
        agent()
            .put(format!("{}/api/v1/publish/{game}/descriptor", s.url))
            .header("Authorization", format!("Bearer {token}"))
            .send(format!("id = \"{game}\"\nname = \"N\"\ntagline = \"t\"\n[install]\nhosted = true\n"))
            .unwrap()
            .status()
            .as_u16()
    };
    // Past the token (what is left is the descriptor check of this test's bare one).
    assert!(![401, 404].contains(&put("demo", DEMO_TOKEN)));
    assert_eq!(put("hush", DEMO_TOKEN), 401);
    assert_eq!(put("demo", "another-token-another-token-0000"), 401);
}

fn hex_sha256(s: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn rules_numbers_let_neighbouring_versions_play() {
    let s = start();
    let (host, same, other, old) =
        (Http::registered(&s, "RulesHost"), Http::registered(&s, "SameRules"), Http::registered(&s, "OtherRules"), Http::registered(&s, "NoRules"));
    let anon = Http::anonymous(&s);
    let created = host.host(serde_json::json!({ "game": "demo", "game_version": "1.0.3", "rules": "7", "max_players": 4 }));
    let id = created["room"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["room"]["rules"], "7");
    assert_eq!(host.post("/rooms", serde_json::json!({ "game": "demo", "game_version": "1", "rules": "no spaces", "max_players": 4 })).0, 400);

    // The list keeps the rooms a build can play in: rules decide when both have one.
    let listed = |q: &str| anon.get(&format!("/rooms?{q}")).1.as_array().unwrap().len();
    assert_eq!(listed("version=1.0.9&rules=7"), 1);
    assert_eq!(listed("version=1.0.3&rules=8"), 0);
    assert_eq!(listed("version=1.0.3"), 1, "no rules number: the exact version");
    assert_eq!(listed("version=1.0.4"), 0);
    assert_eq!(listed("rules=7"), 1);
    assert_eq!(listed(""), 1);

    // Joining with other rules is refused; without any, nothing is checked (old builds).
    assert_eq!(other.post(&format!("/rooms/{id}/join"), serde_json::json!({ "rules": "8" })).0, 409);
    let (code, j) = same.post(&format!("/rooms/{id}/join"), serde_json::json!({ "rules": "7" }));
    assert_eq!((code, j["status"].as_str()), (200, Some("joined")), "{j}");
    let (code, j) = old.post(&format!("/rooms/{id}/join"), serde_json::json!({}));
    assert_eq!((code, j["status"].as_str()), (200, Some("joined")), "{j}");
}

#[test]
fn the_ladder_matches_by_rules_number() {
    let s = start();
    let mut p1 = client(&s, "RulesOne");
    // A neighbouring release with the same rules number.
    let id2 = Arc::new(Identity::generate());
    Api::new(&s.url, id2.clone()).register("RulesTwo").unwrap();
    let mut cfg = Config::new("demo", "1.0.1");
    cfg.server = s.url.clone();
    cfg.identity = Some(id2);
    let mut p2 = Client::new(cfg).unwrap();
    p1.set_rules(Some("3"));
    p2.set_rules(Some("3"));
    wait_ready(&mut p1);
    wait_ready(&mut p2);
    p1.queue("1v1", "stock");
    p2.queue("1v1", "stock");
    let room = wait(&mut [&mut p1, &mut p2], 0, 15, |e| match e {
        Event::RoomJoined { room, .. } => Some(room.clone()),
        _ => None,
    });
    assert_eq!(room.rules.as_deref(), Some("3"));
    assert!(room.ranked);
}

#[test]
fn a_build_lists_several_rules_numbers_and_the_host_changes_the_rooms() {
    let s = start();
    let (host, guest, typist, other) =
        (Http::registered(&s, "ListHost"), Http::registered(&s, "ListGuest"), Http::registered(&s, "CodeTypist"), Http::registered(&s, "OldBuild"));
    let anon = Http::anonymous(&s);
    let created = host.host(serde_json::json!({ "game": "demo", "game_version": "2.0.0", "rules": "s2", "max_players": 4, "entry": "code" }));
    let id = created["room"]["id"].as_str().unwrap().to_string();
    let code = created["code"].as_str().unwrap().to_string();

    // The list: a room plays with every build whose list has its number.
    let listed = |q: &str| anon.get(&format!("/rooms?{q}")).1.as_array().unwrap().len();
    assert_eq!(listed("version=1.9.0&rules=s1,s2,w"), 1);
    assert_eq!(listed("rules=s1,s2"), 1);
    assert_eq!(listed("version=2.0.0&rules=s1,w"), 0);

    // A guest whose build does not list it learns what the room plays.
    let (st, e) = other.post("/join", serde_json::json!({ "code": code, "rules": ["s1", "w"] }));
    assert_eq!((st, e["error"].as_str(), e["rules"].as_str(), e["game_version"].as_str()), (409, Some("conflict"), Some("s2"), Some("2.0.0")), "{e}");
    let (st, j) = guest.post(&format!("/rooms/{id}/join"), serde_json::json!({ "code": code, "rules": ["s1", "s2", "w"] }));
    assert_eq!((st, j["status"].as_str()), (200, Some("joined")), "{j}");
    // A single string still works (clients before the lists).
    let (st, j) = other.post("/join", serde_json::json!({ "code": code, "rules": "s2" }));
    assert_eq!((st, j["status"].as_str()), (200, Some("joined")), "{j}");
    assert_eq!(host.post(&format!("/rooms/{id}/leave"), serde_json::json!({})).0 / 100, 2);

    // The host picks another game in the lobby: the room's number follows.
    let created = host.host(serde_json::json!({ "game": "demo", "game_version": "2.0.0", "rules": "s2", "max_players": 4, "entry": "code" }));
    let (id, code) = (created["room"]["id"].as_str().unwrap().to_string(), created["code"].as_str().unwrap().to_string());
    let (st, info) = host.post(&format!("/rooms/{id}/heartbeat"), serde_json::json!({ "rules": "w" }));
    assert_eq!((st, info["rules"].as_str()), (200, Some("w")), "{info}");
    assert_eq!(host.post(&format!("/rooms/{id}/heartbeat"), serde_json::json!({ "rules": "no spaces" })).0, 400);
    assert_eq!(host.post(&format!("/rooms/{id}/heartbeat"), serde_json::json!({ "metadata": {} })).1["rules"], "w", "left out: unchanged");
    // Typing a code without knowing the game: no rules, nothing is checked.
    let (st, j) = typist.post("/join", serde_json::json!({ "code": code }));
    assert_eq!((st, j["status"].as_str(), j["room"]["rules"].as_str()), (200, Some("joined"), Some("w")), "{j}");
}

#[test]
fn a_refused_join_tells_the_game_which_rules_the_room_plays() {
    let s = start();
    let mut host = client(&s, "EvHost");
    host.set_rules(["a", "b"]);
    assert_eq!(host.playing_rules(), Some("a"));
    host.select_rules("b");
    wait_ready(&mut host);
    host.host(warpzone_core::client::HostOptions { max_players: 4, entry: warpzone_protocol::api::Entry::Code, ..Default::default() });
    let code = wait(&mut [&mut host], 0, 15, |e| match e {
        Event::RoomHosted { code, .. } => code.clone(),
        _ => None,
    });
    let mut guest = client(&s, "EvGuest");
    guest.set_rules(["a", "c"]);
    wait_ready(&mut guest);
    guest.join_code(&code);
    let (rules, version) = wait(&mut [&mut guest], 0, 15, |e| match e {
        Event::OtherRules { rules, game_version } => Some((rules.clone(), game_version.clone())),
        _ => None,
    });
    assert_eq!((rules.as_str(), version.as_str()), ("b", "1.0.0"));
}

#[test]
fn links_to_watch_and_to_open_a_replay() {
    let s = start();
    let (code, join) = page(&s, "/join/ab12cd");
    assert_eq!(code, 200);
    assert!(join.contains("href=\"warpzone://join/ab12cd\"") && !join.contains("as=spectator"), "{join}");
    let (code, watch) = page(&s, "/join/ab12cd?as=spectator");
    assert_eq!(code, 200);
    assert!(watch.contains("href=\"warpzone://join/ab12cd?as=spectator\""), "{watch}");
    assert!(watch.contains("Watch in the Warpzone launcher"));
    let id = "0123456789abcdef0123456789abcdef";
    let (code, replay) = page(&s, &format!("/replay/{id}"));
    assert_eq!(code, 200);
    assert!(replay.contains(&format!("href=\"warpzone://replay/{id}\"")) && replay.contains(&format!("/api/v1/replays/{id}/file")), "{replay}");
    assert_eq!(
        agent().get(format!("{}/replay/not-an-id", s.url)).call().map(|r| r.status().as_u16()).unwrap_or_else(|e| match e {
            ureq::Error::StatusCode(c) => c,
            _ => 0,
        }),
        404
    );
    let features = Http::anonymous(&s).get("/info").1["features"].clone();
    for f in ["achievement_leaders", "replay_details", "ladder_trend", "spectator_links", "replay_links"] {
        assert!(features.as_array().unwrap().iter().any(|x| x == f), "{f} in {features}");
    }
}

fn drain(c: &mut Client) -> Vec<Event> {
    c.poll();
    std::iter::from_fn(|| c.next_event()).collect()
}

/// Everything client `i` receives on `channel` (reliable) until it has `n`;
/// nobody but `gone` may leave meanwhile.
fn collect(clients: &mut [&mut Client], i: usize, channel: u8, n: usize, gone: Option<i64>) -> Vec<u32> {
    let mut got = Vec::new();
    while got.len() < n {
        got.push(wait(clients, i, 10, |e| match e {
            Event::PeerData { channel: ch, data, reliable: true, .. } if *ch == channel => Some(u32::from_be_bytes(data[..4].try_into().unwrap())),
            Event::PeerLeft { account, .. } if Some(*account) == gone => None,
            Event::PeerLeft { .. } | Event::SpectatorLeft { .. } | Event::RoomClosed { .. } | Event::Kicked { .. } => panic!("{e:?}"),
            _ => None,
        }));
    }
    got
}

/// A game busy on its main thread (a large match opening) does not poll for
/// longer than the peer timeout (15 s) or the server's heartbeat timeout
/// (45 s): it stays in the room, as player, spectator and host, and nothing
/// sent meanwhile is lost. Only past its hang limit does it count as gone.
#[test]
fn a_game_that_does_not_poll_stays_in_the_room() {
    let s = start();
    let mut host = client(&s, "Busyhost");
    let mut guest = client(&s, "Busyguest");
    let mut hung = client(&s, "Hungguest");
    let mut watcher = client(&s, "Busywatcher");
    for c in [&mut host, &mut guest, &mut hung, &mut watcher] {
        wait_ready(c);
    }
    host.host(HostOptions { max_players: 4, visibility: Visibility::Public, spectators: Spectators::Everyone, ..Default::default() });
    let room = wait(&mut [&mut host], 0, 10, |e| match e {
        Event::RoomHosted { room, .. } => Some(room.id.clone()),
        _ => None,
    });
    guest.join(&room, None, None);
    hung.join(&room, None, None);
    watcher.join_spectator(&room, None, None);
    hung.set_hang_limit(Duration::from_secs(2));
    let (mut players, mut spectator) = (Vec::new(), None);
    wait(&mut [&mut host, &mut guest, &mut hung, &mut watcher], 0, 15, |e| {
        match e {
            Event::PeerConnected { peer, .. } => players.push(*peer),
            Event::SpectatorConnected { peer, .. } => spectator = Some(*peer),
            _ => {}
        }
        (players.len() == 2 && spectator.is_some()).then_some(())
    });
    let spectator = spectator.unwrap();
    let to_host = wait(&mut [&mut host, &mut guest], 1, 10, |e| match e {
        Event::PeerConnected { peer, .. } => Some(*peer),
        _ => None,
    });
    wait(&mut [&mut host, &mut watcher], 1, 10, |e| matches!(e, Event::PeerConnected { .. }).then_some(()));
    for c in [&mut guest, &mut hung, &mut watcher] {
        drain(c);
    }
    let hung_account = hung.account().map(|a| a.id);

    // Players and the spectator stop polling for 20 s; the host polls and
    // sends. Only the one past its hang limit leaves.
    let t = Instant::now();
    let mut sent = 0u32;
    let mut left = Vec::new();
    while t.elapsed() < Duration::from_secs(20) {
        for e in drain(&mut host) {
            match e {
                Event::PeerLeft { account, .. } | Event::SpectatorLeft { account, .. } => left.push(Some(account)),
                _ => {}
            }
        }
        if sent < 200 && t.elapsed() > Duration::from_millis(100 * sent as u64) {
            for p in players.iter().chain([&spectator]) {
                host.send(*p, 3, &sent.to_be_bytes(), true);
            }
            sent += 1;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    assert_eq!(left, vec![hung_account], "only the hung guest left");
    drop(hung);
    let all: Vec<u32> = (0..sent).collect();
    assert_eq!(collect(&mut [&mut guest], 0, 3, sent as usize, hung_account), all, "the player got everything");
    assert_eq!(collect(&mut [&mut watcher], 0, 3, sent as usize, hung_account), all, "the spectator got everything");

    // Now the host stops polling for 50 s, past the server's 45 s; the guest
    // polls and sends.
    let t = Instant::now();
    let mut sent = 0u32;
    while t.elapsed() < Duration::from_secs(50) {
        for c in [&mut guest, &mut watcher] {
            for e in drain(c) {
                // The hung guest's leaving reaches the others now.
                if matches!(e, Event::PeerLeft { account, .. } if Some(account) == hung_account) {
                    continue;
                }
                assert!(!matches!(e, Event::PeerLeft { .. } | Event::RoomClosed { .. } | Event::Kicked { .. } | Event::Error { .. }), "{e:?}");
            }
        }
        if sent < 400 && t.elapsed() > Duration::from_millis(100 * sent as u64) {
            guest.send(to_host, 4, &sent.to_be_bytes(), true);
            sent += 1;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    let got = collect(&mut [&mut host], 0, 4, sent as usize, hung_account);
    assert_eq!(got, (0..sent).collect::<Vec<u32>>(), "the host got everything");
    for e in drain(&mut host) {
        if matches!(e, Event::PeerLeft { account, .. } if Some(account) == hung_account) {
            continue;
        }
        assert!(!matches!(e, Event::PeerLeft { .. } | Event::RoomClosed { .. } | Event::Error { .. }), "{e:?}");
    }
    assert_eq!(host.room_id(), Some(room.as_str()));
    let api = Api::new(&s.url, Arc::new(Identity::generate()));
    assert!(api.rooms(Some("demo"), false).unwrap().iter().any(|r| r.id == room), "the server kept the room");
}
