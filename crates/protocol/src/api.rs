//! JSON bodies of the HTTP API. Every route is documented in `docs/api.md`;
//! the types here are the contract.
//!
//! Conventions: ids are strings unless they are database row ids (`i64`),
//! keys and hashes are lower-case hex, times are Unix seconds, optional fields
//! are omitted rather than `null` where the server writes them.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Body of every non-2xx response.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ErrorBody {
    /// Stable machine-readable code (`not_found`, `rate_limited`, ...).
    pub error: String,
    /// Human-readable explanation, safe to show to a player.
    pub message: String,
    /// A join refused for its rules (`409 conflict`): what the room plays,
    /// so the game can fetch a release with these rules.
    #[serde(flatten, default, skip_serializing_if = "Option::is_none")]
    pub room: Option<RoomRules>,
}

/// The rules number and version a room plays ([`ErrorBody::room`]).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomRules {
    pub rules: String,
    pub game_version: String,
}

// ---------------------------------------------------------------- server info

/// `GET /api/v1/info` — what a client needs before anything else.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ServerInfo {
    /// Display name of this Warpzone instance ("Warpzone").
    pub name: String,
    /// Server software version.
    pub version: String,
    /// Ed25519 public key (hex) that signs join tickets and the catalog.
    pub server_key: String,
    /// Public base URL (`https://warpzone.example.org`).
    pub public_url: String,
    /// UDP endpoints for STUN, punching and relay (`203.0.113.7:3478`,
    /// `[2001:db8::1]:3478`). May list one address per family.
    pub udp: Vec<String>,
    /// Enabled features: `rooms`, `relay`, `ladder`, `leaderboards`, `mods`,
    /// `feedback`, `sync` (`/api/v1/sync/...`), `local_players` (rooms take
    /// [`LocalPlayer`]s), `local_players_update` (a member names them again
    /// in a room that is up, [`LocalPlayersUpdate`]), `friends` (friends, requests, blocks, friend codes,
    /// friends-only rooms), `presence`, `spectators`, `achievements`, `replays`.
    pub features: Vec<String>,
    pub limits: Limits,
    /// Servers with public games and a private beta (0.3.77): whether this
    /// request holds the beta key and sees every game. Absent: every game is
    /// public.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beta: Option<bool>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Limits {
    pub max_room_players: u32,
    pub max_metadata_bytes: u32,
    pub max_datagram: u32,
    pub max_mod_mb: u32,
    /// Largest match replay upload, KiB (0 from servers without `replays`).
    #[serde(default)]
    pub max_match_replay_kb: u64,
    /// What a feedback report may carry (0.3.98, feature `feedback_files`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_files: Option<FeedbackFileLimits>,
}

/// Files of one feedback report: how many, bytes of each, bytes of all.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedbackFileLimits {
    pub files: u32,
    pub each: u64,
    pub all: u64,
}

/// `GET /endpoints.json` (and the signed copy in the repository): where a
/// client finds the service. Lets an instance move without breaking old
/// clients.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Endpoints {
    pub api: String,
    pub udp: Vec<String>,
}

// ---------------------------------------------------------------- auth

/// `POST /api/v1/auth/challenge`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ChallengeRequest {
    /// Ed25519 public key of the device (hex, 32 bytes).
    pub key: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ChallengeResponse {
    pub nonce: String,
    pub expires_in: u64,
}

/// `POST /api/v1/auth/login` — the signature is over [`login_message`].
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LoginRequest {
    pub key: String,
    pub nonce: String,
    pub signature: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LoginResponse {
    /// Bearer token for `Authorization: Bearer ...`.
    pub token: String,
    pub expires_in: u64,
    /// The account this key belongs to, if it has registered one.
    pub account: Option<Account>,
    /// `moderator` and/or `reviewer` for staff keys.
    pub roles: Vec<String>,
}

/// The exact bytes a device signs to log in. Binding the server key in stops a
/// signature for one instance from being replayed against another.
pub fn login_message(server_key: &str, nonce: &str) -> Vec<u8> {
    format!("warpzone-login-v1\n{server_key}\n{nonce}").into_bytes()
}

// ---------------------------------------------------------------- accounts

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Account {
    pub id: i64,
    pub username: String,
    pub created: i64,
}

/// `POST /api/v1/accounts` — claim a username for the logged-in key.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RegisterRequest {
    pub username: String,
}

/// `POST /api/v1/accounts/me/link-code` — code to add another device.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LinkCodeResponse {
    pub code: String,
    pub expires_in: u64,
}

/// `POST /api/v1/accounts/link` — the new device redeems the code.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LinkRequest {
    pub code: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DeviceKey {
    pub key: String,
    pub added: i64,
}

/// `GET /api/v1/accounts/{username}` — public profile.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Profile {
    pub username: String,
    pub created: i64,
    pub ratings: Vec<ProfileRating>,
}

/// `GET /api/v1/moderation/accounts/{name}/names` — an account's names.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct NameHistory {
    pub username: String,
    pub created: i64,
    /// Newest first.
    pub former: Vec<FormerName>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FormerName {
    pub username: String,
    /// When the account stopped using it.
    pub changed: i64,
    /// Nobody else may take it before this.
    pub reserved_until: i64,
    /// A moderator changed it (the account cannot take it back).
    pub by_moderator: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ProfileRating {
    pub game: String,
    pub queue: String,
    pub season: String,
    pub rating: i32,
    pub games: u32,
    pub wins: u32,
    pub placing: bool,
}

// ---------------------------------------------------------------- rooms

/// Who can see a room in the browser.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    /// Listed for everyone.
    #[default]
    Public,
    /// Not listed; reachable by join code or invite link only.
    Unlisted,
    /// Listed for the host's friends only, who join without a code. Everybody
    /// else, invite link or not, gets `404`. Never federated.
    Friends,
}

/// Who may watch a room.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Spectators {
    #[default]
    Nobody,
    /// The host's friends.
    Friends,
    Everyone,
}

/// `max_spectators` of a room that does not say.
pub const DEFAULT_MAX_SPECTATORS: u32 = 16;
/// The most spectators a room can ask for.
pub const MAX_SPECTATORS: u32 = 64;
/// The longest `spectator_delay_s`, seconds.
pub const MAX_SPECTATOR_DELAY: u32 = 3600;
/// The shortest `spectator_delay_s` of a ladder match, seconds: long enough that
/// watching cannot be used to cheat.
pub const RANKED_SPECTATOR_DELAY: u32 = 120;

/// What a joiner wants to be in a room.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum JoinRole {
    #[default]
    Player,
    /// Holds no seat and does not count against `max_players`.
    Spectator,
}

/// How a player gets into a room once they found it.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Entry {
    /// Anyone who sees it can join.
    #[default]
    Open,
    /// The 6-character join code is required.
    Code,
    /// The joiner knocks; the host accepts or declines.
    Approve,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Skill {
    Beginners,
    #[default]
    Mixed,
    Experienced,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Casual,
    Serious,
    Learning,
}

/// The room's target audience. Structured on purpose: Warpzone has no chat
/// and no free-text room names, so there is nothing to moderate here.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Audience {
    /// ISO 639-1 codes; empty means "any language".
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub skill: Skill,
    #[serde(default)]
    pub style: Style,
}

