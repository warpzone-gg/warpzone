//! Rooms: in memory only. A room is a star around its host: every guest gets a
//! ticket, the host's candidates and one relay channel to the host. Spectators
//! connect the same way but hold no seat: they are kept apart from the members,
//! so everything that counts players stays as it was.

use crate::auth::{Auth, MaybeAuth, client_ip};
use crate::error::{ApiError, ApiResult};
use crate::state::{AppState, State as Srv, principal_account};
use axum::Json;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::HeaderMap;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use warpzone_protocol::api::*;
use warpzone_protocol::names::{self, ROOM_CODE_LEN};
use warpzone_protocol::now;
use warpzone_protocol::ticket::Ticket;

/// A room dies this long after the host's last heartbeat.
pub const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(45);
/// Tickets are valid for a long session.
const TICKET_TTL: i64 = 6 * 3600;
const KNOCK_TTL: Duration = Duration::from_secs(300);

pub struct Member {
    pub account: i64,
    pub username: String,
    /// When the account was created.
    pub since: i64,
    pub key: String,
    pub candidates: Vec<String>,
    /// Relay channel to the host (guests only).
    pub relay: Option<(u32, [[u8; 16]; 2])>,
    pub joined: Instant,
    /// Further accounts playing on this member's device (design §5).
    pub local_players: Vec<crate::accounts::LocalMember>,
}

pub struct Knock {
    account: i64,
    username: String,
    since: i64,
    key: String,
    candidates: Vec<String>,
    local_players: Vec<crate::accounts::LocalMember>,
    at: Instant,
}

pub struct Room {
    pub id: String,
    pub game: String,
    pub game_version: String,
    pub rules: Option<String>,
    pub host: i64,
    pub max_players: u32,
    pub visibility: Visibility,
    pub entry: Entry,
    pub audience: Audience,
    pub preset: Option<String>,
    pub name: String,
    pub metadata: BTreeMap<String, String>,
    pub lockfile: Option<String>,
    pub code: Option<String>,
    pub secret: String,
    pub staged: bool,
    pub ranked: bool,
    pub created: i64,
    pub beat: Instant,
    pub closed_to_joins: bool,
    pub members: BTreeMap<i64, Member>,
    /// Who may watch.
    pub spectators: Spectators,
    pub spectator_delay_s: u32,
    pub max_spectators: u32,
    /// Who does.
    pub watchers: BTreeMap<i64, Member>,
    pub approved: HashSet<i64>,
    pub banned: HashSet<i64>,
    knocks: HashMap<String, Knock>,
}

#[derive(Default)]
pub struct Rooms {
    pub by_id: HashMap<String, Room>,
    by_code: HashMap<String, String>,
}

impl Room {
    pub fn info(&self) -> RoomInfo {
        let host = self.members.get(&self.host).map(|m| m.username.clone()).unwrap_or_default();
        RoomInfo {
            id: self.id.clone(),
            game: self.game.clone(),
            game_version: self.game_version.clone(),
            rules: self.rules.clone(),
            name: self.name.clone(),
            host,
            players: self.members.len() as u32,
            max_players: self.max_players,
            visibility: self.visibility,
            entry: self.entry,
            audience: self.audience.clone(),
            ranked: self.ranked,
            staged: self.staged,
            lockfile: self.lockfile.clone(),
            preset: self.preset.clone(),
            metadata: self.metadata.clone(),
            members: self.members.values().map(|m| m.username.clone()).collect(),
            created: self.created,
            server: None,
            spectators: self.spectators,
            spectator_delay_s: self.spectator_delay_s,
            max_spectators: self.max_spectators,
            spectator_count: self.watchers.len() as u32,
            local_players: self.members.values().flat_map(|m| m.local_players.iter().map(|p| p.username.clone())).collect(),
            since: self
                .members
                .values()
                .flat_map(|m| std::iter::once((m.username.clone(), m.since)).chain(m.local_players.iter().map(|p| (p.username.clone(), p.since))))
                .collect(),
        }
    }

    /// A member or a spectator.
    fn has(&self, account: i64) -> bool {
        self.members.contains_key(&account) || self.watchers.contains_key(&account)
    }

    fn ticket(&self, srv: &Srv, m: &Member, role: Role) -> String {
        let t = now();
        Ticket {
            v: 1,
            room: self.id.clone(),
            game: self.game.clone(),
            account: m.account,
            username: m.username.clone(),
            key: m.key.clone(),
            role,
            issued: t,
            expires: t + TICKET_TTL,
        }
        .sign(&srv.server_key)
    }

    /// The host as a guest sees it.
    fn host_peer(&self, guest: &Member) -> PeerInfo {
        let h = &self.members[&self.host];
        let (ch, tokens) = guest.relay.expect("guests have a relay channel");
        PeerInfo {
            account: h.account,
            username: h.username.clone(),
            since: h.since,
            key: h.key.clone(),
            role: Role::Host,
            candidates: h.candidates.clone(),
            relay: RelayGrant { channel: ch, side: 1, token: tokens[1] },
        }
    }

