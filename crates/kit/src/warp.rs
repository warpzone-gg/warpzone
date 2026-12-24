//! Warp mode and game switching (design §4, warpzone-game.md §7).
//!
//! * [`WarpLaunch::from_args`]: `--warpzone-warp`, `--warpzone-players
//!   <id>,<id>,…` and `--warpzone-handoff <file>` (the launcher's ⚡ Warp
//!   button, or another game switching here).
//! * [`WarpState`] per player set under the synced key `_wz.warp`
//!   ([`load_state`]/[`save_state`] over any [`KvStore`]): resume that save,
//!   or start a new game with those settings, skipping every menu.
//! * [`switchable_games`]: every Warpzone game all current players can play
//!   (installed, or its data is on this machine), from the catalog cache
//!   ([`catalog`]); remote machines send theirs with a [`WarpMessage`].
//! * [`switch_to`]: writes the [handoff file](Handoff) and starts the other
//!   game through the launcher binary when there is one, else directly.
//! * [`seamless`]: switching without a gap — the target loads hidden in
//!   standby while everybody plays on, then takes over in one frame and the
//!   old game saves in the background and exits.
//! * [`WarpMenu`]: the START/ESC menu model — summary line, a tile per
//!   player, actions with the same glyphs and keys in every game.

use crate::input::{Key, PadButton};
use crate::seats::{Control, Disconnect, LocalDevices, PauseReason, PlayerId, SeatCommand, SeatId, Seats};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[path = "warp_seamless.rs"]
pub mod seamless;

#[path = "warp_android.rs"]
pub mod android;

/// `WARPZONE_WARP`: `0` = start with the menus whatever the player's
/// default, `1` = warp ([`WarpLaunch::with_default`]).
pub const WARP_ENV: &str = "WARPZONE_WARP";

/// The peer channel of Warpzone control messages ([`WarpMessage`]).
pub const WARP_CHANNEL: u8 = 255;

// ------------------------------------------------------------------ launch

/// One player handed over from another game (or the launcher).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffPlayer {
    /// Local account id (`"primary"`, ...); empty = guest.
    pub account: String,
    /// The device they used: an SDL GUID with instance (see
    /// [`crate::seats::DeviceId`]), `"keyboard"` or `"touch"`. Read with the
    /// GUID canonical, as [`crate::seats::DeviceId::pad`] makes it.
    #[serde(deserialize_with = "canonical_device")]
    pub device: String,
    /// Their seat order.
    pub seat: u32,
}

/// A hand-over's device id with its GUID canonical (senders before 0.3.67
/// wrote SDL's GUID with the name CRC).
fn canonical_device<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let s = String::deserialize(d)?;
    Ok(crate::seats::DeviceId(s).canonical().0)
}

/// The online room the group moves to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffRoom {
    /// Room id in the target game (created by the host before switching).
    /// May also be an invite link (`warpzone://join/<room>#<secret>`).
    pub id: String,
    /// This machine hosts it.
    pub host: bool,
    /// The room's join code, when there is one (0.3.31): with it a guest
    /// gets into an unlisted room by id.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// The room's invite link, when known (0.3.31): carries the secret
    /// into an unlisted room.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub invite: String,
}

impl HandoffRoom {
    /// A guest's room for a classic switch on `Go`: the room the host's B
    /// hosted ([`WarpMessage::Room`] → [`WarpMessage::live_room`]), with its
    /// code and invite so an unlisted room lets them in.
    pub fn join(room: &seamless::LiveRoom) -> HandoffRoom {
        HandoffRoom { id: room.room.clone(), host: false, code: room.code.clone(), invite: room.invite.clone() }
    }

    /// What a guest joins: (room id, invite secret, join code). The invite
    /// wins over a bare id; an id that is itself an invite link works too.
    pub fn join_target(&self) -> (String, Option<String>, Option<String>) {
        let code = Some(warpzone_protocol::names::normalize_code(&self.code)).filter(|c| !c.is_empty());
        for link in [&self.invite, &self.id] {
            if let Some((room, secret)) = warpzone_core::launch::parse_invite(link) {
                return (room, secret, code);
            }
        }
        (self.id.clone(), None, code)
    }

    /// `--warpzone-join <invite or id>` [`--warpzone-code <code>`] for a
    /// game started directly.
    pub fn join_args(&self) -> Vec<String> {
        let mut v = vec!["--warpzone-join".to_string(), if self.invite.is_empty() { self.id.clone() } else { self.invite.clone() }];
        if !self.code.is_empty() {
            v.extend(["--warpzone-code".to_string(), self.code.clone()]);
        }
        v
    }
}

/// `<home>/warp/handoff-<ts>.json`: what the next game needs to continue
/// with the same players.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handoff {
    pub from: String,
    pub to: String,
    pub players: Vec<HandoffPlayer>,
    #[serde(default)]
    pub room: Option<HandoffRoom>,
    pub created: i64,
    /// A seamless switch ([`seamless`]): the id of its exchange directory
    /// `<home>/warp/live/<id>/`. The target starts hidden in standby, loads,
    /// connects, says it is ready and waits to be told to take over. Games
    /// without seamless support ignore it (they are never sent one: see
    /// [`seamless::supports`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seamless: Option<String>,
    /// Every input whose holder already answered "Who plays?" (2026-11-17,
    /// [`HandoffInput`]): the next game asks only the others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<HandoffInput>,
}

/// How one input answered "Who plays?" (docs/warp-menu/VERHALTEN.md §4
/// "Spielstart und Weitergabe", 2026-11-17). The launcher hands every
/// answered input to the game it starts (`WARPZONE_INPUTS`, a JSON list, and
/// in a hand-off's `inputs`), and a game hands them on when it warps: as
/// long as the same controllers stay connected, no later game asks again;
/// an input that is not in the list is new and is asked alone. **Designed,
/// not yet acted on by the games** (2026-11-17: no game implements it until
/// the prototype is settled).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffInput {
    /// The input as the sender knows it (`pad:<guid>#<n>`, `keyboard`).
    #[serde(deserialize_with = "canonical_device")]
    pub device: String,
    /// Its key in `<home>/controllers.json` (`pad:<guid>`, `pad:<guid>/<serial>`,
    /// `keyboard`): how another process recognises the same controller.
    pub key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(flatten)]
    pub plays: InputPlays,
}

/// Who holds an input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "plays", rename_all = "snake_case")]
pub enum InputPlays {
    /// A local account.
    Account { account: String },
    Guest,
    /// Answered "not playing".
    Nobody,
}

/// The environment variable with the answered inputs (JSON, a list of [`HandoffInput`]).
pub const INPUTS_ENV: &str = "WARPZONE_INPUTS";

impl Handoff {
    pub fn read(path: &Path) -> crate::Result<Handoff> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    /// Write into `<home>/warp/` and return the path.
    pub fn write(&self) -> crate::Result<PathBuf> {
        self.write_in(&warpzone_core::paths::home().join("warp"))
    }

    pub fn write_in(&self, dir: &Path) -> crate::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        // Old hand-offs are of no use after a day.
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 86_400);
                if old && e.file_name().to_string_lossy().starts_with("handoff-") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let mut path = dir.join(format!("handoff-{}.json", self.created));
        let mut n = 1;
        while path.exists() {
            path = dir.join(format!("handoff-{}-{n}.json", self.created));
            n += 1;
        }
        warpzone_core::paths::write_atomic(&path, &serde_json::to_vec_pretty(self)?)?;
        Ok(path)
    }
}

/// What the game was started for, as far as warp is concerned. The
/// launcher's other arguments (`--warpzone-join`, ...) are in
/// [`WarpLaunch::intent`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WarpLaunch {
    /// `--warpzone-warp` (or a hand-off): skip the menus.
    pub warp: bool,
    /// Local account ids in seat order (`--warpzone-players`, else the hand-off's).
    pub players: Vec<String>,
    pub handoff_path: Option<PathBuf>,
    pub handoff: Option<Handoff>,
    pub intent: warpzone_core::launch::Intent,
    /// The launcher's local party (`WARPZONE_PARTY`, 2026-11-12): every seat
    /// with its account (`""`: a guest) and its controller, also on a plain
    /// Play. A hand-off wins.
    pub party: Vec<HandoffPlayer>,
    /// The inputs that already answered "Who plays?" (the hand-off's, else
    /// `WARPZONE_INPUTS`): see [`HandoffInput`].
    pub inputs: Vec<HandoffInput>,
    /// Vanilla mode ([`crate::vanilla`]): the game looks like the original.
    /// It never warps then.
    pub vanilla: bool,
}

/// The hand-off itself as an argument, `--warpzone-handoff-json=<json>`: how
/// the Android launcher starts the target of a switch (a game cannot read
/// another app's files, so there is no hand-off file to name).
pub const HANDOFF_JSON_ARG: &str = "--warpzone-handoff-json=";

/// The environment variable with the launcher's local party (JSON, a list of [`HandoffPlayer`]).
pub const PARTY_ENV: &str = "WARPZONE_PARTY";

impl WarpLaunch {
    /// From this process's arguments and environment, with the player's
    /// "start games in warp mode" setting ([`WarpLaunch::with_default`]).
    pub fn from_env() -> WarpLaunch {
        // On Android the launcher's arguments arrive in `WARPZONE_ARGS`.
        let args = crate::vanilla::process_args();
        let w = WarpLaunch::from_args(&args)
            .with_party(std::env::var(PARTY_ENV).ok().as_deref())
            .with_inputs(std::env::var(INPUTS_ENV).ok().as_deref())
            .with_default(&args, crate::settings::common().warp_by_default, std::env::var(WARP_ENV).ok().as_deref())
            .with_vanilla(std::env::var(crate::vanilla::ENV).ok().as_deref());
        if w.warp {
            warm_up();
        }
        w
    }