/// `POST /api/v1/rooms`
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct CreateRoom {
    pub game: String,
    pub game_version: String,
    /// The game's rules number ([`valid_rules`]): builds with the same one
    /// play together whatever their `game_version`. `None`: the version decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    /// Lockfile hash of the mod set everybody must run; `None` = no mods.
    #[serde(default)]
    pub lockfile: Option<String>,
    pub max_players: u32,
    #[serde(default)]
    pub visibility: Visibility,
    #[serde(default)]
    pub entry: Entry,
    #[serde(default)]
    pub audience: Audience,
    /// One of the game's room presets (`rooms.presets` in its descriptor);
    /// it names the room ("Alex's 2v2").
    #[serde(default)]
    pub preset: Option<String>,
    /// Game-defined key/values the browser shows (keys the descriptor lists
    /// under `rooms.display`). Limited to `limits.max_metadata_bytes`.
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    /// The host's UDP candidates (`ip:port`), including server-reflexive ones.
    #[serde(default)]
    pub candidates: Vec<String>,
    /// A launcher-staged room (integration tier 0): the launcher, not the game,
    /// runs the lobby and starts the game on every machine.
    #[serde(default)]
    pub staged: bool,
    /// Further accounts playing on the host's device (design §5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_players: Vec<LocalPlayer>,
    /// Who may watch.
    #[serde(default)]
    pub spectators: Spectators,
    /// How far the spectator stream lags behind the game, seconds.
    #[serde(default)]
    pub spectator_delay_s: u32,
    /// `None`: [`DEFAULT_MAX_SPECTATORS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_spectators: Option<u32>,
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

/// A room as the browser sees it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomInfo {
    pub id: String,
    pub game: String,
    pub game_version: String,
    /// The host's rules number, if its game sends one ([`CreateRoom::rules`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    /// Generated name: "<host>'s <preset label>".
    pub name: String,
    pub host: String,
    pub players: u32,
    pub max_players: u32,
    pub visibility: Visibility,
    pub entry: Entry,
    pub audience: Audience,
    pub ranked: bool,
    pub staged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lockfile: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
    pub metadata: BTreeMap<String, String>,
    pub members: Vec<String>,
    pub created: i64,
    /// The room's server (its URL) when it is on another server than the
    /// one that listed it (`GET /rooms?federated=true`); absent for rooms of
    /// the listing server itself. See `docs/federation.md`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Who may watch.
    #[serde(default)]
    pub spectators: Spectators,
    #[serde(default)]
    pub spectator_delay_s: u32,
    #[serde(default = "default_max_spectators")]
    pub max_spectators: u32,
    /// Spectators watching now. They are not in `players` or `members`.
    #[serde(default)]
    pub spectator_count: u32,
    /// The further accounts playing at a member's device (local seats,
    /// design §5), by name; they are not in `players` or `members`. Older
    /// servers leave it out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_players: Vec<String>,
    /// When the account of each name in `members` and `local_players` was
    /// created (Unix time), so a game can show with whom one plays ("since
    /// December 2026"). Older servers leave it out; so do rooms of other
    /// servers whose server does not send it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub since: BTreeMap<String, i64>,
}

fn default_max_spectators() -> u32 {
    DEFAULT_MAX_SPECTATORS
}

/// A rules number: 1-40 characters of letters, digits and `. _ - +`. Opaque:
/// only equality counts.
pub fn valid_rules(r: &str) -> bool {
    (1..=40).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
}

/// Most rules numbers one build or release may list.
pub const MAX_RULES: usize = 32;

/// A build's or release's rules numbers: at most [`MAX_RULES`], each
/// [`valid_rules`]. Empty means none.
pub fn valid_rules_list(list: &[String]) -> bool {
    list.len() <= MAX_RULES && list.iter().all(|r| valid_rules(r))
}

/// The message for a rules number or list that is not [`valid_rules_list`].
pub const RULES_FORMAT: &str = "rules: at most 32 numbers, each 1-40 characters of letters, digits and . _ - +";

/// Whether a room with `room_version` and rules number `room_rules` is one a
/// build with `game_version` and the rules numbers `rules` can play in: the
/// room's number must be one of the build's when both sides have rules, the
/// exact version decides otherwise.
pub fn plays_together(room_version: &str, room_rules: Option<&str>, game_version: &str, rules: &[String]) -> bool {
    match room_rules {
        Some(r) if !rules.is_empty() => rules.iter().any(|x| x == r),
        _ => room_version == game_version,
    }
}

impl RoomInfo {
    /// Whether a build with `game_version` and the rules numbers `rules` can
    /// play in this room ([`plays_together`]).
    pub fn plays_with(&self, game_version: &str, rules: &[String]) -> bool {
        plays_together(&self.game_version, self.rules.as_deref(), game_version, rules)
    }
}

/// Serde for a list of rules numbers that also reads a single string (what
/// clients before 0.3.86 send) and writes one number as a plain string, so
/// those clients read it too.
pub mod rules_list {
    use serde::{Deserialize, Deserializer, Serializer};

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Repr {
        One(String),
        Many(Vec<String>),
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
        Ok(match Option::<Repr>::deserialize(d)? {
            None => Vec::new(),
            Some(Repr::One(r)) => vec![r],
            Some(Repr::Many(l)) => l,
        })
    }

    pub fn serialize<S: Serializer>(list: &[String], s: S) -> Result<S::Ok, S::Error> {
        match list {
            [one] => s.serialize_str(one),
            l => s.collect_seq(l),
        }
    }
}

/// Response to `POST /api/v1/rooms`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CreatedRoom {
    pub room: RoomInfo,
    /// Join code (for `entry = code` and for unlisted rooms; friends-only rooms
    /// have none).
    pub code: Option<String>,
    /// `warpzone://join/<room>#<secret>` — bypasses the entry rule. In a
    /// friends-only room it spares a friend the host's approval, nothing more.
    pub invite: String,
    /// The same invite naming this server, `warpzone://join/<server>/<room>#<secret>`,
    /// so players of other servers can use it (servers with federation on; never
    /// for friends-only rooms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    pub session: PeerSession,
}

/// `POST /api/v1/rooms/{id}/join`
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct JoinRequest {
    #[serde(default)]
    pub code: Option<String>,
    /// The `#secret` part of an invite link.
    #[serde(default)]
    pub invite: Option<String>,
    #[serde(default)]
    pub candidates: Vec<String>,
    /// Further accounts playing on this device (design §5); servers without
    /// the `local_players` feature ignore it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_players: Vec<LocalPlayer>,
    /// Play or watch; servers without the `spectators` feature ignore it.
    #[serde(default)]
    pub role: JoinRole,
    /// The joining build's rules numbers (one string or a list): a room whose
    /// number is not among them refuses it (`409`, the body naming the room's
    /// `rules` and `game_version`). Without any, or in a room without one,
    /// nothing is checked.
    #[serde(default, with = "rules_list", skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

/// The bytes a further local account signs so that the device it plays on
/// may name it in a room (`LocalPlayer`): bound to the server, the device
/// key that joins and a time, so it cannot be used by another device or for
/// long.
pub fn local_player_message(server_key: &str, device_key: &str, issued: i64) -> Vec<u8> {
    format!("warpzone-local-player-v1\n{server_key}\n{device_key}\n{issued}").into_bytes()
}

/// How long a [`local_player_message`] signature is accepted, seconds.
pub const LOCAL_PLAYER_TTL: i64 = 24 * 3600;

/// An extra local player in a room member's seat list (design §5): another
/// account playing on the same machine, proven by its own key's signature.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LocalPlayer {
    /// Server account id.
    pub account_id: i64,
    /// The local account's device key (hex).
    pub key: String,
    /// Unix seconds the signature was made.
    pub issued: i64,
    /// Hex Ed25519 signature of [`local_player_message`].
    pub signature: String,
}