    /// A guest or a spectator as the host sees it.
    fn guest_peer(guest: &Member, role: Role) -> PeerInfo {
        let (ch, tokens) = guest.relay.expect("guests have a relay channel");
        PeerInfo {
            account: guest.account,
            username: guest.username.clone(),
            since: guest.since,
            key: guest.key.clone(),
            role,
            candidates: guest.candidates.clone(),
            relay: RelayGrant { channel: ch, side: 0, token: tokens[0] },
        }
    }

    fn joined_as_host(&self, srv: &Srv) -> Joined {
        let h = &self.members[&self.host];
        Joined {
            room: self.info(),
            session: PeerSession { ticket: self.ticket(srv, h, Role::Host), role: Role::Host },
            peers: self
                .members
                .values()
                .filter(|m| m.account != self.host)
                .map(|m| Room::guest_peer(m, Role::Guest))
                .chain(self.watchers.values().map(|m| Room::guest_peer(m, Role::Spectator)))
                .collect(),
        }
    }

    fn joined_as_guest(&self, srv: &Srv, account: i64) -> Joined {
        let g = &self.members[&account];
        Joined { room: self.info(), session: PeerSession { ticket: self.ticket(srv, g, Role::Guest), role: Role::Guest }, peers: vec![self.host_peer(g)] }
    }

    fn joined_as_spectator(&self, srv: &Srv, account: i64) -> Joined {
        let s = &self.watchers[&account];
        Joined {
            room: self.info(),
            session: PeerSession { ticket: self.ticket(srv, s, Role::Spectator), role: Role::Spectator },
            peers: vec![self.host_peer(s)],
        }
    }
}

pub struct NewRoom {
    pub game: String,
    pub game_version: String,
    pub rules: Option<String>,
    pub max_players: u32,
    pub visibility: Visibility,
    pub entry: Entry,
    pub audience: Audience,
    pub preset: Option<String>,
    pub name: String,
    pub metadata: BTreeMap<String, String>,
    pub lockfile: Option<String>,
    pub staged: bool,
    pub ranked: bool,
    pub host: Member,
    pub spectators: Spectators,
    pub spectator_delay_s: u32,
    pub max_spectators: u32,
}

impl Rooms {
    fn unique_code(&self) -> String {
        loop {
            let c = names::generate_code(ROOM_CODE_LEN);
            if !self.by_code.contains_key(&c) {
                return c;
            }
        }
    }

    pub fn create(&mut self, r: NewRoom) -> &Room {
        let id = loop {
            let id = names::generate_code(10).to_ascii_lowercase();
            if !self.by_id.contains_key(&id) {
                break id;
            }
        };
        let code = (r.entry == Entry::Code || r.visibility == Visibility::Unlisted).then(|| self.unique_code());
        if let Some(c) = &code {
            self.by_code.insert(c.clone(), id.clone());
        }
        let host = r.host.account;
        let mut members = BTreeMap::new();
        members.insert(host, r.host);
        let room = Room {
            id: id.clone(),
            game: r.game,
            game_version: r.game_version,
            rules: r.rules,
            host,
            max_players: r.max_players,
            visibility: r.visibility,
            entry: r.entry,
            audience: r.audience,
            preset: r.preset,
            name: r.name,
            metadata: r.metadata,
            lockfile: r.lockfile,
            code,
            secret: hex::encode(rand::random::<[u8; 16]>()),
            staged: r.staged,
            ranked: r.ranked,
            created: now(),
            beat: Instant::now(),
            closed_to_joins: false,
            members,
            spectators: r.spectators,
            spectator_delay_s: r.spectator_delay_s,
            max_spectators: r.max_spectators,
            watchers: BTreeMap::new(),
            approved: HashSet::new(),
            banned: HashSet::new(),
            knocks: HashMap::new(),
        };
        self.by_id.insert(id.clone(), room);
        &self.by_id[&id]
    }

    /// Add a guest; tells the host. Returns what the guest needs.
    pub fn add_member(&mut self, srv: &Srv, room_id: &str, account: i64, username: String, since: i64, key: String, candidates: Vec<String>) -> Joined {
        let room = self.by_id.get_mut(room_id).expect("room exists");
        // A spectator may take a free seat: the same account, a new connection.
        for old in [room.members.remove(&account), room.watchers.remove(&account)].into_iter().flatten() {
            if let Some((ch, _)) = old.relay {
                srv.relay.close(ch);
            }
        }
        let relay = srv.relay.open(room_id);
        let m = Member { account, username, since, key, candidates, relay: Some(relay), joined: Instant::now(), local_players: Vec::new() };
        srv.events.push(&principal_account(room.host), ServerEvent::PeerJoined { room: room_id.into(), peer: Room::guest_peer(&m, Role::Guest) });
        room.members.insert(account, m);
        room.joined_as_guest(srv, account)
    }