    /// `WARPZONE_VANILLA` ([`crate::vanilla::ENV`]); the argument is read by
    /// [`WarpLaunch::from_args`]. Vanilla mode turns warp off.
    pub fn with_vanilla(mut self, env: Option<&str>) -> WarpLaunch {
        self.vanilla |= crate::vanilla::requested::<&str>(&[], env);
        if self.vanilla {
            self.warp = false;
        }
        self
    }

    /// The common setting `warp_by_default` ("Start games in warp mode", the
    /// launcher's Settings → For all games): a start without any Warpzone
    /// argument — a desktop icon, a Steam shortcut — warps too. Anything
    /// that says what to do (`--warpzone-*`, an invite link) wins, and so
    /// does `WARPZONE_WARP=0`, which the launcher sets when the player
    /// chose to start with the game's menus. `WARPZONE_WARP=1` warps
    /// whatever the setting says.
    pub fn with_default<S: AsRef<str>>(mut self, args: &[S], warp_by_default: bool, env: Option<&str>) -> WarpLaunch {
        if self.vanilla {
            self.warp = false;
            return self;
        }
        if self.warp {
            return self;
        }
        // `--warpzone-players` only says who plays (the Android launcher adds
        // it when its player changed), not what to do.
        let told = args
            .iter()
            .skip(1)
            .map(|a| a.as_ref())
            .any(|a| (a.starts_with("--warpzone-") && !a.starts_with("--warpzone-players")) || a.starts_with("warpzone://"));
        let intent = self.intent.join.is_some() || self.intent.host || self.intent.code.is_some() || self.intent.spectate;
        self.warp = match env.map(str::trim) {
            Some("0") => false,
            Some("1") => !told && !intent,
            _ => warp_by_default && !told && !intent,
        };
        self
    }

    /// The launcher's party (`WARPZONE_PARTY`): seats in order. Without
    /// `--warpzone-players` and a hand-off it also says who plays (guests
    /// as `""`).
    pub fn with_party(mut self, json: Option<&str>) -> WarpLaunch {
        let Some(mut party) = json.and_then(|j| serde_json::from_str::<Vec<HandoffPlayer>>(j).ok()) else { return self };
        party.sort_by_key(|p| p.seat);
        if self.players.is_empty() && self.handoff.is_none() {
            self.players = party.iter().map(|p| p.account.clone()).collect();
        }
        self.party = party;
        self
    }

    /// The main player (2026-11-22): the first account in
    /// [`WarpLaunch::players`]. The launcher puts its current player there
    /// (the name at its top) and the others after it by name, so the same
    /// players always arrive in the same order. Seat it first and load and
    /// save the game's progress as this account — no guessing of your own.
    pub fn main_player(&self) -> Option<&str> {
        self.players.iter().map(String::as_str).find(|p| !p.is_empty())
    }

    /// `WARPZONE_INPUTS`, unless the hand-off brought its own list.
    pub fn with_inputs(mut self, json: Option<&str>) -> WarpLaunch {
        if let Some(h) = self.handoff.as_ref().filter(|h| !h.inputs.is_empty()) {
            self.inputs = h.inputs.clone();
        } else if let Some(v) = json.and_then(|j| serde_json::from_str::<Vec<HandoffInput>>(j).ok()) {
            self.inputs = v;
        }
        self
    }

    pub fn from_args<S: AsRef<str>>(args: &[S]) -> WarpLaunch {
        let mut w = WarpLaunch { intent: warpzone_core::launch::from_args(args), ..Default::default() };
        let mut players: Option<String> = None;
        let mut it = args.iter().map(|s| s.as_ref());
        while let Some(a) = it.next() {
            if a == "--warpzone-warp" {
                w.warp = true;
            } else if a == "--warpzone-players" {
                players = it.next().map(String::from);
            } else if let Some(v) = a.strip_prefix("--warpzone-players=") {
                players = Some(v.into());
            } else if a == "--warpzone-handoff" {
                w.handoff_path = it.next().map(PathBuf::from);
            } else if let Some(v) = a.strip_prefix("--warpzone-handoff=") {
                w.handoff_path = Some(PathBuf::from(v));
            } else if let Some(v) = a.strip_prefix(HANDOFF_JSON_ARG) {
                // Android (2026-11-29): the launcher hands the hand-off over
                // itself, as no game can read another's files.
                match serde_json::from_str::<Handoff>(v) {
                    Ok(h) => {
                        w.warp = true;
                        w.handoff = Some(h);
                    }
                    Err(e) => log::warn!("warp hand-off in the arguments: {e}"),
                }
            }
        }
        w.vanilla = crate::vanilla::requested(args, None);
        if let Some(p) = &w.handoff_path {
            match Handoff::read(p) {
                Ok(h) => {
                    w.warp = true;
                    w.handoff = Some(h);
                }
                Err(e) => log::warn!("warp hand-off {}: {e}", p.display()),
            }
        }
        if w.vanilla {
            // The original has no warp: its menus, whatever else was asked.
            w.warp = false;
        }
        w.players = match players {
            Some(p) => p.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            None => {
                let mut hp = w.handoff.as_ref().map(|h| h.players.clone()).unwrap_or_default();
                hp.sort_by_key(|p| p.seat);
                hp.into_iter().map(|p| p.account).collect()
            }
        };
        if w.intent.join.is_none()
            && let Some(r) = w.handoff.as_ref().and_then(|h| h.room.clone()).filter(|r| !r.host)
        {
            let (room, secret, code) = r.join_target();
            w.intent.join = Some(room);
            w.intent.secret = secret.or(w.intent.secret.take());
            w.intent.code = w.intent.code.take().or(code);
        }
        w
    }

    /// The hand-off's device for a seat, to give each player their controller back.
    pub fn device_for_seat(&self, seat: u32) -> Option<&str> {
        match &self.handoff {
            Some(h) => h.players.iter().find(|p| p.seat == seat).map(|p| p.device.as_str()),
            None => self.party.iter().find(|p| p.seat == seat).map(|p| p.device.as_str()),
        }
    }
}

// ------------------------------------------------------------------ state

/// Where a player set left off (`_wz.warp`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WarpState {
    /// Game mode id ("versus", "quest", "campaign").
    pub mode: String,
    /// Mode settings to start a new game with (map, rules, ...).
    #[serde(default)]
    pub settings: Value,
    /// A running game to resume: a cloud save name or a local save ref.
    #[serde(default)]
    pub save: Option<String>,
    pub updated_at: i64,
}

/// Key for a player set: sorted account ids, hashed (16 hex digits). Guests
/// (empty ids) count by number so "Ada + a guest" is its own set.
pub fn player_set_key<S: AsRef<str>>(accounts: &[S]) -> String {
    use sha2::Digest;
    let mut ids: Vec<&str> = accounts.iter().map(|s| s.as_ref()).collect();
    ids.sort_unstable();
    let joined = ids.join("\n");
    hex::encode(&sha2::Sha256::digest(joined.as_bytes())[..8])
}

/// A synced key-value store of one account (the account's sync data for
/// this game; [`FileKv`] stands in without the core sync module).
pub trait KvStore {
    fn get(&self, key: &str) -> Option<Value>;
    fn set(&mut self, key: &str, value: Value) -> crate::Result<()>;
}

/// A JSON object in a file, as a [`KvStore`].
#[derive(Clone, Debug)]
pub struct FileKv {
    path: PathBuf,
    map: serde_json::Map<String, Value>,
}

impl FileKv {
    pub fn open(path: &Path) -> FileKv {
        let map = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        FileKv { path: path.to_path_buf(), map }
    }
}

impl KvStore for FileKv {
    fn get(&self, key: &str) -> Option<Value> {
        self.map.get(key).cloned()
    }
    fn set(&mut self, key: &str, value: Value) -> crate::Result<()> {
        self.map.insert(key.into(), value);
        warpzone_core::paths::write_atomic(&self.path, &serde_json::to_vec_pretty(&self.map)?)?;
        Ok(())
    }
}

impl KvStore for std::collections::BTreeMap<String, Value> {
    fn get(&self, key: &str) -> Option<Value> {
        std::collections::BTreeMap::get(self, key).cloned()
    }
    fn set(&mut self, key: &str, value: Value) -> crate::Result<()> {
        self.insert(key.into(), value);
        Ok(())
    }
}

/// The newest warp state for this player set across the players' stores
/// (any player may have played the set last on another machine).
pub fn load_state<S: AsRef<str>>(stores: &[&dyn KvStore], players: &[S]) -> Option<WarpState> {
    let key = player_set_key(players);
    stores
        .iter()
        .filter_map(|s| s.get(crate::sync::keys::WARP))
        .filter_map(|v| v.get(&key).cloned())
        .filter_map(|v| serde_json::from_value::<WarpState>(v).ok())
        .max_by_key(|s| s.updated_at)
}