/// `POST /api/v1/rooms/{id}/local_players` — a member names the further
/// accounts playing at its device again, once the room is up (a seat picked
/// its account after the join). Replaces the member's list; empty clears it.
/// Answer: the room's [`RoomInfo`].
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct LocalPlayersUpdate {
    #[serde(default)]
    pub local_players: Vec<LocalPlayer>,
}

/// `POST /api/v1/join` — join by code alone.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct JoinByCode {
    pub code: String,
    #[serde(default)]
    pub candidates: Vec<String>,
    /// As in [`JoinRequest`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_players: Vec<LocalPlayer>,
    /// As in [`JoinRequest`].
    #[serde(default)]
    pub role: JoinRole,
    /// As in [`JoinRequest`]: a guest who typed a code may send none.
    #[serde(default, with = "rules_list", skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum JoinResponse {
    Joined(Joined),
    /// Waiting for the host; a `knock_result` event follows.
    Knocking {
        room: RoomInfo,
        knock: String,
    },
}

/// What a member needs to talk to the other members.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Joined {
    pub room: RoomInfo,
    pub session: PeerSession,
    /// For a guest: the host. (Rooms are a star around the host.)
    pub peers: Vec<PeerInfo>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Host,
    Guest,
    /// Watches through the host; its ticket says so, so the host can refuse
    /// anything but the stream.
    Spectator,
}

/// My own ticket for a room.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PeerSession {
    /// Server-signed ticket ([`crate::ticket`]); shown to peers in the handshake.
    pub ticket: String,
    pub role: Role,
}

/// Another member and how to reach them.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PeerInfo {
    pub account: i64,
    pub username: String,
    /// When that account was created (Unix time); 0 from servers before 0.3.88.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub since: i64,
    /// The peer's device key (hex); its handshake must be signed by it.
    pub key: String,
    pub role: Role,
    pub candidates: Vec<String>,
    /// My half of the relay channel to this peer.
    pub relay: RelayGrant,
}

/// A relay channel grant: bind with `WZB1 channel side token` on the server's
/// UDP port, then send `WZD1 channel payload` datagrams.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct RelayGrant {
    pub channel: u32,
    pub side: u8,
    /// 16 bytes, hex.
    #[serde(with = "hex16")]
    pub token: [u8; 16],
}

mod hex16 {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    pub fn serialize<S: Serializer>(v: &[u8; 16], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(v))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 16], D::Error> {
        let s = String::deserialize(d)?;
        let v = hex::decode(&s).map_err(D::Error::custom)?;
        v.try_into().map_err(|_| D::Error::custom("expected 16 bytes"))
    }
}

/// `POST /api/v1/rooms/{id}/knocks/{knock}`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct KnockDecision {
    pub accept: bool,
}

/// `POST /api/v1/rooms/{id}/heartbeat` (host, every ~15 s). Fields that are
/// present replace the stored value.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct Heartbeat {
    #[serde(default)]
    pub metadata: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub candidates: Option<Vec<String>>,
    /// The host may close the room to new joiners (game started) without
    /// closing it.
    #[serde(default)]
    pub closed_to_joins: Option<bool>,
    /// Accounts the host is actually connected to (besides itself). Members
    /// and spectators not listed are dropped from the room, so player counts
    /// stay true when a guest crashes instead of leaving.
    #[serde(default)]
    pub connected: Option<Vec<i64>>,
    /// Who may watch from now on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spectators: Option<Spectators>,
    /// Ladder matches stay at [`RANKED_SPECTATOR_DELAY`] or above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spectator_delay_s: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_spectators: Option<u32>,
    /// The room's rules number from now on (the host picked another game in
    /// the lobby); left out: unchanged. A ladder match keeps its number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
}

/// `POST /api/v1/rooms/{id}/kick`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Kick {
    pub account: i64,
    #[serde(default)]
    pub ban: bool,
}

/// `POST /api/v1/rooms/{id}/candidates` (guest): update my candidates; the
/// host receives a `peer_candidates` event.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Candidates {
    pub candidates: Vec<String>,
}

// ---------------------------------------------------------------- events

/// `GET /api/v1/events?after=<seq>&timeout=<s>` — long poll.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct EventsResponse {
    pub events: Vec<EventEnvelope>,
    /// Pass as `after` in the next poll.
    pub next: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct EventEnvelope {
    pub seq: u64,
    #[serde(flatten)]
    pub event: ServerEvent,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    /// Host: somebody knocks.
    Knock {
        room: String,
        knock: String,
        account: i64,
        username: String,
        /// When the account was created (Unix time); 0 from older servers.
        #[serde(default, skip_serializing_if = "is_zero")]
        since: i64,
    },
    /// Joiner: the host decided.
    KnockResult { room: String, accepted: bool, joined: Option<Box<Joined>> },
    /// Host: a guest joined.
    PeerJoined { room: String, peer: PeerInfo },
    /// Everybody: a member left or was kicked.
    PeerLeft { room: String, account: i64 },
    /// A member's candidates changed.
    PeerCandidates { room: String, account: i64, candidates: Vec<String> },
    /// You were removed from a room.
    Kicked { room: String, banned: bool },
    /// The host closed the room or it timed out.
    RoomClosed { room: String },
    /// Matchmaking put you into a match; join `room` (you are a member already).
    MatchFound { match_id: String, game: String, queue: String, room: String, host: bool, teams: Vec<Vec<String>> },
    /// A match you played was rated, disputed or abandoned.
    MatchFinished { match_id: String, state: String },
    /// Moderators and reviewers: a mod version waits for review.
    ModSubmitted { game: String, name: String, version: String, author: String },
    /// Author: a moderator decided on your mod version.
    ModDecision { game: String, name: String, version: String, decision: String, reason: Option<String> },
    /// Somebody wants to be your friend.
    FriendRequest {
        id: i64,
        username: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server: Option<String>,
    },
    /// Somebody accepted your request.
    FriendAccepted {
        username: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server: Option<String>,
    },
    /// A friend came online, went offline or changed game.
    FriendPresence {
        username: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server: Option<String>,
        online: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        game: Option<String>,
        /// Online but away (0.3.101): there, but not to expect a quick
        /// answer. Absent from older servers.
        #[serde(default, skip_serializing_if = "is_false")]
        away: bool,
    },
    /// An online party (2026-11-17): `from` asks you to join party `party`.
    PartyInvite { party: String, from: String },
    /// Your party changed: who is in it, what they play with.
    PartyChanged { party: PartyInfo },
    /// Your party ended (its leader left) or you were taken out of it.
    PartyEnded { party: String },
    /// The party's leader hosted a room: join it with your players.
    PartyRoom { party: String, game: String, room: String, code: String, invite: String, warp: bool },
    /// An event newer than this program; skip it. Without this, one such event
    /// fails the whole poll, again and again.
    #[serde(other)]
    Unknown,
}