    /// Add a spectator; tells the host. Returns what the spectator needs.
    pub fn add_watcher(&mut self, srv: &Srv, room_id: &str, account: i64, username: String, since: i64, key: String, candidates: Vec<String>) -> Joined {
        let room = self.by_id.get_mut(room_id).expect("room exists");
        if let Some(old) = room.watchers.remove(&account)
            && let Some((ch, _)) = old.relay
        {
            srv.relay.close(ch);
        }
        let relay = srv.relay.open(room_id);
        let m = Member { account, username, since, key, candidates, relay: Some(relay), joined: Instant::now(), local_players: Vec::new() };
        srv.events.push(&principal_account(room.host), ServerEvent::PeerJoined { room: room_id.into(), peer: Room::guest_peer(&m, Role::Spectator) });
        room.watchers.insert(account, m);
        room.joined_as_spectator(srv, account)
    }

    pub fn set_local_players(&mut self, room_id: &str, account: i64, players: Vec<crate::accounts::LocalMember>) {
        if let Some(m) = self.by_id.get_mut(room_id).and_then(|r| r.members.get_mut(&account)) {
            m.local_players = players;
        }
    }

    pub fn remove_member(&mut self, srv: &Srv, room_id: &str, account: i64) {
        let Some(room) = self.by_id.get_mut(room_id) else { return };
        if account == room.host {
            self.close(srv, room_id);
            return;
        }
        // Only the host knows the spectators.
        if let Some(m) = room.watchers.remove(&account) {
            if let Some((ch, _)) = m.relay {
                srv.relay.close(ch);
            }
            srv.events.push(&principal_account(room.host), ServerEvent::PeerLeft { room: room_id.into(), account });
        }
        if let Some(m) = room.members.remove(&account) {
            if let Some((ch, _)) = m.relay {
                srv.relay.close(ch);
            }
            for other in room.members.keys() {
                srv.events.push(&principal_account(*other), ServerEvent::PeerLeft { room: room_id.into(), account });
            }
        }
    }

    pub fn close(&mut self, srv: &Srv, room_id: &str) {
        if let Some(room) = self.by_id.remove(room_id) {
            if let Some(c) = &room.code {
                self.by_code.remove(c);
            }
            srv.relay.close_room(room_id);
            for m in room.members.keys().chain(room.watchers.keys()) {
                srv.events.push(&principal_account(*m), ServerEvent::RoomClosed { room: room_id.into() });
            }
            for k in room.knocks.values() {
                srv.events.push(&principal_account(k.account), ServerEvent::KnockResult { room: room_id.into(), accepted: false, joined: None });
            }
        }
    }

    /// Leave every room (account deletion).
    pub fn remove_account(&mut self, srv: &Srv, account: i64) {
        let ids: Vec<String> = self.by_id.values().filter(|r| r.has(account)).map(|r| r.id.clone()).collect();
        for id in ids {
            self.remove_member(srv, &id, account);
        }
    }

    /// The room a join code belongs to.
    pub fn find_code(&self, code: &str) -> Option<String> {
        self.by_code.get(code).cloned()
    }

    pub fn hosted_by(&self, account: i64) -> usize {
        self.by_id.values().filter(|r| r.host == account && !r.ranked).count()
    }

    /// Close rooms whose host stopped sending heartbeats; expire knocks.
    pub fn sweep(&mut self, srv: &Srv) {
        let dead: Vec<String> = self.by_id.values().filter(|r| r.beat.elapsed() > HEARTBEAT_TIMEOUT).map(|r| r.id.clone()).collect();
        for id in dead {
            log::debug!("room {id} timed out");
            self.close(srv, &id);
        }
        for room in self.by_id.values_mut() {
            let id = room.id.clone();
            room.knocks.retain(|_, k| {
                let keep = k.at.elapsed() < KNOCK_TTL;
                if !keep {
                    srv.events.push(&principal_account(k.account), ServerEvent::KnockResult { room: id.clone(), accepted: false, joined: None });
                }
                keep
            });
        }
    }
}

fn valid_candidates(c: &[String]) -> Result<Vec<String>, ApiError> {
    if c.len() > 16 {
        return Err(ApiError::bad("at most 16 candidates"));
    }
    for a in c {
        a.parse::<SocketAddr>().map_err(|_| ApiError::bad(format!("bad candidate {a}")))?;
    }
    Ok(c.to_vec())
}

fn check_spectators(delay: Option<u32>, max: Option<u32>) -> Result<(), ApiError> {
    if delay.is_some_and(|d| d > MAX_SPECTATOR_DELAY) {
        return Err(ApiError::bad(format!("spectator_delay_s is at most {MAX_SPECTATOR_DELAY}")));
    }
    if max.is_some_and(|m| m > MAX_SPECTATORS) {
        return Err(ApiError::bad(format!("max_spectators is at most {MAX_SPECTATORS}")));
    }
    Ok(())
}

fn check_rules(rules: Option<&str>) -> Result<(), ApiError> {
    if rules.is_some_and(|r| !warpzone_protocol::api::valid_rules(r)) {
        return Err(ApiError::bad(warpzone_protocol::api::RULES_FORMAT));
    }
    Ok(())
}