/// Store the warp state for this player set in every player's store. At
/// most `MAX_SETS` sets are kept per account (oldest dropped).
pub fn save_state<S: AsRef<str>>(stores: &mut [&mut dyn KvStore], players: &[S], state: &WarpState) -> crate::Result<()> {
    const MAX_SETS: usize = 16;
    let key = player_set_key(players);
    for s in stores.iter_mut() {
        let mut map = match s.get(crate::sync::keys::WARP) {
            Some(Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        map.insert(key.clone(), serde_json::to_value(state)?);
        while map.len() > MAX_SETS {
            let oldest = map.iter().min_by_key(|(_, v)| v["updated_at"].as_i64().unwrap_or(0)).map(|(k, _)| k.clone()).expect("non-empty");
            map.remove(&oldest);
        }
        s.set(crate::sync::keys::WARP, Value::Object(map))?;
    }
    Ok(())
}

// ------------------------------------------------------------------ catalog

/// The catalog cache: `<home>/catalog.json`, the server's `/api/v1/games`
/// answer as it came (so keys newer than this library, like `[features]`,
/// survive). Written by [`catalog::refresh`] and by the launcher.
pub mod catalog {
    use super::*;
    use warpzone_protocol::descriptor::GameDescriptor;

    /// A catalog game: its descriptor and the raw `features` table.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Entry {
        pub desc: GameDescriptor,
        /// `[features]` (design §7) as JSON, when the server sends it.
        pub features: Option<Value>,
    }

    impl Entry {
        /// `features.warp`: `Some(true)` = supports warp mode.
        pub fn warp(&self) -> Option<bool> {
            self.features.as_ref()?.get("warp")?.as_bool()
        }

        /// A number in `[features]` (`local_players`, `online_players`).
        pub fn feature_u32(&self, key: &str) -> Option<u32> {
            self.features.as_ref()?.get(key)?.as_u64().map(|n| n.min(u32::MAX as u64) as u32)
        }

        /// `features.warp_online`: `Some(false)` = cannot be switched to
        /// from an online warp match (it joins online games only from its
        /// own menus). `"n/a"` counts as false.
        pub fn warp_online(&self) -> Option<bool> {
            match self.features.as_ref()?.get("warp_online")? {
                Value::Bool(b) => Some(*b),
                Value::String(_) => Some(false),
                _ => None,
            }
        }
    }

    /// The copy every game reads, in the form games built with older kits
    /// understand ([`for_older_kits`]).
    pub fn path() -> PathBuf {
        warpzone_core::paths::home().join("catalog.json")
    }

    /// The catalog exactly as the server sent it (launchers from 0.3.5 on).
    pub fn full_path() -> PathBuf {
        warpzone_core::paths::home().join("catalog-full.json")
    }

    /// Parse a catalog (JSON array of descriptors); entries this version
    /// cannot read are skipped, keys it does not know are ignored.
    pub fn parse(json: &[u8]) -> Vec<Entry> {
        let Ok(Value::Array(list)) = serde_json::from_slice::<Value>(json) else { return Vec::new() };
        list.into_iter()
            .filter_map(|mut v| {
                let features = v.as_object_mut().and_then(|o| o.remove("features"));
                let id = v["id"].clone();
                match descriptor(v) {
                    Ok(desc) => Some(Entry { desc, features }),
                    Err(e) => {
                        log::debug!("catalog entry {id}: {e}");
                        None
                    }
                }
            })
            .collect()
    }

    /// A descriptor from a newer server: keys this version does not know
    /// are dropped instead of losing the whole game (the descriptor types
    /// deny unknown fields, which is right for a descriptor file being
    /// checked, wrong for a catalog read by a game built months ago).
    pub fn descriptor(mut v: Value) -> Result<GameDescriptor, serde_json::Error> {
        warpzone_protocol::text::from_wire(&mut v);
        for _ in 0..64 {
            match serde_json::from_value::<GameDescriptor>(v.clone()) {
                Ok(d) => return Ok(d),
                Err(e) => {
                    let msg = e.to_string();
                    let Some((field, expected)) = unknown_field(&msg) else { return Err(e) };
                    if !drop_key(&mut v, &field, &expected) {
                        return Err(e);
                    }
                }
            }
        }
        serde_json::from_value(v)
    }

    /// serde's "unknown field `x`, expected one of `a`, `b`" (or "expected
    /// `a` or `b`", "there are no fields"): the field and the known ones.
    fn unknown_field(msg: &str) -> Option<(String, Vec<String>)> {
        let rest = msg.split_once("unknown field `")?.1;
        let (field, rest) = rest.split_once('`')?;
        let expected = rest.split('`').skip(1).step_by(2).map(str::to_string).collect();
        Some((field.to_string(), expected))
    }

    /// Remove `field` from every object in `v` whose other keys are all in
    /// `expected` (that is the struct serde complained about).
    fn drop_key(v: &mut Value, field: &str, expected: &[String]) -> bool {
        let mut dropped = false;
        match v {
            Value::Object(o) => {
                if o.contains_key(field) && o.keys().all(|k| k == field || expected.iter().any(|e| e == k)) {
                    o.remove(field);
                    dropped = true;
                }
                for c in o.values_mut() {
                    dropped |= drop_key(c, field, expected);
                }
            }
            Value::Array(a) => {
                for c in a {
                    dropped |= drop_key(c, field, expected);
                }
            }
            _ => {}
        }
        dropped
    }

    /// Top-level descriptor keys and `[install]` keys that every kit before
    /// 0.3.5 knows. Their descriptor types deny unknown fields, so one key
    /// more (`install.hosted`, 0.3.1) made games built before it drop every
    /// game and "Switch game" said there was none. Keys added from now on stay out of
    /// [`path`]; newer kits read [`full_path`] and ignore what they do not know.
    const V1_KEYS: &[&str] = &[
        "id",
        "name",
        "tagline",
        "description",
        "homepage",
        "art",
        "accent",
        "tier",
        "third_party",
        "status",
        "requires",
        "hidden",
        "local_players",
        "install",
        "launch",
        "rooms",
        "mods",
        "ladder",
        "leaderboards",
        "season",
        "data",
        "steam",
        "motif",
        "steamgriddb",
        "features",
    ];
    const V1_INSTALL: &[&str] = &["github", "prerelease", "assets", "checksums", "minisign_key", "unpack"];

    /// The catalog for games built with older kits: only the keys they know,
    /// and `install.github` (required by them) present.
    pub fn for_older_kits(raw: &Value) -> Value {
        let Value::Array(list) = raw else { return Value::Array(Vec::new()) };
        Value::Array(
            list.iter()
                .map(|e| {
                    let mut e = e.clone();
                    if let Some(o) = e.as_object_mut() {
                        o.retain(|k, _| V1_KEYS.contains(&k.as_str()));
                        if let Some(Value::Object(i)) = o.get_mut("install") {
                            i.retain(|k, _| V1_INSTALL.contains(&k.as_str()));
                            i.entry("github").or_insert_with(|| Value::String(String::new()));
                        }
                        // data.android_zip (0.3.6).
                        for d in o.get_mut("data").and_then(|d| d.as_array_mut()).into_iter().flatten() {
                            if let Some(d) = d.as_object_mut() {
                                d.remove("android_zip");
                            }
                        }
                    }
                    e
                })
                .collect(),
        )
    }

    /// Cache a catalog as the server sent it: [`full_path`] as it is,
    /// [`path`] for older games.
    pub fn store(raw: &Value) -> crate::Result<()> {
        warpzone_core::paths::write_atomic(&full_path(), &serde_json::to_vec(raw)?)?;
        warpzone_core::paths::write_atomic(&path(), &serde_json::to_vec(&for_older_kits(raw))?)?;
        Ok(())
    }

    /// The cached catalog (empty when there is none yet).
    pub fn load() -> Vec<Entry> {
        let full = load_from(&full_path());
        if full.is_empty() { load_from(&path()) } else { full }
    }

    pub fn load_from(path: &Path) -> Vec<Entry> {
        std::fs::read(path).map(|b| parse(&b)).unwrap_or_default()
    }

    /// Fetch the catalog from the server and cache it. Blocks.
    pub fn refresh(api: &warpzone_core::api::Api) -> crate::Result<Vec<Entry>> {
        let raw: Value = api.get_public("/games")?;
        store(&raw)?;
        Ok(parse(&serde_json::to_vec(&raw)?))
    }
}

// ------------------------------------------------------------------ switching

/// Whether a catalog game can be played on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Availability {
    pub id: String,
    pub name: String,
    /// Installed by the launcher (`<home>/games/<id>/current`).
    pub installed: bool,
    pub version: Option<String>,
    /// Every required `[[data]]` is in place or was found on this machine.
    pub data_present: bool,
    /// The game has a build for this platform.
    pub runs_here: bool,
    /// `features.warp` from the catalog.
    pub warp: Option<bool>,
    /// `features.warp_online` from the catalog.
    pub warp_online: Option<bool>,
    /// Players on one machine (`features.local_players`, else the
    /// descriptor's `local_players`): the warp menu's switch list hides the
    /// game when more play at one machine.
    pub local_players: Option<u32>,
    /// Players in an online match (`features.online_players`).
    pub online_players: Option<u32>,
}

impl Availability {
    /// Playable here: installed or installable, with its data.
    pub fn playable(&self) -> bool {
        (self.installed || self.runs_here) && self.data_present
    }

    /// Playable here and able to take over an online warp match (what a
    /// guest reports in [`WarpMessage::Playable`]).
    pub fn playable_online(&self) -> bool {
        self.playable() && self.warp_online != Some(false)
    }
}