impl ServerEvent {
    /// Whether a client up to 0.2.0 fails to parse this: the event types added
    /// since, and the older ones that can now carry a new value. Those clients
    /// parse a poll whole, and the queue is shared by all clients of an account
    /// (see `for_client_events` in `crates/server/src/main.rs`).
    pub fn unreadable_before_0_2_1(&self) -> bool {
        match self {
            ServerEvent::FriendRequest { .. }
            | ServerEvent::FriendAccepted { .. }
            | ServerEvent::FriendPresence { .. }
            | ServerEvent::PartyInvite { .. }
            | ServerEvent::PartyChanged { .. }
            | ServerEvent::PartyEnded { .. }
            | ServerEvent::PartyRoom { .. } => true,
            ServerEvent::PeerJoined { peer, .. } => peer.role == Role::Spectator,
            ServerEvent::KnockResult { joined: Some(j), .. } => j.room.visibility == Visibility::Friends || j.session.role == Role::Spectator,
            _ => false,
        }
    }
}

// ---------------------------------------------------------------- friends

/// A friend as `GET /api/v1/friends` shows them. `server` is for names of other
/// servers (`name@server`); usernames are local in this version, so it is absent.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FriendInfo {
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// When you became friends.
    pub since: i64,
    /// When their account was created (Unix time), as in their profile;
    /// 0 from servers before 0.3.91.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub account_created: i64,
    pub online: bool,
    /// What they play, if they are online and say so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    /// Online but away (0.3.101); always false while offline.
    #[serde(default, skip_serializing_if = "is_false")]
    pub away: bool,
}

/// A pending request. There is no text in it, so nothing new to moderate.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FriendRequestInfo {
    pub id: i64,
    /// The other side.
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// When the request was sent.
    pub created: i64,
    /// When the other side's account was created (Unix time), as in its
    /// profile; 0 from servers before 0.3.91.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub account_created: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BlockedAccount {
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    pub created: i64,
}

/// `GET /api/v1/friends`
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FriendList {
    pub friends: Vec<FriendInfo>,
    pub incoming: Vec<FriendRequestInfo>,
    pub outgoing: Vec<FriendRequestInfo>,
    pub blocks: Vec<BlockedAccount>,
    /// Your own setting.
    pub appear_offline: bool,
    /// Your own "away" (0.3.101): kept only while the account is online.
    #[serde(default, skip_serializing_if = "is_false")]
    pub away: bool,
}

/// `POST /api/v1/friends/requests`: exactly one of the two.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct SendFriendRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// A friend code ([`crate::names::FRIEND_CODE_LEN`] characters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// Answer to [`SendFriendRequest`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FriendRequestSent {
    /// `sent`, or `friends` when you are friends now (they had asked you too).
    /// A blocked account sees `sent`.
    pub status: String,
    /// The request, when one is pending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
}

/// `POST /api/v1/friends/requests/{id}`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FriendDecision {
    pub accept: bool,
}

/// `GET` and `POST /api/v1/accounts/me/friend-code`
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FriendCode {
    pub code: String,
}

/// `PUT /api/v1/presence`
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct PresenceUpdate {
    /// Friends see you offline. Stored; absent keeps what is stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appear_offline: Option<bool>,
    /// Away (0.3.101): friends see you online but not to expect a quick
    /// answer. Not stored: it ends when you say so or when the account goes
    /// offline. Absent keeps what is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<bool>,
    /// A game id; absent means you are not playing anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
}

// ---------------------------------------------------------------- online party

/// One device's part of an online party (2026-11-17): an account of a
/// launcher and the players sitting at that launcher.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct PartyMember {
    pub username: String,
    /// The names of the players at that device (its local party); empty:
    /// just the account itself.
    #[serde(default)]
    pub players: Vec<String>,
    /// The games that device can play now (installed or installable, with
    /// their files): the others' launchers show only games every device has.
    #[serde(default)]
    pub games: Vec<String>,
    /// The device's name ("Steam Deck"), for "Kim · Steam Deck".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device: String,
}

/// `GET /api/v1/party`: the caller's party, members in the order they joined
/// (the leader first), and who has been asked and not answered yet.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct PartyInfo {
    pub id: String,
    pub leader: String,
    pub members: Vec<PartyMember>,
    #[serde(default)]
    pub invited: Vec<String>,
}

/// `POST /api/v1/party/invite`: ask a friend into your party (made when you
/// have none).
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PartyInviteRequest {
    pub username: String,
}

/// `PUT /api/v1/party/me`: what this device brings to the party.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct PartyUpdate {
    #[serde(default)]
    pub players: Vec<String>,
    #[serde(default)]
    pub games: Vec<String>,
    #[serde(default)]
    pub device: String,
}

/// `POST /api/v1/party/start`: the leader starts `game` from the launcher.
/// The next room the leader hosts for it (within a few minutes) goes to the
/// others as [`ServerEvent::PartyRoom`]; rooms a game hosts later by itself
/// (an online warp inside the games) do not.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct PartyStart {
    pub game: String,
    /// The others start it in warp mode too.
    #[serde(default)]
    pub warp: bool,
}

/// `POST /api/v1/party/leave` and `/party/remove`: `username` absent
/// leaves yourself; the leader may name a member.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct PartyLeave {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

// ---------------------------------------------------------------- achievements

/// `POST /api/v1/games/{game}/achievements`: idempotent, the earliest time wins.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AchievementUnlock {
    /// An id from the game's `[[achievements]]`.
    pub id: String,
    /// When it was earned (it may have been offline); 0 or absent means now.
    #[serde(default)]
    pub at: i64,
    /// For an achievement with a `goal`: how far the player got (the highest
    /// value counts). Reaching the goal earns it at `at`; below it, only the
    /// progress is kept. Absent: earned outright. Send it only to a server
    /// with the `achievement_progress` feature: older ones would unlock (0.3.92).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u32>,
}

/// One achievement of an account: earned (`unlocked` > 0), or with progress
/// towards its goal only (`unlocked` 0, from 0.3.92).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AchievementEntry {
    pub game: String,
    pub id: String,
    pub unlocked: i64,
    /// Progress towards the goal, kept also once earned (0.3.92).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub progress: u32,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

/// One achievement of one game.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AchievementRef {
    pub game: String,
    pub id: String,
}

/// `GET /api/v1/accounts/{username}/achievements`
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AccountAchievements {
    pub username: String,
    /// What the account earned (newest first).
    pub achievements: Vec<AchievementEntry>,
    /// Achievements with progress that are not earned yet (0.3.92).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub progress: Vec<AchievementEntry>,
    /// The sum of the descriptors' `points` of what is listed as earned (0.3.92).
    #[serde(default)]
    pub points: u32,
    /// Up to five earned achievements the player chose to show, in their order (0.3.92).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub showcase: Vec<AchievementRef>,
}

/// `PUT /api/v1/accounts/me/achievements/showcase`: replaces the showcase;
/// at most [`MAX_SHOWCASE`] achievements the account has earned (0.3.92).
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct AchievementShowcase {
    pub achievements: Vec<AchievementRef>,
}

pub const MAX_SHOWCASE: usize = 5;

/// `GET /api/v1/games/{game}/achievements/stats`: how rare each one is
/// (0.3.92). `players` counts the accounts with any achievement or progress
/// in the game; `earned` how many of them earned each id (ids nobody has are
/// left out). Rarity is `earned[id] / players`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct AchievementStats {
    pub game: String,
    pub players: u32,
    pub earned: std::collections::BTreeMap<String, u32>,
}