fn check_metadata(state: &AppState, m: &BTreeMap<String, String>) -> Result<(), ApiError> {
    let size: usize = m.iter().map(|(k, v)| k.len() + v.len()).sum();
    if size > state.cfg.limits.max_metadata_bytes as usize {
        return Err(ApiError::bad("room metadata too large"));
    }
    if m.keys().any(|k| !names::valid_slug(k)) {
        return Err(ApiError::bad("metadata keys are 1-32 characters of a-z 0-9 _ - ."));
    }
    Ok(())
}

pub async fn create(State(state): State<AppState>, auth: Auth, Json(req): Json<CreateRoom>) -> ApiResult<CreatedRoom> {
    let acc = auth.account()?.clone();
    let game = state.game(&req.game)?;
    let rooms_cfg = game.rooms.as_ref().ok_or_else(|| ApiError::bad(format!("{} has no online rooms", game.name)))?;
    if req.staged && game.tier0.is_none() {
        return Err(ApiError::bad("this game has no launcher-staged mode"));
    }
    let max = rooms_cfg.max_players.min(state.cfg.limits.max_room_players);
    if req.max_players < 2 || req.max_players > max {
        return Err(ApiError::bad(format!("max_players must be 2..={max}")));
    }
    if req.game_version.is_empty() || req.game_version.len() > 40 {
        return Err(ApiError::bad("game_version is required"));
    }
    check_rules(req.rules.as_deref())?;
    check_metadata(&state, &req.metadata)?;
    if req.audience.languages.len() > 5 || req.audience.languages.iter().any(|l| !names::valid_language(l)) {
        return Err(ApiError::bad("up to 5 ISO 639-1 language codes"));
    }
    if let Some(l) = &req.lockfile
        && (l.len() != 64 || !l.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(ApiError::bad("lockfile must be a sha256 hex hash"));
    }
    let label = match &req.preset {
        Some(p) => game.preset_label(p).ok_or_else(|| ApiError::bad(format!("unknown preset {p}")))?.to_string(),
        None => "game".to_string(),
    };
    if req.visibility == Visibility::Friends {
        if req.entry == Entry::Code {
            return Err(ApiError::bad("friends join without a code: use entry open or approve"));
        }
        if acc.username.contains('@') {
            return Err(ApiError::forbidden("friends stay on your home server: host friends-only rooms there"));
        }
    }
    check_spectators(Some(req.spectator_delay_s), req.max_spectators)?;
    let candidates = valid_candidates(&req.candidates)?;
    let local_players = crate::accounts::verify_local_players(&state, acc.id, &auth.key, &req.local_players)?;
    let mut rooms = state.rooms.lock().unwrap();
    if rooms.hosted_by(acc.id) >= state.cfg.limits.rooms_per_account as usize {
        return Err(ApiError::conflict("you host too many rooms already; close one first"));
    }
    let room = rooms.create(NewRoom {
        game: req.game,
        game_version: req.game_version,
        rules: req.rules,
        max_players: req.max_players,
        visibility: req.visibility,
        entry: req.entry,
        audience: req.audience,
        preset: req.preset,
        name: format!("{}'s {}", acc.username, label),
        metadata: req.metadata,
        lockfile: req.lockfile,
        staged: req.staged,
        ranked: false,
        host: Member { account: acc.id, username: acc.username.clone(), since: acc.created, key: auth.key.clone(), candidates, relay: None, joined: Instant::now(), local_players },
        spectators: req.spectators,
        spectator_delay_s: req.spectator_delay_s,
        max_spectators: req.max_spectators.unwrap_or(DEFAULT_MAX_SPECTATORS),
    });
    let joined = room.joined_as_host(&state);
    // A friends-only room is not for players of other servers: no link for them.
    let federated = state.federation.enabled() && room.visibility != Visibility::Friends;
    let invite = format!("warpzone://join/{}#{}", room.id, room.secret);
    // The leader of an online party started this game: the others follow.
    crate::party::room_hosted(&state, acc.id, &room.game, &room.id, room.code.as_deref().unwrap_or(""), &invite);
    Ok(Json(CreatedRoom {
        code: room.code.clone(),
        invite,
        link: federated.then(|| state.federation.authority()).flatten().map(|a| format!("warpzone://join/{a}/{}#{}", room.id, room.secret)),
        room: joined.room,
        session: joined.session,
    }))
}

#[derive(serde::Deserialize, Default)]
pub struct RoomQuery {
    pub game: Option<String>,
    pub language: Option<String>,
    pub skill: Option<Skill>,
    pub style: Option<Style>,
    #[serde(default)]
    pub has_space: bool,
    /// Also the friends-only rooms of the caller's friends; needs a login. Asked
    /// for, not automatic: clients up to 0.2.0 cannot parse that visibility, and
    /// one such room would cost them the whole list.
    #[serde(default)]
    pub friends: bool,
    /// Also the public rooms of other servers (docs/federation.md).
    #[serde(default)]
    pub federated: bool,
    /// Only rooms a build with this version (and `rules`, if it has rules
    /// numbers) can play in (`RoomInfo::plays_with`).
    pub version: Option<String>,
    /// The build's rules numbers, separated by commas.
    pub rules: Option<String>,
}