/// Check every catalog game on this machine. Scans for game data (Steam,
/// GOG, Downloads...), which takes about a second on a busy machine: the
/// answer is kept for [`AVAILABILITY_FRESH`] and, once older, returned at
/// once while a background thread looks again (2026-11-07: a JK2 host
/// that opened its switch list froze its listen server, "Connection
/// Interrupted" for the guests). Only the very first call of a process
/// waits for the scan — and [`warm_up`] does that one in the background.
pub fn local_availability(catalog: &[catalog::Entry]) -> Vec<Availability> {
    use std::sync::atomic::Ordering;
    if let Some(list) = launcher_games() {
        return list;
    }
    let key = catalog_key(catalog);
    let cached = AVAILABILITY.lock().ok().and_then(|c| c.as_ref().filter(|c| c.key == key).map(|c| (c.at.elapsed(), c.list.clone())));
    match cached {
        Some((age, list)) => {
            if age > AVAILABILITY_FRESH && !AVAILABILITY_REFRESHING.swap(true, Ordering::SeqCst) {
                let catalog = catalog.to_vec();
                let spawned = std::thread::Builder::new().name("wz-availability".into()).spawn(move || {
                    scan_availability(&catalog);
                    AVAILABILITY_REFRESHING.store(false, Ordering::SeqCst);
                });
                if spawned.is_err() {
                    AVAILABILITY_REFRESHING.store(false, Ordering::SeqCst);
                }
            }
            // Installing is quick to check and changes under a running game.
            list.into_iter().map(with_install).collect()
        }
        None => scan_availability(catalog),
    }
}

/// How long [`local_availability`] trusts its last scan without looking again.
pub const AVAILABILITY_FRESH: std::time::Duration = std::time::Duration::from_secs(60);

struct AvailabilityCache {
    key: String,
    at: std::time::Instant,
    list: Vec<Availability>,
}

static AVAILABILITY: std::sync::Mutex<Option<AvailabilityCache>> = std::sync::Mutex::new(None);
static AVAILABILITY_REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the scan depends on: the games and their data requirements.
fn catalog_key(catalog: &[catalog::Entry]) -> String {
    let mut k = String::new();
    for e in catalog {
        k.push_str(&e.desc.id);
        k.push(':');
        k.push_str(&serde_json::to_string(&e.desc.data).unwrap_or_default());
        k.push_str(&format!("{:?}{:?}{}\n", e.warp(), e.warp_online(), e.desc.hidden));
    }
    k
}

/// Start the switch list's scan in the background now (a game in warp mode
/// does it at its start), so opening the list never waits for it.
pub fn warm_up() {
    use std::sync::atomic::Ordering;
    if launcher_games().is_some() {
        return;
    }
    if AVAILABILITY_REFRESHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new().name("wz-availability".into()).spawn(|| {
        let catalog = catalog::load();
        if !catalog.is_empty() {
            scan_availability(&catalog);
        }
        AVAILABILITY_REFRESHING.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        AVAILABILITY_REFRESHING.store(false, Ordering::SeqCst);
    }
}

/// The argument with the launcher's list of games, `--warpzone-games=<json>`
/// (2026-11-29, the Android launcher on every start that is not vanilla):
/// `[{"id","name","installed","version"?,"data","features"?,"local_players"?}]`,
/// every game with an Android build. A game's own files hold no catalog and
/// no other game's data on Android, so this list is what it can switch to.
pub const GAMES_ARG: &str = "--warpzone-games=";

/// The same list in an environment variable (for games whose activity
/// passes it so).
pub const GAMES_ENV: &str = "WARPZONE_GAMES";

#[derive(Deserialize)]
struct LauncherGame {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    installed: bool,
    #[serde(default)]
    version: Option<String>,
    /// Its required data are here (or it needs none). Unknown: present.
    #[serde(default = "yes")]
    data: bool,
    #[serde(default)]
    features: Option<serde_json::Map<String, Value>>,
    #[serde(default)]
    local_players: Option<u32>,
}

fn yes() -> bool {
    true
}

impl LauncherGame {
    fn availability(self) -> Availability {
        let f = self.features.unwrap_or_default();
        let num = |k: &str| f.get(k).and_then(Value::as_u64).map(|n| n.min(u32::MAX as u64) as u32);
        Availability {
            warp: f.get("warp").and_then(Value::as_bool),
            warp_online: match f.get("warp_online") {
                Some(Value::Bool(b)) => Some(*b),
                Some(Value::String(_)) => Some(false),
                _ => None,
            },
            local_players: num("local_players").or(self.local_players),
            online_players: num("online_players"),
            name: if self.name.is_empty() { self.id.clone() } else { self.name },
            id: self.id,
            installed: self.installed,
            version: self.version,
            data_present: self.data,
            // The launcher lists only games with a build for this device.
            runs_here: true,
        }
    }
}

/// Parse the launcher's list ([`GAMES_ARG`]).
pub fn parse_launcher_games(json: &str) -> Option<Vec<Availability>> {
    match serde_json::from_str::<Vec<LauncherGame>>(json) {
        Ok(l) => Some(l.into_iter().map(LauncherGame::availability).collect()),
        Err(e) => {
            log::warn!("the launcher's list of games: {e}");
            None
        }
    }
}

/// The games the launcher passed ([`GAMES_ARG`] in the arguments, on Android
/// in `WARPZONE_ARGS`, else [`GAMES_ENV`]); `None` when it passed none —
/// then the catalog cache and the scan of this machine say.
pub fn launcher_games() -> Option<Vec<Availability>> {
    let args = crate::vanilla::process_args();
    if let Some(v) = args.iter().rev().find_map(|a| a.strip_prefix(GAMES_ARG)) {
        return parse_launcher_games(v);
    }
    std::env::var(GAMES_ENV).ok().filter(|v| !v.trim().is_empty()).and_then(|v| parse_launcher_games(&v))
}

fn with_install(mut a: Availability) -> Availability {
    let inst = warpzone_core::install::installed(&a.id);
    a.installed = inst.is_some();
    a.version = inst.map(|i| i.version);
    a
}

fn scan_availability(catalog: &[catalog::Entry]) -> Vec<Availability> {
    let platform = warpzone_core::install::platform();
    let extra = launcher_data_folders();
    let list: Vec<Availability> = catalog
        .iter()
        .filter(|e| !e.desc.hidden)
        .map(|e| {
            let inst = warpzone_core::install::installed(&e.desc.id);
            let install_dir = inst.as_ref().map(|i| i.dir.as_path());
            let data_present = e
                .desc
                .data
                .iter()
                .filter(|r| !r.optional)
                .all(|r| warpzone_core::gamedata::present(r, install_dir) || !warpzone_core::gamedata::find(r, &extra).is_empty());
            let runs_here = e.desc.install.as_ref().is_some_and(|i| {
                i.assets.contains_key(platform)
                    || (platform == "deck" && i.assets.contains_key("linux"))
                    || (platform == "linux" && i.assets.contains_key("appimage"))
            });
            Availability {
                id: e.desc.id.clone(),
                name: e.desc.name.clone(),
                installed: inst.is_some(),
                version: inst.map(|i| i.version),
                data_present,
                runs_here,
                warp: e.warp(),
                warp_online: e.warp_online(),
                local_players: e.feature_u32("local_players").or(e.desc.local_players),
                online_players: e.feature_u32("online_players"),
            }
        })
        .collect();
    if let Ok(mut c) = AVAILABILITY.lock() {
        *c = Some(AvailabilityCache { key: catalog_key(catalog), at: std::time::Instant::now(), list: list.clone() });
    }
    list
}

/// The folders the player pointed the launcher's data search at
/// (`data_folders` in its settings): games found there count as here.
fn launcher_data_folders() -> Vec<PathBuf> {
    let Ok(t) = std::fs::read(warpzone_core::paths::launcher_settings()) else { return Vec::new() };
    let v: Value = serde_json::from_slice(&t).unwrap_or_default();
    v["data_folders"].as_array().into_iter().flatten().filter_map(|f| f.as_str()).map(PathBuf::from).collect()
}

/// A game the whole group can switch to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchableGame {
    pub id: String,
    pub name: String,
    /// Installed here (else the launcher installs it on the way).
    pub installed: bool,
}

/// Games every machine of the group can play: this machine's
/// [`Availability`] list intersected with the game ids each remote machine
/// reported ([`WarpMessage::Playable`]). Games that declare `warp = false`
/// and the current game are left out, and online (any `remote` list) also
/// those with `warp_online = false`; sorted by name.
pub fn switchable_games(local: &[Availability], remote: &[Vec<String>], current: &str) -> Vec<SwitchableGame> {
    let mut out: Vec<SwitchableGame> = local
        .iter()
        .filter(|a| a.playable() && a.id != current && a.warp != Some(false))
        .filter(|a| remote.is_empty() || a.warp_online != Some(false))
        .filter(|a| remote.iter().all(|r| r.iter().any(|id| id == &a.id)))
        .map(|a| SwitchableGame { id: a.id.clone(), name: a.name.clone(), installed: a.installed })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    out
}