/// One entry of `GET /games/{game}/achievements/leaders?limit=` (0.3.94):
/// the players with the most achievement points in a game. The same points
/// share a rank; a game without points ranks by the number earned.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AchievementLeader {
    pub rank: u32,
    pub username: String,
    pub points: u32,
    pub earned: u32,
}

// ---------------------------------------------------------------- replays

/// Shown for a seat whose account was deleted.
pub const REPLAY_DELETED_PLAYER: &str = "deleted player";
/// Shown for a computer player.
pub const REPLAY_BOT: &str = "bot";
/// Shown for a player without an account on this server.
pub const REPLAY_GUEST: &str = "guest";

/// One seat of a replay. Names come from the account, never from the upload.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReplayPlayer {
    pub seat: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<i64>,
    pub name: String,
}

/// A stored match replay. No titles: there is no free text to moderate.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReplayInfo {
    pub id: String,
    pub game: String,
    pub version: String,
    /// Who uploaded it.
    pub owner: String,
    pub ranked: bool,
    /// `public` (ranked) or `participants`.
    pub visibility: String,
    /// For the players of the match only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_token: Option<String>,
    pub sha256: String,
    pub size: u64,
    pub created: i64,
    pub duration_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_tick: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_id: Option<String>,
    pub players: Vec<ReplayPlayer>,
    /// The winning seats (0.3.94): of a rated ladder match from its result,
    /// otherwise as the uploader said (`?winner=` on the upload).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub winner: Vec<u32>,
    /// From the replay's header (0.3.94).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// The ladder queue and season of a ranked replay (0.3.94).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<String>,
    /// Seconds of play (0.3.94): `duration_ticks` over the header's tick rate.
    /// Unknown for replays uploaded before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<u64>,
    /// The room's metadata when the game began, from the header (0.3.94).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

/// `POST /api/v1/replays/{id}/share`
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct ReplayShareRequest {
    /// Revoke the token instead of creating one.
    #[serde(default)]
    pub revoke: bool,
}

/// Answer to [`ReplayShareRequest`]: pass it as `?token=` to `/replays/{id}` and
/// `/replays/{id}/file`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReplayShare {
    pub token: Option<String>,
}

// ---------------------------------------------------------------- ladder

/// `POST /api/v1/ladder/queue`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct QueueJoin {
    pub game: String,
    pub queue: String,
    pub game_version: String,
    /// The build's rules number: players with the same one are matched
    /// whatever their `game_version`; without one, the version must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    /// `stock`, or the lockfile hash of the mod set this queue runs with.
    #[serde(default = "stock")]
    pub ruleset: String,
    #[serde(default)]
    pub candidates: Vec<String>,
}

fn stock() -> String {
    "stock".into()
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct QueueStatus {
    pub queued: bool,
    pub game: Option<String>,
    pub queue: Option<String>,
    pub since: Option<i64>,
    pub waiting: u32,
}

/// `POST /api/v1/matches/{id}/report`. `placements[0]` is the winning team
/// (account ids); ties share a slot.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MatchReport {
    pub placements: Vec<Vec<i64>>,
    /// Deterministic games: hash of the final game state, compared across
    /// reports.
    #[serde(default)]
    pub state_hash: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MatchInfo {
    pub id: String,
    pub game: String,
    pub queue: String,
    pub season: String,
    /// `open`, `rated`, `disputed` or `abandoned`.
    pub state: String,
    pub room: String,
    pub teams: Vec<Vec<MatchPlayer>>,
    pub created: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MatchPlayer {
    pub account: i64,
    pub username: String,
    pub rating_before: i32,
    pub rating_after: Option<i32>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Standing {
    pub rank: u32,
    pub username: String,
    /// Display rating: `1500 + 20 * (mu - 3 sigma)`.
    pub rating: i32,
    pub mu: f64,
    pub sigma: f64,
    pub games: u32,
    pub wins: u32,
    /// Display rating gained (or lost) in the last 7 days of this season
    /// (0.3.94); 0 without a rated match in them.
    #[serde(default)]
    pub change_7d: i32,
}

/// `GET /api/v1/games/{game}/ladder/{queue}?season=`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StandingsResponse {
    pub game: String,
    pub queue: String,
    pub season: String,
    pub current_season: String,
    pub seasons: Vec<String>,
    pub standings: Vec<Standing>,
    /// Players still in their placement matches (not listed).
    pub placing: u32,
}

// ---------------------------------------------------------------- leaderboards

/// `POST /api/v1/games/{game}/boards/{board}/scores`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ScoreSubmit {
    pub value: i64,
    #[serde(default = "stock")]
    pub ruleset: String,
    #[serde(default)]
    pub replay_hash: Option<String>,
    /// Optional replay file, base64; the server checks it hashes to `replay_hash`.
    #[serde(default)]
    pub replay: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ScoreSubmitted {
    pub best: i64,
    pub rank: u32,
    pub improved: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BoardEntry {
    pub rank: u32,
    pub username: String,
    pub value: i64,
    pub replay_hash: Option<String>,
    pub submitted: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BoardResponse {
    pub game: String,
    pub board: String,
    pub title: String,
    /// `time` (milliseconds, lower is better), `score` (higher is better) or
    /// `count` (plain number, lower is better).
    pub kind: String,
    pub ruleset: String,
    /// `all` or a season id.
    pub season: String,
    pub entries: Vec<BoardEntry>,
    /// The board's key in a `per_key` family (`moves.w1.l3` → `w1.l3`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The caller's own best and rank (authenticated GET with a username;
    /// `None` without a score on this board).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub me: Option<BoardEntry>,
}

/// `GET /api/v1/games/{game}/boards/{family}/keys`: the boards of a
/// `per_key` family that have scores, most players first.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BoardKeys {
    pub game: String,
    pub board: String,
    pub title: String,
    pub kind: String,
    pub ruleset: String,
    pub season: String,
    pub keys: Vec<BoardKey>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BoardKey {
    pub key: String,
    pub players: u32,
    /// Unix seconds of the newest best on it.
    pub last: i64,
}

// ---------------------------------------------------------------- mods

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModSummary {
    pub game: String,
    pub name: String,
    pub title: String,
    pub category: String,
    pub author: String,
    /// Newest approved, non-yanked version.
    pub latest: String,
    pub description: String,
    pub downloads: u64,
    pub updated: i64,
    pub tags: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModVersionInfo {
    pub version: String,
    pub game_version: String,
    pub dependencies: Vec<String>,
    pub sha256: String,
    pub size: u64,
    /// `pending`, `approved`, `rejected` or `hidden`.
    pub state: String,
    pub yanked: bool,
    pub published: i64,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModDetail {
    pub summary: ModSummary,
    pub license: String,
    pub homepage: Option<String>,
    pub contains_code: bool,
    pub versions: Vec<ModVersionInfo>,
}

/// `POST /api/v1/games/{game}/mods/resolve` — `mods` uses dependency syntax
/// without a prefix: `"cave-tiles >= 1.2"`, `"bat"`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ResolveRequest {
    pub game_version: String,
    pub mods: Vec<String>,
}

/// Response of an upload.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Uploaded {
    pub name: String,
    pub version: String,
    pub sha256: String,
    pub state: String,
}

/// `POST /api/v1/reports` — report a mod, a username or a replay to the
/// moderators.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ReportRequest {
    /// `mod`, `user` or `replay:<id>`.
    pub target: String,
    #[serde(default)]
    pub game: Option<String>,
    /// The mod or the username; for a replay it may be left out.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    /// One of [`REPORT_REASONS`].
    pub reason: String,
    /// Optional note, seen only by moderators.
    #[serde(default)]
    pub detail: Option<String>,
}

/// Reasons a player can pick when reporting.
pub const REPORT_REASONS: &[&str] = &["copyright", "malware", "broken", "inappropriate", "spam", "impersonation", "other"];

/// `POST /api/v1/feedback` — a crash, a problem or an idea for one game or
/// for Warpzone itself. No account needed; the server keeps it and may pass
/// it on to whoever looks after that game.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FeedbackRequest {
    /// A game id, or [`FEEDBACK_WARPZONE`] for the launcher, server and library.
    pub game: String,
    /// One of [`FEEDBACK_KINDS`].
    pub kind: String,
    /// One line (at most [`FEEDBACK_TITLE_MAX`] bytes). Identical titles are
    /// counted, not stored twice, so keep varying details out of it.
    pub title: String,
    /// Steps, stack trace, log lines (at most [`FEEDBACK_DETAIL_MAX`] bytes).
    #[serde(default)]
    pub detail: String,
    /// Version of the game (or of Warpzone).
    #[serde(default)]
    pub version: Option<String>,
    /// What sent it, e.g. `warpzone-launcher 0.1.3 (linux x86_64)`.
    #[serde(default)]
    pub client: Option<String>,
}

/// Answer to [`FeedbackRequest`].
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FeedbackResponse {
    pub id: i64,
    /// The same report was already open: it was counted, not added.
    pub duplicate: bool,
    /// For `PUT /feedback/{id}/files/{name}` (header `x-upload-key`), within
    /// an hour; only for a new report on a server with `feedback_files`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_key: Option<String>,
    /// The same key again, for game builds written before 0.3.98 that read
    /// it under this name (they would otherwise post the same report again
    /// and again). To go again in some months; read `upload_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<String>,
}

/// One file of a feedback report (`GET /feedback/{id}/files`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct FeedbackFile {
    pub name: String,
    pub size: u64,
}

/// The header that carries [`FeedbackResponse::upload_key`].
pub const FEEDBACK_UPLOAD_KEY: &str = "x-upload-key";

/// A feedback file's name: 1–64 of `A-Z a-z 0-9 . _ -`, not starting with a dot.
pub fn valid_feedback_file_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// `crash`: the program died; `bug`: something does not work; `idea`: a wish.
pub const FEEDBACK_KINDS: &[&str] = &["crash", "bug", "idea"];
/// The `game` for feedback about Warpzone itself.
pub const FEEDBACK_WARPZONE: &str = "warpzone";
pub const FEEDBACK_TITLE_MAX: usize = 160;
pub const FEEDBACK_DETAIL_MAX: usize = 16 * 1024;

/// `GET /api/v1/moderation/feedback` (staff) — the newest feedback first.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FeedbackEntry {
    pub id: i64,
    pub game: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub client: Option<String>,
    /// How often it came in.
    pub count: i64,
    pub created: i64,
    pub last: i64,
    /// When it was passed on (`[feedback] url`), if it was.
    #[serde(default)]
    pub forwarded: Option<i64>,
}

