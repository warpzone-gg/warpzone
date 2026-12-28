//! The game-facing session.
//!
//! ```no_run
//! use warpzone_core::client::{Client, Config, Event};
//! let mut c = Client::new(Config::new("my-game", "0.3.0")).unwrap();
//! c.host(Default::default());
//! loop {
//!     c.poll();
//!     while let Some(e) = c.next_event() {
//!         match e {
//!             Event::PeerData { peer, data, .. } => { /* game input */ let _ = (peer, data); }
//!             _ => {}
//!         }
//!     }
//!     # break;
//! }
//! ```
//!
//! Everything slow (HTTP) runs on two service threads; `poll` only moves
//! results into the event queue and drives the UDP transport. Requests return
//! immediately; their outcome arrives as an [`Event`].
//!
//! A game that stops calling `poll` for a while (a large match loading on the
//! main thread) stays in its room: a keeper thread drives the transport and
//! the host's heartbeat in its place, and what arrives meanwhile waits for the
//! next `poll`. Only after [`Client::set_hang_limit`] (default
//! [`DEFAULT_HANG_LIMIT`]) without a `poll` does the session count the game as
//! hung and let the room see it go.

use crate::api::Api;
use crate::identity::Identity;
use crate::modstore::ModStore;
use crate::net::{Net, NetEvent, PeerId, PeerSpec};
use crate::{Error, Result};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};
use warpzone_protocol::api::*;
use warpzone_protocol::mods::Lockfile;

#[path = "client_lan.rs"]
mod lan_mode;
use crate::lan::is_lan_room;

#[derive(Clone)]
pub struct Config {
    pub server: String,
    pub game: String,
    pub game_version: String,
    /// The build's rules numbers (`warpzone_protocol::api::valid_rules_list`),
    /// one per game or mode it plays with rules of their own: rooms, joins and
    /// the ladder match builds by them instead of by the exact version. The
    /// first is the one it hosts and queues with until
    /// [`Client::select_rules`] picks another. Empty: the version decides.
    pub rules: Vec<String>,
    /// Defaults to the user's shared identity.
    pub identity: Option<Arc<Identity>>,
    /// Join match rooms automatically when matchmaking finds a match.
    pub auto_join_matches: bool,
}

impl Config {
    pub fn new(game: &str, game_version: &str) -> Config {
        Config { server: crate::server_url(), game: game.into(), game_version: game_version.into(), rules: Vec::new(), identity: None, auto_join_matches: true }
    }
}

/// A further account playing on this device (one seat each, design §5):
/// named to the server when hosting or joining a room, so the room (and a
/// ladder) knows every human at the machine. Make one with
/// [`crate::accounts::Accounts::local_seat`].
#[derive(Clone)]
pub struct LocalSeat {
    /// Its server account id.
    pub account_id: i64,
    pub identity: Arc<Identity>,
}

/// The peer channel of the spectator stream (reserved, see
/// [`crate::tunnel::TUNNEL_CHANNEL`] for its neighbours). A host sends it to
/// spectators only; `warpzone_kit::spectate` is what speaks it.
pub const SPECTATOR_CHANNEL: u8 = 254;

/// Options for hosting.
#[derive(Clone, Debug, Default)]
pub struct HostOptions {
    pub max_players: u32,
    pub visibility: Visibility,
    pub entry: Entry,
    pub audience: Audience,
    pub preset: Option<String>,
    pub metadata: std::collections::BTreeMap<String, String>,
    pub lockfile: Option<String>,
    pub staged: bool,
    /// Who may watch.
    pub spectators: Spectators,
    /// How far the spectator stream lags behind the game, seconds. Ladder rooms
    /// stay at [`RANKED_SPECTATOR_DELAY`] or above.
    pub spectator_delay_s: u32,
    /// `None`: [`DEFAULT_MAX_SPECTATORS`].
    pub max_spectators: Option<u32>,
}

#[derive(Debug, Clone)]
pub enum Event {
    /// Logged in. `account` is `None` until a username is registered.
    LoggedIn {
        account: Option<Account>,
        roles: Vec<String>,
    },
    Registered(Account),
    RoomHosted {
        room: RoomInfo,
        code: Option<String>,
        invite: String,
    },
    /// We are in a room (as host after `RoomHosted`, or as guest).
    RoomJoined {
        room: RoomInfo,
        host: bool,
    },
    /// Waiting for the host to accept our knock.
    Knocking {
        room: RoomInfo,
    },
    KnockDenied {
        room: String,
    },
    /// Host: somebody knocks; answer with [`Client::answer_knock`].
    Knock {
        knock: String,
        account: i64,
        username: String,
        /// When the account was created (Unix time); 0: not known (LAN, older servers).
        since: i64,
    },
    PeerJoined {
        peer: PeerId,
        account: i64,
        username: String,
        /// When the account was created (Unix time); 0: not known.
        since: i64,
    },
    PeerConnected {
        peer: PeerId,
        relayed: bool,
    },
    PeerPathChanged {
        peer: PeerId,
        relayed: bool,
    },
    PeerData {
        peer: PeerId,
        channel: u8,
        data: Vec<u8>,
        reliable: bool,
    },
    PeerLeft {
        peer: PeerId,
        account: i64,
    },
    /// Host: somebody started watching. Spectators are never in
    /// [`Client::peers`], get nothing from [`Client::broadcast`], and what they
    /// send is dropped (except on the channels of
    /// [`Client::accept_spectator_data`]): only the stream goes to them.
    SpectatorJoined {
        peer: PeerId,
        account: i64,
        username: String,
    },
    SpectatorConnected {
        peer: PeerId,
        relayed: bool,
    },
    SpectatorLeft {
        peer: PeerId,
        account: i64,
    },
    /// Host: the room as the server has it after [`Client::set_spectators`],
    /// with the delay it holds to (ladder rooms keep at least 120 s).
    RoomUpdated(RoomInfo),
    RoomClosed {
        room: String,
    },
    Kicked {
        room: String,
        banned: bool,
    },
    RoomList(Vec<RoomInfo>),
    Queued(QueueStatus),
    MatchFound {
        match_id: String,
        queue: String,
        room: String,
        host: bool,
        teams: Vec<Vec<String>>,
    },
    MatchFinished {
        match_id: String,
        state: String,
    },
    MatchReported(MatchInfo),
    ScoreSubmitted {
        board: String,
        result: ScoreSubmitted,
    },
    Standings(StandingsResponse),
    Board(BoardResponse),
    Update(UpdateInfo),
    ModsProgress {
        done: u64,
        total: u64,
    },
    ModsSynced {
        lockfile: Lockfile,
        paths: Vec<PathBuf>,
    },
    /// Somebody wants to be friends: [`Api::answer_friend_request`] with `id`.
    FriendRequest {
        id: i64,
        username: String,
        server: Option<String>,
    },
    /// Somebody accepted a friend request.
    FriendAccepted {
        username: String,
        server: Option<String>,
    },
    /// A friend came online, went offline, changed game or went away.
    FriendPresence {
        username: String,
        server: Option<String>,
        online: bool,
        game: Option<String>,
        /// Online but away; false from servers before 0.3.101.
        away: bool,
    },
    /// Answer to [`Client::request_friends`].
    Friends(FriendList),
    /// A join was refused because the room plays rules this build does not
    /// list ([`Client::set_rules`]): its rules number and the version of the
    /// host's build. An `Error` with op `join`, code `conflict` follows. A
    /// release with these rules can be found with
    /// [`crate::api::Api::release_for_rules`].
    OtherRules {
        rules: String,
        game_version: String,
    },
    /// A request failed. `op` names it (`host`, `join`, ...).
    Error {
        op: String,
        code: String,
        message: String,
    },
}

enum Cmd {
    Login,
    Register(String),
    Host(CreateRoom, Vec<LocalSeat>, u64),
    /// `seats`: the further local players, proven to THIS server; empty when
    /// visiting another server (local players are a home-server feature).
    Join {
        room: String,
        req: JoinRequest,
        seats: Vec<LocalSeat>,
        visit_id: u64,
    },
    JoinCode {
        code: String,
        role: JoinRole,
        candidates: Vec<String>,
        visit_id: u64,
        seats: Vec<LocalSeat>,
        rules: Vec<String>,
    },
    Resolve {
        authority: String,
        then: Then,
        visit_id: u64,
    },
    Knock {
        room: String,
        knock: String,
        accept: bool,
    },
    Heartbeat {
        room: String,
        hb: Heartbeat,
    },
    Presence(PresenceUpdate),
    Friends,
    Candidates {
        room: String,
        candidates: Vec<String>,
    },
    LocalPlayers {
        room: String,
        seats: Vec<LocalSeat>,
    },
    Leave(String),
    Close(String),
    Kick {
        room: String,
        account: i64,
        ban: bool,
    },
    List {
        has_space: bool,
    },
    QueueJoin(QueueJoin),
    QueueLeave,
    Report {
        match_id: String,
        report: MatchReport,
    },
    Score {
        board: String,
        submit: ScoreSubmit,
    },
    Standings {
        queue: String,
        season: Option<String>,
    },
    Board {
        board: String,
        ruleset: String,
        season: String,
    },
    Updates {
        current: String,
    },
    SyncMods {
        hash: Option<String>,
        lockfile: Option<Lockfile>,
    },
    /// Sent by `Drop` after the goodbyes: answered once everything queued
    /// before it went out, so dropping a client waits for its room to close.
    Flush(Sender<()>),
}

/// How long dropping a client waits at most for its room to close
/// (`wz_destroy` right before the process exits).
const GOODBYE_WAIT: Duration = Duration::from_secs(3);

/// What to do on a room's server once the session moved there.
#[derive(Debug)]
enum Then {
    Join { room: String, req: JoinRequest },
    JoinCode { code: String, role: JoinRole },
}