impl RoomQuery {
    /// The query's rules numbers (`rules=a,b`).
    fn rules_list(&self) -> Vec<String> {
        self.rules.as_deref().unwrap_or("").split(',').map(str::trim).filter(|r| !r.is_empty()).map(String::from).collect()
    }

    /// Whether a room with `game_version` and `rules` is one the query's build
    /// can play in. `rules` alone asks for rooms with one of those numbers.
    pub fn playable(&self, game_version: &str, rules: Option<&str>) -> bool {
        let mine = self.rules_list();
        match &self.version {
            Some(v) => warpzone_protocol::api::plays_together(game_version, rules, v, &mine),
            None => mine.is_empty() || rules.is_some_and(|r| mine.iter().any(|m| m == r)),
        }
    }
}

fn matches(r: &Room, q: &RoomQuery) -> bool {
    q.game.as_ref().is_none_or(|g| &r.game == g)
        && q.language.as_ref().is_none_or(|l| r.audience.languages.is_empty() || r.audience.languages.contains(l))
        && q.skill.is_none_or(|s| r.audience.skill == s)
        && q.style.is_none_or(|s| r.audience.style == s)
        && (!q.has_space || ((r.members.len() as u32) < r.max_players && !r.closed_to_joins))
        && q.playable(&r.game_version, r.rules.as_deref())
}

pub fn list_public(state: &AppState, q: &RoomQuery) -> Vec<RoomInfo> {
    let rooms = state.rooms.lock().unwrap();
    let mut v: Vec<RoomInfo> = rooms
        .by_id
        .values()
        .filter(|r| r.visibility == Visibility::Public && !r.ranked && matches(r, q) && crate::access::visible(state, &r.game))
        .map(|r| r.info())
        .collect();
    v.sort_by_key(|r| std::cmp::Reverse(r.created));
    v
}

/// Friends-only rooms `account` may see: its friends' and its own.
fn list_friends(state: &AppState, account: i64, q: &RoomQuery) -> Result<Vec<RoomInfo>, ApiError> {
    let friends = crate::friends::friends_of(state, account)?;
    let rooms = state.rooms.lock().unwrap();
    Ok(rooms
        .by_id
        .values()
        .filter(|r| {
            r.visibility == Visibility::Friends && (r.host == account || friends.contains(&r.host)) && matches(r, q) && crate::access::visible(state, &r.game)
        })
        .map(|r| r.info())
        .collect())
}

/// Public: a stale token must not fail it, so the login is only looked at when
/// `friends=true` needs it.
pub async fn list(State(state): State<AppState>, auth: Result<MaybeAuth, ApiError>, Query(q): Query<RoomQuery>) -> ApiResult<Vec<RoomInfo>> {
    let mut v = list_public(&state, &q);
    if q.friends {
        let MaybeAuth(auth) = auth?;
        let auth = auth.ok_or_else(ApiError::unauthorized)?;
        v.extend(list_friends(&state, auth.account()?.id, &q)?);
        v.sort_by_key(|r| std::cmp::Reverse(r.created));
    }
    if q.federated {
        v.extend(state.federation.rooms(&state, &q).await);
    }
    Ok(Json(v))
}

#[derive(serde::Deserialize)]
pub struct SecretQuery {
    pub s: Option<String>,
}

pub async fn get(State(state): State<AppState>, MaybeAuth(auth): MaybeAuth, Path(id): Path<String>, Query(q): Query<SecretQuery>) -> ApiResult<RoomInfo> {
    let viewer = auth.as_ref().and_then(|a| a.account.as_ref()).map(|a| a.id);
    let (host, visibility) = state
        .rooms
        .lock()
        .unwrap()
        .by_id
        .get(&id)
        .filter(|r| crate::access::visible(&state, &r.game))
        .map(|r| (r.host, r.visibility))
        .ok_or_else(|| ApiError::not_found("no such room"))?;
    // Read before taking the room lock, which never wraps the database's.
    let relation = match viewer {
        Some(v) if visibility == Visibility::Friends => crate::friends::relation(&state, host, v)?,
        _ => Default::default(),
    };
    let rooms = state.rooms.lock().unwrap();
    let room = rooms.by_id.get(&id).ok_or_else(|| ApiError::not_found("no such room"))?;
    let member = viewer.is_some_and(|v| room.has(v));
    let visible = match room.visibility {
        Visibility::Public => true,
        Visibility::Unlisted => member || q.s.as_deref() == Some(room.secret.as_str()),
        Visibility::Friends => viewer == Some(room.host) || ((relation.friend || member) && !relation.blocked),
    };
    if visible { Ok(Json(room.info())) } else { Err(ApiError::not_found("no such room")) }
}

