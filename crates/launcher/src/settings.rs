//! `launcher.json` in the shared data directory.
//!
//! Settings are **per player** (2026-11-06), every one of them (2026-11-07:
//! none is the computer's, server, data folders, background mode and
//! auto-update included): each player's live under `players.<save id>`
//! ([`warpzone_core::accounts::Accounts::save_id`]) and the flat fields
//! hold the current player's too (older launchers read those). The first
//! player to load a file without `players` adopts the flat values; a new
//! player starts from the defaults; a key a player's entry does not have yet
//! (written by an older launcher) reads as the flat value, the computer's
//! until then.
//!
//! One exception ([`COMPUTER_KEYS`], 2026-11-08): the library's filter
//! *Installed / All games* is the screen's, not the player's. Switching the
//! player (View on the controller) must not flip it; only X and the filter
//! itself do (the request: "was eigentlich nur mit X passieren sollte").

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(default)]
pub struct Settings {
    /// `None` until the player answered the first-start question.
    pub background: Option<bool>,
    /// Update installed games automatically (in the background when the
    /// launcher runs, and before every start).
    pub auto_update: bool,
    /// Games the player hid from the library.
    pub hidden_games: Vec<String>,
    /// Folders the player pointed the data search at.
    pub data_folders: Vec<String>,
    /// Last version of each game the player saw the changelog for.
    pub seen_versions: BTreeMap<String, String>,
    /// Server URL override (empty = default).
    pub server: String,
    /// Show the "x" button as "hide to background" hint once.
    pub hinted_background: bool,
    /// The game started last (the feedback box's preset).
    pub last_game: Option<String>,
    /// Report games that crash (with their last log lines) to the server.
    /// Off unless the player turns it on.
    pub crash_reports: bool,
    /// Library tile art the player chose, per game (else SteamGridDB's best).
    pub art: BTreeMap<String, ArtChoice>,
    /// Personal SteamGridDB API key (optional; empty = public endpoints).
    pub griddb_key: String,
    /// Library: show every game, not only the installed ones.
    pub show_all_games: bool,
    /// Interface size in screen pixels per point (1.0 = 100 %); `None`:
    /// automatic (the desktop's scale, but never so big that the Steam
    /// Deck's 1280×800 layout no longer fits the screen).
    pub ui_scale: Option<f32>,
    /// Replay files uploaded from here: path → id on the server.
    pub uploaded_replays: BTreeMap<String, String>,
    /// What choosing a library tile does (click, A); the game page is
    /// always one step away (Y, right click, the tile's "i").
    #[serde(deserialize_with = "lenient")]
    pub tile_action: TileAction,
    /// Every player's own settings ([`player_keys`]), by save id.
    pub players: BTreeMap<String, serde_json::Value>,
    /// Save id of the player these settings are for (empty: none known).
    #[serde(skip)]
    pub player: String,
}

/// The settings that stay with the computer when the player changes.
pub const COMPUTER_KEYS: &[&str] = &["show_all_games"];

/// The settings that are each player's own: all but [`COMPUTER_KEYS`].
pub fn player_keys() -> Vec<String> {
    match serde_json::to_value(Settings::default()) {
        Ok(serde_json::Value::Object(o)) => o.into_iter().map(|(k, _)| k).filter(|k| k != "players" && !COMPUTER_KEYS.contains(&k.as_str())).collect(),
        _ => Vec::new(),
    }
}

/// What choosing a game in the library does.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TileAction {
    /// Open the game's page (the default).
    #[default]
    Details,
    /// Start it (install or update first when needed — the page's big button).
    Play,
    /// ⚡ Warp when the game has warp mode, else as Play.
    Warp,
}

impl TileAction {
    pub const ALL: [TileAction; 3] = [TileAction::Details, TileAction::Play, TileAction::Warp];
}

/// A value this launcher does not know (a newer one's) reads as the default
/// instead of losing every other setting.
fn lenient<'de, D: serde::Deserializer<'de>, T: Default + serde::de::DeserializeOwned>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

/// Where a game's library tile comes from.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "from", rename_all = "lowercase")]
pub enum ArtChoice {
    /// A SteamGridDB grid (`game`: its SteamGridDB game, `url`: the image).
    Griddb { game: u64, url: String },
    /// A picture on this computer.
    File { path: String },
    /// The launcher's generated artwork.
    Generated,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            background: None,
            auto_update: true,
            hidden_games: Vec::new(),
            data_folders: Vec::new(),
            seen_versions: BTreeMap::new(),
            server: String::new(),
            hinted_background: false,
            last_game: None,
            crash_reports: false,
            art: BTreeMap::new(),
            griddb_key: String::new(),
            show_all_games: false,
            ui_scale: None,
            uploaded_replays: BTreeMap::new(),
            tile_action: TileAction::Details,
            players: BTreeMap::new(),
            player: String::new(),
        }
    }
}

impl Settings {
    /// The settings of the computer's current player.
    pub fn load() -> Settings {
        let a = warpzone_core::accounts::Accounts::open();
        Settings::load_for(&a.save_id(&a.active()).unwrap_or_default())
    }

    /// The settings as player `player` (a save id) has them.
    pub fn load_for(player: &str) -> Settings {
        let v = std::fs::read_to_string(warpzone_core::paths::launcher_settings()).ok().and_then(|t| serde_json::from_str(&t).ok());
        Settings::from_json(v.unwrap_or(serde_json::Value::Null), player)
    }

