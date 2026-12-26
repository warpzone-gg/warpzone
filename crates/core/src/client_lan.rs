//! [`Client`] without a server: rooms on the local network (`crate::lan`).
//!
//! The session falls back to this when the server cannot be reached (the login
//! failed, or a host/join/list request did): the game calls the same methods
//! and sees the same events. The host stands in for the server: it signs the
//! tickets of its room, checks the entry rule and keeps the member list.

use super::*;
use crate::lan::{self, Beacon, Control, Discovery, is_lan_room};
use ed25519_dalek::SigningKey;
use warpzone_protocol::names;
use warpzone_protocol::ticket::Ticket;

/// How long a join looks for the room's beacon.
const FIND_FOR: Duration = Duration::from_secs(6);
/// How long a join waits for the host's answer (not knocking).
const ANSWER_FOR: Duration = Duration::from_secs(12);
const KNOCK_FOR: Duration = Duration::from_secs(300);
/// A room list waits this long for beacons when there is no server.
pub(super) const LIST_WAIT: Duration = Duration::from_millis(1200);
const TICKET_DAYS: i64 = 7;

#[derive(Default)]
pub(super) struct LanState {
    pub disc: Discovery,
    /// The server could not be reached the last time we tried.
    pub offline: bool,
    pub host: Option<LanHost>,
    pub join: Option<LanJoin>,
    pub list_due: Option<Instant>,
    /// The server's UDP side, set aside while `net` is a LAN room's.
    pub server_net: Option<Net>,
    pub in_lan_net: bool,
    last_beacon: Option<Instant>,
    pub me: Option<(i64, String)>,
}

pub(super) struct LanHost {
    key: SigningKey,
    room: RoomInfo,
    code: Option<String>,
    secret: String,
    closed: bool,
    /// Knock id → (the join, where it came from).
    knocks: HashMap<String, (Control, std::net::SocketAddr)>,
    banned: HashSet<String>,
}

pub(super) enum LanTarget {
    Room(String),
    Code(String),
}

pub(super) struct LanJoin {
    target: LanTarget,
    role: JoinRole,
    code: Option<String>,
    secret: Option<String>,
    started: Instant,
    /// The host, once its beacon was heard: peer socket, room id.
    found: Option<(std::net::SocketAddr, String)>,
    asked: Option<Instant>,
    knocking: bool,
}

fn no_relay() -> RelayGrant {
    RelayGrant { channel: 0, side: 0, token: [0; 16] }
}

/// A stable stand-in account id for a device without a server account.
fn lan_account(key_hex: &str) -> i64 {
    let h = sha2::Sha256::digest(key_hex.as_bytes());
    let n = i64::from_be_bytes(h[..8].try_into().unwrap()) & 0x0000_7fff_ffff_ffff;
    -(n + 1)
}

use sha2::Digest;

impl Client {
    /// Who we are on the LAN: the server account if we know it, else the
    /// name this device's account has locally.
    pub(super) fn lan_me(&mut self) -> (i64, String) {
        if let Some(a) = self.api.account() {
            return (a.id, a.username);
        }
        if let Some(m) = &self.lan.me {
            return m.clone();
        }
        let key = self.identity.public_hex();
        let local = crate::accounts::Accounts::open().list().ok().and_then(|l| l.into_iter().find(|a| a.public_key == key));
        let me = match local {
            Some(a) => (a.account_id.unwrap_or_else(|| lan_account(&key)), a.display_name().to_string()),
            None => (lan_account(&key), format!("Player-{}", key[..4].to_ascii_uppercase())),
        };
        self.lan.me = Some(me.clone());
        me
    }

    /// Whether the server could not be reached and rooms are on the LAN.
    pub fn is_offline(&self) -> bool {
        self.lan.offline
    }

    /// Whether the current room is a LAN room (no server involved).
    pub fn in_lan_room(&self) -> bool {
        self.room.as_ref().is_some_and(|r| is_lan_room(&r.id))
    }

    /// Rooms of this game heard on the local network (listed ones).
    pub fn lan_rooms(&self) -> Vec<RoomInfo> {
        self.lan.disc.listed(Some(&self.cfg.game))
    }

    pub(super) fn lan_open(&mut self) {
        if !self.lan.disc.is_open() && self.lan.disc.open() {
            self.lan.disc.probe();
        }
    }