/// Shared by `join` and `join_by_code`.
fn do_join(state: &AppState, auth: &Auth, room_id: &str, req: &JoinRequest) -> Result<JoinResponse, ApiError> {
    let acc = auth.account()?.clone();
    let candidates = valid_candidates(&req.candidates)?;
    if !warpzone_protocol::api::valid_rules_list(&req.rules) {
        return Err(ApiError::bad(warpzone_protocol::api::RULES_FORMAT));
    }
    let local_players = crate::accounts::verify_local_players(state, acc.id, &auth.key, &req.local_players)?;
    if req.role == JoinRole::Spectator && !local_players.is_empty() {
        return Err(ApiError::bad("spectators hold no seat, so they bring no local players"));
    }
    // Read before taking the room lock, which never wraps the database's. A room
    // keeps its host, so this cannot go stale.
    // A room of a beta game is not there for a request without the key.
    let host = state
        .rooms
        .lock()
        .unwrap()
        .by_id
        .get(room_id)
        .filter(|r| crate::access::visible(state, &r.game))
        .map(|r| r.host)
        .ok_or_else(|| ApiError::not_found("no such room"))?;
    let relation = crate::friends::relation(state, host, acc.id)?;
    let local_blocked = {
        let db = state.db();
        local_players.iter().map(|p| crate::friends::has_blocked(&db, host, p.account)).collect::<Result<Vec<_>, _>>()?.contains(&true)
    };
    let mut rooms = state.rooms.lock().unwrap();
    let room = rooms.by_id.get_mut(room_id).ok_or_else(|| ApiError::not_found("no such room"))?;
    // No code or invite opens this: anyone but a friend, blocked accounts above
    // all, finds no such room.
    if room.visibility == Visibility::Friends && acc.id != room.host && (!relation.friend || relation.blocked || local_blocked) {
        return Err(ApiError::not_found("no such room"));
    }
    if let Some(theirs) = room.rules.as_deref()
        && !req.rules.is_empty()
        && !req.rules.iter().any(|r| r == theirs)
    {
        let mut e = ApiError::conflict(format!("this room plays rules {theirs}, your build has rules {}", req.rules.join(", ")));
        e.room = Some(warpzone_protocol::api::RoomRules { rules: theirs.to_string(), game_version: room.game_version.clone() });
        return Err(e);
    }
    if room.banned.contains(&acc.id) || local_players.iter().any(|p| room.banned.contains(&p.account)) {
        return Err(ApiError::forbidden("the host removed you from this room"));
    }
    if acc.id == room.host {
        // The same account on another device (a linked phone joining the
        // tablet's room) would take the host's seat over: both devices then
        // sat as host, each waiting for an opponent. One account plays once.
        if room.members.get(&acc.id).is_some_and(|h| h.key != auth.key) {
            return Err(ApiError::conflict(
                "this room is hosted by your own player on another device; play here as another player (unlink this device or switch players in the launcher)",
            ));
        }
        if let Some(h) = room.members.get_mut(&acc.id) {
            h.key = auth.key.clone();
            if !candidates.is_empty() {
                h.candidates = candidates;
            }
            h.local_players = local_players;
        }
        return Ok(JoinResponse::Joined(room.joined_as_host(state)));
    }
    let code_ok = req.code.as_deref().map(names::normalize_code).is_some_and(|c| room.code.as_deref() == Some(c.as_str()));
    let invite_ok = req.invite.as_deref() == Some(room.secret.as_str());
    let member = room.members.contains_key(&acc.id);
    let approved = room.approved.contains(&acc.id) || member;
    if req.role == JoinRole::Spectator {
        if member {
            return Err(ApiError::conflict("you are playing in this room; leave it to watch"));
        }
        // The room decides who may watch, whatever its entry rule says. An
        // unlisted room stays hidden, except from the friends it lets watch.
        let friend_watches = room.spectators == Spectators::Friends && relation.friend;
        if room.visibility == Visibility::Unlisted && !(code_ok || invite_ok || approved || friend_watches) {
            return Err(ApiError::not_found("no such room"));
        }
        let allowed = match room.spectators {
            Spectators::Nobody => false,
            Spectators::Friends => friend_watches,
            Spectators::Everyone => !relation.blocked,
        };
        if !allowed {
            return Err(ApiError::forbidden("this room does not allow you to watch"));
        }
        if !room.watchers.contains_key(&acc.id) && room.watchers.len() as u32 >= room.max_spectators {
            return Err(ApiError::conflict("this room has all the spectators it allows"));
        }
        return Ok(JoinResponse::Joined(rooms.add_watcher(state, room_id, acc.id, acc.username, acc.created, auth.key.clone(), candidates)));
    }
    if room.visibility == Visibility::Unlisted && !(code_ok || invite_ok || approved) {
        return Err(ApiError::not_found("no such room"));
    }
    if !member {
        if room.closed_to_joins && !approved {
            return Err(ApiError::forbidden("this game has already started"));
        }
        if room.members.len() as u32 >= room.max_players {
            return Err(ApiError::conflict("the room is full"));
        }
    }
    let allowed = invite_ok
        || approved
        || match room.entry {
            Entry::Open => true,
            Entry::Code => code_ok,
            Entry::Approve => false,
        };
    if !allowed {
        if room.entry == Entry::Code {
            return Err(ApiError::forbidden("wrong join code"));
        }
        // Knock: the host decides.
        let knock = hex::encode(rand::random::<[u8; 8]>());
        state.events.push(
            &principal_account(room.host),
            ServerEvent::Knock { room: room.id.clone(), knock: knock.clone(), account: acc.id, username: acc.username.clone(), since: acc.created },
        );
        room.knocks
            .insert(knock.clone(), Knock { account: acc.id, username: acc.username, since: acc.created, key: auth.key.clone(), candidates, local_players, at: Instant::now() });
        return Ok(JoinResponse::Knocking { room: room.info(), knock });
    }
    let joined = rooms.add_member(state, room_id, acc.id, acc.username, acc.created, auth.key.clone(), candidates);
    rooms.set_local_players(room_id, acc.id, local_players);
    Ok(JoinResponse::Joined(joined))
}