/// Control messages between the machines of a room, on [`WARP_CHANNEL`],
/// reliable. JSON, so other languages can speak it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WarpMessage {
    /// "These games can be played here" (sent when the switch list opens).
    Playable { games: Vec<String> },
    /// Host: everybody switch to `to` and join `room` there.
    Warp { to: String, room: String },
    /// Host: seamless switch `switch` to `to` ([`seamless`]): start it in
    /// standby, join `room` there, play on, answer [`WarpMessage::Ready`].
    /// `room` is empty when the host's B hosts it: then [`WarpMessage::Room`]
    /// follows.
    Prepare { switch: String, to: String, room: String },
    /// Host: B's room of switch `switch` is hosted now — guests pass it to
    /// their B ([`WarpMessage::live_room`], [`seamless::Outgoing::set_live_room`]).
    /// `code` and `invite` (may be empty) get them into an unlisted room.
    Room {
        switch: String,
        room: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        code: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        invite: String,
    },
    /// A machine's standby game is loaded and connected (`seamless: false`:
    /// this machine cannot switch seamlessly and will switch the classic way
    /// on [`WarpMessage::Go`]).
    Ready { switch: String, seamless: bool },
    /// Host: everybody is ready, take over now.
    Go { switch: String },
    /// Anyone: the switch is off, everybody plays on where they are.
    Abort { switch: String, reason: String },
}

impl WarpMessage {
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("serialisable")
    }
    pub fn decode(data: &[u8]) -> Option<WarpMessage> {
        serde_json::from_slice(data).ok()
    }

    /// The room a [`WarpMessage::Room`] (or a [`WarpMessage::Prepare`] that
    /// names one) hands on, for [`seamless::Outgoing::set_live_room`].
    pub fn live_room(&self) -> Option<seamless::LiveRoom> {
        match self {
            WarpMessage::Room { room, code, invite, .. } => Some(seamless::LiveRoom { room: room.clone(), code: code.clone(), invite: invite.clone() }),
            // An invite link as the room (what JK2 0.1.3 sends) works too.
            WarpMessage::Prepare { room, .. } if room.contains("://") => {
                let id = room.split('#').next().unwrap_or("").rsplit('/').next().unwrap_or("");
                (!id.is_empty()).then(|| seamless::LiveRoom { room: id.into(), code: String::new(), invite: room.clone() })
            }
            WarpMessage::Prepare { room, .. } if !room.is_empty() => Some(seamless::LiveRoom { room: room.clone(), ..Default::default() }),
            _ => None,
        }
    }
}

/// How the other game was started.
#[derive(Debug)]
pub struct Switched {
    pub handoff: PathBuf,
    /// The started process. Not on Android: there the launcher starts the
    /// game ([`android`]), and `handoff` is empty.
    #[cfg(not(target_os = "android"))]
    pub child: std::process::Child,
    /// Through the launcher (it installs the game first if needed).
    pub via_launcher: bool,
}

impl Switched {
    /// The started process exited (with its status); `None` while it runs
    /// or when it is not ours to watch (Android).
    pub fn exited(&mut self) -> Option<std::process::ExitStatus> {
        #[cfg(not(target_os = "android"))]
        {
            self.child.try_wait().ok().flatten()
        }
        #[cfg(target_os = "android")]
        {
            None
        }
    }
}

/// The launcher executable, if this machine has one: `WARPZONE_LAUNCHER`
/// (the launcher sets it for the games it starts), else the path the
/// launcher records in `<home>/launcher.path`.
pub fn launcher_binary() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("WARPZONE_LAUNCHER").filter(|p| !p.is_empty()).map(PathBuf::from)
        && p.is_file()
    {
        return Some(p);
    }
    let text = std::fs::read_to_string(warpzone_core::paths::home().join("launcher.path")).ok()?;
    let p = PathBuf::from(text.trim());
    p.is_file().then_some(p)
}

/// Warp the group into another game: write the hand-off, start `to` with
/// `--warpzone-warp --warpzone-handoff <file>` (through the launcher when
/// present: `warpzone-launcher --warp <to> --handoff <file>`, which installs
/// it first if needed; else directly from its install), and return. The
/// calling game should exit once this succeeded.
///
/// Hands on no answered inputs: a game that asked "Who plays?" (or got
/// [`WarpLaunch::inputs`]) uses [`switch_to_with_inputs`].
pub fn switch_to(from: &str, to: &str, players: Vec<HandoffPlayer>, room: Option<HandoffRoom>) -> crate::Result<Switched> {
    switch_to_with_inputs(from, to, players, room, Vec::new())
}

/// [`switch_to`] that hands the answered inputs on (2026-11-18, the hand-off's
/// `inputs`, [`HandoffInput`]): the target asks "Who plays?" only of inputs
/// that are not in the list.
pub fn switch_to_with_inputs(
    from: &str,
    to: &str,
    players: Vec<HandoffPlayer>,
    room: Option<HandoffRoom>,
    inputs: Vec<HandoffInput>,
) -> crate::Result<Switched> {
    let handoff = Handoff { from: from.into(), to: to.into(), players, room, created: crate::unix_now(), seamless: None, inputs };
    switch_to_handoff(&handoff)
}

/// Write `handoff` and start its target (the second half of [`switch_to`],
/// also used by [`seamless::Outgoing::begin`]); for a game that fills the
/// [`Handoff`] itself.
pub fn switch_to_handoff(handoff: &Handoff) -> crate::Result<Switched> {
    #[cfg(target_os = "android")]
    {
        // No process to spawn and no file the target could read: the
        // launcher gets the hand-off in an intent and starts (or installs)
        // the target with it (2026-11-29).
        android::send_warp(handoff)?;
        Ok(Switched { handoff: PathBuf::new(), via_launcher: true })
    }
    #[cfg(not(target_os = "android"))]
    switch_to_handoff_desktop(handoff)
}

#[cfg(not(target_os = "android"))]
fn switch_to_handoff_desktop(handoff: &Handoff) -> crate::Result<Switched> {
    let to = handoff.to.as_str();
    let path = handoff.write()?;
    if let Some(l) = launcher_binary() {
        let child = std::process::Command::new(&l).arg("--warp").arg(to).arg("--handoff").arg(&path).spawn()?;
        return Ok(Switched { handoff: path, child, via_launcher: true });
    }
    let inst =
        warpzone_core::install::installed(to).ok_or_else(|| crate::Error::Other(format!("{to} is not installed and there is no launcher to install it")))?;
    let desc = catalog::load()
        .into_iter()
        .find(|e| e.desc.id == to)
        .map(|e| e.desc)
        .ok_or_else(|| crate::Error::Other(format!("{to} is not in the catalog cache")))?;
    let mut args = vec!["--warpzone-warp".to_string(), "--warpzone-handoff".to_string(), path.display().to_string()];
    if let Some(r) = handoff.room.as_ref().filter(|r| !r.host) {
        args.extend(r.join_args());
    }
    let child = warpzone_core::install::launch(&desc, &inst, &args)?;
    Ok(Switched { handoff: path, child, via_launcher: false })
}

// ------------------------------------------------------------------ menu

/// The warp menu's actions of warp menu 0.2 (tiles; (Y) mode, (X) switch,
/// (B) held to quit). Superseded by [`crate::warp_ui`] (2026-11-17,
/// docs/warp-menu.md): kept for games built against it until they move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuAction {
    Resume,
    /// Game mode, map, settings screen.
    ChangeMode,
    SwitchGame,
    /// Seats and controllers (who plays what, AI, idle, add/remove).
    Players,
    /// Held: leave warp mode for the game's own main menu.
    QuitToMenu,
}

/// An action's controller button and key — identical in every game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub action: MenuAction,
    /// The English label. Show [`Binding::text`].
    pub label: &'static str,
    /// Its key in [`crate::i18n`].
    pub text_id: &'static str,
    pub button: PadButton,
    pub key: Key,
    /// Must be held for [`HOLD_MS`].
    pub hold: bool,
}

/// How long "hold" actions must be held.
pub const HOLD_MS: u32 = 800;

/// The warp menu bindings, in the order the menu lists them.
pub fn bindings() -> [Binding; 5] {
    [
        Binding { action: MenuAction::Resume, label: "Resume", text_id: "wz-menu-resume", button: PadButton::South, key: Key::Esc, hold: false },
        Binding {
            action: MenuAction::ChangeMode,
            label: "Change mode",
            text_id: "wz-menu-change-mode",
            button: PadButton::North,
            key: Key::Char('M'),
            hold: false,
        },
        Binding {
            action: MenuAction::SwitchGame,
            label: "Switch game",
            text_id: "wz-menu-switch-game",
            button: PadButton::West,
            key: Key::Char('G'),
            hold: false,
        },
        Binding { action: MenuAction::Players, label: "Players", text_id: "wz-menu-players", button: PadButton::RightBumper, key: Key::Char('P'), hold: false },
        Binding { action: MenuAction::QuitToMenu, label: "Quit to menu", text_id: "wz-menu-quit", button: PadButton::East, key: Key::Char('Q'), hold: true },
    ]
}

impl Binding {
    /// The label in the player's language.
    pub fn text(&self) -> String {
        crate::i18n::text(self.text_id)
    }
}

/// The binding of an action.
pub fn binding(action: MenuAction) -> Binding {
    bindings().into_iter().find(|b| b.action == action).expect("every action is bound")
}

/// How a player tile's player plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileInput {
    Pad(crate::input::PadFamily),
    Keyboard,
    Touch,
    /// On another machine.
    Remote,
}

/// What a tile's player controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileControl {
    /// This seat (alone or with others: `shared`).
    Seat {
        seat: SeatId,
        shared: bool,
    },
    Spectating,
}

impl TileInput {
    /// What to write on the tile, in the player's language.
    pub fn text(&self) -> String {
        crate::i18n::text(match self {
            TileInput::Pad(_) => "wz-tile-controller",
            TileInput::Keyboard => "wz-tile-keyboard",
            TileInput::Touch => "wz-tile-touch",
            TileInput::Remote => "wz-tile-remote",
        })
    }
}

