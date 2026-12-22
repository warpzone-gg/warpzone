//! LAN play without a server: two sessions whose server cannot be reached find
//! each other's room and connect directly (docs/protocol.md, "LAN rooms").

use std::sync::Arc;
use std::time::{Duration, Instant};
use warpzone_core::client::{Client, Config, Event, HostOptions};
use warpzone_core::identity::Identity;
use warpzone_protocol::api::{Entry, Visibility};

fn offline(game: &str) -> Client {
    let mut cfg = Config::new(game, "1.0");
    // Nothing listens on the discard port: every request fails with a network error.
    cfg.server = "http://127.0.0.1:9".into();
    cfg.identity = Some(Arc::new(Identity::generate()));
    Client::new(cfg).unwrap()
}

/// Poll both until `f` returns something (or panic after `secs`).
fn until<T>(a: &mut Client, b: &mut Client, secs: u64, log: &mut Vec<String>, mut f: impl FnMut(&Event, bool) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for (c, is_a) in [(&mut *a, true), (&mut *b, false)] {
            c.poll();
            while let Some(e) = c.next_event() {
                log.push(format!("{}: {e:?}", if is_a { "host" } else { "guest" }));
                if let Some(t) = f(&e, is_a) {
                    return t;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out; events:\n{}", log.join("\n"));
}

fn wait_offline(a: &mut Client, b: &mut Client, log: &mut Vec<String>) {
    let mut n = 0;
    until(a, b, 20, log, |e, _| {
        if matches!(e, Event::Error { op, .. } if op == "login") {
            n += 1;
        }
        (n == 2).then_some(())
    });
    assert!(a.is_offline() && b.is_offline());
    assert!(a.account().is_some_and(|x| x.id < 0), "a stand-in account without a server");
}

fn connect_and_talk(host: &mut Client, guest: &mut Client, log: &mut Vec<String>) {
    let mut connected = (false, false);
    until(host, guest, 15, log, |e, is_host| {
        if let Event::PeerConnected { relayed, .. } = e {
            assert!(!relayed);
            if is_host { connected.0 = true } else { connected.1 = true }
        }
        (connected == (true, true)).then_some(())
    });
    let to_host = guest.peers()[0];
    assert!(guest.send(to_host, 3, b"hello host", true));
    let got = until(host, guest, 10, log, |e, is_host| match e {
        Event::PeerData { data, channel: 3, .. } if is_host => Some(data.clone()),
        _ => None,
    });
    assert_eq!(got, b"hello host");
    assert_eq!(host.peer_name(host.peers()[0]), guest.account().map(|a| a.username));
}

#[test]
fn lan_rooms_without_a_server() {
    let game = format!("lantest{}", rand::random::<u32>());
    let (mut host, mut guest) = (offline(&game), offline(&game));
    let mut log = Vec::new();
    wait_offline(&mut host, &mut guest, &mut log);

    // 1. An open public room: listed, joined from the list.
    host.host(HostOptions { max_players: 4, ..Default::default() });
    let room = until(&mut host, &mut guest, 5, &mut log, |e, is_host| match e {
        Event::RoomJoined { room, host: true } if is_host => Some(room.clone()),
        _ => None,
    });
    assert!(host.in_lan_room() && host.is_host());
    guest.list_rooms(false);
    let list = until(&mut host, &mut guest, 5, &mut log, |e, is_host| match e {
        Event::RoomList(l) if !is_host => Some(l.clone()),
        _ => None,
    });
    assert!(list.iter().any(|r| r.id == room.id), "{list:?}");
    guest.join(&room.id, None, None);
    until(&mut host, &mut guest, 15, &mut log, |e, is_host| matches!(e, Event::RoomJoined { host: false, .. } if !is_host).then_some(()));
    connect_and_talk(&mut host, &mut guest, &mut log);

    // The guest leaves: the host sees it go.
    guest.leave();
    until(&mut host, &mut guest, 10, &mut log, |e, is_host| matches!(e, Event::PeerLeft { .. } if is_host).then_some(()));

    // 2. An unlisted room: not in the list, joined by its code.
    host.host(HostOptions { max_players: 2, visibility: Visibility::Unlisted, entry: Entry::Code, ..Default::default() });
    let (room, code) = until(&mut host, &mut guest, 5, &mut log, |e, is_host| match e {
        Event::RoomHosted { room, code, .. } if is_host => Some((room.clone(), code.clone().expect("a code"))),
        _ => None,
    });
    guest.join(&room.id, Some("WRONG1"), None);
    until(&mut host, &mut guest, 10, &mut log, |e, is_host| matches!(e, Event::Error { op, .. } if op == "join" && !is_host).then_some(()));
    guest.list_rooms(false);
    let list = until(&mut host, &mut guest, 5, &mut log, |e, is_host| match e {
        Event::RoomList(l) if !is_host => Some(l.clone()),
        _ => None,
    });
    assert!(!list.iter().any(|r| r.id == room.id), "unlisted rooms stay out of lists");
    guest.join_code(&code.to_lowercase());
    until(&mut host, &mut guest, 15, &mut log, |e, is_host| matches!(e, Event::RoomJoined { host: false, .. } if !is_host).then_some(()));
    connect_and_talk(&mut host, &mut guest, &mut log);

    // The host closes: the guest hears the room is gone.
    host.leave();
    until(&mut host, &mut guest, 10, &mut log, |e, is_host| matches!(e, Event::RoomClosed { .. } if !is_host).then_some(()));
    assert!(!guest.in_lan_room());

    // 3. A code nobody hosts.
    guest.join_code("ZZZZZZ");
    until(&mut host, &mut guest, 15, &mut log, |e, is_host| matches!(e, Event::Error { op, code, .. } if op == "join" && code == "not_found" && !is_host).then_some(()));
}