    pub fn from_json(mut v: serde_json::Value, player: &str) -> Settings {
        if let Some(o) = v.as_object_mut() {
            let mine = o.get("players").and_then(|p| p.get(player)).cloned();
            let any = o.get("players").and_then(|p| p.as_object()).is_some_and(|p| !p.is_empty());
            match mine {
                // What the entry lacks (an older launcher's) stays the flat value.
                Some(serde_json::Value::Object(p)) => {
                    for (k, x) in p {
                        // An older launcher's entry may hold a computer key: the flat one counts.
                        if k != "players" && !COMPUTER_KEYS.contains(&k.as_str()) {
                            o.insert(k, x);
                        }
                    }
                }
                // A new player starts from the defaults; the first one ever
                // keeps what the file had before players had their own.
                _ if any && !player.is_empty() => player_keys().iter().for_each(|k| {
                    o.remove(k);
                }),
                _ => {}
            }
        }
        let mut s: Settings = serde_json::from_value(v).unwrap_or_default();
        s.player = player.to_string();
        s
    }

    pub fn to_json(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self).expect("serialisable");
        if !self.player.is_empty() {
            let mine: serde_json::Map<String, serde_json::Value> = player_keys().into_iter().filter_map(|k| Some((k.clone(), v.get(&k)?.clone()))).collect();
            v["players"][&self.player] = serde_json::Value::Object(mine);
        }
        v
    }

    pub fn save(&self) {
        let _ = warpzone_core::paths::write_atomic(&warpzone_core::paths::launcher_settings(), &serde_json::to_vec_pretty(&self.to_json()).unwrap());
    }

    /// Save these and continue with `player`'s (a save id).
    pub fn switch_player(&mut self, player: &str) {
        if player == self.player {
            return;
        }
        self.save();
        *self = Settings::load_for(player);
    }

    pub fn server(&self) -> String {
        if self.server.trim().is_empty() { warpzone_core::server_url() } else { self.server.trim().to_string() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_action_reads_leniently() {
        let s: Settings = serde_json::from_str(r#"{"auto_update":false,"tile_action":"warp"}"#).unwrap();
        assert_eq!((s.auto_update, s.tile_action), (false, TileAction::Warp));
        let s: Settings = serde_json::from_str(r#"{"auto_update":false,"tile_action":"teleport"}"#).unwrap();
        assert_eq!((s.auto_update, s.tile_action), (false, TileAction::Details));
        assert!(serde_json::to_string(&Settings::default()).unwrap().contains(r#""tile_action":"details""#));
    }

    #[test]
    fn each_player_has_their_own() {
        // A file from before: the first player adopts it.
        let old = serde_json::json!({"server": "https://x", "hidden_games": ["a"], "tile_action": "play"});
        let mut mia = Settings::from_json(old, "aaaa");
        assert_eq!((mia.hidden_games.clone(), mia.tile_action), (vec!["a".to_string()], TileAction::Play));
        mia.show_all_games = true;
        let file = mia.to_json();
        // Another player: only defaults, the server too (2026-11-07: nothing is the computer's).
        let mut sam = Settings::from_json(file.clone(), "bbbb");
        assert_eq!(sam.server, "");
        assert!(sam.hidden_games.is_empty() && sam.tile_action == TileAction::Details);
        assert!(sam.show_all_games, "the library filter is the computer's (2026-11-08)");
        sam.hidden_games.push("b".into());
        sam.server = "https://y".into();
        sam.auto_update = false;
        let mut v = sam.to_json();
        v["players"]["aaaa"] = file["players"]["aaaa"].clone();
        // Back to the first: all theirs again.
        let back = Settings::from_json(v.clone(), "aaaa");
        assert_eq!((back.hidden_games, back.show_all_games, back.server.as_str(), back.auto_update), (vec!["a".to_string()], true, "https://x", true));
        let sam = Settings::from_json(v, "bbbb");
        assert_eq!((sam.hidden_games, sam.server.as_str(), sam.auto_update), (vec!["b".to_string()], "https://y", false));
    }

    #[test]
    fn the_library_filter_stays_when_the_player_changes() {
        let mut mia = Settings::from_json(serde_json::json!({"players": {"aaaa": {"tile_action": "warp"}}}), "aaaa");
        assert!(!mia.show_all_games);
        mia.show_all_games = true;
        let file = mia.to_json();
        assert!(file["players"]["aaaa"].get("show_all_games").is_none());
        // Another player, and one whose entry (an older launcher's) says otherwise.
        assert!(Settings::from_json(file.clone(), "bbbb").show_all_games);
        let mut v = file;
        v["players"]["cccc"] = serde_json::json!({"show_all_games": false});
        assert!(Settings::from_json(v, "cccc").show_all_games);
    }

    #[test]
    fn an_older_entry_keeps_the_computers_values() {
        // 0.3.24 kept server and auto-update per computer: its entries lack them.
        let old = serde_json::json!({"server": "https://x", "auto_update": false, "tile_action": "play",
            "players": {"aaaa": {"tile_action": "warp"}, "bbbb": {"tile_action": "details"}}});
        let a = Settings::from_json(old.clone(), "aaaa");
        assert_eq!((a.server.as_str(), a.auto_update, a.tile_action), ("https://x", false, TileAction::Warp));
        assert_eq!(Settings::from_json(old, "bbbb").server, "https://x");
    }
}