impl TileControl {
    /// What to write on the tile, in the player's language. Seats are numbered
    /// from 1 here, as players count.
    pub fn text(&self) -> String {
        match self {
            TileControl::Seat { seat, shared } => {
                crate::i18n::format(if *shared { "wz-tile-seat-shared" } else { "wz-tile-seat" }, &[("seat", crate::i18n::Arg::from(*seat + 1))])
            }
            TileControl::Spectating => crate::i18n::text("wz-tile-spectating"),
        }
    }
}

/// One tile per player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerTile {
    pub player: PlayerId,
    pub name: String,
    pub input: TileInput,
    pub control: TileControl,
    pub connected: bool,
    /// The player settings to show ("Colour" → "Red").
    pub settings: Vec<(String, String)>,
}

impl PlayerTile {
    /// The status to write on the tile: what they control, or that they are gone.
    pub fn status(&self) -> String {
        if self.connected { self.control.text() } else { crate::i18n::text("wz-tile-disconnected") }
    }
}

/// One tile per seat without players (AI or idle), so every force is visible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatTile {
    pub seat: SeatId,
    pub control: Control,
}

impl SeatTile {
    /// What to write on the tile, in the player's language.
    pub fn text(&self) -> String {
        match self.control {
            Control::Ai { level } => crate::i18n::format("wz-tile-ai", &[("level", crate::i18n::Arg::from(level))]),
            _ => crate::i18n::text("wz-tile-idle"),
        }
    }
}

/// Why the game stands still, in the player's language, for the pause screen.
pub fn pause_text(reason: PauseReason, seats: &Seats) -> String {
    use crate::i18n::Arg;
    let name = |p: PlayerId| seats.player(p).map(|p| p.name.clone()).unwrap_or_default();
    match reason {
        PauseReason::Menu(p) => crate::i18n::format("wz-pause-menu", &[("player", Arg::from(&name(p)))]),
        PauseReason::Disconnected(Disconnect::Device(p)) => crate::i18n::format("wz-pause-controller", &[("player", Arg::from(&name(p)))]),
        PauseReason::Disconnected(Disconnect::Peer(m)) => {
            let names: Vec<String> = seats.players().filter(|p| p.machine == m).map(|p| p.name.clone()).collect();
            crate::i18n::format("wz-pause-peer", &[("players", Arg::from(&names.join(", ")))])
        }
        PauseReason::Joining(_) => crate::i18n::text("wz-pause-joining"),
        PauseReason::Devices(m) => {
            let names: Vec<String> = seats.players().filter(|p| p.machine == m).map(|p| p.name.clone()).collect();
            crate::i18n::format("wz-pause-devices", &[("players", Arg::from(&names.join(", ")))])
        }
    }
}

/// Menu input, already decoded by the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuInput {
    /// A controller button went down (`true`) or up.
    Button(PadButton, bool),
    /// A key went down or up.
    Key(Key, bool),
    /// The menu button (START) or Esc toggles the menu: closing = Resume.
    Toggle,
    /// Mouse click / tap on an action.
    Click(MenuAction),
    /// Time passed (for held actions).
    Tick { ms: u32 },
}

/// The 0.2 menu's model (superseded by [`crate::warp_ui::WarpUi`]). The
/// game fills the summary and tiles and draws them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarpMenu {
    /// The game-mode summary line ("Versus · Sacred Ground · first to 10").
    pub summary: String,
    pub players: Vec<PlayerTile>,
    pub seats: Vec<SeatTile>,
    holding: Option<(MenuAction, u32)>,
}

impl WarpMenu {
    pub fn new(summary: impl Into<String>) -> WarpMenu {
        WarpMenu { summary: summary.into(), players: Vec::new(), seats: Vec::new(), holding: None }
    }

    /// Fill the tiles from the seat model. `family_of` gives the pad family
    /// of a local device; `settings_of` the settings lines of a player.
    pub fn set_tiles(
        &mut self,
        seats: &Seats,
        local: &LocalDevices,
        family_of: impl Fn(&crate::seats::DeviceId) -> crate::input::PadFamily,
        settings_of: impl Fn(PlayerId) -> Vec<(String, String)>,
    ) {
        self.players = seats
            .players()
            .map(|p| {
                let input = if p.machine != local.machine {
                    TileInput::Remote
                } else {
                    match local.device_of(p.id, seats) {
                        Some(d) if d.is_keyboard() => TileInput::Keyboard,
                        Some(d) if d.is_touch() => TileInput::Touch,
                        Some(d) => TileInput::Pad(family_of(d)),
                        None => TileInput::Remote,
                    }
                };
                let control = match seats.seat_of(p.id) {
                    Some(s) => TileControl::Seat { seat: s, shared: seats.seat(s).is_some_and(|x| x.control.players().len() > 1) },
                    None => TileControl::Spectating,
                };
                PlayerTile { player: p.id, name: p.name.clone(), input, control, connected: p.connected, settings: settings_of(p.id) }
            })
            .collect();
        self.seats = seats.seats().iter().filter(|s| !s.control.is_human()).map(|s| SeatTile { seat: s.id, control: s.control.clone() }).collect();
    }

    /// The held action and how far (0..1), to draw a progress ring.
    pub fn hold_progress(&self) -> Option<(MenuAction, f32)> {
        self.holding.map(|(a, ms)| (a, (ms as f32 / HOLD_MS as f32).min(1.0)))
    }

    /// Feed input; returns the action to perform now.
    pub fn input(&mut self, input: MenuInput) -> Option<MenuAction> {
        let by_button = |b: PadButton| bindings().into_iter().find(|x| x.button == b);
        let by_key = |k: &Key| bindings().into_iter().find(|x| &x.key == k || (x.action == MenuAction::Resume && *k == Key::Enter));
        let (found, down) = match input {
            MenuInput::Toggle => return Some(MenuAction::Resume),
            MenuInput::Click(a) => return Some(a),
            MenuInput::Tick { ms } => {
                if let Some((a, t)) = &mut self.holding {
                    *t += ms;
                    if *t >= HOLD_MS {
                        let a = *a;
                        self.holding = None;
                        return Some(a);
                    }
                }
                return None;
            }
            MenuInput::Button(b, down) => (by_button(b), down),
            MenuInput::Key(k, down) => (by_key(&k), down),
        };
        let b = found?;
        if b.hold {
            if down {
                if self.holding.map(|h| h.0) != Some(b.action) {
                    self.holding = Some((b.action, 0));
                }
            } else {
                self.holding = None;
            }
            None
        } else {
            down.then_some(b.action)
        }
    }
}

/// Players page helper: the command that moves `player` to the next (or
/// previous) seat, through "spectate" — the same cycling in every game.
pub fn cycle_seat(seats: &Seats, player: PlayerId, forward: bool) -> Option<SeatCommand> {
    seats.player(player)?;
    let ids: Vec<Option<SeatId>> = std::iter::once(None).chain(seats.seats().iter().map(|s| Some(s.id))).collect();
    let now = ids.iter().position(|s| *s == seats.seat_of(player)).unwrap_or(0);
    let n = ids.len();
    let next = ids[if forward { (now + 1) % n } else { (now + n - 1) % n }];
    Some(match next {
        None => SeatCommand::Release { player },
        Some(seat) => SeatCommand::Take { player, seat },
    })
}