    /// `net` becomes a fresh socket for a LAN room whose tickets `key` signs.
    fn lan_net_enter(&mut self, key_hex: &str) -> bool {
        match Net::new(self.identity.clone(), &[], key_hex) {
            Ok(n) => {
                let old = self.live.net().replace(n);
                if !self.lan.in_lan_net {
                    self.lan.server_net = old;
                }
                self.lan.in_lan_net = true;
                true
            }
            Err(e) => {
                self.events.push_back(Event::Error { op: "udp".into(), code: "io".into(), message: e.to_string() });
                false
            }
        }
    }

    pub(super) fn lan_net_leave(&mut self) {
        if self.lan.in_lan_net {
            if let Some(n) = self.live.net().as_mut() {
                n.clear();
            }
            *self.live.net() = self.lan.server_net.take();
            self.lan.in_lan_net = false;
        }
    }

    /// Host a room on the LAN.
    pub(super) fn lan_host(&mut self, req: CreateRoom) {
        self.lan.join = None;
        self.lan_open();
        let key = SigningKey::from_bytes(&rand::random::<[u8; 32]>());
        if !self.lan_net_enter(&hex::encode(key.verifying_key().to_bytes())) {
            self.events.push_back(Event::Error { op: "host".into(), code: "io".into(), message: "no UDP socket for the LAN room".into() });
            return;
        }
        let (me, name) = self.lan_me();
        let id = lan::new_room_id();
        let code = (req.entry == Entry::Code || req.visibility == Visibility::Unlisted).then(|| names::generate_code(names::ROOM_CODE_LEN));
        let secret = hex::encode(rand::random::<[u8; 12]>());
        let label = req.preset.clone().unwrap_or_else(|| self.cfg.game.clone());
        let room = RoomInfo {
            since: Default::default(),
            id: id.clone(),
            game: req.game.clone(),
            game_version: req.game_version.clone(),
            rules: req.rules.clone(),
            name: format!("{name}'s {label}"),
            host: name.clone(),
            players: 1,
            max_players: req.max_players.max(1),
            visibility: req.visibility,
            entry: req.entry,
            audience: req.audience.clone(),
            ranked: false,
            staged: req.staged,
            lockfile: req.lockfile.clone(),
            preset: req.preset.clone(),
            metadata: req.metadata.clone(),
            members: vec![name.clone()],
            created: warpzone_protocol::now(),
            server: None,
            spectators: req.spectators,
            spectator_delay_s: req.spectator_delay_s,
            max_spectators: req.max_spectators.unwrap_or(DEFAULT_MAX_SPECTATORS),
            spectator_count: 0,
            local_players: Vec::new(),
        };
        let ticket = self.lan_ticket(&key, &id, me, &name, &self.identity.public_hex(), Role::Host);
        self.lan.host = Some(LanHost {
            key,
            room: room.clone(),
            code: code.clone(),
            secret: secret.clone(),
            closed: false,
            knocks: HashMap::new(),
            banned: HashSet::new(),
        });
        self.lan.last_beacon = None;
        self.events.push_back(Event::RoomHosted { room: room.clone(), code, invite: format!("warpzone://join/{id}#{secret}") });
        self.on_joined(Joined { room, session: PeerSession { ticket, role: Role::Host }, peers: Vec::new() }, true);
    }

    fn lan_ticket(&self, key: &SigningKey, room: &str, account: i64, username: &str, device: &str, role: Role) -> String {
        let now = warpzone_protocol::now();
        Ticket {
            v: 1,
            room: room.into(),
            game: self.cfg.game.clone(),
            account,
            username: username.into(),
            key: device.into(),
            role,
            issued: now - 86_400,
            expires: now + TICKET_DAYS * 86_400,
        }
        .sign(key)
    }

    /// Join a LAN room by id or code.
    pub(super) fn lan_join(&mut self, target: LanTarget, role: JoinRole, code: Option<String>, secret: Option<String>) {
        self.lan_open();
        self.lan.disc.probe();
        self.lan.join = Some(LanJoin { target, role, code, secret, started: Instant::now(), found: None, asked: None, knocking: false });
    }