pub async fn join(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    auth: Auth,
    Path(id): Path<String>,
    Json(req): Json<JoinRequest>,
) -> ApiResult<JoinResponse> {
    if req.code.is_some() || req.invite.is_some() {
        let ip = client_ip(&state, &headers, peer);
        state.limiter.check(&format!("guess:{ip}"), state.cfg.limits.code_guesses_per_ip_per_minute, Duration::from_secs(60))?;
    }
    Ok(Json(do_join(&state, &auth, &id, &req)?))
}

pub async fn join_by_code(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    auth: Auth,
    Json(req): Json<JoinByCode>,
) -> ApiResult<JoinResponse> {
    let ip = client_ip(&state, &headers, peer);
    state.limiter.check(&format!("guess:{ip}"), state.cfg.limits.code_guesses_per_ip_per_minute, Duration::from_secs(60))?;
    let code = names::normalize_code(&req.code);
    let id = state.rooms.lock().unwrap().by_code.get(&code).cloned().ok_or_else(|| ApiError::not_found("no room with that code"))?;
    let jr = JoinRequest { code: Some(code), invite: None, candidates: req.candidates, local_players: req.local_players, role: req.role, rules: req.rules };
    Ok(Json(do_join(&state, &auth, &id, &jr)?))
}

pub async fn decide_knock(
    State(state): State<AppState>,
    auth: Auth,
    Path((id, knock)): Path<(String, String)>,
    Json(req): Json<KnockDecision>,
) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?.clone();
    let mut rooms = state.rooms.lock().unwrap();
    let room = rooms.by_id.get_mut(&id).ok_or_else(|| ApiError::not_found("no such room"))?;
    if room.host != acc.id {
        return Err(ApiError::forbidden("only the host decides"));
    }
    let k = room.knocks.remove(&knock).ok_or_else(|| ApiError::not_found("no such knock"))?;
    if !req.accept || room.members.len() as u32 >= room.max_players {
        state.events.push(&principal_account(k.account), ServerEvent::KnockResult { room: id.clone(), accepted: false, joined: None });
        return Ok(Json(serde_json::json!({ "accepted": false })));
    }
    room.approved.insert(k.account);
    let joined = rooms.add_member(&state, &id, k.account, k.username, k.since, k.key, k.candidates);
    rooms.set_local_players(&id, k.account, k.local_players);
    state.events.push(&principal_account(k.account), ServerEvent::KnockResult { room: id.clone(), accepted: true, joined: Some(Box::new(joined)) });
    Ok(Json(serde_json::json!({ "accepted": true })))
}

pub async fn heartbeat(State(state): State<AppState>, auth: Auth, Path(id): Path<String>, Json(req): Json<Heartbeat>) -> ApiResult<RoomInfo> {
    let acc = auth.account()?.clone();
    check_spectators(req.spectator_delay_s, req.max_spectators)?;
    let mut rooms = state.rooms.lock().unwrap();
    let room = rooms.by_id.get_mut(&id).ok_or_else(|| ApiError::not_found("no such room"))?;
    if room.host != acc.id {
        return Err(ApiError::forbidden("only the host sends heartbeats"));
    }
    room.beat = Instant::now();
    if let Some(s) = req.spectators {
        room.spectators = s;
    }
    if let Some(d) = req.spectator_delay_s {
        room.spectator_delay_s = if room.ranked { d.max(RANKED_SPECTATOR_DELAY) } else { d };
    }
    if let Some(m) = req.max_spectators {
        room.max_spectators = m;
    }
    if let Some(m) = req.metadata {
        check_metadata(&state, &m)?;
        room.metadata = m;
    }
    if let Some(r) = req.rules
        && room.rules.as_ref() != Some(&r)
    {
        check_rules(Some(&r))?;
        if room.ranked {
            return Err(ApiError::bad("a ladder match keeps its rules number"));
        }
        room.rules = Some(r);
    }
    if let Some(c) = req.candidates {
        let c = valid_candidates(&c)?;
        if let Some(h) = room.members.get_mut(&acc.id) {
            h.candidates = c.clone();
        }
        for g in room.members.keys().chain(room.watchers.keys()).filter(|a| **a != acc.id) {
            state.events.push(&principal_account(*g), ServerEvent::PeerCandidates { room: id.clone(), account: acc.id, candidates: c.clone() });
        }
    }
    if let Some(c) = req.closed_to_joins {
        room.closed_to_joins = c;
    }
    let gone: Vec<i64> = match &req.connected {
        // A guest that joined moments ago may not have reached the host yet.
        Some(list) => room
            .members
            .values()
            .chain(room.watchers.values())
            .filter(|m| m.account != acc.id && !list.contains(&m.account) && m.joined.elapsed() > Duration::from_secs(30))
            .map(|m| m.account)
            .collect(),
        None => Vec::new(),
    };
    for a in gone {
        rooms.remove_member(&state, &id, a);
    }
    let room = &rooms.by_id[&id];
    let info = room.info();
    let game = room.game.clone();
    // Everybody playing is online, and in this game.
    let players: Vec<i64> = room.members.values().flat_map(|m| std::iter::once(m.account).chain(m.local_players.iter().map(|p| p.account))).collect();
    drop(rooms);
    crate::friends::touch_room(&state, &game, &players);
    Ok(Json(info))
}