enum Msg {
    Event(Event),
    /// Move the session to the server at this URL, then do `then`.
    Retarget {
        server: String,
        then: Then,
        /// The join this belongs to; a newer join (or host, leave) wins.
        visit_id: u64,
    },
    Joined {
        joined: Joined,
        host: bool,
    },
    Hosted(CreatedRoom),
    Server(ServerEvent),
    Ready {
        info: ServerInfo,
    },
    /// A heartbeat for this room went through.
    Beat {
        room: String,
    },
    /// The server cannot be reached: do this on the LAN instead.
    Offline(OfflineOp),
}

enum OfflineOp {
    Host(CreateRoom, u64),
    Join { room: String, req: JoinRequest, visit_id: u64 },
    JoinCode { code: String, role: JoinRole, visit_id: u64 },
    List,
}

/// An error that means "no server here" rather than "the server said no".
fn unreachable(e: &Error) -> bool {
    e.code() == "network"
}

struct RoomState {
    id: String,
    host: bool,
    session: PeerSession,
    peers: HashMap<i64, PeerId>,
    /// What the server told us about each peer, to re-add one that timed out.
    infos: HashMap<i64, PeerInfo>,
    /// Peers re-added after a timeout that have not connected since.
    retried: HashSet<i64>,
    /// Host: the accounts in `peers` that only watch.
    watching: HashSet<i64>,
    /// The last heartbeat the server accepted (or when we joined).
    beat_ok: Instant,
}

/// How long the game may go without [`Client::poll`] before the session takes
/// it for hung and stops keeping its room alive (peers see it leave 15 s
/// later; a host's room closes when the server misses its heartbeats).
pub const DEFAULT_HANG_LIMIT: Duration = Duration::from_secs(300);

/// The keeper steps in once the game has not polled for this long.
const KEEP_AFTER: Duration = Duration::from_millis(100);
const KEEP_EVERY: Duration = Duration::from_millis(20);
const BEAT_EVERY: Duration = Duration::from_secs(15);

/// What has to keep running while the game does not poll: the peer transport
/// and the heartbeat of a server room. Shared with the keeper thread; lock
/// `net` before `beat`, and never call back into the client while holding one.
struct Live {
    net: Mutex<Option<Net>>,
    beat: Mutex<Option<Beat>>,
    /// The last `Client::poll`, and the hang limit.
    polled: Mutex<(Instant, Duration)>,
}

/// Heartbeat state of the server room we are in.
struct Beat {
    room: String,
    host: bool,
    last_beat: Instant,
    sent_candidates: Vec<String>,
    tx: Sender<Cmd>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Live {
    fn net(&self) -> MutexGuard<'_, Option<Net>> {
        lock(&self.net)
    }

    /// Drive the transport and send what the room's heartbeat needs. Net
    /// events stay queued in `Net` for the game's next `poll`.
    fn keep(&self) {
        let mut net = self.net();
        let Some(net) = net.as_mut() else { return };
        net.poll();
        self.beat(net);
    }

    /// Heartbeats (host) and candidate updates (STUN finished later).
    fn beat(&self, net: &Net) {
        let mut beat = lock(&self.beat);
        let Some(b) = beat.as_mut() else { return };
        let cands = net.candidates();
        let changed = cands != b.sent_candidates && !cands.is_empty();
        let due = b.last_beat.elapsed() > BEAT_EVERY;
        if b.host && (due || changed) {
            // Peers we still know (connected or connecting); the server
            // drops members missing from this list after a grace period.
            let report = due.then(|| net.accounts());
            b.last_beat = Instant::now();
            let hb = Heartbeat { candidates: changed.then(|| cands.clone()), connected: report, ..Default::default() };
            b.sent_candidates = cands;
            let _ = b.tx.send(Cmd::Heartbeat { room: b.room.clone(), hb });
        } else if !b.host && changed {
            b.sent_candidates = cands.clone();
            let _ = b.tx.send(Cmd::Candidates { room: b.room.clone(), candidates: cands });
        }
    }
}

/// Polls in the game's place while it does not, until the hang limit or the
/// client is gone.
fn spawn_keeper(live: Weak<Live>) {
    let _ = std::thread::Builder::new().name("warpzone-keeper".into()).spawn(move || {
        loop {
            std::thread::sleep(KEEP_EVERY);
            let Some(live) = live.upgrade() else { return };
            let (polled, limit) = *lock(&live.polled);
            let idle = polled.elapsed();
            if idle >= KEEP_AFTER && idle < limit {
                live.keep();
            }
        }
    });
}

pub struct Client {
    cfg: Config,
    api: Arc<Api>,
    tx: Sender<Cmd>,
    rx: Receiver<Msg>,
    /// The peer transport (`net`) and heartbeat, shared with the keeper.
    live: Arc<Live>,
    /// `force_relay`, kept for a `Net` that is created later.
    relay_only: bool,
    /// Testing: put the peer socket behind an emulated NAT ([`Client::emulate_nat`]).
    nat: Option<crate::natsim::NatSpec>,
    events: VecDeque<Event>,
    room: Option<RoomState>,
    stop: Arc<AtomicBool>,
    identity: Arc<Identity>,
    pending_net: Vec<Msg>,
    local_seats: Vec<LocalSeat>,
    /// Room events that arrived before the room's join answer (the events
    /// stream and the join request race; ranked rooms are joined by all
    /// players at once). Replayed when we join that room.
    early: Vec<(Instant, ServerEvent)>,
    /// The player's own server. `api` is another server's while we visit a
    /// room there (docs/federation.md).
    home: Arc<Api>,
    /// Rooms of other servers from the last listing: id → server URL.
    room_servers: HashMap<String, String>,
    /// A join waiting for the new server's UDP side (after a retarget).
    after_ready: Option<Then>,
    /// The next `LoggedIn` comes from a retarget: the game already had one.
    quiet_login: bool,
    /// Counts joins, hosts and leaves: a server move answers only the latest.
    intent: u64,
    /// What [`Client::set_presence`] said last, so changing one part keeps the
    /// other: the server takes a missing game for "not playing".
    presence_game: Option<String>,
    /// The rules number it plays now ([`Client::select_rules`]).
    playing_rules: Option<String>,
    /// Rooms on the local network, for when the server cannot be reached.
    lan: lan_mode::LanState,
    /// Whether this session ever queued a room goodbye (or a host request):
    /// only then does `Drop` wait for the service thread.
    goodbyes: bool,
    /// Host: the channels on which spectators may talk to the game
    /// ([`Client::accept_spectator_data`]).
    spectator_channels: Vec<u8>,
}

/// How long an early room event is kept, and how many.
const EARLY_KEEP: Duration = Duration::from_secs(60);
const EARLY_MAX: usize = 256;

/// A host whose heartbeats have not gone through for this long has lost its
/// room: the server closes rooms 45 s after the last one (and tells everyone
/// but a host it cannot reach).
const BEAT_LOST: Duration = Duration::from_secs(50);

/// The room a room-scoped server event belongs to.
fn event_room(e: &ServerEvent) -> Option<&str> {
    match e {
        ServerEvent::Knock { room, .. }
        | ServerEvent::PeerJoined { room, .. }
        | ServerEvent::PeerLeft { room, .. }
        | ServerEvent::PeerCandidates { room, .. }
        | ServerEvent::RoomClosed { room }
        | ServerEvent::Kicked { room, .. } => Some(room),
        _ => None,
    }
}

impl Client {
    pub fn new(cfg: Config) -> Result<Client> {
        let identity = match &cfg.identity {
            Some(i) => i.clone(),
            None => Arc::new(Identity::shared()?),
        };
        let api = Arc::new(Api::new(&cfg.server, identity.clone()));
        let playing_rules = cfg.rules.first().cloned();
        let (tx, cmd_rx) = channel::<Cmd>();
        let (msg_tx, rx) = channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        spawn_service(api.clone(), cfg.clone(), cmd_rx, msg_tx, stop.clone());
        tx.send(Cmd::Login).ok();
        let live = Arc::new(Live { net: Mutex::new(None), beat: Mutex::new(None), polled: Mutex::new((Instant::now(), DEFAULT_HANG_LIMIT)) });
        spawn_keeper(Arc::downgrade(&live));
        Ok(Client {
            cfg,
            home: api.clone(),
            api,
            tx,
            rx,
            live,
            relay_only: crate::net::relay_forced_by_env(),
            nat: None,
            events: VecDeque::new(),
            room: None,
            stop,
            identity,
            pending_net: Vec::new(),
            local_seats: Vec::new(),
            early: Vec::new(),
            spectator_channels: Vec::new(),
            room_servers: HashMap::new(),
            after_ready: None,
            quiet_login: false,
            intent: 0,
            presence_game: None,
            playing_rules,
            lan: Default::default(),
            goodbyes: false,
        })
    }

    /// The server this session talks to now: the home server, or the
    /// server of a room on another server while we are in it.
    pub fn server(&self) -> &str {
        self.api.base()
    }

    /// Whether we are visiting a room on another server.
    pub fn is_away(&self) -> bool {
        !Arc::ptr_eq(&self.api, &self.home)
    }

    /// Move the whole session (HTTP, events, UDP) to `url`; home if it is the
    /// home server.
    fn retarget(&mut self, url: &str) {
        let home = crate::federation::same_server(self.home.base(), url);
        if (home && !self.is_away()) || (!home && self.api.base() == url) {
            return;
        }
        let api = if home { self.home.clone() } else { Arc::new(Api::with_home(url, self.identity.clone(), self.home.clone())) };
        log::info!("session moves to {}", api.base());
        // The old threads finish the goodbyes already queued, then stop.
        self.stop.store(true, Ordering::SeqCst);
        let (tx, cmd_rx) = channel::<Cmd>();
        let (msg_tx, rx) = channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        spawn_service(api.clone(), self.cfg.clone(), cmd_rx, msg_tx, stop.clone());
        tx.send(Cmd::Login).ok();
        self.api = api;
        self.tx = tx;
        self.rx = rx;
        self.stop = stop;
        *self.live.net() = None;
        *lock(&self.live.beat) = None;
        self.pending_net.clear();
        self.after_ready = None;
        self.quiet_login = true;
    }

    fn go_home(&mut self) {
        if self.is_away() {
            let home = self.home.base().to_string();
            self.retarget(&home);
        }
    }

