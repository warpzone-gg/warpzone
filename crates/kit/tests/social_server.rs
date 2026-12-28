//! The client side against the real server binary over loopback: every new
//! `Api` route, the achievements journal, replays with their names stripped, and a
//! spectator watching a host through `Client`, the relay and the feed.
//!
//! `cargo test --workspace` builds `warpzone-server`. On its own this test may
//! find no binary: then it says so and passes.

use std::net::{TcpListener, UdpSocket};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};
use warpzone_core::accounts::{Accounts, PRIMARY};
use warpzone_core::achievements::Store;
use warpzone_core::api::Api;
use warpzone_core::client::{Client, Config, Event, HostOptions, SPECTATOR_CHANNEL};
use warpzone_core::identity::Identity;
use warpzone_kit::replay::{ReplayGame, ReplayOptions, ReplayReader, ReplayWriter, SeatInput, seats_for_header, stats_schema};
use warpzone_kit::seats::{Control, JoinSeat, SeatCommand, Seats, SeatsConfig};
use warpzone_kit::spectate::{SpectatorFeed, SpectatorReceiver};
use warpzone_protocol::api::*;
use warpzone_protocol::replay::ReplayHeader;

const GAME: &str = r#"
id = "demo"
name = "Demo Game"
tagline = "A test game"
tier = 3
[rooms]
max_players = 16
[provenance]
method = "observation"
url = "https://example.org/demo/PROVENANCE.md"
licence = "MIT"
[[achievements]]
id = "first-win"
name = { en = "First" }
description = { en = "Win once" }
[[achievements]]
id = "ten-wins"
name = { en = "Ten" }
description = { en = "Win ten times" }
"#;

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