/// A member names its further local players again (a seat picked its
/// account after the join, or left): replaces its list. Checked like the
/// list of a join — signed for this device, accounts not banned or blocking
/// the host — and a full room stays full: local players take no member slot.
pub async fn local_players(State(state): State<AppState>, auth: Auth, Path(id): Path<String>, Json(req): Json<LocalPlayersUpdate>) -> ApiResult<RoomInfo> {
    let acc = auth.account()?.clone();
    let local_players = crate::accounts::verify_local_players(&state, acc.id, &auth.key, &req.local_players)?;
    let host = {
        let rooms = state.rooms.lock().unwrap();
        let room = rooms.by_id.get(&id).ok_or_else(|| ApiError::not_found("no such room"))?;
        if !room.members.contains_key(&acc.id) {
            return Err(ApiError::forbidden("only players in the room name local players"));
        }
        if local_players.iter().any(|p| room.banned.contains(&p.account)) {
            return Err(ApiError::forbidden("a local player is banned from this room"));
        }
        room.host
    };
    if host != acc.id {
        let db = state.db();
        if local_players.iter().map(|p| crate::friends::has_blocked(&db, host, p.account)).collect::<Result<Vec<_>, _>>()?.contains(&true) {
            return Err(ApiError::forbidden("the host does not play with a local player"));
        }
    }
    let mut rooms = state.rooms.lock().unwrap();
    rooms.set_local_players(&id, acc.id, local_players);
    let info = rooms.by_id.get(&id).ok_or_else(|| ApiError::not_found("no such room"))?.info();
    Ok(Json(info))
}

pub async fn candidates(State(state): State<AppState>, auth: Auth, Path(id): Path<String>, Json(req): Json<Candidates>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?.clone();
    let c = valid_candidates(&req.candidates)?;
    let mut rooms = state.rooms.lock().unwrap();
    let room = rooms.by_id.get_mut(&id).ok_or_else(|| ApiError::not_found("no such room"))?;
    let m = room.members.get_mut(&acc.id).or_else(|| room.watchers.get_mut(&acc.id)).ok_or_else(|| ApiError::forbidden("not a member"))?;
    m.candidates = c.clone();
    let targets: Vec<i64> =
        if acc.id == room.host { room.members.keys().chain(room.watchers.keys()).copied().filter(|a| *a != acc.id).collect() } else { vec![room.host] };
    for t in targets {
        state.events.push(&principal_account(t), ServerEvent::PeerCandidates { room: id.clone(), account: acc.id, candidates: c.clone() });
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn leave(State(state): State<AppState>, auth: Auth, Path(id): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?.clone();
    let mut rooms = state.rooms.lock().unwrap();
    if !rooms.by_id.get(&id).is_some_and(|r| r.has(acc.id)) {
        return Err(ApiError::not_found("not in that room"));
    }
    rooms.remove_member(&state, &id, acc.id);
    Ok(Json(serde_json::json!({ "left": id })))
}

pub async fn close(State(state): State<AppState>, auth: Auth, Path(id): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?.clone();
    let mut rooms = state.rooms.lock().unwrap();
    let room = rooms.by_id.get(&id).ok_or_else(|| ApiError::not_found("no such room"))?;
    if room.host != acc.id {
        return Err(ApiError::forbidden("only the host closes a room"));
    }
    rooms.close(&state, &id);
    Ok(Json(serde_json::json!({ "closed": id })))
}

pub async fn kick(State(state): State<AppState>, auth: Auth, Path(id): Path<String>, Json(req): Json<Kick>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?.clone();
    let mut rooms = state.rooms.lock().unwrap();
    let room = rooms.by_id.get_mut(&id).ok_or_else(|| ApiError::not_found("no such room"))?;
    if room.host != acc.id {
        return Err(ApiError::forbidden("only the host kicks"));
    }
    if req.account == acc.id {
        return Err(ApiError::bad("you cannot kick yourself"));
    }
    if req.ban {
        room.banned.insert(req.account);
    }
    room.approved.remove(&req.account);
    rooms.remove_member(&state, &id, req.account);
    state.events.push(&principal_account(req.account), ServerEvent::Kicked { room: id.clone(), banned: req.ban });
    Ok(Json(serde_json::json!({ "kicked": req.account })))
}