    /// Run `then` on the server at `url` (now, if we are there).
    fn visit(&mut self, url: &str, then: Then) {
        let here = crate::federation::same_server(self.api.base(), url);
        if !here {
            self.retarget(url);
            self.after_ready = Some(then);
            return;
        }
        if self.live.net().is_none() {
            self.after_ready = Some(then);
        } else {
            self.run_then(then);
        }
    }

    /// Local players go with a join only on the home server: their accounts
    /// (and the proofs signed for this server's key) live there.
    fn seats_here(&self) -> Vec<LocalSeat> {
        if self.is_away() { Vec::new() } else { self.local_seats.clone() }
    }

    /// The server refuses local players on a spectator: they hold no seat.
    fn seats_for(&self, role: JoinRole) -> Vec<LocalSeat> {
        if role == JoinRole::Spectator { Vec::new() } else { self.seats_here() }
    }

    fn run_then(&mut self, then: Then) {
        let candidates = self.candidates();
        match then {
            Then::Join { room, mut req } => {
                req.candidates = candidates;
                let seats = self.seats_for(req.role);
                self.cmd(Cmd::Join { room, req, seats, visit_id: self.intent });
            }
            Then::JoinCode { code, role } => {
                let seats = self.seats_for(role);
                self.cmd(Cmd::JoinCode { code, role, candidates, visit_id: self.intent, seats, rules: self.cfg.rules.clone() });
            }
        }
    }