    /// The host's room as it stands (players, members).
    fn lan_room_now(&self) -> Option<RoomInfo> {
        let h = self.lan.host.as_ref()?;
        let mut room = h.room.clone();
        if let Some(r) = self.room.as_ref().filter(|r| r.id == room.id) {
            let players: Vec<String> = r.infos.iter().filter(|(a, _)| !r.watching.contains(a)).map(|(_, p)| p.username.clone()).collect();
            room.players = 1 + players.len() as u32;
            room.members.truncate(1);
            room.members.extend(players);
            room.spectator_count = r.watching.len() as u32;
        }
        Some(room)
    }

    fn lan_beacon(&self) -> Option<Beacon> {
        let h = self.lan.host.as_ref()?;
        let port = self.live.net().as_ref()?.local_port();
        let room = self.lan_room_now()?;
        let listed = room.visibility != Visibility::Unlisted;
        Some(Beacon { port, key: hex::encode(h.key.verifying_key().to_bytes()), listed, code_tag: h.code.as_ref().map(|c| lan::code_tag(&room.id, c)), room })
    }

    /// Host: stop announcing. Guests learn it from the goodbye of `net.clear()`.
    pub(super) fn lan_stop_hosting(&mut self) {
        if let Some(h) = self.lan.host.take() {
            self.lan.disc.forget(&h.room.id);
        }
    }

    /// Host: change what the room shows, as a server heartbeat would.
    pub(super) fn lan_update(&mut self, f: impl FnOnce(&mut LanHost)) -> Option<RoomInfo> {
        let h = self.lan.host.as_mut()?;
        f(h);
        self.lan.last_beacon = None;
        self.lan_room_now()
    }

    pub(super) fn lan_set_metadata(&mut self, m: std::collections::BTreeMap<String, String>) {
        self.lan_update(|h| h.room.metadata = m);
    }

    pub(super) fn lan_set_rules(&mut self, rules: &str) {
        if let Some(room) = self.lan_update(|h| h.room.rules = Some(rules.to_string())) {
            self.events.push_back(Event::RoomUpdated(room));
        }
    }

    pub(super) fn lan_set_closed(&mut self, closed: bool) {
        self.lan_update(|h| h.closed = closed);
    }

    pub(super) fn lan_set_spectators(&mut self, who: Spectators, delay_s: u32, max: Option<u32>) {
        if let Some(room) = self.lan_update(|h| {
            h.room.spectators = who;
            h.room.spectator_delay_s = delay_s;
            if let Some(m) = max {
                h.room.max_spectators = m;
            }
        }) {
            self.events.push_back(Event::RoomUpdated(room));
        }
    }

    pub(super) fn lan_kick(&mut self, account: i64, ban: bool) {
        let key = self.room.as_ref().and_then(|r| r.infos.get(&account)).map(|p| p.key.clone());
        if ban && let (Some(h), Some(k)) = (self.lan.host.as_mut(), key) {
            h.banned.insert(k);
        }
        self.drop_peer(account);
        self.lan.last_beacon = None;
    }

    pub(super) fn lan_answer_knock(&mut self, knock: &str, accept: bool) {
        let Some((join, from)) = self.lan.host.as_mut().and_then(|h| h.knocks.remove(knock)) else { return };
        if accept {
            self.lan_admit(join, from);
        } else if let Control::Join { room, .. } = join {
            self.lan_send(&Control::Refused { room, code: "denied".into(), message: "the host declined".into() }, from);
        }
    }

    fn lan_send(&self, c: &Control, to: std::net::SocketAddr) {
        if let Some(n) = self.live.net().as_ref() {
            n.send_raw(&lan::encode_control(c), to);
        }
    }

    /// Called from `poll`: discovery, the host's beacon, joins under way, control packets.
    pub(super) fn lan_poll(&mut self) {
        self.lan.disc.poll();
        if self.lan.host.is_some() {
            let probed = self.lan.disc.take_probed();
            if probed || self.lan.last_beacon.is_none_or(|t| t.elapsed() >= lan::BEACON_EVERY) {
                self.lan.last_beacon = Some(Instant::now());
                if let Some(b) = self.lan_beacon() {
                    self.lan.disc.announce(&b);
                }
            }
        }
        if self.lan.list_due.is_some_and(|t| Instant::now() >= t) {
            self.lan.list_due = None;
            let list = self.lan_rooms();
            self.events.push_back(Event::RoomList(list));
        }
        self.lan_join_step();
        if self.lan.in_lan_net {
            loop {
                let next = self.live.net().as_mut().and_then(|n| n.next_lan_packet());
                let Some((pkt, from)) = next else { break };
                if let Some(c) = lan::decode_control(&pkt) {
                    self.lan_control(c, from);
                }
            }
        }
    }