/// `target/debug/deps/this-test` → `target/debug/warpzone-server`.
fn server_binary() -> Option<std::path::PathBuf> {
    let name = format!("warpzone-server{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.parent()?.join(name);
    p.is_file().then_some(p)
}

fn start() -> Option<Server> {
    let Some(bin) = server_binary() else {
        eprintln!("no warpzone-server binary next to this test: skipped");
        return None;
    };
    let dir = tempfile::tempdir().unwrap();
    let http = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::create_dir_all(dir.path().join("games")).unwrap();
    std::fs::write(dir.path().join("games/demo.toml"), GAME).unwrap();
    std::fs::write(dir.path().join("staff.toml"), "").unwrap();
    let url = format!("http://127.0.0.1:{http}");
    std::fs::write(
        dir.path().join("server.toml"),
        format!(
            "public_url = \"{url}\"\nhttp_listen = \"127.0.0.1:{http}\"\nudp_listen = \"127.0.0.1:{udp}\"\ndata_dir = \"data\"\ngames_dir = \"games\"\nstaff_file = \"staff.toml\"\n[limits]\nregistrations_per_ip_per_day = 100\nlogins_per_ip_per_minute = 1000\ncode_guesses_per_ip_per_minute = 100\n"
        ),
    )
    .unwrap();
    let mut child = Command::new(bin).arg("--config").arg(dir.path().join("server.toml")).env("WARPZONE_LOG", "warn").spawn().unwrap();
    let t = Instant::now();
    while std::net::TcpStream::connect(format!("127.0.0.1:{http}")).is_err() {
        if t.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            panic!("server did not start");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Some(Server { child, url, _dir: dir })
}

fn account(s: &Server, name: &str) -> Api {
    let api = Api::new(&s.url, Arc::new(Identity::generate()));
    api.register(name).unwrap();
    api
}

#[test]
fn friends_presence_and_blocks() {
    let Some(s) = start() else { return };
    let (ann, bob, cid) = (account(&s, "Ann"), account(&s, "Bob"), account(&s, "Cid"));

    // By name.
    let sent = ann.friend_request("Bob").unwrap();
    assert_eq!(sent.status, "sent");
    let id = sent.id.unwrap();
    let list = bob.friends().unwrap();
    assert_eq!(list.incoming[0].username, "Ann");
    // The account's age, as in the profile, so a game needs no extra call.
    let (ann_created, bob_created) = (bob.profile("Ann").unwrap().created, ann.profile("Bob").unwrap().created);
    assert!(ann_created > 0);
    assert_eq!(list.incoming[0].account_created, ann_created);
    let out = ann.friends().unwrap().outgoing[0].clone();
    assert_eq!((out.username.as_str(), out.account_created), ("Bob", bob_created));
    bob.answer_friend_request(id, true).unwrap();
    let f = ann.friends().unwrap().friends[0].clone();
    assert_eq!((f.username.as_str(), f.account_created), ("Bob", bob_created));

    // By code, which can be replaced.
    let code = cid.friend_code().unwrap().code;
    assert_eq!(cid.friend_code().unwrap().code, code);
    let new = cid.rotate_friend_code().unwrap().code;
    assert_ne!(new, code);
    assert_eq!(ann.friend_request_by_code(&code).unwrap_err().code(), "not_found");
    let id = ann.friend_request_by_code(&new).unwrap().id.unwrap();
    cid.answer_friend_request(id, false).unwrap();
    assert!(ann.friends().unwrap().outgoing.is_empty());

    // Presence: visible to friends, and the setting holds.
    bob.events(0, 0).unwrap();
    bob.set_presence(&PresenceUpdate { appear_offline: None, away: None, game: Some("demo".into()) }).unwrap();
    let f = ann.friends().unwrap().friends[0].clone();
    assert!(f.online && !f.away);
    assert_eq!(f.game.as_deref(), Some("demo"));
    bob.set_presence(&PresenceUpdate { appear_offline: None, away: Some(true), game: Some("demo".into()) }).unwrap();
    assert!(ann.friends().unwrap().friends[0].away);
    assert!(bob.friends().unwrap().away);
    bob.set_presence(&PresenceUpdate { appear_offline: Some(true), away: None, game: Some("demo".into()) }).unwrap();
    assert!(!ann.friends().unwrap().friends[0].online);
    assert!(bob.friends().unwrap().appear_offline);

    // Blocking ends the friendship; unblocking does not bring it back.
    ann.block("Bob").unwrap();
    assert!(ann.friends().unwrap().friends.is_empty());
    assert_eq!(ann.friends().unwrap().blocks[0].username, "Bob");
    ann.unblock("Bob").unwrap();
    assert!(ann.friends().unwrap().blocks.is_empty());
    let id = ann.friend_request("Bob").unwrap().id.unwrap();
    bob.answer_friend_request(id, true).unwrap();
    ann.remove_friend("Bob").unwrap();
    assert!(ann.friends().unwrap().friends.is_empty());
}

#[test]
fn friends_only_rooms_come_with_a_login() {
    let Some(s) = start() else { return };
    let (ann, bob, cid) = (account(&s, "Ann"), account(&s, "Bob"), account(&s, "Cid"));
    let id = ann.friend_request("Bob").unwrap().id.unwrap();
    bob.answer_friend_request(id, true).unwrap();
    let room = CreateRoom { game: "demo".into(), game_version: "1".into(), max_players: 4, visibility: Visibility::Friends, ..Default::default() };
    let created = ann.create_room(&room).unwrap();
    let listed = |api: &Api| api.rooms_with_friends(Some("demo"), false).unwrap().iter().any(|r| r.id == created.room.id);
    assert!(listed(&bob) && listed(&ann));
    assert!(!listed(&cid));
    assert!(!bob.rooms(Some("demo"), false).unwrap().iter().any(|r| r.id == created.room.id), "only when asked for");
    // A device without a username has no friends to ask about.
    let anon = Api::new(&s.url, Arc::new(Identity::generate()));
    assert_eq!(anon.rooms_with_friends(Some("demo"), false).unwrap_err().code(), "needs_account");
    assert!(anon.rooms(Some("demo"), false).is_ok());
}

#[test]
fn achievements_wait_offline_and_arrive() {
    let Some(s) = start() else { return };
    let home = tempfile::tempdir().unwrap();
    let accounts = Accounts::at(home.path());
    let dead = "http://127.0.0.1:9";
    let store = Store::open(&accounts, PRIMARY, "demo").unwrap();
    store.unlock_at("first-win", 1_000_000).unwrap();
    store.unlock("not-in-the-descriptor").unwrap();
    assert!(store.flush(&accounts.api(PRIMARY, dead).unwrap()).unwrap().offline);
    assert_eq!(store.queued().unwrap(), 2);

    // No username yet: everything stays.
    let api = accounts.api(PRIMARY, &s.url).unwrap();
    let r = store.flush(&api).unwrap();
    assert_eq!(r.remaining, 2, "{r:?}");
    api.register("Ann").unwrap();

    let r = store.flush(&api).unwrap();
    assert_eq!((r.pushed, r.rejected.len(), r.remaining), (1, 1, 1), "{r:?}");
    let got = api.achievements("Ann", Some("demo")).unwrap();
    assert_eq!(got.achievements.len(), 1);
    assert_eq!(got.achievements[0].id, "first-win");
    assert_eq!(got.achievements[0].unlocked, 1_000_000, "the time it was earned");
    // Public, without a login.
    let anon = Api::new(&s.url, Arc::new(Identity::generate()));
    assert_eq!(anon.achievements("Ann", None).unwrap().achievements.len(), 1);

    // What the launcher does sends the rest of an account's journals.
    let other = Store::open(&accounts, PRIMARY, "demo").unwrap();
    other.unlock("ten-wins").unwrap();
    let out = warpzone_core::sync::flush_all(&accounts, &s.url);
    assert!(out.iter().any(|o| o.game == "demo" && o.result.as_ref().is_ok_and(|r| r.pushed == 1)), "{}", out.len());
    assert_eq!(anon.achievements("Ann", None).unwrap().achievements.len(), 2);
}

/// A game small enough to read: a counter per seat.
#[derive(Default)]
struct Counter {
    seats: [u64; 2],
    tick: u64,
}

impl ReplayGame for Counter {
    fn snapshot(&self) -> Vec<u8> {
        [self.seats[0], self.seats[1], self.tick].iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn restore(&mut self, s: &[u8]) -> warpzone_kit::Result<()> {
        let w = |i: usize| u64::from_le_bytes(s[i * 8..i * 8 + 8].try_into().unwrap());
        (self.seats, self.tick) = ([w(0), w(1)], w(2));
        Ok(())
    }

    fn step(&mut self, _tick: u64, inputs: &[SeatInput<'_>]) {
        for i in inputs {
            self.seats[i.seat as usize] = self.seats[i.seat as usize].wrapping_mul(33) + i.data[0] as u64;
        }
        self.tick += 1;
    }

    fn checksum(&self) -> u64 {
        self.seats[0] ^ self.seats[1].rotate_left(17) ^ self.tick
    }
}

fn seats() -> Seats {
    let mut s = Seats::new(SeatsConfig::default());
    s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
    s.apply(SeatCommand::AddSeat { control: Control::Ai { level: 1 } }).unwrap();
    s.apply(SeatCommand::Join { machine: 0, slot: 0, account: Some("primary".into()), name: "Ann".into(), seat: JoinSeat::Seat(0) }).unwrap();
    s.drain_events();
    s
}

fn header(id: i64, seats: &Seats) -> ReplayHeader {
    let (seat_list, participants) = seats_for_header(seats.state(), |p| (p.account.as_deref() == Some("primary")).then_some(id));
    ReplayHeader {
        game: "demo".into(),
        game_version: "1.0".into(),
        build: "b1".into(),
        tick_rate: 10,
        started: 1_800_000_000,
        seats: seat_list,
        participants,
        stats: stats_schema(&["score"]),
        ..Default::default()
    }
}

#[test]
fn replays_go_up_without_names_and_come_back() {
    let Some(s) = start() else { return };
    let (ann, bob) = (account(&s, "Ann"), account(&s, "Bob"));
    let me = ann.account().unwrap().id;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("match.wzreplay");
    let (mut game, st) = (Counter::default(), seats());
    let mut w = ReplayWriter::create(&path, header(me, &st), ReplayOptions::default(), &game, Some(st.state())).unwrap();
    for t in 0..35u64 {
        w.input(0, &[t as u8]).unwrap();
        game.step(t, &[SeatInput { seat: 0, data: &[t as u8] }]);
        w.end_tick(&game, Some(st.state())).unwrap();
    }
    let finished = w.finish().unwrap();
    assert_eq!(ReplayReader::open(&path).unwrap().header().participants[0].name.as_deref(), Some("Ann"), "the local file has them");

    let info = ann.upload_replay("demo", &path, finished.duration_ticks).unwrap();
    assert_eq!(info.duration_ticks, 35);
    assert_eq!(info.players[0].name, "Ann");
    assert_eq!(info.players[0].account, Some(me));
    assert_eq!(ann.replays("demo", None, None).unwrap().len(), 1);
    assert!(bob.replays("demo", None, None).unwrap().is_empty(), "not bob's");
    assert_eq!(ann.replay(&info.id, None).unwrap().id, info.id);
    assert_eq!(bob.replay(&info.id, None).unwrap_err().code(), "not_found");

    // What comes back plays, and has no names in it.
    let back = dir.path().join("back.wzreplay");
    let size = ann.download_replay(&info.id, None, &back).unwrap();
    assert_eq!(size, info.size);
    let r = ReplayReader::open(&back).unwrap();
    assert!(r.header().participants.is_empty());
    let mut p = warpzone_kit::replay::ReplayPlayer::new(r).unwrap();
    let mut watched = Counter::default();
    p.seek(&mut watched, 35).unwrap();
    assert_eq!(watched.checksum(), game.checksum());
    assert!(p.desyncs().is_empty());

    // A link works for anybody, until it is revoked.
    let anon = Api::new(&s.url, Arc::new(Identity::generate()));
    assert_eq!(anon.download_replay(&info.id, None, &dir.path().join("x")).unwrap_err().code(), "not_found");
    let token = ann.share_replay(&info.id).unwrap().token.unwrap();
    assert_eq!(anon.replay(&info.id, Some(&token)).unwrap().id, info.id);
    assert_eq!(anon.download_replay(&info.id, Some(&token), &dir.path().join("y")).unwrap(), size);
    ann.unshare_replay(&info.id).unwrap();
    assert_eq!(anon.replay(&info.id, Some(&token)).unwrap_err().code(), "not_found");

    // The uploader can delete it; another player cannot.
    assert_eq!(bob.delete_replay(&info.id).unwrap_err().code(), "not_found");
    ann.delete_replay(&info.id).unwrap();
    assert!(ann.replays("demo", None, None).unwrap().is_empty());
}

fn client(s: &Server, name: &str) -> Client {
    let mut cfg = Config::new("demo", "1");
    cfg.server = s.url.clone();
    cfg.identity = Some(Arc::new(Identity::generate()));
    let c = Client::new(cfg).unwrap();
    c.register(name);
    c
}

fn wait_for(c: &mut Client, what: &str, mut seen: impl FnMut(&Event) -> bool) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) {
        c.poll();
        while let Some(e) = c.next_event() {
            if let Event::Error { op, message, .. } = &e {
                panic!("{op}: {message}");
            }
            if seen(&e) {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no {what}");
}

/// The whole way: a host records, a guest plays, a spectator joins, the stream goes
/// over a real peer channel and arrives delayed, and the guest hears nothing of it.
#[test]
fn a_spectator_watches_through_the_real_stack() {
    let Some(s) = start() else { return };
    let (mut host, mut guest, mut watcher) = (client(&s, "Hana"), client(&s, "Gil"), client(&s, "Wes"));
    wait_for(&mut host, "registration", |e| matches!(e, Event::Registered(_)));
    wait_for(&mut guest, "registration", |e| matches!(e, Event::Registered(_)));
    wait_for(&mut watcher, "registration", |e| matches!(e, Event::Registered(_)));
    let t = Instant::now();
    while host.net_candidates().is_empty() || guest.net_candidates().is_empty() || watcher.net_candidates().is_empty() {
        host.poll();
        guest.poll();
        watcher.poll();
        assert!(t.elapsed() < Duration::from_secs(10), "no candidates");
        std::thread::sleep(Duration::from_millis(5));
    }
    host.host(HostOptions { max_players: 4, spectators: Spectators::Everyone, spectator_delay_s: 2, ..Default::default() });
    let mut room = String::new();
    let mut delay = 0;
    wait_for(&mut host, "room", |e| {
        if let Event::RoomJoined { room: r, .. } = e {
            room = r.id.clone();
            delay = r.spectator_delay_s;
            return true;
        }
        false
    });
    assert_eq!(delay, 2);
    guest.join(&room, None, None);
    wait_for(&mut guest, "join", |e| matches!(e, Event::RoomJoined { .. }));
    watcher.join_spectator(&room, None, None);
    wait_for(&mut watcher, "spectator join", |e| matches!(e, Event::RoomJoined { .. }));
    assert!(watcher.is_spectating() && !guest.is_spectating());

    let (mut game, st) = (Counter::default(), seats());
    let opts = ReplayOptions { keyframe_ticks: 20, checksum_ticks: 5, flush_ticks: 5, stream: true };
    let mut w = ReplayWriter::start(Vec::new(), header(host.account().unwrap().id, &st), opts, &game, Some(st.state())).unwrap();
    let mut feed = SpectatorFeed::new(w.header(), delay);
    let mut sums = vec![game.checksum()];
    let mut rx = SpectatorReceiver::new();
    let mut watched = Counter::default();
    // The game hears its spectators on one channel it opted into, never on others.
    host.accept_spectator_data(&[250]);
    let mut camera_got = 0u32;
    let (mut players_seen, mut spectators_seen, mut guest_got) = (0, 0, 0u32);
    let started = Instant::now();
    while rx.tick().is_none_or(|t| t < 60) {
        assert!(started.elapsed() < Duration::from_secs(30), "the stream did not arrive: {:?}", rx.tick());
        // The game runs at whatever pace, and broadcasts to its players.
        if w.tick() < 400 {
            let t = w.tick();
            let d = [t as u8];
            w.input(0, &d).unwrap();
            game.step(t, &[SeatInput { seat: 0, data: &d }]);
            w.end_tick(&game, Some(st.state())).unwrap();
            sums.push(game.checksum());
            host.broadcast(0, &d, true);
        }
        feed.push(w.take_stream());
        feed.pump(w.tick(), &mut host);
        host.poll();
        while let Some(e) = host.next_event() {
            feed.on_event(&e);
            match e {
                Event::PeerJoined { .. } => players_seen += 1,
                Event::SpectatorJoined { .. } => spectators_seen += 1,
                Event::PeerData { peer, channel, data, .. } => {
                    assert_ne!(data, b"let me in", "a spectator reached the game");
                    if data == b"camera" {
                        assert_eq!(channel, 250);
                        assert!(host.is_spectator(peer));
                        camera_got += 1;
                    }
                }
                Event::Error { op, message, .. } => panic!("{op}: {message}"),
                _ => {}
            }
        }
        guest.poll();
        while let Some(e) = guest.next_event() {
            if let Event::PeerData { channel, .. } = e {
                assert_eq!(channel, 0, "the guest never sees the stream");
                guest_got += 1;
            }
        }
        watcher.poll();
        while let Some(e) = watcher.next_event() {
            if let Event::PeerData { channel, data, .. } = e {
                assert_eq!(channel, SPECTATOR_CHANNEL, "the spectator only gets the stream: not the game's broadcast");
                rx.receive(&data).unwrap();
            }
        }
        // Nothing a spectator sends reaches the host's game.
        for p in watcher.peers() {
            watcher.send(p, 0, b"let me in", true);
            watcher.send(p, 250, b"camera", true);
        }
        rx.advance(&mut watched, 10).unwrap();
        if let Some(t) = rx.tick() {
            assert!(t + 20 <= w.tick(), "at tick {t} with the game at {}", w.tick());
            assert_eq!(watched.checksum(), sums[t as usize]);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!((players_seen, spectators_seen), (1, 1));
    assert!(guest_got > 0);
    assert!(camera_got > 0, "the spectator's data on the accepted channel never arrived");
    assert!(rx.desyncs().is_empty());
    assert_eq!(host.peers().len(), 1);
    assert_eq!(host.spectators().len(), 1);
    assert!(host.peer_backlog(host.spectators()[0]).is_some());
    let room_info = host.api().room(&room, None).unwrap();
    assert_eq!((room_info.players, room_info.spectator_count), (2, 1));
}