    /// The HTTP API, for anything this session type does not wrap. Its calls
    /// block: use them from another thread, or only outside a frame loop.
    pub fn api(&self) -> Arc<Api> {
        self.api.clone()
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    /// Without a server: the account this device last had, or a stand-in
    /// (negative id) with its local name, as LAN rooms know it.
    pub fn account(&self) -> Option<Account> {
        self.api.account().or_else(|| {
            let (id, username) = self.lan.me.clone().filter(|_| self.lan.offline)?;
            Some(Account { id, username, created: 0 })
        })
    }

    pub fn game(&self) -> &str {
        &self.cfg.game
    }

    pub fn game_version(&self) -> &str {
        &self.cfg.game_version
    }

    /// The build's rules numbers ([`Config::rules`]).
    pub fn rules(&self) -> &[String] {
        &self.cfg.rules
    }

    /// Set the build's rules numbers ([`Config::rules`]) for the next host,
    /// join and queue: one (`Some("7")`, `["7"]`) or several (`["s2", "w"]`);
    /// none, or invalid ones: the version decides. Also picks the first as
    /// the number it plays now ([`Client::select_rules`]).
    pub fn set_rules<I: IntoIterator<Item = S>, S: Into<String>>(&mut self, rules: I) {
        let list: Vec<String> = rules.into_iter().map(Into::into).collect();
        self.cfg.rules = if warpzone_protocol::api::valid_rules_list(&list) { list } else { Vec::new() };
        self.playing_rules = self.cfg.rules.first().cloned();
    }

    /// The rules number this build plays now: the one its next hosted room,
    /// queue entry and replay carry.
    pub fn playing_rules(&self) -> Option<&str> {
        self.playing_rules.as_deref()
    }

    /// Pick which of the build's rules numbers it plays now (the player chose
    /// another game or mode). The host of a room changes the room's number
    /// with it, as with [`Client::set_metadata`]; guests whose builds do not
    /// list it can no longer join. A number not in [`Client::rules`] is ignored.
    pub fn select_rules(&mut self, rules: &str) {
        if !self.cfg.rules.iter().any(|r| r == rules) {
            log::warn!("select_rules({rules}): not one of the build's rules numbers {:?}", self.cfg.rules);
            return;
        }
        self.playing_rules = Some(rules.to_string());
        if self.in_lan_room() {
            return self.lan_set_rules(rules);
        }
        if let Some(r) = &self.room
            && r.host
        {
            self.cmd(Cmd::Heartbeat { room: r.id.clone(), hb: Heartbeat { rules: Some(rules.to_string()), ..Default::default() } });
        }
    }

    fn cmd(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    /// The further accounts playing on this device, named in the next
    /// `host`/`join` (servers with the `local_players` feature check and
    /// keep them; older ones ignore them). Unregistered accounts cannot be
    /// named: leave them out. In a room already (a seat picked its account
    /// after the join), the room learns the new list too
    /// (`local_players_update` servers; a refusal comes as
    /// `Error { op: "local_players" }`, older servers are left alone).
    pub fn set_local_players(&mut self, seats: Vec<LocalSeat>) {
        let changed = !same_seats(&self.local_seats, &seats);
        self.local_seats = seats;
        if !changed || self.lan.offline || self.is_away() {
            return;
        }
        if let Some(r) = self.room.as_ref().filter(|r| r.session.role != Role::Spectator && !is_lan_room(&r.id)) {
            let room = r.id.clone();
            self.cmd(Cmd::LocalPlayers { room, seats: self.local_seats.clone() });
        }
    }

    pub fn register(&self, username: &str) {
        self.cmd(Cmd::Register(username.into()));
    }

    fn candidates(&self) -> Vec<String> {
        self.live.net().as_ref().map(|n| n.candidates()).unwrap_or_default()
    }

    /// Host a room. Result: `RoomHosted` then `RoomJoined`, or `Error`.
    pub fn host(&mut self, o: HostOptions) {
        self.intent += 1;
        self.leave_current();
        // Rooms are hosted on the home server.
        self.go_home();
        let req = CreateRoom {
            game: self.cfg.game.clone(),
            game_version: self.cfg.game_version.clone(),
            rules: self.playing_rules.clone(),
            lockfile: o.lockfile,
            max_players: if o.max_players == 0 { 2 } else { o.max_players },
            visibility: o.visibility,
            entry: o.entry,
            audience: o.audience,
            preset: o.preset,
            metadata: o.metadata,
            candidates: self.candidates(),
            staged: o.staged,
            local_players: Vec::new(),
            spectators: o.spectators,
            spectator_delay_s: o.spectator_delay_s,
            max_spectators: o.max_spectators,
        };
        if self.lan.offline {
            return self.lan_host(req);
        }
        self.goodbyes = true;
        self.cmd(Cmd::Host(req, self.local_seats.clone(), self.intent));
    }

    /// Join a listed room, or one from an invite link (`secret` = the part
    /// after `#`), or a room we are already approved for (launcher hand-off).
    ///
    /// `room` may name its server: `b.example.org/k3x9q2m7ab` (as invite
    /// links and `--warpzone-join` do). A room from the last [`Client::list_rooms`]
    /// is found on its server without that.
    pub fn join(&mut self, room: &str, code: Option<&str>, secret: Option<&str>) {
        self.join_as(room, code, secret, JoinRole::Player);
    }

    /// Watch a room instead of playing in it, if its `spectators` setting lets
    /// us. `code` and `secret` as in [`Client::join`]. The result is `RoomJoined`
    /// (with [`Client::is_spectating`] true) or `Error`; the host's stream then
    /// arrives as `PeerData` on [`SPECTATOR_CHANNEL`] (`warpzone_kit::spectate`).
    /// Spectators hold no seat, so local players stay at home.
    pub fn join_spectator(&mut self, room: &str, code: Option<&str>, secret: Option<&str>) {
        self.join_as(room, code, secret, JoinRole::Spectator);
    }

    fn join_as(&mut self, room: &str, code: Option<&str>, secret: Option<&str>, role: JoinRole) {
        self.intent += 1;
        let visit_id = self.intent;
        self.leave_current();
        let (server, room) = match crate::federation::parse_room_ref(room) {
            Some((server, id)) => (server, id),
            None => (None, room.to_string()),
        };
        let room = room.as_str();
        self.lan.join = None;
        if is_lan_room(room) || (self.lan.offline && server.is_none()) {
            return self.lan_join(lan_mode::LanTarget::Room(room.into()), role, code.map(String::from), secret.map(String::from));
        }
        // An old kick or close must not end the visit we start now.
        self.early.retain(|(_, e)| !(matches!(e, ServerEvent::RoomClosed { .. } | ServerEvent::Kicked { .. }) && event_room(e) == Some(room)));
        let req = JoinRequest {
            code: code.map(String::from),
            invite: secret.map(String::from),
            candidates: Vec::new(),
            local_players: Vec::new(),
            role,
            rules: self.cfg.rules.clone(),
        };
        let then = Then::Join { room: room.into(), req };
        match (server, self.room_servers.get(room).cloned()) {
            (Some(authority), _) => self.cmd(Cmd::Resolve { authority, then, visit_id }),
            (None, Some(url)) => self.visit(&url, then),
            (None, None) => {
                let home = self.home.base().to_string();
                self.visit(&home, then);
            }
        }
    }

    /// Join by code. A code of a room on another server is found through
    /// the home server; `CODE@b.example.org` asks that server directly.
    pub fn join_code(&mut self, code: &str) {
        self.join_code_as(code, JoinRole::Player);
    }

    /// [`Client::join_spectator`] by join code.
    pub fn join_code_spectator(&mut self, code: &str) {
        self.join_code_as(code, JoinRole::Spectator);
    }

    fn join_code_as(&mut self, code: &str, role: JoinRole) {
        self.intent += 1;
        let visit_id = self.intent;
        self.leave_current();
        let (code, server) = crate::federation::parse_code_ref(code);
        self.lan.join = None;
        if server.is_none() && (self.lan.offline || self.lan.disc.by_code(&code).is_some()) {
            return self.lan_join(lan_mode::LanTarget::Code(code.clone()), role, Some(code), None);
        }
        match server {
            Some(authority) => self.cmd(Cmd::Resolve { authority, then: Then::JoinCode { code, role }, visit_id }),
            None => {
                let home = self.home.base().to_string();
                self.visit(&home, Then::JoinCode { code, role });
            }
        }
    }

    pub fn answer_knock(&mut self, knock: &str, accept: bool) {
        if self.in_lan_room() {
            return self.lan_answer_knock(knock, accept);
        }
        if let Some(r) = &self.room {
            self.cmd(Cmd::Knock { room: r.id.clone(), knock: knock.into(), accept });
        }
    }

    /// Host: update the metadata the browser shows (map, mode, ...).
    pub fn set_metadata(&mut self, metadata: std::collections::BTreeMap<String, String>) {
        if self.in_lan_room() {
            return self.lan_set_metadata(metadata);
        }
        if let Some(r) = &self.room
            && r.host
        {
            self.cmd(Cmd::Heartbeat { room: r.id.clone(), hb: Heartbeat { metadata: Some(metadata), ..Default::default() } });
        }
    }

    /// Host: stop (or allow) new joiners, e.g. once the game started.
    pub fn set_closed(&mut self, closed: bool) {
        if self.in_lan_room() {
            return self.lan_set_closed(closed);
        }
        if let Some(r) = &self.room
            && r.host
        {
            self.cmd(Cmd::Heartbeat { room: r.id.clone(), hb: Heartbeat { closed_to_joins: Some(closed), ..Default::default() } });
        }
    }

    /// Host: who may watch from now on, how far the stream lags, and how many
    /// may watch (`None` keeps it). A ladder room starts at `Nobody`, and this is
    /// how it opens up. The server's answer comes as [`Event::RoomUpdated`].
    pub fn set_spectators(&mut self, who: Spectators, delay_s: u32, max: Option<u32>) {
        if self.in_lan_room() {
            return self.lan_set_spectators(who, delay_s, max);
        }
        if let Some(r) = &self.room
            && r.host
        {
            let hb = Heartbeat { spectators: Some(who), spectator_delay_s: Some(delay_s), max_spectators: max, ..Default::default() };
            self.cmd(Cmd::Heartbeat { room: r.id.clone(), hb });
        }
    }

    pub fn kick(&mut self, account: i64, ban: bool) {
        if self.in_lan_room() {
            return self.lan_kick(account, ban);
        }
        if let Some(r) = &self.room {
            self.cmd(Cmd::Kick { room: r.id.clone(), account, ban });
        }
    }

    fn leave_current(&mut self) {
        self.lan.join = None;
        *lock(&self.live.beat) = None;
        if self.room.as_ref().is_some_and(|r| is_lan_room(&r.id)) {
            self.room = None;
            self.lan_stop_hosting();
            self.lan_net_leave();
            return;
        }
        // A join that found its LAN host but got no answer yet.
        self.lan_net_leave();
        if let Some(r) = self.room.take() {
            self.goodbyes = true;
            if r.host {
                self.cmd(Cmd::Close(r.id));
            } else {
                self.cmd(Cmd::Leave(r.id));
            }
            if let Some(n) = self.live.net().as_mut() {
                n.clear();
            }
        }
    }

    /// Leave (or, as host, close) the current room.
    pub fn leave(&mut self) {
        self.intent += 1;
        self.leave_current();
        self.go_home();
    }

    pub fn room_id(&self) -> Option<&str> {
        self.room.as_ref().map(|r| r.id.as_str())
    }

    pub fn is_host(&self) -> bool {
        self.room.as_ref().is_some_and(|r| r.host)
    }

    /// Public rooms of this game, plus friends-only rooms of this account's
    /// friends once it has a username: [`Event::RoomList`].
    /// Without a server (or besides it) the list holds the rooms of this game
    /// heard on the local network.
    pub fn list_rooms(&mut self, has_space: bool) {
        self.lan_open();
        self.lan.disc.probe();
        if self.lan.offline {
            self.lan.list_due = Some(Instant::now() + lan_mode::LIST_WAIT);
            return;
        }
        self.cmd(Cmd::List { has_space });
    }

    /// Friends, requests, blocks: [`Event::Friends`].
    pub fn request_friends(&self) {
        self.cmd(Cmd::Friends);
    }

    /// What friends see: that we play `game` (`None`: nothing). Being online
    /// follows from this session's long poll and needs no call.
    pub fn set_presence(&mut self, game: Option<&str>) {
        self.presence_game = game.map(String::from);
        self.cmd(Cmd::Presence(PresenceUpdate { appear_offline: None, away: None, game: self.presence_game.clone() }));
    }

    /// "Appear offline": friends see this account as offline, on every device.
    pub fn set_appear_offline(&self, hide: bool) {
        self.cmd(Cmd::Presence(PresenceUpdate { appear_offline: Some(hide), away: None, game: self.presence_game.clone() }));
    }

    /// "Away" (server 0.3.101): friends still see this account online, but not
    /// to expect a quick answer. The server keeps it only until it is cleared
    /// or the account's last client goes offline; going away after some time
    /// without input is the game's choice.
    pub fn set_away(&self, away: bool) {
        self.cmd(Cmd::Presence(PresenceUpdate { appear_offline: None, away: Some(away), game: self.presence_game.clone() }));
    }

    pub fn queue(&self, queue: &str, ruleset: &str) {
        let q = QueueJoin {
            game: self.cfg.game.clone(),
            queue: queue.into(),
            game_version: self.cfg.game_version.clone(),
            rules: self.playing_rules.clone(),
            ruleset: ruleset.into(),
            candidates: self.candidates(),
        };
        self.cmd(Cmd::QueueJoin(q));
    }

    pub fn leave_queue(&self) {
        self.cmd(Cmd::QueueLeave);
    }

    pub fn report_match(&self, match_id: &str, report: MatchReport) {
        self.cmd(Cmd::Report { match_id: match_id.into(), report });
    }

    pub fn submit_score(&self, board: &str, submit: ScoreSubmit) {
        self.cmd(Cmd::Score { board: board.into(), submit });
    }

    pub fn request_standings(&self, queue: &str, season: Option<&str>) {
        self.cmd(Cmd::Standings { queue: queue.into(), season: season.map(String::from) });
    }

    pub fn request_board(&self, board: &str, ruleset: &str, season: &str) {
        self.cmd(Cmd::Board { board: board.into(), ruleset: ruleset.into(), season: season.into() });
    }

    /// Ask whether there is a newer release and what changed since ours.
    pub fn check_update(&self) {
        self.cmd(Cmd::Updates { current: self.cfg.game_version.clone() });
    }

    /// Install (if needed) and activate the mod set `hash` (a room's lockfile).
    pub fn sync_mods(&self, hash: &str) {
        self.cmd(Cmd::SyncMods { hash: Some(hash.into()), lockfile: None });
    }

    pub fn sync_lockfile(&self, lock: Lockfile) {
        self.cmd(Cmd::SyncMods { hash: None, lockfile: Some(lock) });
    }

    // ------------------------------------------------------------ peers

    pub fn send(&mut self, peer: PeerId, channel: u8, data: &[u8], reliable: bool) -> bool {
        match self.live.net().as_mut() {
            Some(n) if reliable => n.send_reliable(peer, channel, data),
            Some(n) => n.send(peer, channel, data),
            None => false,
        }
    }

    /// Send to every player. Never to spectators, or they would see the game
    /// live and not `spectator_delay_s` behind it.
    pub fn broadcast(&mut self, channel: u8, data: &[u8], reliable: bool) -> usize {
        self.peers().into_iter().filter(|p| self.send(*p, channel, data, reliable)).count()
    }

    /// The players we are connected to, spectators not included.
    pub fn peers(&self) -> Vec<PeerId> {
        self.room.as_ref().map(|r| r.peers.iter().filter(|(a, _)| !r.watching.contains(a)).map(|(_, p)| *p).collect()).unwrap_or_default()
    }

    /// Host: who is watching.
    pub fn spectators(&self) -> Vec<PeerId> {
        self.room.as_ref().map(|r| r.peers.iter().filter(|(a, _)| r.watching.contains(a)).map(|(_, p)| *p).collect()).unwrap_or_default()
    }

    /// Host: `peer` is a spectator in this room.
    pub fn is_spectator(&self, peer: PeerId) -> bool {
        self.is_watcher(peer)
    }

    /// Host: let spectators talk to the game on these channels, for games
    /// whose watchers need a two-way connection (Minecraft's spectator mode
    /// logs in and sends its camera). Their data on these channels arrives
    /// as [`Event::PeerData`] (tell them apart with [`Client::is_spectator`]);
    /// on every other channel it is still dropped. Spectators stay out of
    /// [`Client::peers`] and [`Client::broadcast`]. Holds for every room
    /// from now on; an empty list turns it off again (the default).
    pub fn accept_spectator_data(&mut self, channels: &[u8]) {
        self.spectator_channels = channels.to_vec();
    }

    /// We are in the current room as a spectator.
    pub fn is_spectating(&self) -> bool {
        self.room.as_ref().is_some_and(|r| r.session.role == Role::Spectator)
    }

    /// Reliable messages to `peer` not delivered yet. What paces a stream, so
    /// that a slow spectator does not pile up.
    pub fn peer_backlog(&self, peer: PeerId) -> Option<usize> {
        self.live.net().as_ref()?.reliable_backlog(peer)
    }

    pub fn peer_name(&self, peer: PeerId) -> Option<String> {
        self.live.net().as_ref()?.peer_name(peer).map(String::from)
    }

    pub fn peer_account(&self, peer: PeerId) -> Option<i64> {
        self.live.net().as_ref()?.peer_account(peer)
    }

    pub fn peer_rtt(&self, peer: PeerId) -> Option<Duration> {
        self.live.net().as_ref()?.rtt(peer)
    }

    pub fn peer_relayed(&self, peer: PeerId) -> Option<bool> {
        self.live.net().as_ref()?.is_relayed(peer)
    }

    /// Testing: route all peer traffic through the relay. Holds for
    /// connections made afterwards; `WARPZONE_FORCE_RELAY=1` in the
    /// environment sets it from the start (games, the C library).
    /// Testing (the NAT matrix): put this client's peer traffic behind an
    /// emulated NAT. Call right after [`Client::new`], before the first poll.
    #[doc(hidden)]
    pub fn emulate_nat(&mut self, nat: crate::natsim::NatSpec) {
        self.nat = Some(nat);
    }

    pub fn force_relay(&mut self, on: bool) {
        self.relay_only = on;
        if let Some(n) = self.live.net().as_mut() {
            n.relay_only = on;
        }
    }

    pub fn net_candidates(&self) -> Vec<String> {
        self.candidates()
    }

    /// How long the game may go without [`Client::poll`] before the session
    /// takes it for hung (default [`DEFAULT_HANG_LIMIT`]). Until then a thread
    /// of the library keeps the room alive: peers, spectators and the server
    /// see the game still there, and whatever arrives waits for the next
    /// `poll`. After it, the room sees the game go as if it had closed (peers
    /// within 15 s). `Duration::ZERO`: the game alone keeps the room alive.
    pub fn set_hang_limit(&mut self, limit: Duration) {
        lock(&self.live.polled).1 = limit;
    }

    pub fn next_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    fn add_peer(&mut self, p: &PeerInfo) {
        // The same announcement twice (join answer and an early event): keep
        // the session we have. A changed one (the peer re-joined): start over.
        match self.room.as_ref().and_then(|r| r.infos.get(&p.account)) {
            Some(known) if known == p && self.room.as_ref().is_some_and(|r| r.peers.contains_key(&p.account)) => return,
            Some(_) => self.drop_peer(p.account),
            None => {}
        }
        let Some(room) = self.room.as_mut() else { return };
        let mut net = self.live.net();
        let Some(net) = net.as_mut() else { return };
        let spec = PeerSpec {
            room: room.id.clone(),
            account: p.account,
            username: p.username.clone(),
            key: p.key.clone(),
            candidates: p.candidates.clone(),
            relay: p.relay,
            my_ticket: room.session.ticket.clone(),
            my_role: room.session.role,
        };
        if let Ok(id) = net.add_peer(spec) {
            room.peers.insert(p.account, id);
            room.infos.insert(p.account, p.clone());
            let username = p.username.clone();
            if p.role == Role::Spectator {
                room.watching.insert(p.account);
                self.events.push_back(Event::SpectatorJoined { peer: id, account: p.account, username });
            } else {
                room.watching.remove(&p.account);
                self.events.push_back(Event::PeerJoined { peer: id, account: p.account, username, since: p.since });
            }
        }
    }

    fn on_joined(&mut self, j: Joined, host: bool) {
        if let Some(n) = self.live.net().as_mut() {
            n.clear();
        }
        self.room = Some(RoomState {
            id: j.room.id.clone(),
            host,
            session: j.session.clone(),
            peers: HashMap::new(),
            infos: HashMap::new(),
            retried: HashSet::new(),
            watching: HashSet::new(),
            beat_ok: Instant::now(),
        });
        *lock(&self.live.beat) = (!is_lan_room(&j.room.id)).then(|| Beat {
            room: j.room.id.clone(),
            host,
            last_beat: Instant::now(),
            // Not what we have now: the request carried what we had then, and
            // STUN may have answered since (then nobody would ever learn our
            // public address). One candidate update after each join instead.
            sent_candidates: Vec::new(),
            tx: self.tx.clone(),
        });
        self.events.push_back(Event::RoomJoined { room: j.room.clone(), host });
        for p in &j.peers {
            self.add_peer(p);
        }
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.early).into_iter().partition(|(_, e)| event_room(e) == Some(j.room.id.as_str()));
        self.early = rest;
        for (_, e) in mine {
            self.on_server(e);
        }
    }

    fn drop_peer(&mut self, account: i64) {
        let Some(room) = self.room.as_mut() else { return };
        room.infos.remove(&account);
        room.retried.remove(&account);
        let watching = room.watching.remove(&account);
        if let Some(id) = room.peers.remove(&account) {
            if let Some(n) = self.live.net().as_mut() {
                n.remove_peer(id);
            }
            self.events.push_back(if watching { Event::SpectatorLeft { peer: id, account } } else { Event::PeerLeft { peer: id, account } });
        }
    }

    fn on_server(&mut self, e: ServerEvent) {
        let in_room = |r: &str, s: &Option<RoomState>| s.as_ref().is_some_and(|x| x.id == r);
        if let Some(r) = event_room(&e)
            && !in_room(r, &self.room)
        {
            self.early.retain(|(t, _)| t.elapsed() < EARLY_KEEP);
            if self.early.len() >= EARLY_MAX {
                self.early.remove(0);
            }
            self.early.push((Instant::now(), e));
            return;
        }
        match e {
            ServerEvent::Knock { room, knock, account, username, since } if in_room(&room, &self.room) => {
                self.events.push_back(Event::Knock { knock, account, username, since });
            }
            ServerEvent::KnockResult { room, accepted, joined } => {
                if accepted && let Some(j) = joined {
                    self.on_joined(*j, false);
                } else {
                    self.events.push_back(Event::KnockDenied { room });
                    if self.room.is_none() {
                        self.go_home();
                    }
                }
            }
            ServerEvent::PeerJoined { room, peer } if in_room(&room, &self.room) => self.add_peer(&peer),
            ServerEvent::PeerLeft { room, account } if in_room(&room, &self.room) => self.drop_peer(account),
            ServerEvent::PeerCandidates { room, account, candidates } if in_room(&room, &self.room) => {
                if let (Some(r), Some(n)) = (self.room.as_ref(), self.live.net().as_mut())
                    && let Some(id) = r.peers.get(&account)
                {
                    n.update_candidates(*id, &candidates);
                }
            }
            ServerEvent::RoomClosed { room } if in_room(&room, &self.room) => {
                self.room = None;
                if let Some(n) = self.live.net().as_mut() {
                    n.clear();
                }
                self.events.push_back(Event::RoomClosed { room });
                self.go_home();
            }
            ServerEvent::Kicked { room, banned } if in_room(&room, &self.room) => {
                self.room = None;
                if let Some(n) = self.live.net().as_mut() {
                    n.clear();
                }
                self.events.push_back(Event::Kicked { room, banned });
                self.go_home();
            }
            ServerEvent::MatchFound { match_id, game, queue, room, host, teams } if game == self.cfg.game => {
                if self.cfg.auto_join_matches {
                    self.join(&room, None, None);
                }
                self.events.push_back(Event::MatchFound { match_id, queue, room, host, teams });
            }
            ServerEvent::MatchFinished { match_id, state } => self.events.push_back(Event::MatchFinished { match_id, state }),
            ServerEvent::FriendRequest { id, username, server } => self.events.push_back(Event::FriendRequest { id, username, server }),
            ServerEvent::FriendAccepted { username, server } => self.events.push_back(Event::FriendAccepted { username, server }),
            ServerEvent::FriendPresence { username, server, online, game, away } => {
                self.events.push_back(Event::FriendPresence { username, server, online, game, away })
            }
            _ => {}
        }
    }

    /// Process results, events and peer traffic. Call every frame; a pause
    /// (up to the hang limit) does no harm.
    pub fn poll(&mut self) {
        lock(&self.live.polled).0 = Instant::now();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Ready { info } => {
                    self.lan.offline = false;
                    match Net::new_behind(self.identity.clone(), &info.udp, &info.server_key, self.nat) {
                        Ok(mut n) => {
                            n.relay_only = self.relay_only;
                            if self.lan.in_lan_net {
                                // A LAN room goes on; the server's side waits.
                                self.lan.server_net = Some(n);
                            } else {
                                *self.live.net() = Some(n)
                            }
                        }
                        Err(e) => {
                            self.events.push_back(Event::Error { op: "udp".into(), code: "io".into(), message: e.to_string() });
                            // A join waiting for this server's UDP side cannot happen.
                            if self.after_ready.take().is_some() {
                                self.events.push_back(Event::Error { op: "join".into(), code: "io".into(), message: format!("no UDP socket: {e}") });
                                self.go_home();
                            }
                        }
                    }
                    let held: Vec<Msg> = std::mem::take(&mut self.pending_net);
                    for h in held {
                        self.handle_msg(h);
                    }
                    let ready = self.live.net().is_some();
                    if ready && let Some(then) = self.after_ready.take() {
                        self.run_then(then);
                    }
                }
                Msg::Retarget { server, then, visit_id } => {
                    if visit_id == self.intent {
                        self.visit(&server, then);
                    }
                }
                Msg::Event(Event::LoggedIn { .. }) if std::mem::take(&mut self.quiet_login) => {}
                Msg::Offline(op) => self.on_offline(op),
                Msg::Event(Event::RoomList(mut list)) => {
                    for r in self.lan_rooms() {
                        if !list.iter().any(|x| x.id == r.id) {
                            list.push(r);
                        }
                    }
                    // Joining one of these by its id goes to its server, unless
                    // the id is not unique in the list (then only `server/id` does).
                    let mut seen: HashMap<&str, usize> = HashMap::new();
                    for r in &list {
                        *seen.entry(r.id.as_str()).or_default() += 1;
                    }
                    self.room_servers =
                        list.iter().filter(|r| seen[r.id.as_str()] == 1).filter_map(|r| Some((r.id.clone(), r.server.clone()?))).take(1000).collect();
                    self.events.push_back(Event::RoomList(list));
                }
                Msg::Event(Event::Error { op, code, message }) => {
                    if op == "login" && code == "network" && !self.lan.offline {
                        self.lan.offline = true;
                        self.lan_me();
                        self.lan_open();
                    }
                    // A visit to another server that went nowhere ends at home;
                    // to the game it is a failed join, not a lost login.
                    let failed_visit = (op == "join" || op == "login") && self.room.is_none() && self.is_away();
                    let op = if failed_visit { "join".to_string() } else { op };
                    self.events.push_back(Event::Error { op, code, message });
                    if failed_visit {
                        self.go_home();
                    }
                }
                // Only room traffic needs the UDP side; plain events (the
                // offline login error above all) go out right away.
                Msg::Event(e) => self.events.push_back(e),
                m if self.live.net().is_none() => self.pending_net.push(m),
                m => self.handle_msg(m),
            }
        }
        if self.lan.in_lan_net
            && let Some(n) = self.lan.server_net.as_mut()
        {
            // Keep the server's side alive (STUN) while a LAN room has `net`.
            n.poll();
            while n.next_event().is_some() {}
        }
        if let Some(n) = self.live.net().as_mut() {
            n.poll();
        }
        self.lan_poll();
        if self.live.net().is_none() {
            return;
        }
        loop {
            // Not in the `while let`: its lock would last through the body.
            let next = self.live.net().as_mut().and_then(|n| n.next_event());
            let Some(e) = next else { break };
            match e {
                NetEvent::Connected { peer, relayed } => {
                    if let Some(r) = self.room.as_mut() {
                        r.retried.retain(|a| r.peers.get(a) != Some(&peer));
                    }
                    self.events.push_back(if self.is_watcher(peer) {
                        Event::SpectatorConnected { peer, relayed }
                    } else {
                        Event::PeerConnected { peer, relayed }
                    })
                }
                NetEvent::PathChanged { peer, relayed } => {
                    if !self.is_watcher(peer) {
                        self.events.push_back(Event::PeerPathChanged { peer, relayed })
                    }
                }
                // Spectators have nothing to say to a game, unless it asked
                // for their data on that channel.
                NetEvent::Data { peer, channel, data, reliable } => {
                    if self.takes_data(peer, channel) {
                        self.events.push_back(Event::PeerData { peer, channel, data, reliable })
                    }
                }
                NetEvent::Lost { peer, bye } => self.on_lost(peer, bye),
            }
        }
        if self.in_lan_room() {
            return;
        }
        if self.room.as_ref().is_some_and(|r| r.host && r.beat_ok.elapsed() > BEAT_LOST) {
            self.lose_room();
        }
        self.sync_beat();
        if let Some(n) = self.live.net().as_ref() {
            self.live.beat(n);
        }
    }

    /// The keeper's heartbeat follows the room: none once we are out of it.
    fn sync_beat(&self) {
        let mut beat = lock(&self.live.beat);
        if beat.as_ref().is_some_and(|b| self.room.as_ref().is_none_or(|r| r.id != b.room)) {
            *beat = None;
        }
    }

    fn takes_data(&self, peer: PeerId, channel: u8) -> bool {
        !self.is_watcher(peer) || self.spectator_channels.contains(&channel)
    }

    fn is_watcher(&self, peer: PeerId) -> bool {
        self.room.as_ref().is_some_and(|r| r.peers.iter().any(|(a, p)| *p == peer && r.watching.contains(a)))
    }

    /// Host: the server has not taken a heartbeat for too long, so it has
    /// closed the room and told the guests. Say so instead of waiting forever,
    /// and close it in case the server only lost our requests.
    fn lose_room(&mut self) {
        let Some(r) = self.room.take() else { return };
        self.cmd(Cmd::Close(r.id.clone()));
        if let Some(n) = self.live.net().as_mut() {
            n.clear();
        }
        self.events.push_back(Event::Error {
            op: "heartbeat".into(),
            code: "unreachable".into(),
            message: format!("the server took no heartbeat for {} s", BEAT_LOST.as_secs()),
        });
        self.events.push_back(Event::RoomClosed { room: r.id });
    }

    /// A peer went silent or said goodbye. One that timed out but is still a
    /// member (as far as we know) gets one fresh handshake: the game sees
    /// `PeerLeft` and then `PeerJoined` again. The server's `PeerLeft` ends it.
    fn on_lost(&mut self, peer: PeerId, bye: bool) {
        let account = {
            let mut net = self.live.net();
            let Some(net) = net.as_mut() else { return };
            // Gone already (the server's `PeerLeft` came first).
            let Some(account) = net.peer_account(peer) else { return };
            net.remove_peer(peer);
            account
        };
        let mut retry = None;
        let mut watching = false;
        if let Some(r) = self.room.as_mut()
            && r.peers.get(&account) == Some(&peer)
        {
            r.peers.remove(&account);
            watching = r.watching.remove(&account);
            let info = r.infos.remove(&account);
            if !bye && r.retried.insert(account) {
                retry = info;
            } else {
                r.retried.remove(&account);
            }
        }
        self.events.push_back(if watching { Event::SpectatorLeft { peer, account } } else { Event::PeerLeft { peer, account } });
        if let Some(p) = retry {
            self.add_peer(&p);
        } else if let Some(r) = self.room.as_ref().filter(|r| is_lan_room(&r.id) && !r.host && r.peers.is_empty()) {
            // A LAN room has no server to say it closed: the host is gone.
            let room = r.id.clone();
            self.room = None;
            self.lan_net_leave();
            self.events.push_back(Event::RoomClosed { room });
        }
    }

    fn on_offline(&mut self, op: OfflineOp) {
        if !self.lan.offline {
            self.lan.offline = true;
            self.lan_me();
        }
        match op {
            OfflineOp::Host(req, id) if id == self.intent => self.lan_host(req),
            OfflineOp::Join { room, req, visit_id } if visit_id == self.intent => {
                self.lan_join(lan_mode::LanTarget::Room(room), req.role, req.code, req.invite)
            }
            OfflineOp::JoinCode { code, role, visit_id } if visit_id == self.intent => {
                self.lan_join(lan_mode::LanTarget::Code(code.clone()), role, Some(code), None)
            }
            OfflineOp::List => {
                self.lan_open();
                self.lan.disc.probe();
                self.lan.list_due = Some(Instant::now() + lan_mode::LIST_WAIT);
            }
            _ => {}
        }
    }

    fn handle_msg(&mut self, m: Msg) {
        match m {
            Msg::Event(e) => self.events.push_back(e),
            Msg::Hosted(c) => {
                // The invite that names this server, where the server makes one.
                let invite = c.link.clone().unwrap_or_else(|| c.invite.clone());
                self.events.push_back(Event::RoomHosted { room: c.room.clone(), code: c.code.clone(), invite });
                self.on_joined(Joined { room: c.room, session: c.session, peers: Vec::new() }, true);
            }
            Msg::Joined { joined, host } => self.on_joined(joined, host),
            Msg::Server(e) => self.on_server(e),
            Msg::Beat { room } => {
                if let Some(r) = self.room.as_mut()
                    && r.id == room
                {
                    r.beat_ok = Instant::now();
                }
            }
            Msg::Ready { .. } => {}
            Msg::Offline(op) => self.on_offline(op),
            Msg::Retarget { server, then, visit_id } => {
                if visit_id == self.intent {
                    self.visit(&server, then);
                }
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // A room hosted but not polled yet is ours too.
        while let Ok(m) = self.rx.try_recv() {
            if let Msg::Hosted(c) = m {
                self.cmd(Cmd::Close(c.room.id));
            }
        }
        self.leave_current();
        self.stop.store(true, Ordering::SeqCst);
        // The goodbyes go out on the service thread; a game that destroys the
        // client and exits right away would kill them on the way (the room
        // stayed open until the server's timeout, and a host has only three).
        if self.goodbyes {
            let (ack, done) = channel();
            self.cmd(Cmd::Flush(ack));
            let _ = done.recv_timeout(GOODBYE_WAIT);
        }
    }
}

fn err_event(op: &str, e: &Error) -> Event {
    let message = e.to_string();
    Event::Error { op: op.into(), code: e.code().into(), message }
}

fn spawn_service(api: Arc<Api>, cfg: Config, rx: Receiver<Cmd>, tx: Sender<Msg>, stop: Arc<AtomicBool>) {
    let events_started = Arc::new(Mutex::new(false));
    std::thread::Builder::new()
        .name("warpzone-api".into())
        .spawn(move || {
            // Ladders, boards, room lists and updates belong to the player's
            // own server, also while the session visits a room elsewhere.
            let home = api.home().cloned().unwrap_or_else(|| api.clone());
            while let Ok(cmd) = rx.recv() {
                if stop.load(Ordering::SeqCst) {
                    // Finish the goodbye commands queued by Drop, then stop.
                    match cmd {
                        Cmd::Leave(r) => {
                            let _ = api.leave_room(&r);
                        }
                        Cmd::Close(r) => {
                            let _ = api.close_room(&r);
                        }
                        Cmd::Flush(ack) => {
                            let _ = ack.send(());
                        }
                        _ => {}
                    }
                    continue;
                }
                let send = |m: Msg| {
                    let _ = tx.send(m);
                };
                let ev = |e: Event| {
                    let _ = tx.send(Msg::Event(e));
                };
                match cmd {
                    Cmd::Login => match api.info().and_then(|info| api.login().map(|l| (info, l))) {
                        Ok((info, l)) => {
                            if let Some(acc) = &l.account {
                                start_events(&api, &tx, &stop, &events_started);
                                note_login(&api, acc);
                            }
                            send(Msg::Ready { info });
                            ev(Event::LoggedIn { account: l.account.clone(), roles: l.roles.clone() });
                        }
                        Err(e) => {
                            ev(err_event("login", &e));
                            // Offline: try again in a while.
                            let api2 = api.clone();
                            let tx2 = tx.clone();
                            let stop2 = stop.clone();
                            let started = events_started.clone();
                            std::thread::spawn(move || {
                                for _ in 0..30 {
                                    std::thread::sleep(Duration::from_secs(10));
                                    if stop2.load(Ordering::SeqCst) {
                                        return;
                                    }
                                    if let Ok((info, l)) = api2.info().and_then(|info| api2.login().map(|l| (info, l))) {
                                        if let Some(acc) = &l.account {
                                            start_events(&api2, &tx2, &stop2, &started);
                                            note_login(&api2, acc);
                                        }
                                        let _ = tx2.send(Msg::Ready { info });
                                        let _ = tx2.send(Msg::Event(Event::LoggedIn { account: l.account.clone(), roles: l.roles }));
                                        return;
                                    }
                                }
                            });
                        }
                    },
                    Cmd::Register(name) => match api.register(&name) {
                        Ok(a) => {
                            ev(Event::Registered(a));
                            start_events(&api, &tx, &stop, &events_started);
                        }
                        Err(e) => ev(err_event("register", &e)),
                    },
                    Cmd::Host(mut req, seats, intent) => match local_proofs(&api, &seats).and_then(|lp| {
                        req.local_players = lp;
                        api.create_room(&req)
                    }) {
                        // Dropped while the room was being made: close it again.
                        Ok(c) if stop.load(Ordering::SeqCst) => {
                            let _ = api.close_room(&c.room.id);
                        }
                        Ok(c) => send(Msg::Hosted(c)),
                        Err(e) if unreachable(&e) && api.home().is_none() => {
                            req.local_players = Vec::new();
                            send(Msg::Offline(OfflineOp::Host(req, intent)))
                        }
                        Err(e) => ev(err_event("host", &e)),
                    },
                    Cmd::Join { room, mut req, seats, visit_id } => {
                        let r = local_proofs(&api, &seats).and_then(|lp| {
                            req.local_players = lp;
                            api.join_room(&room, &req)
                        });
                        match r {
                            Err(e) if unreachable(&e) && api.home().is_none() => send(Msg::Offline(OfflineOp::Join { room, req, visit_id })),
                            r => handle_join(&tx, r),
                        }
                    }
                    Cmd::JoinCode { code, role, candidates, visit_id, seats, rules } => {
                        let r = local_proofs(&api, &seats)
                            .and_then(|local_players| api.join_by_code(&JoinByCode { code: code.clone(), candidates, local_players, role, rules }));
                        match r {
                            // Not here: maybe on another server (asked only from home).
                            Err(e) if e.code() == "not_found" && api.home().is_none() => match crate::federation::locate_code(&api, &code) {
                                Ok(Some(r)) => send(Msg::Retarget { server: r.server, then: Then::JoinCode { code, role }, visit_id }),
                                Ok(None) => handle_join(&tx, Err(e)),
                                Err(e2) => handle_join(&tx, Err(e2)),
                            },
                            Err(e) if unreachable(&e) && api.home().is_none() => send(Msg::Offline(OfflineOp::JoinCode { code, role, visit_id })),
                            r => handle_join(&tx, r),
                        }
                    }
                    Cmd::Resolve { authority, then, visit_id } => {
                        let server = crate::federation::resolve_server(&home, &authority);
                        send(Msg::Retarget { server, then, visit_id });
                    }
                    Cmd::Knock { room, knock, accept } => {
                        if let Err(e) = api.decide_knock(&room, &knock, accept) {
                            ev(err_event("knock", &e));
                        }
                    }
                    Cmd::Heartbeat { room, hb } => match api.heartbeat(&room, &hb) {
                        Ok(info) => {
                            send(Msg::Beat { room });
                            if hb.spectators.is_some() || hb.rules.is_some() {
                                ev(Event::RoomUpdated(info));
                            }
                        }
                        Err(e) if e.code() == "not_found" => send(Msg::Server(ServerEvent::RoomClosed { room })),
                        Err(e) if hb.spectators.is_some() => ev(err_event("spectators", &e)),
                        Err(e) if hb.rules.is_some() => ev(err_event("rules", &e)),
                        Err(_) => {}
                    },
                    // Both belong to the player's own server, as friends do.
                    Cmd::Presence(update) => {
                        if let Err(e) = home.set_presence(&update) {
                            ev(err_event("presence", &e));
                        }
                    }
                    Cmd::Friends => match home.friends() {
                        Ok(f) => ev(Event::Friends(f)),
                        Err(e) => ev(err_event("friends", &e)),
                    },
                    Cmd::Candidates { room, candidates } => {
                        let _ = api.update_candidates(&room, candidates);
                    }
                    Cmd::LocalPlayers { room, seats } => match local_proofs(&api, &seats).and_then(|lp| api.update_local_players(&room, lp)) {
                        // An older server without `local_players_update`.
                        Err(e) if e.code() == "not_found" || unreachable(&e) => {}
                        Err(e) => ev(err_event("local_players", &e)),
                        Ok(_) => {}
                    },
                    Cmd::Leave(room) => {
                        let _ = api.leave_room(&room);
                    }
                    Cmd::Close(room) => {
                        let _ = api.close_room(&room);
                    }
                    Cmd::Kick { room, account, ban } => {
                        if let Err(e) = api.kick(&room, account, ban) {
                            ev(err_event("kick", &e));
                        }
                    }
                    // Friends' rooms need a login, the public list does not: a
                    // device without a username still gets that.
                    Cmd::List { has_space } => match home.rooms_with_friends(Some(&cfg.game), has_space).or_else(|_| home.rooms(Some(&cfg.game), has_space)) {
                        Ok(r) => ev(Event::RoomList(r)),
                        Err(e) if unreachable(&e) => send(Msg::Offline(OfflineOp::List)),
                        Err(e) => ev(err_event("list", &e)),
                    },
                    Cmd::QueueJoin(q) => match home.queue_join(&q) {
                        Ok(s) => ev(Event::Queued(s)),
                        Err(e) => ev(err_event("queue", &e)),
                    },
                    Cmd::QueueLeave => match home.queue_leave() {
                        Ok(s) => ev(Event::Queued(s)),
                        Err(e) => ev(err_event("queue", &e)),
                    },
                    Cmd::Report { match_id, report } => match home.report_match(&match_id, &report) {
                        Ok(m) => ev(Event::MatchReported(m)),
                        Err(e) => ev(err_event("report", &e)),
                    },
                    Cmd::Score { board, submit } => match home.submit_score(&cfg.game, &board, &submit) {
                        Ok(r) => ev(Event::ScoreSubmitted { board, result: r }),
                        Err(e) => ev(err_event("score", &e)),
                    },
                    Cmd::Standings { queue, season } => match home.standings(&cfg.game, &queue, season.as_deref()) {
                        Ok(s) => ev(Event::Standings(s)),
                        Err(e) => ev(err_event("standings", &e)),
                    },
                    Cmd::Board { board, ruleset, season } => match home.board(&cfg.game, &board, &ruleset, &season) {
                        Ok(b) => ev(Event::Board(b)),
                        Err(e) => ev(err_event("board", &e)),
                    },
                    Cmd::Updates { current } => match home.updates(&cfg.game, &current) {
                        Ok(u) => ev(Event::Update(u)),
                        Err(e) => ev(err_event("update", &e)),
                    },
                    Cmd::SyncMods { hash, lockfile } => {
                        let result = (|| -> Result<(Lockfile, Vec<PathBuf>)> {
                            let lock = match (lockfile, hash) {
                                (Some(l), _) => l,
                                (None, Some(h)) => api.lockfile(&cfg.game, &h)?,
                                (None, None) => return Err(Error::Other("no lockfile".into())),
                            };
                            let extract = api.game(&cfg.game).ok().and_then(|g| g.mods).is_some_and(|m| m.install == "extract");
                            let store = ModStore::new(&cfg.game, extract);
                            let tx2 = tx.clone();
                            let paths = store.sync(&api, &lock, &mut |done, total| {
                                let _ = tx2.send(Msg::Event(Event::ModsProgress { done, total }));
                            })?;
                            Ok((lock, paths))
                        })();
                        match result {
                            Ok((lockfile, paths)) => ev(Event::ModsSynced { lockfile, paths }),
                            Err(e) => ev(err_event("mods", &e)),
                        }
                    }
                    Cmd::Flush(ack) => {
                        let _ = ack.send(());
                    }
                }
            }
        })
        .expect("spawn warpzone-api thread");
}

/// Signatures of the local seats for this server and device.
fn local_proofs(api: &Api, seats: &[LocalSeat]) -> Result<Vec<LocalPlayer>> {
    if seats.is_empty() {
        return Ok(Vec::new());
    }
    let server_key = api.info()?.server_key;
    let device = api.identity().public_hex();
    let t = warpzone_protocol::now();
    Ok(seats.iter().map(|s| crate::accounts::sign_local_player(&s.identity, s.account_id, &server_key, &device, t)).collect())
}

fn same_seats(a: &[LocalSeat], b: &[LocalSeat]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.account_id == y.account_id && x.identity.public_hex() == y.identity.public_hex())
}