    fn lan_join_fail(&mut self, code: &str, message: &str) {
        self.lan.join = None;
        self.lan_net_leave();
        self.events.push_back(Event::Error { op: "join".into(), code: code.into(), message: message.into() });
    }

    fn lan_join_step(&mut self) {
        let Some(j) = self.lan.join.as_ref() else { return };
        if j.found.is_none() {
            let seen = match &j.target {
                LanTarget::Room(id) => self.lan.disc.room(id),
                LanTarget::Code(code) => self.lan.disc.by_code(code),
            }
            .cloned();
            match seen {
                Some(s) if s.beacon.room.game == self.cfg.game => {
                    if !self.lan_net_enter(&s.beacon.key) {
                        self.lan_join_fail("io", "no UDP socket for the LAN room");
                        return;
                    }
                    let j = self.lan.join.as_mut().unwrap();
                    j.found = Some((s.addr, s.beacon.room.id.clone()));
                    j.started = Instant::now();
                }
                Some(_) => return self.lan_join_fail("wrong_game", "that room is of another game"),
                None if j.started.elapsed() > FIND_FOR => return self.lan_join_fail("not_found", "no such room on this network"),
                None => {
                    if j.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
                        self.lan.join.as_mut().unwrap().asked = Some(Instant::now());
                        self.lan.disc.probe();
                    }
                    return;
                }
            }
        }
        let j = self.lan.join.as_ref().unwrap();
        let limit = if j.knocking { KNOCK_FOR } else { ANSWER_FOR };
        if j.started.elapsed() > limit {
            let msg = if j.knocking { "the host did not answer" } else { "the host did not answer (is a firewall in the way?)" };
            return self.lan_join_fail("network", msg);
        }
        let every = if j.knocking { Duration::from_secs(2) } else { Duration::from_millis(400) };
        if j.asked.is_some_and(|t| t.elapsed() < every) {
            return;
        }
        let (addr, room) = j.found.clone().unwrap();
        let code = j.code.clone().or(match &j.target {
            LanTarget::Code(c) => Some(c.clone()),
            LanTarget::Room(_) => None,
        });
        let (role, invite) = (j.role, j.secret.clone());
        let (account, username) = self.lan_me();
        let c = Control::Join { room, code, invite, role, account, username, key: self.identity.public_hex() };
        self.lan.join.as_mut().unwrap().asked = Some(Instant::now());
        self.lan_send(&c, addr);
    }

    fn lan_control(&mut self, c: Control, from: std::net::SocketAddr) {
        match c {
            Control::Join { .. } if self.lan.host.is_some() => self.lan_on_join(c, from),
            Control::Welcome { joined } => {
                let Some(j) = self.lan.join.as_ref() else { return };
                // The host's socket, not necessarily the address its beacon came
                // from: with two interfaces (docker0, a VPN) the beacon may name
                // one and the answer come from the other.
                if j.found.as_ref().is_none_or(|(a, r)| *r != joined.room.id || a.port() != from.port()) {
                    return;
                }
                self.lan.join = None;
                let mut joined = *joined;
                for p in &mut joined.peers {
                    p.candidates = vec![from.to_string()];
                }
                self.on_joined(joined, false);
            }
            Control::Knocking { room } => {
                if let Some(j) = self.lan.join.as_mut()
                    && j.found.as_ref().is_some_and(|(_, r)| *r == room.id)
                    && !j.knocking
                {
                    j.knocking = true;
                    j.started = Instant::now();
                    self.events.push_back(Event::Knocking { room });
                }
            }
            Control::Refused { room, code, message } => {
                if self.lan.join.as_ref().is_some_and(|j| j.found.as_ref().is_some_and(|(_, r)| *r == room)) {
                    if code == "denied" {
                        self.lan.join = None;
                        self.lan_net_leave();
                        self.events.push_back(Event::KnockDenied { room });
                    } else {
                        self.lan_join_fail(&code, &message);
                    }
                }
            }
            Control::Join { .. } => {}
        }
    }

    /// Host: somebody asks to join.
    fn lan_on_join(&mut self, c: Control, from: std::net::SocketAddr) {
        let Control::Join { room, code, invite, role, account, key, .. } = &c else { return };
        let refuse = |s: &Client, code: &str, message: &str| {
            s.lan_send(&Control::Refused { room: room.clone(), code: code.into(), message: message.into() }, from);
        };
        let Some(h) = self.lan.host.as_ref() else { return };
        if *room != h.room.id {
            return refuse(self, "not_found", "no such room");
        }
        let Some(r) = self.room.as_ref() else { return };
        let me = self.identity.public_hex();
        if *key == me || h.banned.contains(key) {
            return refuse(self, "forbidden", "not allowed in this room");
        }
        // Already in: answer again (our welcome may have been lost).
        if let Some(p) = r.infos.get(account) {
            if p.key == *key {
                return self.lan_admit(c, from);
            }
            return refuse(self, "conflict", "this account is already in the room");
        }
        if r.infos.values().any(|p| p.key == *key) {
            return refuse(self, "conflict", "this device is already in the room");
        }
        let with_secret = invite.as_ref().is_some_and(|s| *s == h.secret);
        // The code also counts as an invite secret: that is how a launcher
        // hands a LAN room's code to the game (`warpzone://join/<room>#<code>`).
        let is_code = |c: &String| h.code.as_ref().is_some_and(|hc| names::normalize_code(c) == *hc);
        let with_code = code.as_ref().is_some_and(is_code) || invite.as_ref().is_some_and(is_code);
        let room_now = self.lan_room_now().unwrap();
        if *role == JoinRole::Spectator {
            if h.room.spectators == Spectators::Nobody && !with_secret {
                return refuse(self, "forbidden", "this room cannot be watched");
            }
            if room_now.spectator_count >= room_now.max_spectators {
                return refuse(self, "full", "no more spectators");
            }
            return self.lan_admit(c, from);
        }
        if h.closed && !with_secret {
            return refuse(self, "closed", "the game has started");
        }
        if room_now.players >= room_now.max_players {
            return refuse(self, "full", "the room is full");
        }
        let needs_code = h.room.entry == Entry::Code || h.room.visibility == Visibility::Unlisted;
        if with_secret || with_code || (!needs_code && h.room.entry == Entry::Open) {
            return self.lan_admit(c, from);
        }
        if needs_code && !with_code {
            return refuse(self, if code.is_some() { "bad_code" } else { "code_required" }, "wrong join code");
        }
        // Approve: knock once per device; repeats only get "knocking" again.
        let h = self.lan.host.as_mut().unwrap();
        let known = h.knocks.iter().find(|(_, (k, _))| matches!(k, Control::Join { key: k2, .. } if k2 == key)).map(|(id, _)| id.clone());
        match known {
            Some(id) => {
                h.knocks.insert(id, (c.clone(), from));
            }
            None => {
                let id = hex::encode(rand::random::<[u8; 6]>());
                h.knocks.insert(id.clone(), (c.clone(), from));
                if let Control::Join { account, username, .. } = &c {
                    self.events.push_back(Event::Knock { knock: id, account: *account, username: username.clone(), since: 0 });
                }
            }
        }
        self.lan_send(&Control::Knocking { room: room_now }, from);
    }

    /// Host: let them in (as a server would after the entry check).
    fn lan_admit(&mut self, c: Control, from: std::net::SocketAddr) {
        let Control::Join { room, role, account, username, key, .. } = c else { return };
        let Some(h) = self.lan.host.as_ref() else { return };
        let role = if role == JoinRole::Spectator { Role::Spectator } else { Role::Guest };
        let ticket = self.lan_ticket(&h.key, &room, account, &username, &key, role);
        let info = PeerInfo { account, username: username.clone(), since: 0, key: key.clone(), role, candidates: vec![from.to_string()], relay: no_relay() };
        self.add_peer(&info);
        let (me, my_name) = self.lan_me();
        let host =
            PeerInfo { account: me, username: my_name, since: 0, key: self.identity.public_hex(), role: Role::Host, candidates: Vec::new(), relay: no_relay() };
        let Some(room_now) = self.lan_room_now() else { return };
        self.lan.last_beacon = None;
        let joined = Joined { room: room_now, session: PeerSession { ticket, role }, peers: vec![host] };
        self.lan_send(&Control::Welcome { joined: Box::new(joined) }, from);
    }
}
