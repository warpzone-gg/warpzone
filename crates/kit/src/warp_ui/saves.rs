//! The save list of the Spielstand tab (docs/warp-menu.md §7).
//!
//! A game keeps its saves in a [`SaveIndex`]: a directory (in the main
//! account's save directory, `Accounts::save_dir`) with `index.json` and one
//! file per save holding whatever bytes the game wrote. The index knows each
//! save's name (or the automatic summary), its time, why an automatic save
//! was made, and the seats for the preview picture. Automatic saves are made
//! before everything that replaces the running state; of those, the 5 newest
//! stay. Named and hand-made saves are removed only by the player.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How many automatic saves a game keeps.
pub const AUTO_KEEP: usize = 5;
/// Longest save name.
pub const NAME_MAX: usize = 40;

/// Why an automatic save was made (shown on its row).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "reason")]
pub enum AutoReason {
    /// "automatisch · beim Warp zu <game>"
    Warp {
        to: String,
    },
    /// "automatisch · vor Kartenwechsel"
    MapChange,
    Restart,
    MainMenu,
    Quit,
    /// Before loading another save.
    Load,
    /// "automatisch · vor Wechsel des Hauptkontos"
    MainAccount,
}

impl AutoReason {
    /// The row's note in the player's language. `game_name` names a warp's target.
    pub fn text(&self, game_name: &dyn Fn(&str) -> String) -> String {
        use crate::i18n::{Arg, format, text};
        match self {
            AutoReason::Warp { to } => format("wz-ui-auto-warp", &[("game", Arg::from(&game_name(to)))]),
            AutoReason::MapChange => text("wz-ui-auto-map"),
            AutoReason::Restart => text("wz-ui-auto-restart"),
            AutoReason::MainMenu => text("wz-ui-auto-main-menu"),
            AutoReason::Quit => text("wz-ui-auto-quit"),
            AutoReason::Load => text("wz-ui-auto-load"),
            AutoReason::MainAccount => text("wz-ui-auto-main-account"),
        }
    }
}

/// One figure on a save's preview picture.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewSeat {
    /// The game's colour id of the figure.
    pub colour: String,
    /// Its variant/character id, if the game draws one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub variant: String,
    #[serde(default)]
    pub ai: bool,
}

/// One save.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveEntry {
    pub id: String,
    /// The player's name for it; `None`: the summary is its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// "Jeder gegen jeden · 5 Siege · 4 Spieler + 2 KI · Runde 7" ([`summary`]).
    pub summary: String,
    /// Unix seconds.
    pub created: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<AutoReason>,
    /// The seats (who sat where, colour, variant, AI) for the preview.
    #[serde(default)]
    pub seats: Vec<PreviewSeat>,
    /// [`crate::warp::player_set_key`] of the players: a warp back loads the
    /// newest save of exactly this set.
    #[serde(default)]
    pub player_set: String,
}

impl SaveEntry {
    /// The row's title.
    pub fn title(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.summary)
    }
}

/// The automatic name: mode · players + AI · round (§7).
pub fn summary(mode: &str, humans: usize, ai: usize, round: Option<u32>) -> String {
    use crate::i18n::{Arg, format};
    let mut parts = vec![];
    if !mode.is_empty() {
        parts.push(mode.to_string());
    }
    parts.push(if ai > 0 {
        format("wz-ui-save-players-ai", &[("players", Arg::from(humans as u32)), ("ai", Arg::from(ai as u32))])
    } else {
        format("wz-ui-save-players", &[("players", Arg::from(humans as u32))])
    });
    if let Some(r) = round {
        parts.push(format("wz-ui-save-round", &[("round", Arg::from(r))]));
    }
    parts.join(" · ")
}

/// A name as typed: trimmed, at most [`NAME_MAX`] characters; empty means
/// "the automatic name".
pub fn clean_name(name: &str) -> Option<String> {
    let t: String = name.trim().chars().take(NAME_MAX).collect();
    (!t.trim().is_empty()).then(|| t.trim().to_string())
}

#[derive(Default, Serialize, Deserialize)]
struct IndexFile {
    #[serde(default)]
    saves: Vec<SaveEntry>,
}

/// A game's saves in one directory.
#[derive(Clone, Debug)]
pub struct SaveIndex {
    dir: PathBuf,
    entries: Vec<SaveEntry>,
}