/// Reasons a moderator picks when rejecting; the author sees it.
pub const REJECT_REASONS: &[&str] = &["copyright", "malware", "broken", "inappropriate", "spam", "wrong-category", "missing-license", "other"];

/// `GET /api/v1/moderation/queue`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModerationQueue {
    pub pending: Vec<PendingMod>,
    pub reports: Vec<OpenReport>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PendingMod {
    pub game: String,
    pub name: String,
    pub version: String,
    pub title: String,
    pub category: String,
    pub author: String,
    pub size: u64,
    pub sha256: String,
    pub submitted: i64,
    pub manifest: serde_json::Value,
    pub contains_code: bool,
    pub notes: Vec<Note>,
    /// API path to download the archive (moderators may fetch pending ones).
    pub download: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct OpenReport {
    pub id: i64,
    pub target: String,
    pub game: Option<String>,
    pub name: String,
    pub version: Option<String>,
    pub reason: String,
    pub detail: Option<String>,
    pub reporter: String,
    pub created: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Note {
    pub role: String,
    pub text: String,
    pub created: i64,
}

/// `POST /api/v1/moderation/mods/{game}/{name}/{version}`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Decision {
    /// `approve`, `reject`, `hide` or `unhide`.
    pub decision: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// `POST /api/v1/moderation/notes` (reviewer or moderator)
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct NoteRequest {
    pub game: String,
    pub name: String,
    pub version: String,
    pub text: String,
}

// ---------------------------------------------------------------- releases

/// `GET /api/v1/games/{game}/release` — the newest release and the asset for
/// each platform, from the game's GitHub releases or, for a hosted game, from
/// the server itself.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReleaseInfo {
    pub version: String,
    pub name: String,
    pub published: String,
    pub prerelease: bool,
    pub page: String,
    /// Platform (`linux`, `windows`, `macos`, `deck`, `portmaster`, `android`) → asset.
    pub assets: BTreeMap<String, AssetInfo>,
    /// URL of the checksum file, if the release has one. Clients fetch it from
    /// GitHub themselves rather than trusting this server.
    pub checksums: Option<String>,
    /// Release notes (Markdown, as written on GitHub).
    #[serde(default)]
    pub notes: String,
    /// The notes in other languages too (language tag → Markdown, `en`
    /// among them; 0.3.88); `notes` stays the English text. Readers take
    /// [`notes_in`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes_i18n: BTreeMap<String, String>,
    /// This server holds the files, and each asset states its `sha256`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hosted: bool,
    /// The rules numbers it was published with (`wz publish --rules`): one
    /// string when there is one, a list otherwise.
    #[serde(default, with = "rules_list", skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

/// `GET /api/v1/games/{game}/releases`: the hosted releases of a game, newest
/// first, with what the server still keeps of them.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReleaseEntry {
    pub version: String,
    pub published: String,
    pub prerelease: bool,
    /// As in [`ReleaseInfo::rules`].
    #[serde(default, with = "rules_list", skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Kept whatever else is published (`wz release pin`).
    #[serde(default)]
    pub pinned: bool,
    /// Its files can still be downloaded; otherwise only its notes are left.
    pub kept: bool,
    /// Bytes of its files while they are kept (on this server).
    #[serde(default)]
    pub bytes: u64,
    /// How many of its files lie elsewhere (0.3.94, `--files-at`).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub elsewhere: u32,
}

/// `POST /api/v1/publish/{game}/{version}/pin`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct PinRequest {
    pub pinned: bool,
}

/// One release in a game's changelog.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ChangelogEntry {
    pub version: String,
    pub name: String,
    pub published: String,
    pub prerelease: bool,
    pub page: String,
    /// Markdown.
    pub notes: String,
    /// The notes in other languages too (language tag → Markdown, `en`
    /// among them; 0.3.88); `notes` stays the English text. Readers take
    /// [`notes_in`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes_i18n: BTreeMap<String, String>,
}