/// Players page helper: the next control of a seat in the cycle
/// idle → AI level 0..levels-1 → idle (for seats nobody plays).
pub fn cycle_seat_control(seats: &Seats, seat: SeatId, levels: u16) -> Option<SeatCommand> {
    let s = seats.seat(seat)?;
    Some(match s.control {
        Control::Idle | Control::Players(_) if levels > 0 => SeatCommand::SetAi { seat, level: 0 },
        Control::Ai { level } if level + 1 < levels => SeatCommand::SetAi { seat, level: level + 1 },
        _ => SeatCommand::SetIdle { seat },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seats::{DeviceId, JoinSeat, SeatsConfig};
    use std::collections::BTreeMap;

    #[test]
    fn a_classic_guest_gets_into_an_unlisted_room() {
        let dir = tempfile::tempdir().unwrap();
        let live = seamless::LiveRoom { room: "r00m".into(), code: "abcd23".into(), invite: "warpzone://join/r00m#5ec7e7".into() };
        let room = HandoffRoom::join(&live);
        let h = Handoff { from: "wusel-engine".into(), to: "wusel-engine".into(), players: vec![], room: Some(room.clone()), created: 1, seamless: None, inputs: Vec::new() };
        let p = h.write_in(dir.path()).unwrap();
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(raw["room"], serde_json::json!({"id": "r00m", "host": false, "code": "abcd23", "invite": "warpzone://join/r00m#5ec7e7"}));
        let w = WarpLaunch::from_args(&["game".to_string(), "--warpzone-handoff".into(), p.display().to_string()]);
        assert_eq!(w.intent.join.as_deref(), Some("r00m"));
        assert_eq!(w.intent.secret.as_deref(), Some("5ec7e7"));
        assert_eq!(w.intent.code.as_deref(), Some("ABCD23"));
        assert_eq!(room.join_args(), ["--warpzone-join", "warpzone://join/r00m#5ec7e7", "--warpzone-code", "abcd23"]);
        // An older hand-off: the id alone, or an invite link as the id.
        let old: HandoffRoom = serde_json::from_str(r#"{"id":"warpzone://join/r1#s1","host":false}"#).unwrap();
        assert_eq!(old.join_target(), ("r1".to_string(), Some("s1".to_string()), None));
        let host: HandoffRoom = serde_json::from_str(r#"{"id":"","host":true}"#).unwrap();
        assert_eq!(serde_json::to_string(&host).unwrap(), r#"{"id":"","host":true}"#);
    }

    #[test]
    fn answered_inputs_travel_with_the_game() {
        let json = r#"[{"device":"pad:0300#0","key":"pad:0300","label":"Pad","plays":"account","account":"a1"},
                       {"device":"pad:0300#1","key":"pad:0300/#1","plays":"nobody"},{"device":"keyboard","key":"keyboard","plays":"guest"}]"#;
        let w = WarpLaunch::default().with_inputs(Some(json));
        assert_eq!(w.inputs.len(), 3);
        assert_eq!(w.inputs[0].plays, InputPlays::Account { account: "a1".into() });
        assert_eq!(w.inputs[1].plays, InputPlays::Nobody);
        assert_eq!(serde_json::to_value(&w.inputs[2]).unwrap(), serde_json::json!({"device":"keyboard","key":"keyboard","plays":"guest"}));
        // A hand-off without inputs reads as before; one with them wins over the environment.
        let old: Handoff = serde_json::from_str(r#"{"from":"a","to":"b","players":[],"created":1}"#).unwrap();
        assert!(old.inputs.is_empty());
        let mut w = WarpLaunch { handoff: Some(Handoff { inputs: vec![w.inputs[2].clone()], ..old }), ..Default::default() };
        w = w.with_inputs(Some(json));
        assert_eq!(w.inputs.len(), 1);
    }

    #[test]
    fn the_android_launchers_list_of_games() {
        let l = parse_launcher_games(
            r#"[{"id":"brawl","name":"Brawl Arena","installed":true,"version":"1.2.0","data":true,"features":{"warp":true,"warp_online":"n/a","local_players":4}},
                {"id":"puzzle","name":"Puzzle Game","installed":false,"data":false,"local_players":2}]"#,
        )
        .unwrap();
        assert_eq!(l.len(), 2);
        assert!(l[0].playable() && l[0].installed && l[0].warp == Some(true) && l[0].warp_online == Some(false));
        assert_eq!(l[0].local_players, Some(4));
        assert!(!l[1].playable() && l[1].runs_here && l[1].local_players == Some(2));
        let s = switchable_games(&l, &[], "archers");
        assert_eq!(s, vec![SwitchableGame { id: "brawl".into(), name: "Brawl Arena".into(), installed: true }]);
        assert!(parse_launcher_games("nope").is_none());
    }

    #[test]
    fn a_handoff_in_the_arguments_is_no_invite() {
        let h = r#"{"from":"a","to":"b","players":[],"room":{"id":"k3x9q2m7ab","host":false,"invite":"https://warpzone.gg/join/k3x9q2m7ab#s3cret"},"created":1}"#;
        let w = WarpLaunch::from_args(&["game".to_string(), format!("{HANDOFF_JSON_ARG}{h}")]);
        assert!(w.warp);
        assert_eq!(w.handoff.as_ref().map(|h| h.to.as_str()), Some("b"));
        // The join comes from the hand-off's room, not from reading the argument as a link.
        assert!(w.intent.join.as_deref().is_some_and(|j| j.ends_with("k3x9q2m7ab")), "{:?}", w.intent);
    }

    #[test]
    fn launch_args_and_handoff() {
        let dir = tempfile::tempdir().unwrap();
        let h = Handoff {
            from: "brawler-port".into(),
            to: "archers-port".into(),
            players: vec![
                HandoffPlayer { account: "a2".into(), device: "keyboard".into(), seat: 1 },
                HandoffPlayer { account: "primary".into(), device: "pad:abc#0".into(), seat: 0 },
            ],
            room: Some(HandoffRoom { id: "r00m".into(), host: false, ..Default::default() }),
            created: 1000,
            seamless: None,
            inputs: Vec::new(),
        };
        let p = h.write_in(dir.path()).unwrap();
        let p2 = h.write_in(dir.path()).unwrap();
        assert_ne!(p, p2, "same second: distinct files");
        let w = WarpLaunch::from_args(&["game".to_string(), "--warpzone-handoff".into(), p.display().to_string()]);
        assert!(w.warp);
        assert_eq!(w.players, vec!["primary", "a2"]);
        assert_eq!(w.intent.join.as_deref(), Some("r00m"));
        assert_eq!(w.device_for_seat(0), Some("pad:abc#0"));
        let party = r#"[{"account":"a1","device":"pad:abc#1","seat":1},{"account":"","device":"pad:abc#0","seat":0}]"#;
        let p = WarpLaunch::from_args(&["game"]).with_party(Some(party));
        assert_eq!((p.players.clone(), p.device_for_seat(1)), (vec![String::new(), "a1".to_string()], Some("pad:abc#1")));
        let p = WarpLaunch::from_args(&["game", "--warpzone-players", "primary"]).with_party(Some(party));
        assert_eq!((p.players.clone(), p.device_for_seat(0)), (vec!["primary".to_string()], Some("pad:abc#0")));
        let w = WarpLaunch::from_args(&["game", "--warpzone-warp", "--warpzone-players=primary, a1"]);
        assert_eq!(w.main_player(), Some("primary"));
        assert_eq!(WarpLaunch::default().main_player(), None);
        assert!(w.warp && w.handoff.is_none());
        assert_eq!(w.players, vec!["primary", "a1"]);
        // The player's default: only a start that says nothing else warps.
        let d = |a: &[&str], on: bool, env: Option<&str>| WarpLaunch::from_args(a).with_default(a, on, env).warp;
        assert!(d(&["game"], true, None));
        assert!(!d(&["game"], false, None));
        assert!(!d(&["game"], true, Some("0")));
        assert!(d(&["game"], false, Some("1")));
        assert!(!d(&["game", "--warpzone-join", "r1"], true, Some("1")));
        assert!(!d(&["game", "--warpzone-replay", "x.wzreplay"], true, None));
        assert!(!d(&["game", "warpzone://join/r2#s"], true, None));
        assert!(d(&["game", "--fullscreen"], true, None));
        // Who plays (the Android launcher after a player change) is not what to do.
        assert!(d(&["game", "--warpzone-players", "primary"], true, None));
        assert!(!d(&["game", "--warpzone-players", "primary"], false, None));
        assert!(!d(&["game", "--warpzone-players=primary", "--warpzone-host"], true, None));
        assert!(d(&["game", "--warpzone-warp"], false, Some("0")), "an explicit warp stays one");
        // Vanilla mode (2026-11-19) never warps: not by default, not when told.
        assert!(!d(&["game", "--warpzone-vanilla"], true, Some("1")));
        assert!(!d(&["game", "--warpzone-vanilla", "--warpzone-warp"], true, None));
        assert!(WarpLaunch::from_args(&["game", "--warpzone-vanilla"]).vanilla);
        let v = WarpLaunch::from_args(&["game"]).with_default(&["game"], true, None).with_vanilla(Some("1"));
        assert!(v.vanilla && !v.warp);
        let w = WarpLaunch::from_args(&["game", "--warpzone-join", "x1"]);
        assert!(!w.warp);
        assert_eq!(w.intent.join.as_deref(), Some("x1"));
    }

    #[test]
    fn state_per_player_set() {
        assert_eq!(player_set_key(&["b", "a"]), player_set_key(&["a", "b"]));
        assert_ne!(player_set_key(&["a"]), player_set_key(&["a", ""]));
        let mut jan: BTreeMap<String, Value> = BTreeMap::new();
        let mut mia: BTreeMap<String, Value> = BTreeMap::new();
        let s1 = WarpState { mode: "versus".into(), settings: serde_json::json!({"map": 3}), save: None, updated_at: 10 };
        save_state(&mut [&mut jan, &mut mia], &["jan", "mia"], &s1).unwrap();
        // Ada later plays the same set on another machine (only his store is updated there).
        let s2 = WarpState { updated_at: 20, mode: "quest".into(), ..s1.clone() };
        save_state(&mut [&mut jan], &["mia", "jan"], &s2).unwrap();
        assert_eq!(load_state(&[&mia, &jan], &["jan", "mia"]), Some(s2));
        assert_eq!(load_state(&[&mia], &["jan"]), None);
        let dir = tempfile::tempdir().unwrap();
        let mut f = FileKv::open(&dir.path().join("kv.json"));
        save_state(&mut [&mut f], &["x"], &s1).unwrap();
        assert_eq!(load_state(&[&FileKv::open(&dir.path().join("kv.json"))], &["x"]), Some(s1));
    }

    #[test]
    fn catalog_from_a_newer_server() {
        // Keys this kit does not know (top level, in [install], in [[data]])
        // cost the key, not the game.
        let raw = serde_json::json!([
          {"id":"rp","name":"Brawler","tagline":"x","shiny":1,
           "install":{"hosted":true,"future":"y","assets":{"linux":"a.tar.gz"}},
           "data":[{"id":"r","label":"R","files":["Brawler.exe"],"later":[1],"android_zip":true}]},
          {"id":"hidden-twice","name":"H","tagline":"z","hidden":true,"achievements":[{"id":"a","hidden":true,"name":{},"description":{},"sparkle":2}]}
        ]);
        let c = catalog::parse(&serde_json::to_vec(&raw).unwrap());
        assert_eq!(c.len(), 2);
        assert!(c[0].desc.install.as_ref().unwrap().hosted);
        assert!(c[1].desc.hidden, "the descriptor's own key with a name that also appears elsewhere stays");
        assert_eq!(c[1].desc.achievements.len(), 1);

        // What games with kits up to 0.3.4 read: only keys they know, and a github.
        let old = catalog::for_older_kits(&raw);
        assert!(old[0].get("shiny").is_none() && old[1].get("achievements").is_none());
        assert_eq!(old[0]["install"], serde_json::json!({"github":"","assets":{"linux":"a.tar.gz"}}));
        assert_eq!(old[1]["hidden"], true);
        assert!(old[0]["data"][0].get("android_zip").is_none());
    }

    #[test]
    fn catalog_keeps_features_and_skips_bad_entries() {
        let json = br#"[
          {"id":"tf","name":"Archers","tagline":"x","features":{"warp":true,"bots":"n/a"},
           "install":{"github":"o/r","assets":{"linux":"a.tar.gz"}}},
          {"id":"bad"},
          {"id":"old","name":"Old","tagline":"y"}
        ]"#;
        let c = catalog::parse(json);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].warp(), Some(true));
        assert_eq!(c[1].warp(), None);
    }

    #[test]
    fn switchable_intersection() {
        let a = |id: &str, installed: bool, data: bool, warp: Option<bool>| Availability {
            id: id.into(),
            name: id.to_uppercase(),
            installed,
            version: None,
            data_present: data,
            runs_here: true,
            warp,
            warp_online: None,
            local_players: None,
            online_players: None,
        };
        let local = vec![
            a("rounds", true, true, Some(true)),
            a("tf", false, true, None),
            a("s4", true, false, None),
            a("old", true, true, Some(false)),
            a("me", true, true, None),
        ];
        let ids: Vec<String> = switchable_games(&local, &[], "me").into_iter().map(|g| g.id).collect();
        assert_eq!(ids, vec!["rounds", "tf"]);
        let ids: Vec<String> = switchable_games(&local, &[vec!["tf".into()]], "me").into_iter().map(|g| g.id).collect();
        assert_eq!(ids, vec!["tf"]);
        let m = WarpMessage::Warp { to: "tf".into(), room: "abc".into() };
        assert_eq!(WarpMessage::decode(&m.encode()), Some(m));
        assert_eq!(String::from_utf8(WarpMessage::Playable { games: vec!["x".into()] }.encode()).unwrap(), r#"{"type":"playable","games":["x"]}"#);
    }

    #[test]
    fn games_that_cannot_warp_online_stay_out_of_online_switches() {
        // 2026-11-07: an online VERA20k match offered a game that joins
        // online games only from its own menus, and the switch failed.
        let json = br#"[{"id":"hog","name":"Hog","tagline":"x","features":{"warp":true,"warp_online":false}},
                        {"id":"ra2","name":"RA2","tagline":"y","features":{"warp":true}}]"#;
        let c = catalog::parse(json);
        assert_eq!((c[0].warp_online(), c[1].warp_online()), (Some(false), None));
        let a = |id: &str, warp_online: Option<bool>| Availability {
            id: id.into(),
            name: id.into(),
            installed: true,
            version: None,
            data_present: true,
            runs_here: true,
            warp: Some(true),
            warp_online,
            local_players: None,
            online_players: None,
        };
        let local = vec![a("hog", Some(false)), a("jk2", None), a("tf", Some(true))];
        let ids = |remote: &[Vec<String>]| switchable_games(&local, remote, "ra2").into_iter().map(|g| g.id).collect::<Vec<_>>();
        assert_eq!(ids(&[]), vec!["hog", "jk2", "tf"], "alone: every warp game");
        let everything: Vec<String> = ["hog", "jk2", "tf"].iter().map(|s| s.to_string()).collect();
        assert_eq!(ids(&[everything]), vec!["jk2", "tf"], "online: not the one that cannot join");
        assert!(!local[0].playable_online() && local[1].playable_online());
    }

    #[test]
    fn menu_bindings_and_hold() {
        let mut m = WarpMenu::new("Versus");
        assert_eq!(m.input(MenuInput::Button(PadButton::South, true)), Some(MenuAction::Resume));
        assert_eq!(m.input(MenuInput::Key(Key::Char('G'), true)), Some(MenuAction::SwitchGame));
        assert_eq!(m.input(MenuInput::Button(PadButton::RightBumper, true)), Some(MenuAction::Players));
        assert_eq!(m.input(MenuInput::Button(PadButton::North, false)), None, "release does nothing");
        assert_eq!(m.input(MenuInput::Button(PadButton::East, true)), None, "quit must be held");
        assert_eq!(m.input(MenuInput::Tick { ms: 500 }), None);
        assert!((m.hold_progress().unwrap().1 - 0.625).abs() < 1e-6);
        assert_eq!(m.input(MenuInput::Tick { ms: 400 }), Some(MenuAction::QuitToMenu));
        m.input(MenuInput::Key(Key::Char('Q'), true));
        m.input(MenuInput::Key(Key::Char('Q'), false));
        assert_eq!(m.input(MenuInput::Tick { ms: 2000 }), None, "let go early");
        assert_eq!(m.input(MenuInput::Toggle), Some(MenuAction::Resume));
        // Each action has a distinct button and key.
        let b = bindings();
        for i in 0..b.len() {
            for j in i + 1..b.len() {
                assert_ne!(b[i].button, b[j].button);
                assert_ne!(b[i].key, b[j].key);
            }
        }
    }

    #[test]
    fn tiles_and_the_pause_screen_speak_the_language() {
        crate::i18n::set_language("en");
        assert_eq!(binding(MenuAction::Players).text(), "Players");
        assert_eq!(TileInput::Keyboard.text(), "Keyboard");
        assert_eq!(TileControl::Seat { seat: 1, shared: true }.text(), "Seat 2 (shared)");
        assert_eq!(TileControl::Spectating.text(), "Watching");
        assert_eq!(SeatTile { seat: 1, control: Control::Ai { level: 3 } }.text(), "Computer, level 3");
        assert_eq!(SeatTile { seat: 1, control: Control::Idle }.text(), "Idle");
        let mut seats = Seats::new(SeatsConfig::default());
        seats.apply(SeatCommand::Join { machine: 0, slot: 0, account: None, name: "Ada".into(), seat: JoinSeat::Spectate }).unwrap();
        seats.apply(SeatCommand::Join { machine: 1, slot: 0, account: None, name: "Mia".into(), seat: JoinSeat::Spectate }).unwrap();
        seats.apply(SeatCommand::Join { machine: 1, slot: 1, account: None, name: "Tom".into(), seat: JoinSeat::Spectate }).unwrap();
        assert_eq!(pause_text(PauseReason::Menu(0), &seats), "Paused by Ada");
        assert_eq!(pause_text(PauseReason::Disconnected(Disconnect::Device(1)), &seats), "Controller disconnected: Mia");
        assert_eq!(pause_text(PauseReason::Disconnected(Disconnect::Peer(1)), &seats), "Connection lost: Mia, Tom");
        assert_eq!(pause_text(PauseReason::Joining(2), &seats), "A player is joining…");
        let tile = PlayerTile { player: 0, name: "Ada".into(), input: TileInput::Remote, control: TileControl::Spectating, connected: false, settings: vec![] };
        assert_eq!(tile.status(), "Disconnected");
    }

    #[test]
    fn tiles_and_seat_cycling() {
        let mut seats = Seats::new(SeatsConfig::default());
        seats.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        seats.apply(SeatCommand::AddSeat { control: Control::Ai { level: 1 } }).unwrap();
        let mut local = LocalDevices::new(0);
        let pad = DeviceId::pad("030000004c050000cc09000011810000", 0);
        let crate::seats::DeviceAction::Join { slot } = local.connected(&pad, &seats) else { panic!() };
        seats.apply(SeatCommand::Join { machine: 0, slot, account: None, name: "Ada".into(), seat: JoinSeat::Auto }).unwrap();
        seats.apply(SeatCommand::Join { machine: 1, slot: 0, account: None, name: "Mia".into(), seat: JoinSeat::Spectate }).unwrap();
        let mut m = WarpMenu::new("Versus");
        m.set_tiles(&seats, &local, |d| crate::input::PadFamily::from_sdl_guid(d.guid().unwrap_or("")), |_| vec![("Colour".into(), "Red".into())]);
        assert_eq!(m.players.len(), 2);
        assert_eq!(m.players[0].input, TileInput::Pad(crate::input::PadFamily::PlayStation));
        assert_eq!(m.players[0].control, TileControl::Seat { seat: 0, shared: false });
        assert_eq!(m.players[1].input, TileInput::Remote);
        assert_eq!(m.seats, vec![SeatTile { seat: 1, control: Control::Ai { level: 1 } }]);
        assert_eq!(cycle_seat(&seats, 0, true), Some(SeatCommand::Take { player: 0, seat: 1 }));
        assert_eq!(cycle_seat(&seats, 0, false), Some(SeatCommand::Release { player: 0 }));
        assert_eq!(cycle_seat(&seats, 1, true), Some(SeatCommand::Take { player: 1, seat: 0 }));
        assert_eq!(cycle_seat_control(&seats, 1, 3), Some(SeatCommand::SetAi { seat: 1, level: 2 }));
        assert_eq!(cycle_seat_control(&seats, 1, 2), Some(SeatCommand::SetIdle { seat: 1 }));
    }
}