impl SaveIndex {
    /// Open (or start) the index in `dir`.
    pub fn open(dir: &Path) -> SaveIndex {
        let entries =
            std::fs::read(dir.join("index.json")).ok().and_then(|b| serde_json::from_slice::<IndexFile>(&b).ok()).map(|f| f.saves).unwrap_or_default();
        let mut s = SaveIndex { dir: dir.to_path_buf(), entries };
        s.sort();
        s
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn sort(&mut self) {
        self.entries.sort_by(|a, b| b.created.cmp(&a.created).then(b.id.cmp(&a.id)));
    }

    fn write(&self) -> crate::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let body = serde_json::to_vec_pretty(&IndexFile { saves: self.entries.clone() })?;
        warpzone_core::paths::write_atomic(&self.dir.join("index.json"), &body)?;
        Ok(())
    }

    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.save"))
    }

    /// Every save, the newest first.
    pub fn list(&self) -> &[SaveEntry] {
        &self.entries
    }

    pub fn get(&self, id: &str) -> Option<&SaveEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// The newest save of exactly this player set (a warp back, §8).
    pub fn latest_of_set(&self, player_set: &str) -> Option<&SaveEntry> {
        self.entries.iter().find(|e| e.player_set == player_set)
    }

    /// Store a save. `entry.id` is replaced by a fresh one (returned);
    /// automatic saves beyond [`AUTO_KEEP`] are removed, oldest first.
    pub fn add(&mut self, mut entry: SaveEntry, data: &[u8]) -> crate::Result<String> {
        let base = format!("{}", entry.created.max(0));
        let id = (0..).map(|n| if n == 0 { base.clone() } else { format!("{base}-{n}") }).find(|id| self.get(id).is_none()).expect("free id");
        entry.id = id.clone();
        entry.name = entry.name.as_deref().and_then(clean_name);
        std::fs::create_dir_all(&self.dir)?;
        warpzone_core::paths::write_atomic(&self.file(&id), data)?;
        self.entries.push(entry);
        self.sort();
        let autos: Vec<String> = self.entries.iter().filter(|e| e.auto.is_some()).skip(AUTO_KEEP).map(|e| e.id.clone()).collect();
        for old in autos {
            let _ = std::fs::remove_file(self.file(&old));
            self.entries.retain(|e| e.id != old);
        }
        self.write()?;
        Ok(id)
    }

    /// The bytes the game stored.
    pub fn read(&self, id: &str) -> crate::Result<Vec<u8>> {
        Ok(std::fs::read(self.file(id))?)
    }

    /// Rename (empty: back to the automatic name). A renamed automatic save
    /// is the player's from then on: it is no longer pruned.
    pub fn rename(&mut self, id: &str, name: &str) -> crate::Result<()> {
        let Some(e) = self.entries.iter_mut().find(|e| e.id == id) else { return Ok(()) };
        e.name = clean_name(name);
        if e.name.is_some() {
            e.auto = None;
        }
        self.write()
    }

    pub fn delete(&mut self, id: &str) -> crate::Result<()> {
        let _ = std::fs::remove_file(self.file(id));
        self.entries.retain(|e| e.id != id);
        self.write()
    }

    /// The tab's mini summary: how many saves and the time of the newest.
    pub fn tab_summary(&self) -> (usize, Option<i64>) {
        (self.entries.len(), self.entries.first().map(|e| e.created))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(t: i64, auto: Option<AutoReason>, name: Option<&str>) -> SaveEntry {
        SaveEntry { id: String::new(), name: name.map(str::to_string), summary: format!("s{t}"), created: t, auto, seats: vec![], player_set: "set".into() }
    }

    #[test]
    fn five_automatic_saves_stay_named_ones_never_go() {
        let dir = tempfile::tempdir().unwrap();
        let mut idx = SaveIndex::open(dir.path());
        let mine = idx.add(e(1, None, Some("  Mein Stand  ")), b"x").unwrap();
        for t in 2..10 {
            idx.add(e(t, Some(AutoReason::MapChange), None), &[t as u8]).unwrap();
        }
        let again = SaveIndex::open(dir.path());
        let autos: Vec<i64> = again.list().iter().filter(|e| e.auto.is_some()).map(|e| e.created).collect();
        assert_eq!(autos, [9, 8, 7, 6, 5]);
        assert_eq!(again.get(&mine).unwrap().title(), "Mein Stand");
        assert_eq!(again.read(&again.list()[0].id).unwrap(), [9]);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1 + 1 + AUTO_KEEP);
        idx.rename(&mine, "").unwrap();
        assert_eq!(idx.get(&mine).unwrap().title(), "s1", "empty: the automatic name again");
        let first_auto = idx.list()[0].id.clone();
        idx.rename(&first_auto, "Behalten").unwrap();
        assert!(idx.get(&first_auto).unwrap().auto.is_none());
        idx.delete(&mine).unwrap();
        assert!(idx.get(&mine).is_none());
        assert_eq!(idx.latest_of_set("set").unwrap().created, 9);
        assert_eq!(clean_name(&"x".repeat(50)).unwrap().len(), NAME_MAX);
    }

    #[test]
    fn the_automatic_name_says_mode_players_and_round() {
        crate::i18n::set_language("en");
        assert_eq!(summary("Free for all · 5 wins", 4, 2, Some(7)), "Free for all · 5 wins · 4 players + 2 AI · round 7");
        assert_eq!(summary("", 1, 0, None), "1 player");
        let de = crate::i18n::Catalogs::for_languages(&["de"]);
        let n = |n: u32| crate::i18n::Arg::from(n);
        assert_eq!(de.format("wz-ui-save-players-ai", &[("players", n(4)), ("ai", n(2))]), "4 Spieler + 2 KI");
    }
}