fn handle_join(tx: &Sender<Msg>, r: Result<JoinResponse>) {
    let _ = match r {
        Ok(JoinResponse::Joined(j)) => {
            let host = j.session.role == Role::Host;
            tx.send(Msg::Joined { joined: j, host })
        }
        Ok(JoinResponse::Knocking { room, .. }) => tx.send(Msg::Event(Event::Knocking { room })),
        Err(e) => {
            // The room plays rules this build does not have: say which, so the
            // game can fetch a release with them.
            if let Error::Api { room: Some(r), .. } = &e {
                let _ = tx.send(Msg::Event(Event::OtherRules { rules: r.rules.clone(), game_version: r.game_version.clone() }));
            }
            tx.send(Msg::Event(err_event("join", &e)))
        }
    };
}

/// The account's event queue is shared by all its clients and keeps older events
/// (matches found and finished before this client existed). Start at its current
/// end, so a new client never acts on them.
fn events_head(api: &Api) -> Option<u64> {
    api.events(0, 0).ok().map(|r| r.next)
}

/// The server said who this key is: the home's account with this key shows
/// that name in every program (games that never call `reconcile`).
fn note_login(api: &Api, acc: &warpzone_protocol::api::Account) {
    if let Err(e) = crate::accounts::Accounts::open().note_login(&api.identity().public_hex(), api.base(), acc) {
        log::debug!("noting the login in the accounts: {e}");
    }
}