/// Release notes in the first language of `order` they have (`de` for
/// `de-AT`), else English: from `i18n` when there is one, else `notes`.
pub fn notes_in<'a, S: AsRef<str>>(notes: &'a str, i18n: &'a BTreeMap<String, String>, order: &[S]) -> &'a str {
    match crate::text::pick(i18n, order).1 {
        "" => notes,
        t => t,
    }
}

/// Most languages one release's notes may have.
pub const MAX_NOTE_LANGUAGES: usize = 32;

/// Why `i18n` cannot be a release's notes in several languages, or None: a
/// language tag for each (letters, digits, `-`), at most
/// [`MAX_NOTE_LANGUAGES`], English among them when there are any.
pub fn notes_i18n_problem(i18n: &BTreeMap<String, String>) -> Option<String> {
    if i18n.is_empty() {
        return None;
    }
    if i18n.len() > MAX_NOTE_LANGUAGES {
        return Some(format!("release notes in at most {MAX_NOTE_LANGUAGES} languages"));
    }
    if let Some(bad) = i18n.keys().find(|k| k.is_empty() || k.len() > 16 || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
        return Some(format!("release notes: {bad:?} is no language tag"));
    }
    if i18n.get("en").is_none_or(|t| t.trim().is_empty()) {
        return Some("release notes in several languages need English (\"en\") among them".into());
    }
    None
}

/// `GET /api/v1/games/{game}/updates?current=<version>` — what a game (or the
/// launcher) shows on start: is there something newer, and what changed since
/// the running version.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct UpdateInfo {
    pub current: String,
    pub update_available: bool,
    pub latest: Option<ReleaseInfo>,
    /// Releases newer than `current`, newest first (at most the last ten).
    pub changes: Vec<ChangelogEntry>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AssetInfo {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Hex SHA-256, stated by the server for hosted releases only: clients
    /// check GitHub's own digest for everything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

// ---------------------------------------------------------------- publishing

/// Answer to `PUT /api/v1/publish/{game}/{version}/{asset}`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PublishedAsset {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// `POST /api/v1/publish/{game}/{version}/external` (0.3.94, `wz publish
/// --files-at`): a file of the release that lies elsewhere (a GitHub
/// release), stated by name, size and hash; the server checks that `url`
/// answers with that size and stores no file. `add` as for `?add=1`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ExternalAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub add: bool,
}

/// `POST /api/v1/publish/{game}/{version}/files-at` (0.3.94, `wz release
/// files-at`): the files of a published release lie at `base` from now on
/// (`<base>/<name>`). The server fetches each, and once its hash is the one
/// published deletes its own copy. `names` empty: every file it still holds.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct FilesAtRequest {
    pub base: String,
    #[serde(default)]
    pub names: Vec<String>,
}

/// Answer to [`FilesAtRequest`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct FilesAtResult {
    /// The files that now lie at `base`.
    pub moved: Vec<String>,
    /// Bytes this server no longer holds.
    pub freed: u64,
}

/// Why `notes` are not a player-facing changelog, or None when they are. Players
/// read them in the launcher and in games: a bare link (GitHub's "Full
/// Changelog: …compare/…") or a line or two of nothing tells them nothing.
/// Links are fine inside real text; they do not count towards it.
pub fn release_notes_problem(notes: &str) -> Option<String> {
    let lower = notes.to_lowercase();
    if lower.contains("/compare/") || lower.contains("full changelog") {
        return Some("release notes are a comparison link: write what changed for players instead".into());
    }
    // Text without link targets, bare URLs and markdown syntax.
    let mut text = String::new();
    let mut rest = notes;
    while let Some(i) = rest.find("](") {
        text.push_str(&rest[..i]);
        rest = rest[i + 2..].split_once(')').map_or("", |(_, r)| r);
    }
    text.push_str(rest);
    let words = text
        .split_whitespace()
        .filter(|w| !w.contains("://") && !w.starts_with("www."))
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 2)
        .count();
    if words < 8 {
        return Some("release notes are too short: say in a few sentences or bullets what changed for players".into());
    }
    None
}

// `PUT /api/v1/publish/{game}/{version}/notes` (body: Markdown) replaces the notes
// of a published release: its files never change, its changelog text may.

/// `POST /api/v1/publish/{game}/{version}/finalise`: the release goes live and
/// can no longer change.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct FinaliseRequest {
    #[serde(default)]
    pub prerelease: bool,
    /// Display name; empty means the version.
    #[serde(default)]
    pub name: String,
    /// Markdown.
    #[serde(default)]
    pub notes: String,
    /// The notes in other languages too (language tag → Markdown, `en`
    /// among them; 0.3.88); `notes` stays the English text. Readers take
    /// [`notes_in`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes_i18n: BTreeMap<String, String>,
    /// Rules numbers ([`valid_rules_list`]; one string or a list): a room
    /// plays with a release when its number is in the list. The newest
    /// release of every rules number keeps its files.
    #[serde(default, with = "rules_list", skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

/// Answer to `finalise`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PublishResult {
    /// The release that was just finalised, assets per platform.
    pub release: ReleaseInfo,
    /// The version players are offered now, which may be another one (an
    /// older version published late, or a prerelease the descriptor hides).
    pub latest: Option<String>,
}

#[cfg(test)]
mod notes_tests {
    use super::release_notes_problem as check;