/// Called on the API thread before `LoggedIn` goes out, so the cursor is set
/// before the game can queue or host.
fn start_events(api: &Arc<Api>, tx: &Sender<Msg>, stop: &Arc<AtomicBool>, started: &Arc<Mutex<bool>>) {
    {
        let mut s = started.lock().unwrap();
        if *s {
            return;
        }
        *s = true;
    }
    let head = events_head(api);
    let api = api.clone();
    let tx = tx.clone();
    let stop = stop.clone();
    std::thread::Builder::new()
        .name("warpzone-events".into())
        .spawn(move || {
            let mut after = head;
            while !stop.load(Ordering::SeqCst) {
                let Some(a) = after else {
                    after = events_head(&api);
                    if after.is_none() {
                        std::thread::sleep(Duration::from_secs(3));
                    }
                    continue;
                };
                match api.events(a, 25) {
                    Ok(r) => {
                        after = Some(r.next);
                        for e in r.events {
                            if tx.send(Msg::Server(e.event)).is_err() {
                                return;
                            }
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_secs(3)),
                }
            }
        })
        .expect("spawn warpzone-events thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_login_error_is_delivered() {
        let mut cfg = Config::new("test", "0");
        cfg.server = "http://127.0.0.1:9".into();
        cfg.identity = Some(Arc::new(Identity::generate()));
        let mut c = Client::new(cfg).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            c.poll();
            if let Some(e) = c.next_event() {
                assert!(matches!(e, Event::Error { ref op, .. } if op == "login"), "{e:?}");
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("no event while offline");
    }

    fn offline_client() -> Client {
        let mut cfg = Config::new("test", "0");
        cfg.server = "http://127.0.0.1:9".into();
        cfg.identity = Some(Arc::new(Identity::generate()));
        let mut c = Client::new(cfg).unwrap();
        let server_key = Identity::generate().public_hex();
        *c.live.net() = Some(Net::new(c.identity.clone(), &["127.0.0.1:9".into()], &server_key).unwrap());
        c
    }

    fn peer(account: i64) -> PeerInfo {
        serde_json::from_value(serde_json::json!({
            "account": account, "username": format!("P{account}"), "key": Identity::generate().public_hex(),
            "role": "guest", "candidates": ["127.0.0.1:9"], "relay": { "channel": account, "side": 0, "token": "00".repeat(16) }
        }))
        .unwrap()
    }

    fn joined(room: &str, peers: Vec<PeerInfo>) -> Joined {
        let info = serde_json::json!({
            "id": room, "game": "test", "game_version": "0", "name": "r", "host": "P1", "players": 1, "max_players": 4,
            "visibility": "public", "entry": "open", "audience": {}, "ranked": true, "staged": false,
            "metadata": {}, "members": [], "created": 0
        });
        Joined { room: serde_json::from_value(info).unwrap(), session: PeerSession { ticket: "t".into(), role: Role::Host }, peers }
    }

    fn joined_accounts(c: &mut Client) -> Vec<i64> {
        std::iter::from_fn(|| c.next_event())
            .filter_map(|e| match e {
                Event::PeerJoined { account, .. } => Some(account),
                _ => None,
            })
            .collect()
    }

    /// A host that cannot reach the server any more must hear that its room is
    /// gone (the server closed it for the guests after 45 s without heartbeats).
    #[test]
    fn host_without_heartbeats_loses_the_room() {
        let mut c = offline_client();
        c.handle_msg(Msg::Joined { joined: joined("r1", vec![]), host: true });
        while c.next_event().is_some() {}
        c.poll();
        assert!(c.room_id().is_some(), "a fresh room stays");
        c.handle_msg(Msg::Beat { room: "r1".into() });
        let Some(old) = Instant::now().checked_sub(BEAT_LOST + Duration::from_secs(1)) else { return };
        c.room.as_mut().unwrap().beat_ok = old;
        c.poll();
        let events: Vec<Event> = std::iter::from_fn(|| c.next_event()).collect();
        assert!(events.iter().any(|e| matches!(e, Event::Error { op, .. } if op == "heartbeat")), "{events:?}");
        assert!(events.iter().any(|e| matches!(e, Event::RoomClosed { room } if room == "r1")), "{events:?}");
        assert!(c.room_id().is_none());
    }

    /// Ranked rooms: a guest's PeerJoined can overtake the host's own join answer.
    #[test]
    fn room_events_before_the_join_answer_are_kept() {
        let mut c = offline_client();
        let (a, b) = (peer(2), peer(3));
        c.handle_msg(Msg::Server(ServerEvent::PeerJoined { room: "other".into(), peer: peer(9) }));
        c.handle_msg(Msg::Server(ServerEvent::PeerJoined { room: "r1".into(), peer: a.clone() }));
        c.handle_msg(Msg::Server(ServerEvent::PeerJoined { room: "r1".into(), peer: b.clone() }));
        c.handle_msg(Msg::Joined { joined: joined("r1", vec![a.clone()]), host: true });
        assert_eq!(joined_accounts(&mut c), vec![2, 3], "a once, b from the early event, nothing from the other room");
        c.handle_msg(Msg::Server(ServerEvent::PeerJoined { room: "r1".into(), peer: a.clone() }));
        assert!(joined_accounts(&mut c).is_empty(), "the same announcement again changes nothing");
        assert_eq!(c.peers().len(), 2);
    }

    /// Two joins in a row: the server move of the first one is stale.
    #[test]
    fn only_the_latest_join_moves_the_session() {
        let mut c = offline_client();
        let home = c.server().to_string();
        c.intent = 2;
        let then = Then::JoinCode { code: "K7QM3X".into(), role: JoinRole::Player };
        c.handle_msg(Msg::Retarget { server: "http://127.0.0.1:19".into(), then, visit_id: 1 });
        assert_eq!(c.server(), home, "an older join does not move the session");
        c.handle_msg(Msg::Retarget {
            server: "http://127.0.0.1:19".into(),
            then: Then::JoinCode { code: "K7QM3X".into(), role: JoinRole::Player },
            visit_id: 2,
        });
        assert_eq!(c.server(), "http://127.0.0.1:19");
        assert!(c.is_away());
        c.leave();
        assert_eq!(c.server(), home);
    }

    fn spectator(account: i64) -> PeerInfo {
        PeerInfo { role: Role::Spectator, ..peer(account) }
    }

    /// Spectators get the stream and nothing else: never a game's broadcast, or
    /// they would watch live, and what they send never reaches the game.
    #[test]
    fn spectators_are_kept_apart_from_players() {
        let mut c = offline_client();
        c.handle_msg(Msg::Joined { joined: joined("r1", vec![peer(2), spectator(3)]), host: true });
        let ev: Vec<Event> = std::iter::from_fn(|| c.next_event()).collect();
        assert!(ev.iter().any(|e| matches!(e, Event::PeerJoined { account: 2, .. })), "{ev:?}");
        assert!(ev.iter().any(|e| matches!(e, Event::SpectatorJoined { account: 3, .. })), "{ev:?}");
        assert!(!ev.iter().any(|e| matches!(e, Event::PeerJoined { account: 3, .. })), "{ev:?}");
        let player = c.room.as_ref().unwrap().peers[&2];
        let watcher = c.room.as_ref().unwrap().peers[&3];
        assert_eq!(c.peers(), vec![player]);
        assert_eq!(c.spectators(), vec![watcher]);
        assert_eq!(c.broadcast(0, b"input", true), 1, "only the player");
        assert_eq!(c.peer_backlog(player), Some(1));
        assert_eq!(c.peer_backlog(watcher), Some(0));
        assert!(c.is_spectator(watcher) && !c.is_spectator(player));
        // What spectators send reaches the game only on channels it opted into.
        assert!(c.takes_data(player, 0) && !c.takes_data(watcher, 0) && !c.takes_data(watcher, 250));
        c.accept_spectator_data(&[250, 251]);
        assert!(c.takes_data(watcher, 250) && c.takes_data(watcher, 251) && !c.takes_data(watcher, 0));
        assert_eq!(c.peers(), vec![player], "still not a player");
        assert_eq!(c.broadcast(0, b"input", true), 1, "still only the player");
        c.accept_spectator_data(&[]);
        assert!(!c.takes_data(watcher, 250));
        // The host still reports them as connected, or the server drops them.
        assert_eq!(c.room.as_ref().unwrap().peers.len(), 2);
        c.drop_peer(3);
        assert!(matches!(c.next_event(), Some(Event::SpectatorLeft { account: 3, .. })));
        assert!(c.spectators().is_empty());
        c.on_lost(player, true);
        assert!(matches!(c.next_event(), Some(Event::PeerLeft { account: 2, .. })));
    }

    #[test]
    fn friend_events_reach_the_game() {
        let mut c = offline_client();
        c.handle_msg(Msg::Server(ServerEvent::FriendRequest { id: 7, username: "Ann".into(), server: None }));
        c.handle_msg(Msg::Server(ServerEvent::FriendAccepted { username: "Ann".into(), server: None }));
        c.handle_msg(Msg::Server(ServerEvent::FriendPresence { username: "Ann".into(), server: None, online: true, game: Some("g".into()), away: false }));
        c.handle_msg(Msg::Server(ServerEvent::Unknown));
        assert!(matches!(c.next_event(), Some(Event::FriendRequest { id: 7, .. })));
        assert!(matches!(c.next_event(), Some(Event::FriendAccepted { .. })));
        assert!(matches!(c.next_event(), Some(Event::FriendPresence { online: true, .. })));
        assert!(c.next_event().is_none(), "an event from a newer server is skipped");
    }

    /// A spectator brings no local players, wherever the join goes: the server
    /// refuses them.
    #[test]
    fn spectators_join_without_local_players() {
        let mut c = offline_client();
        c.local_seats = vec![LocalSeat { account_id: 5, identity: Arc::new(Identity::generate()) }];
        assert_eq!(c.seats_for(JoinRole::Player).len(), 1);
        assert!(c.seats_for(JoinRole::Spectator).is_empty());
    }

    /// A peer that timed out but is still a member is tried once more.
    #[test]
    fn a_timed_out_peer_gets_one_more_handshake() {
        let mut c = offline_client();
        c.handle_msg(Msg::Joined { joined: joined("r1", vec![peer(2)]), host: true });
        let _ = joined_accounts(&mut c);
        let first = c.peers()[0];
        c.on_lost(first, false);
        let second = c.peers()[0];
        assert_ne!(first, second);
        let ev: Vec<Event> = std::iter::from_fn(|| c.next_event()).collect();
        assert!(matches!(ev.as_slice(), [Event::PeerLeft { account: 2, .. }, Event::PeerJoined { account: 2, .. }]), "{ev:?}");
        c.on_lost(second, false);
        assert!(c.peers().is_empty(), "only once until it connects");
        c.handle_msg(Msg::Joined { joined: joined("r2", vec![peer(2)]), host: true });
        let p = c.peers()[0];
        c.on_lost(p, true);
        assert!(c.peers().is_empty(), "a goodbye is final");
    }
}