    #[test]
    fn player_facing_notes_pass_and_links_alone_do_not() {
        assert!(check("**Full Changelog**: https://github.com/o/r/compare/v0.1.0...v0.2.0").is_some());
        assert!(check("See https://github.com/o/r/releases").is_some());
        assert!(check("Bug fixes.").is_some());
        assert!(check("").is_some());
        assert!(
            check("- Four players can now share one screen\n- The menu remembers your last game\n- Fixed a crash when a controller is unplugged").is_none()
        );
        assert!(
            check("## What's new\n\nRooms now show who is ready, and [the guide](https://x.org/a) explains hosting step by step for new players.").is_none()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_read_as_a_string_or_a_list_and_one_is_written_as_a_string() {
        let one: JoinByCode = serde_json::from_str(r#"{"code":"AB","rules":"7"}"#).unwrap();
        assert_eq!(one.rules, ["7"]);
        let many: JoinByCode = serde_json::from_str(r#"{"code":"AB","rules":["7","8"]}"#).unwrap();
        assert_eq!(many.rules, ["7", "8"]);
        let none: JoinByCode = serde_json::from_str(r#"{"code":"AB","rules":null}"#).unwrap();
        assert!(none.rules.is_empty());
        assert!(serde_json::from_str::<JoinByCode>(r#"{"code":"AB"}"#).unwrap().rules.is_empty());
        assert_eq!(serde_json::to_value(&one).unwrap()["rules"], "7");
        assert_eq!(serde_json::to_value(&many).unwrap()["rules"], serde_json::json!(["7", "8"]));
        assert!(serde_json::to_value(&none).unwrap().get("rules").is_none());
    }

    #[test]
    fn a_room_plays_with_a_build_that_lists_its_rules_number() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(plays_together("1.0", Some("b"), "2.0", &l(&["a", "b"])));
        assert!(!plays_together("1.0", Some("c"), "1.0", &l(&["a", "b"])));
        assert!(plays_together("1.0", Some("c"), "1.0", &[]), "no rules: the version");
        assert!(plays_together("1.0", None, "1.0", &l(&["a"])));
        assert!(!plays_together("1.0", None, "2.0", &l(&["a"])));
        assert!(valid_rules_list(&l(&["a", "b.1"])) && !valid_rules_list(&l(&["a b"])) && !valid_rules_list(&vec!["x".to_string(); 33]));
        let e = ErrorBody { error: "conflict".into(), message: "m".into(), room: Some(RoomRules { rules: "7".into(), game_version: "1.2".into() }) };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!((v["rules"].as_str(), v["game_version"].as_str()), (Some("7"), Some("1.2")));
        assert_eq!(serde_json::from_value::<ErrorBody>(v).unwrap().room, e.room);
        assert!(serde_json::from_str::<ErrorBody>(r#"{"error":"x","message":"y"}"#).unwrap().room.is_none());
    }

    #[test]
    fn events_are_tagged() {
        let e = EventEnvelope { seq: 3, event: ServerEvent::RoomClosed { room: "r1".into() } };
        let s = serde_json::to_string(&e).unwrap();
        assert_eq!(s, r#"{"seq":3,"type":"room_closed","room":"r1"}"#);
        let back: EventEnvelope = serde_json::from_str(&s).unwrap();
        assert_eq!(back.event, e.event);
    }

    #[test]
    fn friend_events_are_tagged() {
        let e = ServerEvent::FriendPresence { username: "a".into(), server: None, online: true, game: Some("g".into()), away: false };
        let s = serde_json::to_string(&EventEnvelope { seq: 1, event: e.clone() }).unwrap();
        assert_eq!(s, r#"{"seq":1,"type":"friend_presence","username":"a","online":true,"game":"g"}"#);
        assert_eq!(serde_json::from_str::<EventEnvelope>(&s).unwrap().event, e);
        let away = ServerEvent::FriendPresence { username: "a".into(), server: None, online: true, game: None, away: true };
        let s = serde_json::to_string(&EventEnvelope { seq: 1, event: away.clone() }).unwrap();
        assert_eq!(s, r#"{"seq":1,"type":"friend_presence","username":"a","online":true,"away":true}"#);
        assert_eq!(serde_json::from_str::<EventEnvelope>(&s).unwrap().event, away);
        assert!(e.unreadable_before_0_2_1() && !ServerEvent::RoomClosed { room: "r".into() }.unreadable_before_0_2_1());
        let peer = |role| PeerInfo {
            since: 0,
            account: 1,
            username: "a".into(),
            key: "k".into(),
            role,
            candidates: vec![],
            relay: RelayGrant { channel: 1, side: 0, token: [0; 16] },
        };
        let joined = |role| ServerEvent::PeerJoined { room: "r".into(), peer: peer(role) };
        assert!(joined(Role::Spectator).unreadable_before_0_2_1() && !joined(Role::Guest).unreadable_before_0_2_1());
    }

    /// A client must survive events newer than itself: one it cannot parse would
    /// fail the whole poll, and every poll after it.
    #[test]
    fn unknown_events_do_not_fail_the_poll() {
        let s = r#"{"events":[{"seq":1,"type":"something_new","x":[1,2]},{"seq":2,"type":"room_closed","room":"r"}],"next":2}"#;
        let r: EventsResponse = serde_json::from_str(s).unwrap();
        assert_eq!(r.events[0].event, ServerEvent::Unknown);
        assert_eq!(r.events[1].event, ServerEvent::RoomClosed { room: "r".into() });
    }

    #[test]
    fn rooms_of_older_servers_still_parse() {
        let s = r#"{"id":"a","game":"g","game_version":"1","name":"n","host":"h","players":1,"max_players":2,"visibility":"public","entry":"open","audience":{},"ranked":false,"staged":false,"metadata":{},"members":["h"],"created":0}"#;
        let r: RoomInfo = serde_json::from_str(s).unwrap();
        assert_eq!((r.spectators, r.spectator_delay_s, r.max_spectators, r.spectator_count), (Spectators::Nobody, 0, DEFAULT_MAX_SPECTATORS, 0));
        assert_eq!(serde_json::to_value(Visibility::Friends).unwrap(), "friends");
        assert_eq!(serde_json::to_value(JoinRole::Spectator).unwrap(), "spectator");
        assert_eq!(serde_json::from_str::<JoinRequest>("{}").unwrap().role, JoinRole::Player);
    }

    #[test]
    fn join_response_is_tagged() {
        let s = r#"{"status":"knocking","room":{"id":"a","game":"g","game_version":"1","name":"n","host":"h","players":1,"max_players":2,"visibility":"public","entry":"approve","audience":{},"ranked":false,"staged":false,"metadata":{},"members":["h"],"created":0},"knock":"k"}"#;
        let r: JoinResponse = serde_json::from_str(s).unwrap();
        assert!(matches!(r, JoinResponse::Knocking { .. }));
    }

    #[test]
    fn relay_token_is_hex() {
        let g = RelayGrant { channel: 7, side: 1, token: [0xab; 16] };
        let s = serde_json::to_string(&g).unwrap();
        assert!(s.contains(&"ab".repeat(16)));
        assert_eq!(serde_json::from_str::<RelayGrant>(&s).unwrap(), g);
    }
}

// ------------------------------------------------------------ game file transfer

/// `PUT /api/v1/transfers/{id}` — a device offers the player's own game files
/// (a `[[data]]` source it found) to the other devices of the same account.
/// The server only keeps the offer in memory and shows it to those devices;
/// the files go straight from device to device over the local network,
/// encrypted with `key` (docs/launcher.md, "Game files to another device").
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TransferOffer {
    /// Random, chosen by the sender (16–64 of `[A-Za-z0-9_-]`).
    #[serde(default)]
    pub id: String,
    pub game: String,
    /// The `[[data]]` id.
    pub data: String,
    /// The requirement's label, for display.
    #[serde(default)]
    pub label: String,
    /// File name the receiver saves (a folder arrives as `<name>.zip`).
    pub name: String,
    /// `"file"`: the found file as it is; `"zip"`: a found folder, zipped.
    pub kind: String,
    /// Bytes and SHA-256 (hex) of what is sent, before encryption.
    pub size: u64,
    pub sha256: String,
    /// Where the sender listens (`ip:port`, the LAN addresses first).
    pub addrs: Vec<String>,
    /// AES-256-GCM key (hex) the stream is encrypted with.
    pub key: String,
    /// The sending device's name ("steamdeck").
    #[serde(default)]
    pub device: String,
    /// Seconds until the offer lapses (set by the server in answers).
    #[serde(default)]
    pub expires_in: u64,
}

/// `PUT /api/v1/transfers/wants/{game}/{data}` — a device that received a
/// game's files earlier misses some its descriptor copies now (2026-12-13:
/// the `[[data]] copy` list grew). The account's other devices see it at
/// `GET /transfers/wants` and offer the files again by themselves; the
/// device withdraws it (`DELETE`) once it has them. In memory only, like offers.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct TransferWant {
    /// Set by the server from the path.
    #[serde(default)]
    pub game: String,
    #[serde(default)]
    pub data: String,
    /// The `copy` lines nothing received matches, for display.
    #[serde(default)]
    pub missing: Vec<String>,
    /// The device that wants them ("tablet").
    #[serde(default)]
    pub device: String,
    /// Seconds until it lapses (set by the server in answers).
    #[serde(default)]
    pub expires_in: u64,
}
